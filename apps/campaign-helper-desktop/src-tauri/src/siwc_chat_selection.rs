/*! Fixed, native-only selected ChatGPT registration ID.
 * Stored as protected metadata in its own Windows Credential Manager slot.
 * This does not contain an OAuth token or grant any permission.
 */
use crate::siwc_accounts::select_registration;
use crate::siwc_credentials::plan_grant_enabled;
use keyring::v1::{Entry, Error};
use std::sync::{Mutex, OnceLock};

#[cfg(not(debug_assertions))]
const SERVICE: &str = "com.dicebox.campaign-helper.siwc";
#[cfg(not(debug_assertions))]
fn service() -> &'static str { SERVICE }
#[cfg(debug_assertions)]
fn service() -> &'static str { crate::dev_sandbox::credential_service() }
const SLOT: &str = "active-chatgpt-registration-v1";
fn lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}
fn entry() -> Result<Entry, &'static str> {
    Entry::new(service(), SLOT).map_err(|_| "SIWC_CHAT_ACCOUNT_STORE_UNAVAILABLE")
}
fn valid_client(client: &str) -> bool {
    client.starts_with("oaiapp_")
        && client.len() >= 15
        && client.len() <= 180
        && client
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
fn read_from(slot: &Entry) -> Result<Option<String>, &'static str> {
    match slot.get_password() {
        Ok(raw) if valid_client(&raw) => Ok(Some(raw)),
        Ok(_) => Err("SIWC_CHAT_ACCOUNT_SELECTION_INVALID"),
        Err(Error::NoEntry) => Ok(None),
        Err(_) => Err("SIWC_CHAT_ACCOUNT_STORE_UNAVAILABLE"),
    }
}
pub(crate) fn selected_client() -> Result<Option<String>, &'static str> {
    let _guard = lock()
        .lock()
        .map_err(|_| "SIWC_CHAT_ACCOUNT_STORE_UNAVAILABLE")?;
    read_from(&entry()?)
}
pub(crate) fn select_client(client: &str) -> Result<(), &'static str> {
    if !valid_client(client) {
        return Err("SIWC_CHAT_ACCOUNT_SELECTION_INVALID");
    }
    let identity =
        select_registration(client).map_err(|_| "SIWC_CHAT_ACCOUNT_SELECTION_INVALID")?;
    if !plan_grant_enabled(&identity).map_err(|_| "SIWC_CHAT_ACCOUNT_STATUS_UNAVAILABLE")? {
        return Err("SIWC_CHAT_ACCOUNT_PLAN_NOT_GRANTED");
    }
    let _guard = lock()
        .lock()
        .map_err(|_| "SIWC_CHAT_ACCOUNT_STORE_UNAVAILABLE")?;
    entry()?
        .set_password(client)
        .map_err(|_| "SIWC_CHAT_ACCOUNT_STORE_UNAVAILABLE")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_requires_a_valid_issued_registration_format() {
        for bad in [
            "",
            "oaiapp_bad",
            "other_provider_long_id",
            "oaiapp_spaces are never valid",
            "oaiapp_\nline_break_not_allowed",
        ] {
            assert!(!valid_client(bad));
        }
        assert!(valid_client("oaiapp_account_123456789"));
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn synthetic_protected_selection_round_trip_is_isolated() {
        let mut entropy = [0u8; 12];
        getrandom::fill(&mut entropy).unwrap();
        let suffix = entropy
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let service = "com.dicebox.campaign-helper.test-chat-selector";
        let slot = format!("synthetic-only-selection-{suffix}");
        struct Cleanup(String, String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                if let Ok(e) = Entry::new(&self.0, &self.1) {
                    let _ = e.delete_credential();
                }
            }
        }
        let _cleanup = Cleanup(service.to_owned(), slot.clone());
        let item = Entry::new(service, &slot).unwrap();
        assert!(read_from(&item).unwrap().is_none());
        item.set_password("oaiapp_test_account_A12345").unwrap();
        assert_eq!(
            read_from(&item).unwrap().as_deref(),
            Some("oaiapp_test_account_A12345")
        );
        item.set_password("oaiapp_test_account_B12345").unwrap();
        assert_eq!(
            read_from(&item).unwrap().as_deref(),
            Some("oaiapp_test_account_B12345")
        );
        item.set_password("not-an-oauth-client").unwrap();
        assert!(read_from(&item).is_err());
        item.delete_credential().unwrap();
        assert!(read_from(&item).unwrap().is_none());
    }
}
