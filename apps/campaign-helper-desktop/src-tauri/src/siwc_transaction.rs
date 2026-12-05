/*!
 * Native-only SIWC sign-in transaction. This connects native random OAuth
 * values to the already tested bound loopback callback listener. No user
 * interaction, browser launch, network exchange, credential persistence,
 * privilege grant or frontend command is wired here.
 *
 * Tokens must never be inferred from callback "scope"; verify signed ID
 * token via OpenAI JWKS and the token-response scopes in a later gate.
 */
use crate::siwc_loopback::{bind_loopback, CallbackCancelHandle, CallbackOutcome, LoopbackAttempt};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use getrandom::fill;
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::time::Duration;

const RESOURCE: &str = "https://api.openai.com/v1";
const AUTHORIZE_ENDPOINT: &str = "https://auth.openai.com/api/accounts/authorize";
const EXCHANGE_ENDPOINT: &str = "https://auth.openai.com/api/accounts/oauth/token";
const APP_NAME: &str = "DiceBox Campaign Helper";
const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";

fn random_urlsafe(byte_count: usize) -> Result<String, &'static str> {
    let mut bytes = vec![0u8; byte_count];
    fill(&mut bytes).map_err(|_| "Could not obtain secure OS randomness")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn make_host_id() -> Result<String, &'static str> {
    let mut bytes = [0u8; 16];
    fill(&mut bytes).map_err(|_| "Could not obtain secure host ID randomness")?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40; // UUID v4
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let mut hex = String::with_capacity(36);
    for (index, b) in bytes.iter().enumerate() {
        if [4, 6, 8, 10].contains(&index) {
            hex.push('-')
        }
        hex.push_str(&format!("{b:02x}"));
    }
    Ok(format!("urn:uuid:{hex}"))
}
fn valid_host_id(id: &str) -> bool {
    let Some(uuid) = id.strip_prefix("urn:uuid:") else {
        return false;
    };
    if uuid.len() != 36
        || uuid.as_bytes().get(14) != Some(&b'4')
        || !matches!(uuid.as_bytes().get(19), Some(b'8' | b'9' | b'a' | b'b'))
    {
        return false;
    }
    uuid.bytes().enumerate().all(|(i, b)| {
        if [8, 13, 18, 23].contains(&i) {
            b == b'-'
        } else {
            b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
        }
    })
}
fn valid_client_id(id: &str) -> bool {
    id.starts_with("oaiapp_")
        && id.len() >= 15
        && id.len() <= 180
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The host identifier is NOT a credential. Keep it stable across runs and
/// independent of user accounts. The containing path must be app-local, not a
/// world, project checkout or repository. A corrupted record is never reset.
pub(crate) fn read_or_create_host_id(folder: &Path) -> Result<String, &'static str> {
    if !folder.is_absolute() {
        return Err("SIWC host record requires an absolute app-data directory");
    }
    fs::create_dir_all(folder).map_err(|_| "Cannot create SIWC app-data directory")?;
    // Same schema as the previous native-side SIWC host identity contract.
    // Never mint a different ID when an existing record fails validation.
    let path = folder.join("host-id.json");
    if folder.join("host-id.txt").exists() && !path.exists() {
        return Err("Legacy SIWC host ID must be reconciled before registration");
    }
    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut file) => {
            let id = make_host_id()?;
            let value = serde_json::json!({"schemaVersion": 1, "ext_agent_host_id": id.clone()});
            let encoded = serde_json::to_vec(&value).map_err(|_| "Cannot encode host ID")?;
            file.write_all(&encoded)
                .and_then(|_| file.write_all(b"\n"))
                .and_then(|_| file.sync_all())
                .map_err(|_| "Unable to persist host ID")?;
            Ok(id)
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            let raw =
                fs::read_to_string(&path).map_err(|_| "SIWC host record could not be read")?;
            let record: serde_json::Value =
                serde_json::from_str(&raw).map_err(|_| "SIWC host record invalid")?;
            let object = record.as_object().ok_or("SIWC host record invalid")?;
            if object.len() != 2 || record["schemaVersion"].as_u64() != Some(1) {
                return Err("Invalid SIWC host record schema");
            }
            let id = record["ext_agent_host_id"]
                .as_str()
                .ok_or("Missing host ID")?;
            if !valid_host_id(id) {
                return Err("Invalid existing SIWC host ID; manual recovery required");
            }
            Ok(id.to_owned())
        }
        Err(_) => Err("Cannot create or access SIWC host ID"),
    }
}

/// Never derive the host from a Chrome/Edge profile. This helper intentionally
/// does not read browser storage or any project/campaign file.
pub(crate) fn default_host_directory() -> Result<std::path::PathBuf, &'static str> {
    // The debug host ID is not the production OAuth client host. It must
    // live under the validated debug directory. The opted-in relay profile
    // retains this same native host across restarts in Windows app data.
    #[cfg(debug_assertions)]
    {
        return Ok(crate::dev_sandbox::root_from_environment()?.join("siwc"));
    }
    #[cfg(not(debug_assertions))]
    {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("Windows LOCALAPPDATA unavailable")?;
    let root = std::path::PathBuf::from(local);
    if !root.is_absolute() {
        return Err("Invalid Windows app-data path");
    }
    Ok(root.join("DiceBox Campaign Helper").join("siwc"))
    }
}

pub(crate) struct NativeSignInAttempt {
    pub authorization_url: reqwest::Url,
    pub redirect_uri: String,
    listener: LoopbackAttempt,
    pkce_verifier: String,
    nonce: String,
    host_id: String,
    saved_client_id: Option<String>,
}

pub(crate) struct VerifiedCallbackCode {
    /// This is an OAuth authorization code, NOT an authorized API access token.
    pub code: String,
    pub issued_client_id: String,
    pub pkce_verifier: String,
    pub nonce: String,
    pub host_id: String,
    pub redirect_uri: String,
}
impl VerifiedCallbackCode {
    pub(crate) fn exchange_form(&self) -> Vec<(&'static str, String)> {
        vec![
            ("grant_type", "authorization_code".into()),
            ("client_id", self.issued_client_id.clone()),
            ("code", self.code.clone()),
            ("code_verifier", self.pkce_verifier.clone()),
            ("redirect_uri", self.redirect_uri.clone()),
            ("resource", RESOURCE.into()),
        ]
    }
    pub(crate) fn token_endpoint() -> &'static str {
        EXCHANGE_ENDPOINT
    }
}

pub(crate) fn prepare_native_sign_in(
    host_id: &str,
    returning_client_id: Option<&str>,
) -> Result<NativeSignInAttempt, &'static str> {
    if !valid_host_id(host_id) {
        return Err("Invalid persisted SIWC host ID");
    }
    if let Some(client) = returning_client_id {
        if !valid_client_id(client) {
            return Err("Invalid returning SIWC client ID");
        }
    }
    let state = random_urlsafe(32)?;
    let nonce = random_urlsafe(32)?;
    let verifier = random_urlsafe(64)?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    // Important ordering: listener binds before URL exists/opens in a browser.
    let listener = bind_loopback(
        state.clone(),
        returning_client_id.map(ToOwned::to_owned),
        Duration::from_secs(300),
    )?;
    let redirect_uri = listener.redirect_uri.clone();
    let mut url = reqwest::Url::parse(AUTHORIZE_ENDPOINT)
        .map_err(|_| "Invalid fixed SIWC authorization origin")?;
    {
        let mut params = url.query_pairs_mut();
        params.append_pair(
            "client_id",
            returning_client_id.unwrap_or("dynamic_agent_client"),
        );
        if returning_client_id.is_none() {
            params.append_pair("agent_name_hint", APP_NAME);
        }
        params.append_pair("ext_agent_host_id", host_id);
        params.append_pair("response_type", "code");
        params.append_pair("redirect_uri", &redirect_uri);
        params.append_pair("scope", SCOPES);
        params.append_pair("resource", RESOURCE);
        params.append_pair("state", &state);
        params.append_pair("nonce", &nonce);
        params.append_pair("code_challenge_method", "S256");
        params.append_pair("code_challenge", &challenge);
    }
    Ok(NativeSignInAttempt {
        authorization_url: url,
        redirect_uri,
        listener,
        pkce_verifier: verifier,
        nonce,
        host_id: host_id.to_owned(),
        saved_client_id: returning_client_id.map(ToOwned::to_owned),
    })
}
impl NativeSignInAttempt {
    pub(crate) fn attach_returning_id_token_hint(
        &mut self,
        hint: &str,
    ) -> Result<(), &'static str> {
        if self.saved_client_id.is_none()
            || hint.len() > 16384
            || hint.split('.').count() != 3
            || hint
                .chars()
                .any(|c| !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '.')
        {
            return Err("Invalid protected returning-account hint");
        }
        if self.authorization_url.scheme() != "https"
            || self.authorization_url.host_str() != Some("auth.openai.com")
            || self.authorization_url.path() != "/api/accounts/authorize"
        {
            return Err("Unexpected returning identity hint destination");
        }
        if self
            .authorization_url
            .query_pairs()
            .any(|(k, _)| k == "id_token_hint")
        {
            return Err("Returning sign-in hint already set");
        }
        self.authorization_url
            .query_pairs_mut()
            .append_pair("id_token_hint", hint);
        Ok(())
    }
    pub(crate) fn cancellation_handle(&self) -> CallbackCancelHandle {
        self.listener.cancellation_handle()
    }
    /// Consumes the attempt. The callback code must next be exchanged and the
    /// ID-token signature + audience/nonce/account verified before use.
    pub(crate) fn await_callback(
        self,
        timeout: Duration,
    ) -> Result<Option<VerifiedCallbackCode>, &'static str> {
        match self.listener.await_result(timeout)? {
            CallbackOutcome::Authorized(grant) => {
                let issued_id = grant.client_id.ok_or("No issued OAuth client ID")?;
                if !valid_client_id(&issued_id) {
                    return Err("Issued client ID is invalid");
                }
                if self
                    .saved_client_id
                    .as_deref()
                    .is_some_and(|previous| previous != issued_id)
                {
                    return Err("Returning account registration mismatch");
                }
                Ok(Some(VerifiedCallbackCode {
                    code: grant.code,
                    issued_client_id: issued_id,
                    pkce_verifier: self.pkce_verifier,
                    nonce: self.nonce,
                    host_id: self.host_id,
                    redirect_uri: self.redirect_uri,
                }))
            }
            CallbackOutcome::Denied => Ok(None),
            CallbackOutcome::Expired => Err("SIWC authorization attempt expired"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    fn isolated_folder() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "dch-siwc-test-{}-{}",
            std::process::id(),
            random_urlsafe(12).unwrap()
        ))
    }
    #[test]
    fn host_id_persists_and_corrupt_record_fails_closed() {
        let folder = isolated_folder();
        let a = read_or_create_host_id(&folder).unwrap();
        assert!(valid_host_id(&a));
        assert_eq!(a, read_or_create_host_id(&folder).unwrap());
        #[cfg(debug_assertions)]
        assert_eq!(default_host_directory(), crate::dev_sandbox::root_from_environment().map(|r|r.join("siwc")));
        #[cfg(not(debug_assertions))]
        assert!(default_host_directory().unwrap().ends_with("DiceBox Campaign Helper\\siwc"));
        fs::write(folder.join("host-id.json"), "invalid id\n").unwrap();
        assert!(read_or_create_host_id(&folder).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn fresh_pkce_nonce_and_state_are_bound_to_running_loopback() {
        let host = make_host_id().unwrap();
        let one = prepare_native_sign_in(&host, None).unwrap();
        let two = prepare_native_sign_in(&host, None).unwrap();
        let a = &one.authorization_url;
        let b = &two.authorization_url;
        let get = |u: &reqwest::Url, k: &str| {
            u.query_pairs()
                .find(|(key, _)| key == k)
                .unwrap()
                .1
                .into_owned()
        };
        assert_eq!(a.origin().ascii_serialization(), "https://auth.openai.com");
        assert_eq!(a.path(), "/api/accounts/authorize");
        assert_eq!(get(a, "client_id"), "dynamic_agent_client");
        assert_eq!(get(a, "agent_name_hint"), APP_NAME);
        assert_eq!(get(a, "ext_agent_host_id"), host);
        assert_eq!(get(a, "redirect_uri"), one.redirect_uri);
        assert_eq!(get(a, "resource"), RESOURCE);
        assert_eq!(get(a, "code_challenge_method"), "S256");
        assert_eq!(
            get(a, "code_challenge"),
            URL_SAFE_NO_PAD.encode(Sha256::digest(one.pkce_verifier.as_bytes()))
        );
        assert_ne!(get(a, "state"), get(b, "state"));
        assert_ne!(get(a, "nonce"), get(b, "nonce"));
        assert_ne!(get(a, "code_challenge"), get(b, "code_challenge"));
        assert!(!a.as_str().contains(&one.pkce_verifier));
        assert!(one.redirect_uri.starts_with("http://127.0.0.1:"));
        assert_eq!(
            one.authorization_url
                .query_pairs()
                .filter(|(k, _)| k == "scope")
                .count(),
            1
        );
    }
    #[test]
    fn callback_code_is_not_an_authenticated_session() {
        let host = make_host_id().unwrap();
        let attempt = prepare_native_sign_in(&host, None).unwrap();
        let state = attempt
            .authorization_url
            .query_pairs()
            .find(|(k, _)| k == "state")
            .unwrap()
            .1
            .into_owned();
        let uri = reqwest::Url::parse(&attempt.redirect_uri).unwrap();
        let address = format!("127.0.0.1:{}", uri.port().unwrap());
        let mut stream = TcpStream::connect(&address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let text=format!("GET /auth/callback?state={state}&code=testcode&client_id=oaiapp_testclient_1234 HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
        stream.write_all(text.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 200 OK"));
        assert!(!answer.contains("testcode"));
        let callback = attempt
            .await_callback(Duration::from_secs(2))
            .unwrap()
            .unwrap();
        assert_eq!(callback.code, "testcode");
        assert_eq!(callback.host_id, host);
        assert_eq!(callback.nonce.len(), 43);
        assert_eq!(callback.issued_client_id, "oaiapp_testclient_1234");
        assert_eq!(VerifiedCallbackCode::token_endpoint(), EXCHANGE_ENDPOINT);
        let fields = callback.exchange_form();
        let get = |key: &str| fields.iter().find(|(k, _)| *k == key).unwrap().1.as_str();
        assert_eq!(get("code_verifier"), callback.pkce_verifier);
        assert_eq!(get("redirect_uri"), callback.redirect_uri);
        assert_eq!(get("resource"), RESOURCE);
        assert!(fields.iter().all(|(key, _)| *key != "client_secret"));
    }
    #[test]
    fn returning_client_does_not_redo_registration() {
        let host = make_host_id().unwrap();
        let attempt = prepare_native_sign_in(&host, Some("oaiapp_existinguser01")).unwrap();
        let params = attempt.authorization_url.query_pairs().collect::<Vec<_>>();
        assert!(params
            .iter()
            .any(|(k, v)| k == "client_id" && v == "oaiapp_existinguser01"));
        assert!(!params.iter().any(|(k, _)| k == "agent_name_hint"));
        assert!(prepare_native_sign_in(&host, Some("dynamic_agent_client")).is_err());
        assert_eq!(
            attempt.redirect_uri,
            params.iter().find(|(k, _)| k == "redirect_uri").unwrap().1
        );
    }
    #[test]
    fn returning_hint_is_only_allowed_for_trusted_selected_registration() {
        let host = make_host_id().unwrap();
        let mut returning =
            prepare_native_sign_in(&host, Some("oaiapp_returning_test123")).unwrap();
        returning.attach_returning_id_token_hint("a.b.c").unwrap();
        assert_eq!(
            returning.authorization_url.host_str(),
            Some("auth.openai.com")
        );
        assert_eq!(
            returning
                .authorization_url
                .query_pairs()
                .filter(|(k, _)| k == "id_token_hint")
                .count(),
            1
        );
        assert!(returning.attach_returning_id_token_hint("a.b.c").is_err());
        let mut first = prepare_native_sign_in(&host, None).unwrap();
        assert!(first.attach_returning_id_token_hint("a.b.c").is_err());
    }
}
