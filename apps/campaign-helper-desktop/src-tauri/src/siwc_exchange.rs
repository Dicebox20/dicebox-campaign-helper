/*!
 * Native SIWC exchange: checked callback -> exact HTTPS token POST ->
 * signed ID token/JWKS validation -> explicit granted plan scopes ->
 * account binding. No frontend commands, browser operations or automatic
 * credential writes are wired during this stage.
 *
 * Never log HTTP errors, callback codes, token objects or bearer headers.
 */
use crate::siwc_credentials::{
    from_verified_exchange, from_verified_identity_only, has_required_plan_scopes,
    IdentityOnlyRecord, PlanCredentials,
};
use crate::siwc_identity::{fetch_trusted_openai_jwks, verify_openai_id_token, VerifiedIdentity};
use crate::siwc_transaction::VerifiedCallbackCode;
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_TOKEN_REPLY_BYTES: usize = 64 * 1024;
const EXACT_TOKEN_ENDPOINT: &str = "https://auth.openai.com/api/accounts/oauth/token";

pub(crate) enum GrantedAccount {
    Plan(PlanCredentials),
    IdentityOnly(IdentityOnlyRecord),
}
pub(crate) struct VerifiedPlanExchange {
    pub identity: VerifiedIdentity,
    pub credential: GrantedAccount,
}
fn unix_now() -> Result<i64, &'static str> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "System clock cannot verify identity")?
        .as_secs();
    i64::try_from(seconds).map_err(|_| "System clock out of range")
}
fn validate_callback_exchange_input(value: &VerifiedCallbackCode) -> Result<(), &'static str> {
    if value.issued_client_id.len() < 15
        || value.issued_client_id.len() > 180
        || !value.issued_client_id.starts_with("oaiapp_")
        || !value
            .issued_client_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        || value.code.is_empty()
        || value.code.len() > 4096
        || value.pkce_verifier.len() < 43
        || value.pkce_verifier.len() > 128
        || !value
            .pkce_verifier
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        || value.nonce.len() < 16
        || value.nonce.len() > 128
        || value.host_id.len() != 45
    {
        return Err("Invalid native OAuth callback exchange input");
    }
    let uri = reqwest::Url::parse(&value.redirect_uri).map_err(|_| "Invalid OAuth loopback URI")?;
    let port = uri.port().ok_or("Missing exact callback port")?;
    if uri.scheme() != "http"
        || uri.host_str() != Some("127.0.0.1")
        || port == 0
        || uri.path() != "/auth/callback"
        || uri.query().is_some()
        || uri.fragment().is_some()
    {
        return Err("Mismatch in original loopback URI");
    }
    Ok(())
}
pub(crate) fn finalize_verified_exchange(
    callback: &VerifiedCallbackCode,
    token: &Value,
    jwks_from_trusted_issuer: &str,
    returning_account: Option<&VerifiedIdentity>,
    now: i64,
) -> Result<VerifiedPlanExchange, &'static str> {
    validate_callback_exchange_input(callback)?;
    let id_token = token
        .get("id_token")
        .and_then(Value::as_str)
        .ok_or("Token response has no signed ID token")?;
    let identity = verify_openai_id_token(
        id_token,
        jwks_from_trusted_issuer,
        &callback.issued_client_id,
        &callback.nonce,
        now,
    )?;
    if let Some(previous) = returning_account {
        if identity.issuer != previous.issuer
            || identity.client_id != previous.client_id
            || identity.subject != previous.subject
        {
            return Err("Returning account identity does not match selected account");
        }
    }
    // Only after signed identity AND returning account checks:
    // A valid identity can be connected with plan inference disabled.
    let granted = token
        .get("scope")
        .and_then(Value::as_str)
        .ok_or("OAuth token response has no granted scopes")?;
    let credential = if has_required_plan_scopes(granted) {
        GrantedAccount::Plan(from_verified_exchange(&identity, token, now)?)
    } else {
        GrantedAccount::IdentityOnly(from_verified_identity_only(&identity, token)?)
    };
    Ok(VerifiedPlanExchange {
        identity,
        credential,
    })
}
/// Only the OAuth error enum or status category may cross the trust boundary.
/// Unknown JSON values, descriptions, response headers and request IDs are
/// never retained, printed or forwarded to React.
fn classify_token_rejection(status: reqwest::StatusCode, bytes: &[u8]) -> &'static str {
    if status.is_redirection() {
        return "SIWC_TOKEN_REDIRECT";
    }
    if status.as_u16() == 429 {
        return "SIWC_TOKEN_RATE_LIMITED";
    }
    if status.is_server_error() {
        return "SIWC_TOKEN_SERVER_ERROR";
    }
    // Do not allow arbitrary server-provided text to become user output.
    let parsed: Result<Value, _> = serde_json::from_slice(bytes);
    if let Ok(body) = parsed {
        let raw = body.get("error");
        let code = raw
            .and_then(Value::as_str)
            .or_else(|| raw.and_then(|e| e.get("code")).and_then(Value::as_str));
        return match code {
            Some("invalid_grant") => "SIWC_TOKEN_INVALID_GRANT",
            Some("invalid_client") => "SIWC_TOKEN_INVALID_CLIENT",
            Some("invalid_request") => "SIWC_TOKEN_INVALID_REQUEST",
            Some("unauthorized_client") => "SIWC_TOKEN_UNAUTHORIZED_CLIENT",
            Some("unsupported_grant_type") => "SIWC_TOKEN_UNSUPPORTED_GRANT",
            Some("access_denied") => "SIWC_TOKEN_ACCESS_DENIED",
            _ => "SIWC_TOKEN_REJECTED",
        };
    }
    "SIWC_TOKEN_REJECTED"
}
fn checked_client() -> Result<reqwest::Client, &'static str> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "Cannot initialize pinned OAuth HTTPS client")
}
async fn bounded_token_reply(mut response: reqwest::Response) -> Result<Value, &'static str> {
    let status = response.status();
    if status.is_redirection() {
        return Err("SIWC_TOKEN_REDIRECT");
    }
    if status.as_u16() == 429 {
        return Err("SIWC_TOKEN_RATE_LIMITED");
    }
    if status.is_server_error() {
        return Err("SIWC_TOKEN_SERVER_ERROR");
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_TOKEN_REPLY_BYTES as u64)
    {
        return Err("SIWC_TOKEN_RESPONSE_INVALID");
    }
    let mut data = Vec::new();
    loop {
        let part = response
            .chunk()
            .await
            .map_err(|_| "SIWC_TOKEN_RESPONSE_INVALID")?;
        match part {
            None => break,
            Some(bytes) => {
                if bytes.len() > MAX_TOKEN_REPLY_BYTES.saturating_sub(data.len()) {
                    return Err("SIWC_TOKEN_RESPONSE_INVALID");
                }
                data.extend_from_slice(&bytes);
            }
        }
    }
    if !status.is_success() {
        return Err(classify_token_rejection(status, &data));
    }
    serde_json::from_slice(&data).map_err(|_| "SIWC_TOKEN_RESPONSE_INVALID")
}
/// This function is native-only. The caller has already consumed a verified
/// one-time state/client callback. The response is NEVER forwarded to React.
pub(crate) async fn exchange_signed_and_authorized(
    callback: VerifiedCallbackCode,
    returning_account: Option<&VerifiedIdentity>,
) -> Result<VerifiedPlanExchange, &'static str> {
    validate_callback_exchange_input(&callback)?;
    if VerifiedCallbackCode::token_endpoint() != EXACT_TOKEN_ENDPOINT {
        return Err("Unexpected OpenAI token exchange endpoint");
    }
    let http = checked_client()?;
    let response = http
        .post(EXACT_TOKEN_ENDPOINT)
        .header(reqwest::header::ACCEPT, "application/json")
        .form(&callback.exchange_form())
        .send()
        .await
        .map_err(|_| "SIWC_TOKEN_NETWORK")?;
    let json = bounded_token_reply(response).await?;

    let trusted_jwks = fetch_trusted_openai_jwks()
        .await
        .map_err(|_| "SIWC_JWKS_UNAVAILABLE")?;
    let now = unix_now()?;
    finalize_verified_exchange(&callback, &json, &trusted_jwks, returning_account, now)
        .map_err(|_| "SIWC_IDENTITY_UNVERIFIED")
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::siwc_identity::tests::{CLIENT, JWK, JWT, NONCE};
    fn callback() -> VerifiedCallbackCode {
        VerifiedCallbackCode {
            code: "synthetic-short-lived-code".to_owned(),
            issued_client_id: CLIENT.into(),
            pkce_verifier: "x".repeat(86),
            nonce: NONCE.into(),
            host_id: "urn:uuid:39d3dd86-6b8f-4899-a38d-592684b80dd3".into(),
            redirect_uri: "http://127.0.0.1:45217/auth/callback".into(),
        }
    }
    fn token() -> Value {
        serde_json::json!({
            "access_token":"SYNTHETIC_ACCESS","refresh_token":"SYNTHETIC_REFRESH",
            "id_token":JWT,"scope":"openid profile offline_access resource.invoke chatgpt.tokens.use.direct",
            "token_type":"Bearer","expires_in":3600
        })
    }
    #[test]
    fn mock_http_token_response_is_strictly_bounded_and_redacted() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;
        for (status, body, expected_ok) in [
            (
                "200 OK",
                r#"{"token_type":"Bearer","expires_in":3600}"#,
                true,
            ),
            (
                "400 Bad Request",
                r#"{"error":"invalid_grant","token":"LEAKED_SECRET"}"#,
                false,
            ),
            ("200 OK", "not json", false),
            ("200 OK", "", false),
        ] {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let content = body.to_owned();
            let status = status.to_owned();
            let worker = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut request = [0u8; 512];
                let _ = stream.read(&mut request);
                let reply=format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",content.len(),content);
                stream.write_all(reply.as_bytes()).unwrap();
            });
            let result = tauri::async_runtime::block_on(async {
                let client = checked_client().unwrap();
                let response = client
                    .get(format!("http://127.0.0.1:{port}/test-only"))
                    .send()
                    .await
                    .unwrap();
                bounded_token_reply(response).await
            });
            worker.join().unwrap();
            assert_eq!(result.is_ok(), expected_ok);
            if !expected_ok {
                let error = result.unwrap_err();
                assert!(!error.contains("LEAKED_SECRET"));
                assert!(!error.contains("invalid_grant"));
            }
        }
    }
    #[test]
    fn checked_code_exchange_yields_account_bound_plan_record() {
        let cb = callback();
        assert!(validate_callback_exchange_input(&cb).is_ok());
        let fields = cb.exchange_form();
        assert!(fields
            .iter()
            .any(|(key, val)| *key == "client_id" && val == CLIENT));
        assert!(fields
            .iter()
            .any(|(key, val)| *key == "code_verifier" && val == &cb.pkce_verifier));
        assert!(fields
            .iter()
            .any(|(key, val)| *key == "redirect_uri" && val == &cb.redirect_uri));
        assert!(fields
            .iter()
            .any(|(key, val)| *key == "resource" && val == "https://api.openai.com/v1"));
        assert!(!fields.iter().any(|(key, _)| *key == "client_secret"));
        let result = finalize_verified_exchange(&cb, &token(), JWK, None, 1790000020).unwrap();
        assert_eq!(result.identity.subject, "acct_test_fixture");
        assert_eq!(result.identity.client_id, CLIENT);
        assert!(matches!(result.credential, GrantedAccount::Plan(ref plan)
            if plan.check_for(&result.identity).is_ok()));
    }
    #[test]
    fn untrusted_or_missing_identity_and_wrong_scope_fail_closed() {
        let cb = callback();
        let mut response = token();
        response["id_token"] = Value::Null;
        assert!(finalize_verified_exchange(&cb, &response, JWK, None, 1790000020).is_err());
        response = token();
        response["scope"] = serde_json::json!("openid profile resource.invoke");
        assert!(matches!(
            finalize_verified_exchange(&cb, &response, JWK, None, 1790000020)
                .unwrap()
                .credential,
            GrantedAccount::IdentityOnly(_)
        ));
        response = token();
        response["scope"] = serde_json::json!("chatgpt.tokens.use.direct");
        assert!(finalize_verified_exchange(&cb, &response, JWK, None, 1790000020).is_err());
        response = token();
        response["id_token"] = serde_json::json!("unsigned.payload.");
        assert!(finalize_verified_exchange(&cb, &response, JWK, None, 1790000020).is_err());
        response = token();
        response["access_token"] = serde_json::json!("");
        assert!(finalize_verified_exchange(&cb, &response, JWK, None, 1790000020).is_err());
    }
    #[test]
    fn returning_account_cannot_be_silently_replaced() {
        let cb = callback();
        let a = finalize_verified_exchange(&cb, &token(), JWK, None, 1790000020).unwrap();
        assert!(
            finalize_verified_exchange(&cb, &token(), JWK, Some(&a.identity), 1790000020).is_ok()
        );
        let wrong = VerifiedIdentity {
            issuer: a.identity.issuer,
            client_id: a.identity.client_id.clone(),
            subject: "other-account".into(),
            expires_at: a.identity.expires_at,
        };
        assert!(finalize_verified_exchange(&cb, &token(), JWK, Some(&wrong), 1790000020).is_err());
        let mut mismatch = callback();
        mismatch.issued_client_id = "oaiapp_another_client123".into();
        assert!(finalize_verified_exchange(&mismatch, &token(), JWK, None, 1790000020).is_err());
    }
    #[test]
    fn callback_is_exact_issuer_client_nonce_redirect_and_pkce() {
        let mut cb = callback();
        cb.redirect_uri = "http://localhost:45217/auth/callback".into();
        assert!(finalize_verified_exchange(&cb, &token(), JWK, None, 1790000020).is_err());
        cb = callback();
        cb.redirect_uri = "http://127.0.0.1:45217/callback".into();
        assert!(finalize_verified_exchange(&cb, &token(), JWK, None, 1790000020).is_err());
        cb = callback();
        cb.nonce = "another_nonce_123456789".into();
        assert!(finalize_verified_exchange(&cb, &token(), JWK, None, 1790000020).is_err());
        cb = callback();
        cb.pkce_verifier = "short".into();
        assert!(finalize_verified_exchange(&cb, &token(), JWK, None, 1790000020).is_err());
        cb = callback();
        cb.code.clear();
        assert!(finalize_verified_exchange(&cb, &token(), JWK, None, 1790000020).is_err());
    }
    #[test]
    fn valid_signed_identity_is_preserved_when_plan_permission_declined() {
        let cb = callback();
        let mut result = token();
        result["scope"] = serde_json::json!("openid profile email");
        let signed = finalize_verified_exchange(&cb, &result, JWK, None, 1790000020).unwrap();
        assert_eq!(signed.identity.subject, "acct_test_fixture");
        assert!(
            matches!(signed.credential,GrantedAccount::IdentityOnly(ref saved)
            if saved.check_for(&signed.identity).is_ok())
        );
        result["scope"] = serde_json::json!("openid resource.invoke");
        assert!(matches!(
            finalize_verified_exchange(&cb, &result, JWK, None, 1790000020)
                .unwrap()
                .credential,
            GrantedAccount::IdentityOnly(_)
        ));
        result["scope"] = serde_json::json!("openid chatgpt.tokens.use.direct");
        assert!(matches!(
            finalize_verified_exchange(&cb, &result, JWK, None, 1790000020)
                .unwrap()
                .credential,
            GrantedAccount::IdentityOnly(_)
        ));
        result["scope"] = serde_json::json!("profile email");
        assert!(finalize_verified_exchange(&cb, &result, JWK, None, 1790000020).is_err());
    }
    #[test]
    fn identity_only_never_bypasses_signed_account_verification() {
        let cb = callback();
        let mut token = token();
        token["scope"] = serde_json::json!("openid profile");
        token["id_token"] = serde_json::json!("unsigned.claims.");
        assert!(finalize_verified_exchange(&cb, &token, JWK, None, 1790000020).is_err());
        token["id_token"] = serde_json::json!(JWT);
        let wrong = VerifiedIdentity {
            issuer: "https://auth.openai.com",
            client_id: CLIENT.into(),
            subject: "acct_different".into(),
            expires_at: 1790003600,
        };
        assert!(finalize_verified_exchange(&cb, &token, JWK, Some(&wrong), 1790000020).is_err());
    }
    #[test]
    fn oauth_error_categories_are_allowlisted_without_secret_echo() {
        for (body, expected) in [
            (
                r#"{"error":"invalid_grant","error_description":"CODE_SECRET"}"#,
                "SIWC_TOKEN_INVALID_GRANT",
            ),
            (
                r#"{"error":{"code":"invalid_client","message":"TOKEN_SECRET"}}"#,
                "SIWC_TOKEN_INVALID_CLIENT",
            ),
            (
                r#"{"error":"invalid_request"}"#,
                "SIWC_TOKEN_INVALID_REQUEST",
            ),
            (
                r#"{"error":"unauthorized_client"}"#,
                "SIWC_TOKEN_UNAUTHORIZED_CLIENT",
            ),
            (
                r#"{"error":"unsupported_grant_type"}"#,
                "SIWC_TOKEN_UNSUPPORTED_GRANT",
            ),
            (r#"{"error":"access_denied"}"#, "SIWC_TOKEN_ACCESS_DENIED"),
            (
                r#"{"error":"NOT_A_SAFE_ENUM","token":"SECRET"}"#,
                "SIWC_TOKEN_REJECTED",
            ),
            ("not json CODE_SECRET", "SIWC_TOKEN_REJECTED"),
        ] {
            let actual =
                classify_token_rejection(reqwest::StatusCode::BAD_REQUEST, body.as_bytes());
            assert_eq!(actual, expected);
            assert!(!actual.contains("SECRET"));
        }
        assert_eq!(
            classify_token_rejection(reqwest::StatusCode::FOUND, b""),
            "SIWC_TOKEN_REDIRECT"
        );
        assert_eq!(
            classify_token_rejection(reqwest::StatusCode::TOO_MANY_REQUESTS, b""),
            "SIWC_TOKEN_RATE_LIMITED"
        );
        assert_eq!(
            classify_token_rejection(reqwest::StatusCode::BAD_GATEWAY, b""),
            "SIWC_TOKEN_SERVER_ERROR"
        );
    }
}
