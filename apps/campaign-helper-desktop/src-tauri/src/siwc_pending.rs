/*!
 * Unverified issued OAuth client recovery, separate from signed account catalog.
 * Nothing here is a credential or a granted account. Retain only the issued
 * client ID and stable local host binding to restart with fresh PKCE/code.
 */
use keyring::v1::{Entry, Error};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
#[cfg(not(debug_assertions))]
const SERVICE: &str = "com.dicebox.campaign-helper.siwc";
#[cfg(not(debug_assertions))]
fn service() -> &'static str { SERVICE }
#[cfg(debug_assertions)]
fn service() -> &'static str { crate::dev_sandbox::credential_service() }
const SLOT: &str = "unfinished-issued-client-v1";
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Pending {
    version: u32,
    host: String,
    client: String,
}
fn valid(x: &Pending) -> bool {
    x.version == 1
        && x.host.starts_with("urn:uuid:")
        && x.host.len() == 45
        && x.host
            .bytes()
            .skip(9)
            .all(|b| b.is_ascii_hexdigit() || b == b'-')
        && x.client.starts_with("oaiapp_")
        && (15..=180).contains(&x.client.len())
        && x.client
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn entry() -> Result<Entry, &'static str> {
    Entry::new(service(), SLOT).map_err(|_| "Protected unfinished-registration slot unavailable")
}
fn mutex() -> &'static Mutex<()> {
    static M: OnceLock<Mutex<()>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(()))
}
fn decode(raw: &str, host: &str) -> Result<String, &'static str> {
    if raw.len() > 400 {
        return Err("Oversized unfinished registration");
    }
    let x: Pending = serde_json::from_str(raw).map_err(|_| "Corrupt unfinished registration")?;
    if !valid(&x) || x.host != host {
        return Err("Unfinished registration host binding mismatch");
    }
    Ok(x.client)
}
pub(crate) fn read(host: &str) -> Result<Option<String>, &'static str> {
    let _guard = mutex()
        .lock()
        .map_err(|_| "Unfinished registration lock unavailable")?;
    match entry()?.get_password() {
        Ok(raw) => decode(&raw, host).map(Some),
        Err(Error::NoEntry) => Ok(None),
        Err(_) => Err("Unfinished registration inaccessible"),
    }
}
/// Called only after state-verified callback and before POST code exchange.
pub(crate) fn preserve(host: &str, client: &str) -> Result<(), &'static str> {
    let new = Pending {
        version: 1,
        host: host.into(),
        client: client.into(),
    };
    if !valid(&new) {
        return Err("Invalid unfinished issued OAuth client");
    }
    let _guard = mutex()
        .lock()
        .map_err(|_| "Unfinished registration lock unavailable")?;
    let slot = entry()?;
    match slot.get_password() {
        Ok(raw) => {
            if decode(&raw, host)? == client {
                return Ok(());
            }
            return Err("Different unfinished registration is pending");
        }
        Err(Error::NoEntry) => {}
        Err(_) => return Err("Unfinished registration inaccessible"),
    }
    let raw = serde_json::to_string(&new).map_err(|_| "Unfinished registration encode failed")?;
    slot.set_password(&raw)
        .map_err(|_| "Unfinished client ID protection failed")
}
/// Delete only the unverified, exactly host/client-bound pending registration.
/// Never access signed-in accounts or per-account OAuth credentials.
fn clear_from_entry(slot: &Entry, host: &str, client: &str) -> Result<(), &'static str> {
    match slot.get_password() {
        Ok(raw) => {
            if decode(&raw, host)? != client {
                return Err("Unfinished registration client does not match");
            }
            slot.delete_credential()
                .map_err(|_| "Unfinished registration removal failed")
        }
        Err(Error::NoEntry) => Ok(()),
        Err(_) => Err("Unfinished registration inaccessible"),
    }
}
pub(crate) fn clear_matching(host: &str, client: &str) -> Result<(), &'static str> {
    let _guard = mutex()
        .lock()
        .map_err(|_| "Unfinished registration lock unavailable")?;
    clear_from_entry(&entry()?, host, client)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_record_is_not_a_verified_identity_or_token() {
        let p = Pending {
            version: 1,
            host: "urn:uuid:39d3dd86-6b8f-4899-a38d-592684b80dd3".into(),
            client: "oaiapp_unfinished_client_001".into(),
        };
        assert!(valid(&p));
        let encoded = serde_json::to_string(&p).unwrap();
        assert_eq!(decode(&encoded, &p.host).unwrap(), p.client);
        for banned in [
            "subject",
            "access_token",
            "refresh_token",
            "id_token",
            "code_verifier",
        ] {
            assert!(!encoded.contains(banned));
        }
        assert!(decode(&encoded, "urn:uuid:49d3dd86-6b8f-4899-a38d-592684b80dd3").is_err());
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn separate_synthetic_os_pending_item_can_be_written_read_deleted() {
        let mut b = [0u8; 12];
        getrandom::fill(&mut b).unwrap();
        let slot = format!(
            "synthetic-dch-pending-{}",
            b.iter().map(|v| format!("{v:02x}")).collect::<String>()
        );
        let service = "com.dicebox.siwc.pending.test-only";
        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                if let Ok(e) = Entry::new("com.dicebox.siwc.pending.test-only", &self.0) {
                    let _ = e.delete_credential();
                }
            }
        }
        let _cleanup = Cleanup(slot.clone());
        let e = Entry::new(service, &slot).unwrap();
        let record = Pending {
            version: 1,
            host: "urn:uuid:39d3dd86-6b8f-4899-a38d-592684b80dd3".into(),
            client: "oaiapp_unfinished_client_001".into(),
        };
        e.set_password(&serde_json::to_string(&record).unwrap())
            .unwrap();
        assert_eq!(
            decode(&e.get_password().unwrap(), &record.host).unwrap(),
            record.client
        );

        assert!(clear_from_entry(&e, &record.host, "oaiapp_other_client_002").is_err());
        assert!(e.get_password().is_ok());
        assert!(clear_from_entry(
            &e,
            "urn:uuid:49d3dd86-6b8f-4899-a38d-592684b80dd3",
            &record.client
        )
        .is_err());
        assert!(e.get_password().is_ok());
        clear_from_entry(&e, &record.host, &record.client).unwrap();
        assert!(matches!(e.get_password(), Err(Error::NoEntry)));
    }
}
