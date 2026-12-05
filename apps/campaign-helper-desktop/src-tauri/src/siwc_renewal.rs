/*! Native-only silent ChatGPT session renewal. A single refresh may be in
 * flight per DCH single-instance runtime; no React/Bridge access to tokens.
 */
use crate::siwc_credentials::{
    read_account, refresh_request_fields, rotated_refresh_record, store_account,
};
use crate::siwc_identity::VerifiedIdentity;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
const ENDPOINT: &str = "https://auth.openai.com/api/accounts/oauth/token";
const MAX_REPLY: usize = 32_768;
static REFRESHING: AtomicBool = AtomicBool::new(false);
// Shared with explicit sign-out so a late refresh cannot restore credentials
// after the user has removed their local session.
pub(crate) struct RefreshLease;
impl RefreshLease {
    pub(crate) fn acquire() -> Result<Self, &'static str> {
        REFRESHING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "SIWC_REFRESH_IN_PROGRESS")?;
        Ok(Self)
    }
}
impl Drop for RefreshLease {
    fn drop(&mut self) {
        REFRESHING.store(false, Ordering::Release);
    }
}
fn classify_error(status: u16, code: Option<&str>) -> &'static str {
    if status == 429 {
        return "SIWC_REFRESH_RATE_LIMIT";
    }
    if status >= 500 {
        return "SIWC_REFRESH_SERVER_UNAVAILABLE";
    }
    if (300..400).contains(&status) {
        return "SIWC_REFRESH_REDIRECT";
    }
    match code {
        Some(
            "invalid_grant"
            | "invalid_refresh_token"
            | "token_expired"
            | "refresh_token_expired"
            | "refresh_token_invalidated"
            | "refresh_token_reused",
        ) => "SIWC_REFRESH_LOGIN_REQUIRED",
        Some("invalid_client") => "SIWC_REFRESH_CLIENT_INVALID",
        _ => "SIWC_REFRESH_REJECTED",
    }
}
async fn bounded_reply(mut response: reqwest::Response) -> Result<Value, &'static str> {
    let status = response.status();
    if response
        .content_length()
        .is_some_and(|len| len > MAX_REPLY as u64)
    {
        return Err("SIWC_REFRESH_REPLY_INVALID");
    }
    let mut body = Vec::new();
    while let Some(bytes) = response.chunk().await.map_err(|_| "SIWC_REFRESH_NETWORK")? {
        if bytes.len() > MAX_REPLY.saturating_sub(body.len()) {
            return Err("SIWC_REFRESH_REPLY_INVALID");
        }
        body.extend_from_slice(&bytes);
    }
    let json: Value = serde_json::from_slice(&body).map_err(|_| {
        if status.is_success() {
            "SIWC_REFRESH_REPLY_INVALID"
        } else {
            "SIWC_REFRESH_REJECTED"
        }
    })?;
    if !status.is_success() {
        let code = json
            .pointer("/error/code")
            .or_else(|| json.get("error"))
            .and_then(Value::as_str);
        return Err(classify_error(status.as_u16(), code));
    }
    Ok(json)
}
/// Reads only previously validated identity's account-scoped secret. On
/// failure, does not erase it or silently switch to API-key billing.
pub(crate) async fn fresh_selected_access(
    identity: &VerifiedIdentity,
    now: i64,
) -> Result<String, &'static str> {
    let current = read_account(identity).map_err(|_| "SIWC_REFRESH_LOGIN_REQUIRED")?;
    if !current.should_refresh(identity, now)? {
        return Ok(current.native_access_if_fresh(identity, now)?.to_owned());
    }
    let _lease = RefreshLease::acquire()?;
    let current = read_account(identity).map_err(|_| "SIWC_REFRESH_LOGIN_REQUIRED")?;
    if !current.should_refresh(identity, now)? {
        return Ok(current.native_access_if_fresh(identity, now)?.to_owned());
    }
    current.refresh_earliest(identity, now)?;
    let form = refresh_request_fields(identity, &current)?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(18))
        .build()
        .map_err(|_| "SIWC_REFRESH_NETWORK")?;
    let answer = client
        .post(ENDPOINT)
        .header(reqwest::header::ACCEPT, "application/json")
        .form(&form)
        .send()
        .await
        .map_err(|_| "SIWC_REFRESH_NETWORK")?;
    let fresh = bounded_reply(answer).await?;
    let next = rotated_refresh_record(identity, &current, &fresh, now)
        .map_err(|_| "SIWC_REFRESH_REPLY_INVALID")?;
    store_account(identity, &next).map_err(|_| "SIWC_REFRESH_STORE_FAILED")?;
    next.native_access_if_fresh(identity, now)
        .map(str::to_owned)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_atomic_refresh_may_be_in_flight() {
        let guard = RefreshLease::acquire().unwrap();
        assert!(matches!(
            RefreshLease::acquire(),
            Err("SIWC_REFRESH_IN_PROGRESS")
        ));
        drop(guard);
        assert!(RefreshLease::acquire().is_ok());
    }
    #[test]
    fn error_recovery_is_safe_and_distinguishes_terminal_from_transient() {
        assert_eq!(
            classify_error(400, Some("invalid_grant")),
            "SIWC_REFRESH_LOGIN_REQUIRED"
        );
        assert_eq!(
            classify_error(401, Some("refresh_token_reused")),
            "SIWC_REFRESH_LOGIN_REQUIRED"
        );
        assert_eq!(
            classify_error(400, Some("invalid_client")),
            "SIWC_REFRESH_CLIENT_INVALID"
        );
        assert_eq!(classify_error(429, None), "SIWC_REFRESH_RATE_LIMIT");
        assert_eq!(classify_error(503, None), "SIWC_REFRESH_SERVER_UNAVAILABLE");
        assert_eq!(classify_error(302, None), "SIWC_REFRESH_REDIRECT");
        assert_eq!(
            classify_error(400, Some("secret_unrecognized")),
            "SIWC_REFRESH_REJECTED"
        );
    }
}
