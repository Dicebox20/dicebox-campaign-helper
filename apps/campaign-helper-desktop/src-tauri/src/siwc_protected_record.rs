/*!
 * Native Windows credential records with large OAuth token support.
 * WinCred generic entries have a hard 2560-byte payload cap.
 * Keep each chunk in a separate OS credential and atomically publish a
 * short generation manifest only after all fragments are safely written.
 * No secret ever enters React, browser storage, SQLite, or plaintext disk.
 */
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use keyring::v1::{Entry, Error};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
const PREFIX: &str = "DCH-SIWC-CRED-CHUNKS-V1:";
const SEGMENT_SIZE: usize = 700;
const DIRECT_SIZE_LIMIT: usize = 1000;
const MAX_TEXT_BYTES: usize = 131072;
const MAX_CHUNKS: usize = 256;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u64,
    generation: String,
    count: u16,
    bytes: u32,
    digest: String,
}
fn entry(service: &str, slot: &str) -> Result<Entry, &'static str> {
    Entry::new(service, slot).map_err(|_| "OS credential storage unavailable")
}
fn fragment_key(slot: &str, generation: &str, index: usize) -> String {
    format!("{slot}.siwc-chunk.{generation}.{index:03}")
}
fn validated_manifest(text: &str) -> Result<Option<Manifest>, &'static str> {
    let Some(raw) = text.strip_prefix(PREFIX) else {
        return Ok(None);
    };
    let m: Manifest = serde_json::from_str(raw).map_err(|_| "Invalid credential manifest")?;
    if m.version != 1
        || m.generation.len() != 22
        || m.generation
            .bytes()
            .any(|b| !b.is_ascii_alphanumeric() && b != b'_' && b != b'-')
        || m.count == 0
        || m.count as usize > MAX_CHUNKS
        || m.bytes == 0
        || m.bytes as usize > MAX_TEXT_BYTES
        || m.digest.len() != 43
    {
        return Err("Malformed OS credential manifest");
    }
    if ((m.bytes as usize + SEGMENT_SIZE - 1) / SEGMENT_SIZE) != m.count as usize {
        return Err("Credential fragment count mismatch");
    }
    Ok(Some(m))
}
fn remove_fragments(service: &str, slot: &str, manifest: &Manifest) {
    for i in 0..manifest.count as usize {
        if let Ok(item) = entry(service, &fragment_key(slot, &manifest.generation, i)) {
            let _ = item.delete_credential();
        }
    }
}
fn decode_record(service: &str, slot: &str, manifest: &Manifest) -> Result<String, &'static str> {
    let mut full = Vec::with_capacity(manifest.bytes as usize);
    for i in 0..manifest.count as usize {
        let value = entry(service, &fragment_key(slot, &manifest.generation, i))?
            .get_password()
            .map_err(|_| "A credential fragment is unavailable")?;
        if value.is_empty() || value.len() > 1300 {
            return Err("Invalid credential fragment size");
        }
        let part = URL_SAFE_NO_PAD
            .decode(value)
            .map_err(|_| "Invalid credential fragment")?;
        if part.is_empty() || part.len() > SEGMENT_SIZE || full.len() + part.len() > MAX_TEXT_BYTES
        {
            return Err("Invalid credential fragment length");
        }
        full.extend_from_slice(&part);
    }
    if full.len() != manifest.bytes as usize
        || URL_SAFE_NO_PAD.encode(Sha256::digest(&full)) != manifest.digest
    {
        return Err("Protected credential fragments did not match");
    }
    String::from_utf8(full).map_err(|_| "Invalid encoded protected credentials")
}
fn decode(service: &str, slot: &str, raw: String) -> Result<String, &'static str> {
    if let Some(m) = validated_manifest(&raw)? {
        decode_record(service, slot, &m)
    } else if raw.len() <= MAX_TEXT_BYTES {
        Ok(raw) // Backward compatible with small legacy single-slot records.
    } else {
        Err("Oversized legacy credential record")
    }
}
pub(crate) fn read_optional(service: &str, slot: &str) -> Result<Option<String>, &'static str> {
    match entry(service, slot)?.get_password() {
        Ok(raw) => decode(service, slot, raw).map(Some),
        Err(Error::NoEntry) => Ok(None),
        Err(_) => Err("OS credential unavailable"),
    }
}
pub(crate) fn read(service: &str, slot: &str) -> Result<String, &'static str> {
    read_optional(service, slot)?.ok_or("No protected ChatGPT account record")
}
/// Commit complete generation through the small manifest slot only AFTER
/// fragments verify. Failed writes retain the previous complete generation.
pub(crate) fn write(service: &str, slot: &str, text: &str) -> Result<(), &'static str> {
    if text.is_empty() || text.len() > MAX_TEXT_BYTES {
        return Err("Invalid protected record length");
    }
    let original = entry(service, slot)?;
    let previous = match original.get_password() {
        Ok(raw) => {
            // Refuse to overwrite an existing corrupt record.
            let _ = decode(service, slot, raw.clone())?;
            Some(raw)
        }
        Err(Error::NoEntry) => None,
        Err(_) => return Err("Could not inspect prior protected account"),
    };
    let old_manifest = match previous.as_deref() {
        Some(raw) => validated_manifest(raw)?,
        None => None,
    };
    if text.len() <= DIRECT_SIZE_LIMIT {
        original
            .set_password(text)
            .map_err(|_| "OS credential write failed")?;
        if let Some(old) = old_manifest.as_ref() {
            remove_fragments(service, slot, old)
        }
        return Ok(());
    }
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| "Cannot allocate secure credential generation")?;
    let generation = URL_SAFE_NO_PAD.encode(random);
    let count = text.len().div_ceil(SEGMENT_SIZE);
    if count == 0 || count > MAX_CHUNKS {
        return Err("Protected account needs too many chunks");
    }
    let manifest = Manifest {
        version: 1,
        generation,
        count: count as u16,
        bytes: text.len() as u32,
        digest: URL_SAFE_NO_PAD.encode(Sha256::digest(text.as_bytes())),
    };
    let result = (|| {
        for (i, part) in text.as_bytes().chunks(SEGMENT_SIZE).enumerate() {
            entry(service, &fragment_key(slot, &manifest.generation, i))?
                .set_password(&URL_SAFE_NO_PAD.encode(part))
                .map_err(|_| "OS credential fragment write failed")?;
        }
        // Verify newly written fragments before switching the live manifest.
        if decode_record(service, slot, &manifest)? != text {
            return Err("Protected credential fragment readback failed");
        }
        let encoded = PREFIX.to_owned()
            + &serde_json::to_string(&manifest).map_err(|_| "Manifest encoding unavailable")?;
        original
            .set_password(&encoded)
            .map_err(|_| "OS credential commit failed")
    })();
    if result.is_err() {
        remove_fragments(service, slot, &manifest);
        return result;
    }
    if let Some(old) = old_manifest.as_ref() {
        remove_fragments(service, slot, old)
    }
    Ok(())
}
pub(crate) fn delete(service: &str, slot: &str) -> Result<(), &'static str> {
    let original = entry(service, slot)?;
    let raw = original
        .get_password()
        .map_err(|_| "OS account credential unavailable")?;
    let current = validated_manifest(&raw)?;
    // Revocation starts with the committed manifest; no stale plan entry is
    // ever readable after this delete succeeds.
    original
        .delete_credential()
        .map_err(|_| "OS account removal failed")?;
    if let Some(m) = current.as_ref() {
        remove_fragments(service, slot, m)
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (String, String) {
        let mut x = [0u8; 16];
        getrandom::fill(&mut x).unwrap();
        (
            "com.dicebox.siwc.synthetic.chunk-test".into(),
            format!("synthetic-{}", URL_SAFE_NO_PAD.encode(x)),
        )
    }
    #[test]
    fn split_record_generation_is_bounded_and_fail_closed() {
        assert_eq!(SEGMENT_SIZE, 700);
        assert_eq!(DIRECT_SIZE_LIMIT, 1000);
        assert!(validated_manifest("ordinary OAuth JSON").unwrap().is_none());
        assert!(validated_manifest("DCH-SIWC-CRED-CHUNKS-V1:{").is_err());
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn synthetic_large_token_record_is_atomic_readable_and_deletable() {
        let (service, slot) = fixture();
        struct Cleanup(String, String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = delete(&self.0, &self.1);
            }
        }
        let _cleanup = Cleanup(service.clone(), slot.clone());
        assert!(read_optional(&service, &slot).unwrap().is_none());
        let initial = "old".repeat(1150);
        let replacement = "new-token".repeat(925);
        write(&service, &slot, &initial).unwrap();
        assert_eq!(read(&service, &slot).unwrap(), initial);
        write(&service, &slot, &replacement).unwrap();
        assert_eq!(read(&service, &slot).unwrap(), replacement);
        write(&service, &slot, "small identity-only").unwrap();
        assert_eq!(read(&service, &slot).unwrap(), "small identity-only");
        delete(&service, &slot).unwrap();
        assert!(read_optional(&service, &slot).unwrap().is_none());
    }
}
