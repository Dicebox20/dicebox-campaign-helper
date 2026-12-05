/*!
 * Internal signed OpenAI OIDC ID token verifier. Key-set input MUST be from
 * native TLS retrieval of the discovered OpenAI jwks_uri, never the frontend
 * or an arbitrary callback. ID token identity does NOT grant plan usage.
 */
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::signature::{RsaPublicKeyComponents, RSA_PKCS1_2048_8192_SHA256};
use serde_json::Value;
const ISSUER: &str = "https://auth.openai.com";
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct VerifiedIdentity {
    pub issuer: &'static str,
    pub client_id: String,
    pub subject: String,
    pub expires_at: i64,
}
fn decode(text: &str, max: usize) -> Result<Vec<u8>, &'static str> {
    if text.len() > max * 2 || text.is_empty() {
        return Err("Encoded JWT element missing or too large");
    }
    let value = URL_SAFE_NO_PAD
        .decode(text)
        .map_err(|_| "Invalid base64url JWT element")?;
    if value.len() > max {
        return Err("Decoded JWT element too large");
    }
    Ok(value)
}
fn verify_claims(
    value: &Value,
    client: &str,
    nonce: &str,
    now: i64,
) -> Result<VerifiedIdentity, &'static str> {
    if client.is_empty() || nonce.is_empty() || now <= 0 {
        return Err("Missing expected OAuth transaction identity");
    }
    if value.get("iss").and_then(Value::as_str) != Some(ISSUER) {
        return Err("Issuer mismatch");
    }
    let aud = value.get("aud").ok_or("Missing audience")?;
    let audiences: Vec<&str> = match aud {
        Value::String(s) => vec![s.as_str()],
        Value::Array(a) if !a.is_empty() && a.len() <= 8 => a
            .iter()
            .map(|x| x.as_str().ok_or("Invalid audience"))
            .collect::<Result<_, _>>()?,
        _ => return Err("Invalid audience"),
    };
    if !audiences.contains(&client) {
        return Err("Audience mismatch");
    }
    if audiences.len() > 1 && value.get("azp").and_then(Value::as_str) != Some(client) {
        return Err("Multiple audiences require matching azp");
    }
    if value.get("nonce").and_then(Value::as_str) != Some(nonce) {
        return Err("Nonce mismatch");
    }
    let sub = value
        .get("sub")
        .and_then(Value::as_str)
        .ok_or("Missing subject")?;
    if sub.is_empty() || sub.len() > 256 {
        return Err("Invalid subject");
    }
    let iat = value
        .get("iat")
        .and_then(Value::as_i64)
        .ok_or("Missing iat")?;
    let exp = value
        .get("exp")
        .and_then(Value::as_i64)
        .ok_or("Missing exp")?;
    if exp <= iat || iat > now.saturating_add(5) {
        return Err("Invalid issue time");
    }
    if exp <= now.saturating_sub(5) {
        return Err("Expired ID token");
    }
    if let Some(nbf) = value.get("nbf") {
        if nbf.as_i64().ok_or("Invalid nbf")? > now.saturating_add(5) {
            return Err("ID token not yet valid");
        }
    }
    Ok(VerifiedIdentity {
        issuer: ISSUER,
        client_id: client.to_owned(),
        subject: sub.to_owned(),
        expires_at: exp,
    })
}
pub(crate) fn verify_openai_id_token(
    token: &str,
    trusted_jwks_json: &str,
    expected_client: &str,
    expected_nonce: &str,
    now: i64,
) -> Result<VerifiedIdentity, &'static str> {
    if token.is_empty() || token.len() > 16384 || trusted_jwks_json.len() > 131072 {
        return Err("Missing or oversized JWT or keyset");
    }
    let parts: Vec<_> = token.split('.').collect();
    if parts.len() != 3 {
        return Err("Not a signed compact JWT");
    }
    let header: Value =
        serde_json::from_slice(&decode(parts[0], 4096)?).map_err(|_| "Bad signed JWT header")?;
    if header.get("alg").and_then(Value::as_str) != Some("RS256") {
        return Err("Wrong signed JWT algorithm");
    }
    if ["crit", "jwk", "jku", "x5u"]
        .iter()
        .any(|name| header.get(*name).is_some())
    {
        return Err("Untrusted JWT key selection header");
    }
    let kid = header
        .get("kid")
        .and_then(Value::as_str)
        .ok_or("JWT kid missing")?;
    if kid.is_empty() || kid.len() > 256 {
        return Err("Invalid JWT key ID");
    }
    let keys: Value = serde_json::from_str(trusted_jwks_json).map_err(|_| "Bad trusted keyset")?;
    let list = keys
        .get("keys")
        .and_then(Value::as_array)
        .ok_or("Missing JWK keys")?;
    if list.is_empty() || list.len() > 64 {
        return Err("Invalid trusted keyset size");
    }
    let mut matches = list
        .iter()
        .filter(|j| j.get("kid").and_then(Value::as_str) == Some(kid));
    let jwk = matches.next().ok_or("Unknown trusted key ID")?;
    if matches.next().is_some() {
        return Err("Duplicate key ID");
    }
    if jwk.get("kty").and_then(Value::as_str) != Some("RSA")
        || jwk
            .get("alg")
            .and_then(Value::as_str)
            .is_some_and(|x| x != "RS256")
        || jwk
            .get("use")
            .and_then(Value::as_str)
            .is_some_and(|x| x != "sig")
    {
        return Err("Invalid RSA verification key metadata");
    }
    let n = decode(
        jwk.get("n")
            .and_then(Value::as_str)
            .ok_or("RSA modulus missing")?,
        1024,
    )?;
    let e = decode(
        jwk.get("e")
            .and_then(Value::as_str)
            .ok_or("RSA exponent missing")?,
        8,
    )?;
    if n.len() < 256 || e.is_empty() {
        return Err("Invalid RSA public key length");
    }
    let signature = decode(parts[2], 1024)?;
    let signed = format!("{}.{}", parts[0], parts[1]);
    RsaPublicKeyComponents { n: &n, e: &e }
        .verify(&RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), &signature)
        .map_err(|_| "Signature invalid")?;
    // Claims are untrusted until after the RSA signature has verified.
    let claims: Value =
        serde_json::from_slice(&decode(parts[1], 8192)?).map_err(|_| "Malformed signed claims")?;
    verify_claims(&claims, expected_client, expected_nonce, now)
}
const OPENAI_DISCOVERY: &str = "https://auth.openai.com/.well-known/openid-configuration";
const OPENAI_JWKS: &str = "https://auth.openai.com/.well-known/jwks.json";
fn validate_openai_discovery(metadata: &Value) -> Result<(), &'static str> {
    if metadata.get("issuer").and_then(Value::as_str) != Some(ISSUER)
        || metadata.get("jwks_uri").and_then(Value::as_str) != Some(OPENAI_JWKS)
        || metadata.get("token_endpoint").and_then(Value::as_str)
            != Some("https://auth.openai.com/api/accounts/oauth/token")
    {
        return Err("OpenAI discovery metadata does not match pinned endpoints");
    }
    Ok(())
}
/// Internal HTTPS trust boundary: never accept a JWKS URL or JSON from UI.
/// No redirects, bounded responses, exact issuer and signing-key origin.
pub(crate) async fn fetch_trusted_openai_jwks() -> Result<String, &'static str> {
    use std::time::Duration;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| "OpenAI identity HTTPS client unavailable")?;
    let metadata_response = client
        .get(OPENAI_DISCOVERY)
        .send()
        .await
        .map_err(|_| "OpenAI discovery unavailable")?;
    if !metadata_response.status().is_success()
        || metadata_response
            .content_length()
            .is_some_and(|len| len > 16384)
    {
        return Err("OpenAI discovery HTTP status or size invalid");
    }
    let metadata_body = metadata_response
        .bytes()
        .await
        .map_err(|_| "OpenAI discovery unreadable")?;
    if metadata_body.len() > 16384 {
        return Err("Oversized OpenAI discovery");
    }
    let metadata: Value =
        serde_json::from_slice(&metadata_body).map_err(|_| "Invalid OpenAI discovery JSON")?;
    validate_openai_discovery(&metadata)?;
    let keys_response = client
        .get(OPENAI_JWKS)
        .send()
        .await
        .map_err(|_| "OpenAI JWKS unavailable")?;
    if !keys_response.status().is_success()
        || keys_response
            .content_length()
            .is_some_and(|len| len > 131072)
    {
        return Err("OpenAI JWKS HTTP status or size invalid");
    }
    let body = keys_response
        .bytes()
        .await
        .map_err(|_| "OpenAI JWKS unreadable")?;
    if body.len() > 131072 {
        return Err("Oversized OpenAI JWKS");
    }
    let keys: Value = serde_json::from_slice(&body).map_err(|_| "Invalid OpenAI JWKS JSON")?;
    if keys.get("keys").and_then(Value::as_array).is_none() {
        return Err("Missing OpenAI JWKS keys");
    }
    String::from_utf8(body.to_vec()).map_err(|_| "Invalid OpenAI JWKS bytes")
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) const JWK: &str = r#"{"keys":[{"kty":"RSA","kid":"dch-synthetic-rs256","use":"sig","alg":"RS256","n":"qtqX_uG04HC8IUfLJTDAmbR03otSAI9jktga6IefLnVhJOGLf9g2XRdS8nKO_MajpJGtl1v7BlksSPuX4gMxEZeNuVh0QAAkD_tGJS5uewr02ts3qywlRmrv86gxloi0cJhZPogLBJgL1lVCfsqsjlJEGX5TaIwqQQno65f1uNexNTAbCtE719pI5Vr_za9aFJ48tLkU0EvDJHLQWs2dU2EWFYaDWVgbPsTUBimuF0lCOS9bGgzmtYyYh-51lilyJnrRMEYvBnH_uxwq4RZ0TS1YZODov1SkwjXVXP-fesm3GIUWc6i8rdeVkIEkT3frUn2XX7aRCKIINudFe-CuDw","e":"AQAB"}]}"#;
    pub(crate) const JWT:&str="eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCIsImtpZCI6ImRjaC1zeW50aGV0aWMtcnMyNTYifQ.eyJpc3MiOiJodHRwczovL2F1dGgub3BlbmFpLmNvbSIsImF1ZCI6Im9haWFwcF9maXh0dXJlMTIzNDUiLCJzdWIiOiJhY2N0X3Rlc3RfZml4dHVyZSIsImlhdCI6MTc5MDAwMDAwMCwiZXhwIjoxNzkwMDAzNjAwLCJub25jZSI6ImZpeHR1cmUtbm9uY2UtMDEyMzQ1In0.FY_N1qXJX2Wg0J5GMIZdUiO7g_1NUeyYFdySD6vYyeYJwV9eQdCVE6SqlkS_8C8bGHVIVtSm_XDXGuS_42Qtb13u-HJkpBWo0xWFSIVUeXFnBXfi6VoW2VEPIIBUKSIRYWbgFGD0Oc5BK-OmBdJzbUv34C7QgUobLKnsngg7NfLXDwlyytvd4ejQIizXVfiyhtYaWY6Tp9dadAZH_aUioJG1yjBQsIDrZCHoaggzAlk3FoVrUkXwv0tEdreSOVW1-UdG5Sx0FZLXUK_3u-J1mAs9GO-szrLaKKxjIwcoVeVRihyPMj0ciZcAFaMhjjwYNcteuQCkhDu2FedcGFHGRQ";
    pub(crate) const CLIENT: &str = "oaiapp_fixture12345";
    pub(crate) const NONCE: &str = "fixture-nonce-012345";
    #[test]
    fn synthetic_signed_rs256_accepted() {
        let identity = verify_openai_id_token(JWT, JWK, CLIENT, NONCE, 1790000010).unwrap();
        assert_eq!(identity.subject, "acct_test_fixture");
        assert_eq!(identity.issuer, ISSUER);
    }
    #[test]
    fn signature_changes_and_unknown_key_fail() {
        let mut changed = JWT.to_owned();
        changed.pop();
        changed.push('A');
        assert!(verify_openai_id_token(&changed, JWK, CLIENT, NONCE, 1790000010).is_err());
        assert!(verify_openai_id_token(
            JWT,
            &JWK.replace("dch-synthetic-rs256", "wrong-signing-key"),
            CLIENT,
            NONCE,
            1790000010
        )
        .is_err());
        assert!(
            verify_openai_id_token("unsigned.payload", JWK, CLIENT, NONCE, 1790000010).is_err()
        );
    }
    #[test]
    fn mismatched_client_nonce_or_expired_signed_token_fails() {
        assert!(
            verify_openai_id_token(JWT, JWK, "oaiapp_wrong_client", NONCE, 1790000010).is_err()
        );
        assert!(verify_openai_id_token(JWT, JWK, CLIENT, "different_nonce", 1790000010).is_err());
        assert!(verify_openai_id_token(JWT, JWK, CLIENT, NONCE, 1790004000).is_err());
    }
    #[test]
    fn claim_validation_rejects_wrong_issuer_expiry_iat_sub_and_audience() {
        let base = serde_json::json!({"iss":ISSUER,"aud":CLIENT,"sub":"fixture","iat":1790000000,"exp":1790003600,"nonce":NONCE});
        assert!(verify_claims(&base, CLIENT, NONCE, 1790000100).is_ok());
        for (name, bad) in [
            ("iss", serde_json::json!("https://attacker.example")),
            ("aud", serde_json::json!("other")),
            ("sub", serde_json::json!("")),
            ("nonce", serde_json::json!("other")),
            ("exp", serde_json::json!(1790000000)),
            ("iat", serde_json::json!(1790000200)),
            ("nbf", serde_json::json!(1790000200)),
        ] {
            let mut claims = base.clone();
            claims[name] = bad;
            assert!(
                verify_claims(&claims, CLIENT, NONCE, 1790000100).is_err(),
                "must reject {name}"
            );
        }
        let mut claims = base.clone();
        claims["aud"] = serde_json::json!([CLIENT, "another"]);
        assert!(verify_claims(&claims, CLIENT, NONCE, 1790000100).is_err());
        claims["azp"] = serde_json::json!(CLIENT);
        assert!(verify_claims(&claims, CLIENT, NONCE, 1790000100).is_ok());
    }
    #[test]
    fn discovery_rejects_mismatched_issuer_and_key_origin() {
        let original = serde_json::json!({
            "issuer":ISSUER,"jwks_uri":OPENAI_JWKS,
            "token_endpoint":"https://auth.openai.com/api/accounts/oauth/token"
        });
        assert!(validate_openai_discovery(&original).is_ok());
        for (name, wrong) in [
            ("issuer", "https://wrong.example"),
            ("jwks_uri", "https://wrong.example/keys"),
            ("token_endpoint", "https://wrong.example/token"),
        ] {
            let mut value = original.clone();
            value[name] = serde_json::json!(wrong);
            assert!(validate_openai_discovery(&value).is_err());
        }
    }
    /// Public endpoints only, never sends tokens or consent requests.
    #[test]
    #[ignore = "manual public HTTPS smoke; not part of offline unit regression"]
    fn live_public_openai_jwks_https_smoke() {
        let trusted = tauri::async_runtime::block_on(fetch_trusted_openai_jwks())
            .expect("Native reqwest could not fetch trusted public discovery and JWKS");
        let json: serde_json::Value = serde_json::from_str(&trusted).unwrap();
        assert!(json
            .get("keys")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| arr.len() >= 1));
    }
}
