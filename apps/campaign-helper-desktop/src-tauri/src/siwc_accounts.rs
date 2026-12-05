/*!
 * Native-only SIWC account registration catalog. It retains verified
 * (issuer, issued client_id, sub) mappings independently of renewable tokens.
 * Catalog and credentials live under different Windows keyring items;
 * no project world, source file, browser profile, JS, or SQLite write.
 *
 * The account catalog does not grant ChatGPT-plan usage. Before inference,
 * read/refresh an account-scoped credential and verify granted scopes.
 */
use crate::siwc_credentials::read_account;
use crate::siwc_identity::VerifiedIdentity;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{Mutex, OnceLock};

#[cfg(not(debug_assertions))]
const SERVICE: &str = "com.dicebox.campaign-helper.siwc";
#[cfg(not(debug_assertions))]
fn service() -> &'static str { SERVICE }
#[cfg(debug_assertions)]
fn service() -> &'static str { crate::dev_sandbox::credential_service() }
const CATALOG_SLOT: &str = "registered-chatgpt-accounts-v1";
const ISSUER: &str = "https://auth.openai.com";
const CATALOG_VERSION: u64 = 1;
const MAX_ACCOUNTS: usize = 8;
const MAX_CATALOG_BYTES: usize = 2_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct AccountRegistration {
    pub issuer: String,
    pub client_id: String,
    pub subject: String,
}

impl AccountRegistration {
    pub(crate) fn from_verified(identity: &VerifiedIdentity) -> Result<Self, &'static str> {
        let registration = Self {
            issuer: identity.issuer.into(),
            client_id: identity.client_id.clone(),
            subject: identity.subject.clone(),
        };
        registration.validate()?;
        Ok(registration)
    }
    fn validate(&self) -> Result<(), &'static str> {
        if self.issuer != ISSUER
            || !self.client_id.starts_with("oaiapp_")
            || self.client_id.len() < 15
            || self.client_id.len() > 180
            || !self
                .client_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || self.subject.is_empty()
            || self.subject.len() > 256
            || self.subject.chars().any(char::is_control)
        {
            return Err("Invalid verified account registration");
        }
        Ok(())
    }
    pub(crate) fn to_pending_identity(&self) -> Result<VerifiedIdentity, &'static str> {
        self.validate()?;
        Ok(VerifiedIdentity {
            issuer: ISSUER,
            client_id: self.client_id.clone(),
            subject: self.subject.clone(),
            // Merely a previously signed identity mapping, never a valid new ID token.
            expires_at: 0,
        })
    }
    pub(crate) fn display_label(&self) -> String {
        // Stable, non-email label distinguishes two registrations even when
        // their user identity or the issued IDs' visible suffixes match.
        let digest = Sha256::digest(format!("{}\0{}", self.client_id, self.subject).as_bytes());
        let suffix = self
            .client_id
            .chars()
            .rev()
            .take(5)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>();
        format!(
            "ChatGPT registration · {suffix}-{:02x}{:02x}{:02x}{:02x}",
            digest[0], digest[1], digest[2], digest[3]
        )
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    schema_version: u64,
    registrations: Vec<AccountRegistration>,
}
impl Catalog {
    fn empty() -> Self {
        Self {
            schema_version: CATALOG_VERSION,
            registrations: Vec::new(),
        }
    }
    fn validate(&self) -> Result<(), &'static str> {
        if self.schema_version != CATALOG_VERSION || self.registrations.len() > MAX_ACCOUNTS {
            return Err("Invalid SIWC account catalog schema");
        }
        for (i, entry) in self.registrations.iter().enumerate() {
            entry.validate()?;
            if self.registrations[..i]
                .iter()
                .any(|other| other == entry || other.client_id == entry.client_id)
            {
                return Err("Duplicate SIWC issued client registration");
            }
        }
        Ok(())
    }
    fn insert(&mut self, candidate: AccountRegistration) -> Result<bool, &'static str> {
        self.validate()?;
        candidate.validate()?;
        if let Some(existing) = self
            .registrations
            .iter()
            .find(|a| a.client_id == candidate.client_id)
        {
            if existing != &candidate {
                return Err("Issued SIWC client ID already bound to another identity");
            }
            return Ok(false);
        }
        if self.registrations.len() >= MAX_ACCOUNTS {
            return Err("Protected SIWC account catalog is full");
        }
        self.registrations.push(candidate);
        self.validate()?;
        Ok(true)
    }
}

fn keyring_catalog() -> Result<keyring::v1::Entry, &'static str> {
    keyring::v1::Entry::new(service(), CATALOG_SLOT).map_err(|_| "Protected catalog unavailable")
}
fn synchronized_catalog_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}
fn read_catalog() -> Result<Catalog, &'static str> {
    read_catalog_from(&keyring_catalog()?)
}
fn read_catalog_from(entry: &keyring::v1::Entry) -> Result<Catalog, &'static str> {
    let raw = match entry.get_password() {
        Ok(v) => v,
        Err(keyring::v1::Error::NoEntry) => return Ok(Catalog::empty()),
        Err(_) => return Err("Protected account catalog is inaccessible"),
    };
    if raw.len() > MAX_CATALOG_BYTES {
        return Err("Oversized account catalog");
    }
    let catalog: Catalog =
        serde_json::from_str(&raw).map_err(|_| "Malformed protected account catalog")?;
    catalog.validate()?;
    Ok(catalog)
}
fn write_catalog(catalog: &Catalog) -> Result<(), &'static str> {
    write_catalog_to(&keyring_catalog()?, catalog)
}
fn write_catalog_to(entry: &keyring::v1::Entry, catalog: &Catalog) -> Result<(), &'static str> {
    catalog.validate()?;
    let raw = serde_json::to_string(catalog).map_err(|_| "Could not encode account catalog")?;
    if raw.len() > MAX_CATALOG_BYTES {
        return Err("Protected account catalog exceeds size cap");
    }
    entry
        .set_password(&raw)
        .map_err(|_| "Could not save protected account catalog")
}
/// Read only verified mappings, no token material. A disconnected registration
/// remains available for reauthorization with its original issued client ID.
pub(crate) fn list_registrations() -> Result<Vec<AccountRegistration>, &'static str> {
    let _guard = synchronized_catalog_lock()
        .lock()
        .map_err(|_| "Account catalog lock unavailable")?;
    Ok(read_catalog()?.registrations)
}
/// Called ONLY after the signed ID token, scopes and account credentials were
/// verified and stored. Never replace an issued-client mapping with another sub.
pub(crate) fn record_verified_registration(
    identity: &VerifiedIdentity,
) -> Result<(), &'static str> {
    let account = AccountRegistration::from_verified(identity)?;
    let _guard = synchronized_catalog_lock()
        .lock()
        .map_err(|_| "Account catalog lock unavailable")?;
    let mut catalog = read_catalog()?;
    if catalog.insert(account)? {
        write_catalog(&catalog)?;
    }
    Ok(())
}
/// Unregister exactly one unused issued-client mapping after its separate
/// protected credential was removed. Never infer another account from email.
pub(crate) fn remove_unused_registration(client_id: &str) -> Result<(), &'static str> {
    let _guard = synchronized_catalog_lock()
        .lock()
        .map_err(|_| "SIWC_CATALOG_LOCK_UNAVAILABLE")?;
    let mut catalog = read_catalog()?;
    if !catalog
        .registrations
        .iter()
        .any(|r| r.client_id == client_id)
    {
        return Err("SIWC_UNUSED_ACCOUNT_NOT_FOUND");
    }
    catalog.registrations.retain(|r| r.client_id != client_id);
    write_catalog(&catalog)
}
/// Resolve a native user-selected issued client mapping. Its expired identity
/// is only a comparison target; new OAuth must provide a freshly signed ID token.
pub(crate) fn select_registration(client_id: &str) -> Result<VerifiedIdentity, &'static str> {
    let selected = list_registrations()?
        .into_iter()
        .find(|a| a.client_id == client_id)
        .ok_or("Selected ChatGPT registration is not available")?;
    selected.to_pending_identity()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn registration(client: &str, sub: &str) -> AccountRegistration {
        AccountRegistration {
            issuer: ISSUER.into(),
            client_id: client.into(),
            subject: sub.into(),
        }
    }
    fn identity(client: &str, sub: &str) -> VerifiedIdentity {
        VerifiedIdentity {
            issuer: ISSUER,
            client_id: client.into(),
            subject: sub.into(),
            expires_at: 1790003600,
        }
    }
    #[test]
    fn unused_registration_removal_keeps_selected_mapping_and_identity() {
        let mut c = Catalog::empty();
        let subscribed = registration("oaiapp_plus_saved_A000", "sub_plus");
        let old = registration("oaiapp_free_old_B000", "sub_free");
        c.insert(subscribed.clone()).unwrap();
        c.insert(old.clone()).unwrap();
        c.registrations.retain(|r| r.client_id != old.client_id);
        c.validate().unwrap();
        assert_eq!(c.registrations, [subscribed]);
    }
    #[test]
    fn catalogs_two_clients_with_same_subject_without_mixing_registrations() {
        let mut cat = Catalog::empty();
        let a = registration("oaiapp_same_user_app01", "acct_shared");
        let b = registration("oaiapp_same_user_app02", "acct_shared");
        assert!(cat.insert(a.clone()).unwrap());
        assert!(cat.insert(b.clone()).unwrap());
        assert!(!cat.insert(a.clone()).unwrap());
        assert_eq!(cat.registrations.len(), 2);
        assert_ne!(a.display_label(), b.display_label());
    }
    #[test]
    fn issued_client_cannot_be_rebound_to_a_different_signed_subject() {
        let mut cat = Catalog::empty();
        cat.insert(registration("oaiapp_same_client_01", "acct_original"))
            .unwrap();
        assert!(cat
            .insert(registration("oaiapp_same_client_01", "acct_other"))
            .is_err());
        assert_eq!(cat.registrations[0].subject, "acct_original");
    }
    #[test]
    fn registration_record_is_only_a_pending_account_target_not_new_identity() {
        let signed = identity("oaiapp_some_client01", "acct_somebody");
        let target = AccountRegistration::from_verified(&signed)
            .unwrap()
            .to_pending_identity()
            .unwrap();
        assert_eq!(target.client_id, signed.client_id);
        assert_eq!(target.subject, signed.subject);
        assert_eq!(target.expires_at, 0);
    }
    #[test]
    fn corrupt_or_oversized_catalog_rejected_without_reinitializing() {
        let mut cat = Catalog::empty();
        cat.schema_version = 2;
        assert!(cat.validate().is_err());
        let mut cat = Catalog::empty();
        cat.registrations
            .push(registration("invalid", "acct_somebody"));
        assert!(cat.validate().is_err());
        let mut cat = Catalog::empty();
        for i in 0..9 {
            cat.registrations.push(registration(
                &format!("oaiapp_long_client_{i:02}"),
                &format!("acct_{i:02}"),
            ));
        }
        assert!(cat.validate().is_err());
    }
    #[test]
    fn native_catalog_json_contains_no_tokens_or_browser_profile_information() {
        let mut cat = Catalog::empty();
        cat.insert(registration("oaiapp_test_app_001", "acct_test_001"))
            .unwrap();
        let encoded = serde_json::to_string(&cat).unwrap();
        assert!(!encoded.contains("refresh_token"));
        assert!(!encoded.contains("access_token"));
        assert!(!encoded.contains("id_token"));
        assert!(!encoded.contains("cookie"));
        let restored: Catalog = serde_json::from_str(&encoded).unwrap();
        assert_eq!(restored.registrations.len(), 1);
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn synthetic_protected_catalog_round_trip_and_delete() {
        let mut bytes = [0u8; 12];
        getrandom::fill(&mut bytes).unwrap();
        let suffix = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let slot = format!("dch-test-only-catalog-{suffix}");
        const TEST_SERVICE: &str = "com.dicebox.campaign-helper.siwc-registry-test";
        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                if let Ok(entry) = keyring::v1::Entry::new(TEST_SERVICE, &self.0) {
                    let _ = entry.delete_credential();
                }
            }
        }
        let _cleanup = Cleanup(slot.clone());
        let entry = keyring::v1::Entry::new(TEST_SERVICE, &slot).unwrap();
        assert!(matches!(
            entry.get_password(),
            Err(keyring::v1::Error::NoEntry)
        ));
        let mut expected = Catalog::empty();
        expected
            .insert(registration("oaiapp_synthetic_001", "acct_synthetic_001"))
            .unwrap();
        write_catalog_to(&entry, &expected).unwrap();
        let restored = read_catalog_from(&entry).unwrap();
        assert_eq!(restored.registrations, expected.registrations);
        entry.delete_credential().unwrap();
        assert!(matches!(
            entry.get_password(),
            Err(keyring::v1::Error::NoEntry)
        ));
    }
}
