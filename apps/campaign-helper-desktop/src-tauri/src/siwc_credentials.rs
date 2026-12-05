/*!
 * Native-only SIWC credential boundary. Never expose OAuth tokens or account
 * secrets through Tauri invoke, React, logs, project files, or the DCH KB.
 * This uses the existing Windows native OS credential store, in a separate
 * service from any API key. No real user credential is read during tests.
 */
use crate::siwc_identity::VerifiedIdentity;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
#[cfg(not(debug_assertions))]
const SERVICE: &str = "com.dicebox.campaign-helper.siwc";
#[cfg(not(debug_assertions))]
fn service() -> &'static str { SERVICE }
#[cfg(debug_assertions)]
fn service() -> &'static str { crate::dev_sandbox::credential_service() }
const RECORD_VERSION: u64 = 1;
const REQUIRED_SCOPES: [&str; 2] = ["resource.invoke", "chatgpt.tokens.use.direct"];

#[derive(Serialize, Deserialize)]
pub(crate) struct PlanCredentials {
    schema_version: u64,
    issuer: String,
    client_id: String,
    subject: String,
    scope: String,
    access_token: String,
    refresh_token: Option<String>,
    id_token_hint: Option<String>,
    access_expires_at: i64,
    earliest_refresh_at: Option<i64>,
}
impl PlanCredentials {
    pub(crate) fn should_refresh(
        &self,
        identity: &VerifiedIdentity,
        now: i64,
    ) -> Result<bool, &'static str> {
        self.check_for(identity)?;
        if now <= 0 {
            return Err("SIWC_REFRESH_CLOCK_INVALID");
        }
        Ok(self.access_expires_at <= now.saturating_add(120))
    }
    pub(crate) fn refresh_earliest(
        &self,
        identity: &VerifiedIdentity,
        now: i64,
    ) -> Result<(), &'static str> {
        self.check_for(identity)?;
        if now <= 0 {
            return Err("SIWC_REFRESH_CLOCK_INVALID");
        }
        if self.refresh_token.is_none() {
            return Err("SIWC_REFRESH_LOGIN_REQUIRED");
        }
        if self.earliest_refresh_at.is_some_and(|date| date > now) {
            return Err("SIWC_REFRESH_TOO_EARLY");
        }
        Ok(())
    }
    pub(crate) fn native_access_if_fresh<'a>(
        &'a self,
        identity: &VerifiedIdentity,
        now: i64,
    ) -> Result<&'a str, &'static str> {
        self.check_for(identity)?;
        if now <= 0 || self.access_expires_at <= now.saturating_add(60) {
            return Err("SIWC_PLAN_REAUTHORIZE_REQUIRED");
        }
        Ok(&self.access_token)
    }
    pub(crate) fn check_for(&self, identity: &VerifiedIdentity) -> Result<(), &'static str> {
        if self.schema_version != RECORD_VERSION
            || self.issuer != identity.issuer
            || self.client_id != identity.client_id
            || self.subject != identity.subject
        {
            return Err("Protected SIWC credentials do not match verified identity");
        }
        if !has_required_plan_scopes(&self.scope) {
            return Err("ChatGPT plan permission not granted");
        }
        if self.access_token.is_empty()
            || self.access_token.len() > 32768
            || self
                .refresh_token
                .as_ref()
                .is_some_and(|t| t.is_empty() || t.len() > 32768)
            || self
                .id_token_hint
                .as_ref()
                .is_some_and(|t| t.is_empty() || t.len() > 32768)
        {
            return Err("Invalid OAuth token field");
        }
        if self.access_expires_at <= 0 {
            return Err("Missing OAuth token expiry");
        }
        Ok(())
    }
}
/// A verified account can be signed in without permission to use its plan.
/// Its protected record intentionally cannot deserialize as PlanCredentials,
/// so existing inference callers fail closed after a downgrade.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct IdentityOnlyRecord {
    schema_version: u64,
    grant_state: String,
    issuer: String,
    client_id: String,
    subject: String,
    scope: String,
    id_token_hint: String,
    verified_id_expires_at: i64,
}
impl IdentityOnlyRecord {
    pub(crate) fn check_for(&self, identity: &VerifiedIdentity) -> Result<(), &'static str> {
        if self.schema_version != 2
            || self.grant_state != "identity_only"
            || self.issuer != identity.issuer
            || self.client_id != identity.client_id
            || self.subject != identity.subject
            || self.id_token_hint.is_empty()
            || self.id_token_hint.len() > 16384
            || self.verified_id_expires_at <= 0
            || !self.scope.split_ascii_whitespace().any(|s| s == "openid")
            || has_required_plan_scopes(&self.scope)
        {
            return Err("Invalid or unauthorized identity-only connection");
        }
        Ok(())
    }
}
pub(crate) fn from_verified_identity_only(
    identity: &VerifiedIdentity,
    token: &Value,
) -> Result<IdentityOnlyRecord, &'static str> {
    let scope = token
        .get("scope")
        .and_then(Value::as_str)
        .ok_or("Token response missing identity scope")?;
    if !scope.split_ascii_whitespace().any(|s| s == "openid") || has_required_plan_scopes(scope) {
        return Err("Unexpected identity-only scope");
    }
    let hint = token
        .get("id_token")
        .and_then(Value::as_str)
        .ok_or("Token response missing signed identity")?;
    let record = IdentityOnlyRecord {
        schema_version: 2,
        grant_state: "identity_only".into(),
        issuer: identity.issuer.into(),
        client_id: identity.client_id.clone(),
        subject: identity.subject.clone(),
        scope: scope.into(),
        id_token_hint: hint.into(),
        verified_id_expires_at: identity.expires_at,
    };
    record.check_for(identity)?;
    Ok(record)
}
/// Overwrite the SAME per-account OS credential slot so an old plan token is
/// not retained when the user reauthorizes without plan permission.
pub(crate) fn store_identity_only(
    identity: &VerifiedIdentity,
    record: &IdentityOnlyRecord,
) -> Result<(), &'static str> {
    record.check_for(identity)?;
    let text = serde_json::to_string(record).map_err(|_| "Invalid identity record")?;
    vault_write(identity, &text).map_err(|_| "OS identity storage failed")
}
pub(crate) fn plan_grant_enabled(identity: &VerifiedIdentity) -> Result<bool, &'static str> {
    let text = vault_read(identity).map_err(|_| "Account record inaccessible")?;
    if text.len() > 131072 {
        return Err("Oversized protected account record");
    }
    if let Ok(identity_only) = serde_json::from_str::<IdentityOnlyRecord>(&text) {
        identity_only.check_for(identity)?;
        return Ok(false);
    }
    let plan: PlanCredentials =
        serde_json::from_str(&text).map_err(|_| "Malformed protected account record")?;
    plan.check_for(identity)?;
    Ok(true)
}
/// Internal returning-sign-in hint. Never log or forward to frontend; pass
/// only as id_token_hint at the trusted OpenAI authorization endpoint.
pub(crate) fn read_protected_id_token_hint(
    identity: &VerifiedIdentity,
) -> Result<String, &'static str> {
    let text = vault_read(identity).map_err(|_| "Protected sign-in hint unavailable")?;
    if text.len() > 131072 {
        return Err("Oversized protected sign-in hint");
    }
    if let Ok(identity_only) = serde_json::from_str::<IdentityOnlyRecord>(&text) {
        identity_only.check_for(identity)?;
        return Ok(identity_only.id_token_hint);
    }
    let plan: PlanCredentials =
        serde_json::from_str(&text).map_err(|_| "Invalid protected account record")?;
    plan.check_for(identity)?;
    plan.id_token_hint.ok_or("No retained verified ID token")
}
pub(crate) fn read_optional_returning_hint(
    identity: &VerifiedIdentity,
) -> Result<Option<String>, &'static str> {
    if vault_read_optional(identity)?.is_some() {
        read_protected_id_token_hint(identity).map(Some)
    } else {
        Ok(None)
    }
}
pub(crate) fn has_required_plan_scopes(scope: &str) -> bool {
    let granted = scope.split_ascii_whitespace().collect::<Vec<_>>();
    REQUIRED_SCOPES
        .iter()
        .all(|required| granted.contains(required))
}
fn account_key(identity: &VerifiedIdentity) -> Result<String, &'static str> {
    if identity.issuer != "https://auth.openai.com"
        || identity.client_id.is_empty()
        || identity.subject.is_empty()
    {
        return Err("Untrusted account identity");
    }
    let message = format!(
        "{}\0{}\0{}",
        identity.issuer, identity.client_id, identity.subject
    );
    let fingerprint = URL_SAFE_NO_PAD.encode(Sha256::digest(message.as_bytes()));
    Ok(format!("siwc-{fingerprint}"))
}
fn entry(identity: &VerifiedIdentity) -> Result<keyring::v1::Entry, &'static str> {
    let slot = account_key(identity)?;
    keyring::v1::Entry::new(service(), &slot).map_err(|_| "OS credential entry unavailable")
}
/// Only pass a token endpoint JSON response AFTER signature verification of
/// the corresponding id_token AND identity/client/nonce/account binding.
fn vault_write(identity: &VerifiedIdentity, text: &str) -> Result<(), &'static str> {
    crate::siwc_protected_record::write(service(), &account_key(identity)?, text)
}
fn vault_read(identity: &VerifiedIdentity) -> Result<String, &'static str> {
    crate::siwc_protected_record::read(service(), &account_key(identity)?)
}
fn vault_read_optional(identity: &VerifiedIdentity) -> Result<Option<String>, &'static str> {
    crate::siwc_protected_record::read_optional(service(), &account_key(identity)?)
}
fn vault_delete(identity: &VerifiedIdentity) -> Result<(), &'static str> {
    crate::siwc_protected_record::delete(service(), &account_key(identity)?)
}
pub(crate) fn from_verified_exchange(
    identity: &VerifiedIdentity,
    token: &Value,
    now: i64,
) -> Result<PlanCredentials, &'static str> {
    if now <= 0 {
        return Err("Invalid token exchange time");
    }
    let scope = token
        .get("scope")
        .and_then(Value::as_str)
        .ok_or("Token response granted no scopes")?;
    if !has_required_plan_scopes(scope) {
        return Err("No ChatGPT plan usage authorization");
    }
    let access = token
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or("Token response has no access token")?;
    let lifetime = token
        .get("expires_in")
        .and_then(Value::as_i64)
        .ok_or("Token response has no expiry")?;
    if lifetime <= 0 || lifetime > 86400 {
        return Err("Implausible access token lifetime");
    }
    if token.get("token_type").and_then(Value::as_str) != Some("Bearer") {
        return Err("Unexpected access token type");
    }
    let stored = PlanCredentials {
        schema_version: RECORD_VERSION,
        issuer: identity.issuer.into(),
        client_id: identity.client_id.clone(),
        subject: identity.subject.clone(),
        scope: scope.into(),
        access_token: access.into(),
        refresh_token: token
            .get("refresh_token")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        id_token_hint: token
            .get("id_token")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        access_expires_at: now.saturating_add(lifetime),
        earliest_refresh_at: token.get("earliest_refresh_at").and_then(Value::as_i64),
    };
    stored.check_for(identity)?;
    Ok(stored)
}
/// Store/replace a complete record in the protected OS credential store, not
/// in project artifacts or browser storage. Errors are redacted.
/// Refresh is always scoped to a previously signed, exact account identity.
/// This only constructs native form data; it never sends tokens to frontend.
pub(crate) fn refresh_request_fields(
    identity: &VerifiedIdentity,
    previous: &PlanCredentials,
) -> Result<Vec<(&'static str, String)>, &'static str> {
    previous.check_for(identity)?;
    let refresh = previous
        .refresh_token
        .as_deref()
        .ok_or("No renewable SIWC token")?;
    if refresh.is_empty() {
        return Err("Missing renewable SIWC token");
    }
    Ok(vec![
        ("grant_type", "refresh_token".into()),
        ("client_id", identity.client_id.clone()),
        ("refresh_token", refresh.into()),
        ("resource", "https://api.openai.com/v1".into()),
    ])
}
/// Prepare an all-or-nothing replacement after a successful TLS refresh reply.
/// The old record is never edited on a rejection. Retain only the original,
/// previously validated ID-token hint: a refreshed ID token (if supplied)
/// needs separate signature/claim validation before it may be trusted.
pub(crate) fn rotated_refresh_record(
    identity: &VerifiedIdentity,
    previous: &PlanCredentials,
    fresh: &Value,
    now: i64,
) -> Result<PlanCredentials, &'static str> {
    previous.check_for(identity)?;
    if now <= 0 {
        return Err("Invalid refresh clock");
    }
    let new_refresh = fresh
        .get("refresh_token")
        .and_then(Value::as_str)
        .ok_or("Rotating refresh token missing")?;
    if new_refresh.is_empty() || previous.refresh_token.as_deref() == Some(new_refresh) {
        return Err("Refresh token was not rotated");
    }
    let scope = fresh
        .get("scope")
        .and_then(Value::as_str)
        .ok_or("Refreshed scope grant not supplied")?;
    if !has_required_plan_scopes(scope) {
        return Err("ChatGPT plan usage grant was removed");
    }
    let access = fresh
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or("Refreshed access token absent")?;
    let expiration = fresh
        .get("expires_in")
        .and_then(Value::as_i64)
        .ok_or("Missing refreshed expiry")?;
    if expiration <= 0
        || expiration > 86400
        || fresh.get("token_type").and_then(Value::as_str) != Some("Bearer")
    {
        return Err("Refreshed token type or lifetime invalid");
    }
    let result = PlanCredentials {
        schema_version: RECORD_VERSION,
        issuer: identity.issuer.into(),
        client_id: identity.client_id.clone(),
        subject: identity.subject.clone(),
        scope: scope.into(),
        access_token: access.into(),
        refresh_token: Some(new_refresh.into()),
        id_token_hint: previous.id_token_hint.clone(),
        access_expires_at: now.saturating_add(expiration),
        earliest_refresh_at: fresh.get("earliest_refresh_at").and_then(Value::as_i64),
    };
    result.check_for(identity)?;
    Ok(result)
}
pub(crate) fn store_account(
    identity: &VerifiedIdentity,
    credentials: &PlanCredentials,
) -> Result<(), &'static str> {
    credentials.check_for(identity)?;
    let text = serde_json::to_string(credentials).map_err(|_| "Cannot encode credential record")?;
    vault_write(identity, &text).map_err(|_| "OS credential write failed")
}
pub(crate) fn read_account(identity: &VerifiedIdentity) -> Result<PlanCredentials, &'static str> {
    let text = vault_read(identity).map_err(|_| "OS credential not found or inaccessible")?;
    if text.len() > 131072 {
        return Err("Oversized OS credential record");
    }
    let saved: PlanCredentials =
        serde_json::from_str(&text).map_err(|_| "Invalid OS credential record")?;
    saved.check_for(identity)?;
    Ok(saved)
}
pub(crate) fn disconnect_account(identity: &VerifiedIdentity) -> Result<(), &'static str> {
    vault_delete(identity).map_err(|_| "OS credential removal failed")
}
#[cfg(test)]
mod tests {
    use super::*;
    fn identity(subject: &str) -> VerifiedIdentity {
        VerifiedIdentity {
            issuer: "https://auth.openai.com",
            client_id: "oaiapp_fixture12345".into(),
            subject: subject.into(),
            expires_at: 1790003600,
        }
    }
    fn response() -> Value {
        serde_json::json!({"access_token":"TEST_ONLY_dummy_token","refresh_token":"TEST_ONLY_refresh",
            "id_token":"TEST_ONLY_hint","scope":"openid resource.invoke chatgpt.tokens.use.direct offline_access",
            "token_type":"Bearer","expires_in":3600,"earliest_refresh_at":1790000300})
    }
    #[test]
    fn per_verified_account_slot_is_stable_and_distinct() {
        let a = account_key(&identity("accountA")).unwrap();
        assert_eq!(a, account_key(&identity("accountA")).unwrap());
        assert_ne!(a, account_key(&identity("accountB")).unwrap());
        assert!(!a.contains("accountA"));
    }
    #[test]
    fn plan_permission_is_explicit_and_does_not_fall_back_to_api_key() {
        assert!(has_required_plan_scopes(
            "openid resource.invoke chatgpt.tokens.use.direct"
        ));
        assert!(!has_required_plan_scopes("openid resource.invoke"));
        assert!(!has_required_plan_scopes("chatgpt.tokens.use.direct"));
        assert!(from_verified_exchange(
            &identity("accountA"),
            &serde_json::json!({
                "token_type":"Bearer","access_token":"dummy","expires_in":3600,"scope":"openid"
            }),
            1790000000
        )
        .is_err());
    }
    #[test]
    fn only_bearer_scope_grant_can_construct_matching_credential_record() {
        let a = identity("accountA");
        let record = from_verified_exchange(&a, &response(), 1790000000).unwrap();
        assert_eq!(record.access_expires_at, 1790003600);
        assert!(record.check_for(&a).is_ok());
        assert!(record.check_for(&identity("accountB")).is_err());
        let mut wrong = response();
        wrong["token_type"] = serde_json::json!("Basic");
        assert!(from_verified_exchange(&a, &wrong, 1790000000).is_err());
        wrong = response();
        wrong["expires_in"] = serde_json::json!(0);
        assert!(from_verified_exchange(&a, &wrong, 1790000000).is_err());
        wrong = response();
        wrong["access_token"] = serde_json::json!("");
        assert!(from_verified_exchange(&a, &wrong, 1790000000).is_err());
    }
    #[test]
    fn renewable_saved_session_reuses_fresh_access_and_obeys_refresh_earliest() {
        let user = identity("subscriber_saved_account");
        let mut token = response();
        let base = 1_790_000_000;
        token["earliest_refresh_at"] = serde_json::json!(base + 300);
        let record = from_verified_exchange(&user, &token, base).unwrap();
        assert_eq!(record.should_refresh(&user, base).unwrap(), false);
        assert_eq!(
            record.refresh_earliest(&user, base),
            Err("SIWC_REFRESH_TOO_EARLY")
        );
        assert_eq!(record.refresh_earliest(&user, base + 301), Ok(()));
        assert_eq!(record.should_refresh(&user, base + 3540).unwrap(), true);
        assert_eq!(
            record.native_access_if_fresh(&user, base + 3540),
            Err("SIWC_PLAN_REAUTHORIZE_REQUIRED")
        );
    }
    #[test]
    fn refresh_form_is_exact_and_never_sets_scope_or_client_secret() {
        let account = identity("fixture-refresh");
        let saved = from_verified_exchange(&account, &response(), 1790000000).unwrap();
        let fields = refresh_request_fields(&account, &saved).unwrap();
        assert_eq!(
            fields.iter().find(|(k, _)| *k == "grant_type").unwrap().1,
            "refresh_token"
        );
        assert_eq!(
            fields.iter().find(|(k, _)| *k == "client_id").unwrap().1,
            account.client_id
        );
        assert_eq!(
            fields.iter().find(|(k, _)| *k == "resource").unwrap().1,
            "https://api.openai.com/v1"
        );
        assert!(!fields
            .iter()
            .any(|(k, _)| *k == "scope" || *k == "client_secret"));
        assert!(refresh_request_fields(&identity("another-account"), &saved).is_err());
    }
    #[test]
    fn refresh_requires_rotating_replacement_and_preserves_identity_and_hint() {
        let account = identity("fixture-refresh");
        let previous = from_verified_exchange(&account, &response(), 1790000000).unwrap();
        let mut fresh = response();
        fresh["access_token"] = serde_json::json!("TEST_ONLY_rotated_access");
        fresh["refresh_token"] = serde_json::json!("TEST_ONLY_rotated_refresh");
        fresh["id_token"] = serde_json::json!("UNVERIFIED_NEW_ID_TOKEN_SHOULD_NOT_BE_RETAINED");
        let next = rotated_refresh_record(&account, &previous, &fresh, 1790001000).unwrap();
        assert_eq!(next.access_token, "TEST_ONLY_rotated_access");
        assert_eq!(
            next.refresh_token.as_deref(),
            Some("TEST_ONLY_rotated_refresh")
        );
        assert_eq!(next.id_token_hint.as_deref(), Some("TEST_ONLY_hint"));
        assert_eq!(next.access_expires_at, 1790004600);
        assert_eq!(previous.refresh_token.as_deref(), Some("TEST_ONLY_refresh"));
        fresh["refresh_token"] = serde_json::json!("TEST_ONLY_refresh");
        assert!(rotated_refresh_record(&account, &previous, &fresh, 1790001000).is_err());
        fresh["refresh_token"] = serde_json::json!("TEST_ONLY_rotated_refresh");
        fresh["scope"] = serde_json::json!("openid profile");
        assert!(rotated_refresh_record(&account, &previous, &fresh, 1790001000).is_err());
        assert!(
            rotated_refresh_record(&identity("other"), &previous, &response(), 1790001000).is_err()
        );
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn synthetic_windows_keyring_roundtrip_is_removed() {
        // Dedicated random fixture account. Never touches a real ChatGPT
        // account or API key, and always attempts cleanup during unwinding.
        let mut random = [0u8; 12];
        getrandom::fill(&mut random).unwrap();
        let test_subject = format!("dch-siwc-synthetic-{:02x?}", random);
        let user = identity(&test_subject);
        struct Cleanup<'a>(&'a VerifiedIdentity);
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) {
                let _ = disconnect_account(self.0);
            }
        }
        let _cleanup = Cleanup(&user);
        let target = entry(&user).unwrap();
        assert!(
            target.get_password().is_err(),
            "Unique fixture collision; do not overwrite"
        );
        let record = from_verified_exchange(&user, &response(), 1790000000).unwrap();
        store_account(&user, &record).unwrap();
        let loaded = read_account(&user).unwrap();
        assert_eq!(loaded.subject, test_subject);
        assert_eq!(loaded.scope, record.scope);
        disconnect_account(&user).unwrap();
        assert!(
            target.get_password().is_err(),
            "Synthetic credential was not deleted"
        );
    }
    #[test]
    fn signed_identity_without_plan_scope_cannot_be_used_for_inference() {
        let user = identity("synthetic-free");
        let token = serde_json::json!({"scope":"openid profile email",
            "id_token":"SYNTHETIC_SIGNED_ID","access_token":"SYNTHETIC_ACCESS",
            "refresh_token":"SYNTHETIC_REFRESH"});
        let saved = from_verified_identity_only(&user, &token).unwrap();
        let raw = serde_json::to_string(&saved).unwrap();
        assert!(saved.check_for(&user).is_ok());
        assert!(!raw.contains("SYNTHETIC_ACCESS"));
        assert!(!raw.contains("SYNTHETIC_REFRESH"));
        assert!(serde_json::from_str::<PlanCredentials>(&raw).is_err());
        assert!(from_verified_exchange(&user, &token, 1790000000).is_err());
    }
    #[test]
    fn identity_only_rejects_missing_openid_scope_or_hint() {
        let user = identity("synthetic-free");
        for (scope, hint) in [
            ("profile", "synthetic"),
            (
                "openid resource.invoke chatgpt.tokens.use.direct",
                "synthetic",
            ),
            ("openid", ""),
        ] {
            let token = serde_json::json!({"scope":scope,"id_token":hint});
            assert!(from_verified_identity_only(&user, &token).is_err());
        }
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn synthetic_plan_to_identity_downgrade_revokes_previous_plan_slot() {
        let mut bytes = [0u8; 12];
        getrandom::fill(&mut bytes).unwrap();
        let suffix = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let user = identity(&format!("synthetic-downgrade-{suffix}"));
        struct Cleanup(VerifiedIdentity);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = disconnect_account(&self.0);
            }
        }
        let _cleanup = Cleanup(identity(&user.subject));
        let plan = from_verified_exchange(&user, &response(), 1790000000).unwrap();
        store_account(&user, &plan).unwrap();
        assert!(plan_grant_enabled(&user).unwrap());
        let free = from_verified_identity_only(
            &user,
            &serde_json::json!({
            "scope":"openid profile","id_token":"SYNTHETIC_ID_HINT"}),
        )
        .unwrap();
        store_identity_only(&user, &free).unwrap();
        assert!(!plan_grant_enabled(&user).unwrap());
        assert!(read_account(&user).is_err());
        assert_eq!(
            read_protected_id_token_hint(&user).unwrap(),
            "SYNTHETIC_ID_HINT"
        );
        disconnect_account(&user).unwrap();
        assert!(plan_grant_enabled(&user).is_err());
    }
    /// Windows Generic Credential blob capacity check with a unique fake slot.
    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "manual local keyring capacity probe only; never uses real account"]
    fn manual_windows_keyring_large_synthetic_record_limit() {
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).unwrap();
        let slot = format!("dch-siwc-blob-test-{:02x?}", random);
        let entry = keyring::v1::Entry::new("com.dicebox.siwc.synthetic.capacity", &slot).unwrap();
        struct Cleanup(keyring::v1::Entry);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = self.0.delete_credential();
            }
        }
        let _cleanup =
            Cleanup(keyring::v1::Entry::new("com.dicebox.siwc.synthetic.capacity", &slot).unwrap());
        assert!(
            entry.get_password().is_err(),
            "Synthetic collision must not overwrite"
        );
        let sample = "X".repeat(4096);
        let result = entry.set_password(&sample);
        // For this backend a large record should not be trusted to fit.
        // Failing here would indicate storage capacity is not root cause.
        assert!(
            result.is_err(),
            "This Windows keyring accepted a 4096-byte record"
        );
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn synthetic_realistic_oversized_plan_record_roundtrip() {
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).unwrap();
        let unique = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let account = identity(&format!("synthetic-large-plan-{unique}"));
        struct Cleanup(VerifiedIdentity);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = disconnect_account(&self.0);
            }
        }
        let _cleanup = Cleanup(identity(&account.subject));
        let mut token = response();
        token["access_token"] = serde_json::json!("ACCESS".repeat(320));
        token["refresh_token"] = serde_json::json!("REFRESH".repeat(300));
        token["id_token"] = serde_json::json!("SIGNED".repeat(320));
        let expected = from_verified_exchange(&account, &token, 1790000000).unwrap();
        store_account(&account, &expected).unwrap();
        assert!(plan_grant_enabled(&account).unwrap());
        let restored = read_account(&account).unwrap();
        assert_eq!(
            restored.access_token,
            token["access_token"].as_str().unwrap()
        );
        assert_eq!(
            restored.refresh_token.as_deref(),
            token["refresh_token"].as_str()
        );
        assert_eq!(
            read_protected_id_token_hint(&account).unwrap(),
            token["id_token"].as_str().unwrap()
        );
        let downgraded = from_verified_identity_only(
            &account,
            &serde_json::json!({"id_token":"SYNTHETIC_UNSIGNED_TEST_HINT",
                "scope":"openid profile"}),
        )
        .unwrap();
        store_identity_only(&account, &downgraded).unwrap();
        assert!(!plan_grant_enabled(&account).unwrap());
        assert!(read_account(&account).is_err());
        disconnect_account(&account).unwrap();
        assert!(read_optional_returning_hint(&account).unwrap().is_none());
    }
}
