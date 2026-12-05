/*! Explicit local session sign-out with best-effort OpenAI revocation.
 * No secrets are returned to JS or logs. Remote revocation failure never
 * masquerades as confirmed. The issuer and destination host are pinned.
 */
use crate::siwc_credentials::{disconnect_account, read_account, refresh_request_fields};
use crate::siwc_identity::VerifiedIdentity;
use crate::siwc_renewal::RefreshLease;
use serde_json::Value;
use std::time::Duration;
const DISCOVERY: &str = "https://auth.openai.com/.well-known/openid-configuration";
const ISSUER: &str = "https://auth.openai.com";
const MAX_DISCOVERY: usize = 16_384;
fn sign_out_lease() -> Result<RefreshLease, &'static str> {
    RefreshLease::acquire().map_err(|_| "SIWC_SIGNOUT_REFRESH_IN_PROGRESS")
}
fn trusted_revocation(metadata: &Value) -> Option<String> {
    if metadata.get("issuer").and_then(Value::as_str) != Some(ISSUER) {
        return None;
    }
    let input = metadata.get("revocation_endpoint")?.as_str()?;
    let url = reqwest::Url::parse(input).ok()?;
    if url.scheme() != "https"
        || url.host_str() != Some("auth.openai.com")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.path().starts_with("/api/accounts/oauth/")
    {
        return None;
    }
    Some(input.to_owned())
}
async fn bounded_discovery(mut response: reqwest::Response) -> Option<Value> {
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|v| v > MAX_DISCOVERY as u64)
    {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > MAX_DISCOVERY.saturating_sub(body.len()) {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).ok()
}
async fn revoke_remote(identity: &VerifiedIdentity) -> bool {
    let Ok(record) = read_account(identity) else {
        return false;
    };
    let Ok(fields) = refresh_request_fields(identity, &record) else {
        return false;
    };
    let Some(token) = fields
        .iter()
        .find(|(key, _)| *key == "refresh_token")
        .map(|(_, t)| t.as_str())
    else {
        return false;
    };
    let Ok(client) = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
    else {
        return false;
    };
    let Ok(discovery) = client.get(DISCOVERY).send().await else {
        return false;
    };
    let Some(metadata) = bounded_discovery(discovery).await else {
        return false;
    };
    let Some(url) = trusted_revocation(&metadata) else {
        return false;
    };
    let fields = [
        ("token", token),
        ("token_type_hint", "refresh_token"),
        ("client_id", identity.client_id.as_str()),
    ];
    client
        .post(url)
        .form(&fields)
        .send()
        .await
        .is_ok_and(|response| response.status().as_u16() == 200)
}
/// Explicit user-confirmed command only. Even if OpenAI is unreachable, local
/// sign-out removes the access and rotating refresh credentials. Tell the
/// owner remote revocation was not confirmed and they may disconnect in
/// ChatGPT settings; preserve the issued client mapping for future sign-in.
pub(crate) async fn sign_out(identity: &VerifiedIdentity) -> Result<bool, &'static str> {
    // Hold through revocation and vault deletion; token refresh must never
    // commit a newly rotated credential after confirmed local sign-out.
    let _lease = sign_out_lease()?;
    let remotely_revoked = revoke_remote(identity).await;
    disconnect_account(identity).map_err(|_| "SIWC_SIGNOUT_LOCAL_FAILED")?;
    Ok(remotely_revoked)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_and_sign_out_are_mutually_exclusive_without_touching_credentials() {
        let refreshing = RefreshLease::acquire().unwrap();
        assert!(matches!(
            sign_out_lease(),
            Err("SIWC_SIGNOUT_REFRESH_IN_PROGRESS")
        ));
        drop(refreshing);
        let signing_out = sign_out_lease().unwrap();
        assert!(matches!(
            RefreshLease::acquire(),
            Err("SIWC_REFRESH_IN_PROGRESS")
        ));
        drop(signing_out);
        assert!(RefreshLease::acquire().is_ok());
    }
    #[test]
    fn revocation_discovery_accepts_only_exact_issuer_and_pinned_https_origin() {
        let trusted = serde_json::json!({"issuer":ISSUER,
       "revocation_endpoint":"https://auth.openai.com/api/accounts/oauth/revoke"});
        assert!(trusted_revocation(&trusted).is_some());
        for wrong in [
            serde_json::json!({"issuer":"https://attacker.test","revocation_endpoint":"https://auth.openai.com/api/accounts/oauth/revoke"}),
            serde_json::json!({"issuer":ISSUER,"revocation_endpoint":"https://attacker.test/revoke"}),
            serde_json::json!({"issuer":ISSUER,"revocation_endpoint":"http://auth.openai.com/api/accounts/oauth/revoke"}),
            serde_json::json!({"issuer":ISSUER,"revocation_endpoint":"https://auth.openai.com.attacker.test/api/accounts/oauth/revoke"}),
            serde_json::json!({"issuer":ISSUER,"revocation_endpoint":"https://auth.openai.com/api/accounts/oauth/revoke?steal=1"}),
        ] {
            assert!(trusted_revocation(&wrong).is_none());
        }
    }
}
