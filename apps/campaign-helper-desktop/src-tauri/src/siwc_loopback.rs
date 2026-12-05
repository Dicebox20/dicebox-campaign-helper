/*!
 * A native-only, one-attempt SIWC loopback transport.
 * No browser launch, account access, token exchange or disk credential writes.
 * Only the owner-controlled Rust coordinator should supply the expected OAuth
 * state and consume the returned code. This module is deliberately not exposed
 * as an invoke command until the complete grant/JWKS/keyring gate is installed.
 *
 * Official reference:
 * https://developers.openai.com/siwc/token-sharing-open-source/sign-in
 */
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const MAX_REQUEST_BYTES: usize = 8 * 1024;
const CALLBACK_PATH: &str = "/auth/callback";

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CallbackGrant {
    pub code: String,
    pub client_id: Option<String>,
    // This is informational only. Only token-response scopes authorize usage.
    pub returned_scope: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CallbackOutcome {
    Authorized(CallbackGrant),
    Denied,
    Expired,
}

#[derive(Clone)]
pub(crate) struct CallbackCancelHandle {
    stopped: Arc<AtomicBool>,
}
impl CallbackCancelHandle {
    pub(crate) fn cancel(&self) {
        self.stopped.store(true, Ordering::Release);
    }
    pub(crate) fn is_cancelled(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
}
pub(crate) struct LoopbackAttempt {
    pub redirect_uri: String,
    rx: Receiver<CallbackOutcome>,
    stopped: Arc<AtomicBool>,
}

impl LoopbackAttempt {
    pub(crate) fn await_result(&self, timeout: Duration) -> Result<CallbackOutcome, &'static str> {
        let started = Instant::now();
        loop {
            if self.stopped.load(Ordering::Acquire) {
                return Ok(CallbackOutcome::Denied);
            }
            let remaining = timeout
                .checked_sub(started.elapsed())
                .ok_or("OAuth callback did not complete")?;
            let slice = remaining.min(Duration::from_millis(50));
            match self.rx.recv_timeout(slice) {
                Ok(result) => {
                    // Cancellation takes priority over an accepted but not
                    // yet consumed callback. Do not authorize late grants.
                    if self.stopped.load(Ordering::Acquire) {
                        return Ok(CallbackOutcome::Denied);
                    }
                    return Ok(result);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("OAuth callback listener stopped")
                }
            }
        }
    }
    pub(crate) fn cancellation_handle(&self) -> CallbackCancelHandle {
        CallbackCancelHandle {
            stopped: self.stopped.clone(),
        }
    }
    pub(crate) fn cancel(&self) {
        self.stopped.store(true, Ordering::Release);
    }
}
impl Drop for LoopbackAttempt {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub(crate) fn bind_loopback(
    expected_state: String,
    issued_client: Option<String>,
    lifetime: Duration,
) -> Result<LoopbackAttempt, &'static str> {
    if expected_state.len() < 32
        || expected_state.len() > 128
        || !expected_state
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("OAuth state must be high-entropy base64url");
    }
    if lifetime.is_zero() || lifetime > Duration::from_secs(300) {
        return Err("OAuth callback expiry must be bounded to five minutes");
    }
    if let Some(client) = issued_client.as_ref() {
        if !client.starts_with("oaiapp_")
            || client.len() < 15
            || client.len() > 180
            || !client
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("Issued client ID is invalid");
        }
    }
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|_| "Could not bind OAuth loopback listener")?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Could not restrict OAuth callback listener")?;
    let address = listener
        .local_addr()
        .map_err(|_| "OAuth listener address unavailable")?;
    let redirect_uri = format!("http://127.0.0.1:{}/auth/callback", address.port());
    let stopped = Arc::new(AtomicBool::new(false));
    let thread_stopped = stopped.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let start = Instant::now();
        while !thread_stopped.load(Ordering::Acquire) && start.elapsed() < lifetime {
            match listener.accept() {
                Ok((mut stream, peer)) => {
                    if !peer.ip().is_loopback() {
                        continue;
                    }
                    let result = read_callback(
                        &mut stream,
                        address,
                        &expected_state,
                        issued_client.as_deref(),
                    );
                    let (status, html) = match result {
                        Ok(CallbackOutcome::Authorized(_)) => (
                            "200 OK",
                            "Authorization callback received. DiceBox is still verifying your sign-in. Return to the app for the final result.",
                        ),
                        Ok(CallbackOutcome::Denied) => {
                            ("200 OK", "Sign-in cancelled. You may return to DiceBox.")
                        }
                        Ok(CallbackOutcome::Expired) => ("410 Gone", "Sign-in expired."),
                        Err(_) => ("400 Bad Request", "This sign-in callback was not accepted."),
                    };
                    // No authorization code, token, URI or state is reflected in HTML.
                    let body=format!("<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>DiceBox sign-in</title><body><p>{html}</p></body></html>");
                    let response=format!(
                        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",body.len());
                    let _ = stream.write_all(response.as_bytes());
                    if let Ok(outcome) = result {
                        let _ = tx.send(outcome);
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(30))
                }
                Err(_) => break,
            }
        }
        if !thread_stopped.load(Ordering::Acquire) {
            let _ = tx.send(CallbackOutcome::Expired);
        }
    });
    Ok(LoopbackAttempt {
        redirect_uri,
        rx,
        stopped,
    })
}

fn constant_time_equal(actual: &str, expected: &str) -> bool {
    let a = actual.as_bytes();
    let b = expected.as_bytes();
    let mut difference = (a.len() ^ b.len()) as u64;
    for i in 0..a.len().max(b.len()) {
        difference |= (a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0)) as u64;
    }
    difference == 0
}

fn read_callback(
    stream: &mut TcpStream,
    bound: SocketAddr,
    expected_state: &str,
    expected_client: Option<&str>,
) -> Result<CallbackOutcome, &'static str> {
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| "Callback socket unavailable")?;
    let mut request = Vec::with_capacity(512);
    let mut chunk = [0u8; 512];
    let request_end = loop {
        let count = stream
            .read(&mut chunk)
            .map_err(|_| "Could not read callback")?;
        if count == 0 {
            return Err("Incomplete callback");
        }
        request.extend_from_slice(&chunk[..count]);
        if request.len() > MAX_REQUEST_BYTES {
            return Err("Callback too large");
        }
        if let Some(i) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
            break i + 4;
        }
    };
    let headers =
        std::str::from_utf8(&request[..request_end]).map_err(|_| "Invalid HTTP callback")?;
    let mut lines = headers.split("\r\n");
    let first = lines.next().ok_or("Missing HTTP method")?;
    let mut parts = first.split_whitespace();
    if parts.next() != Some("GET") {
        return Err("Callback method not permitted");
    }
    let target = parts.next().ok_or("Missing callback target")?;
    if parts.next() != Some("HTTP/1.1") || parts.next().is_some() {
        return Err("Invalid HTTP request line");
    }
    if target.starts_with("http:") || target.starts_with("https:") {
        return Err("Absolute request URI not permitted");
    }
    let host = headers
        .lines()
        .filter_map(|line| {
            line.split_once(':').and_then(|(name, value)| {
                if name.eq_ignore_ascii_case("Host") {
                    Some(value.trim())
                } else {
                    None
                }
            })
        })
        .collect::<Vec<_>>();
    let expected_host = format!("127.0.0.1:{}", bound.port());
    if host.len() != 1 || host[0] != expected_host {
        return Err("Callback Host mismatch");
    }
    let url = reqwest::Url::parse(&format!("http://{expected_host}{target}"))
        .map_err(|_| "Invalid callback path")?;
    if url.path() != CALLBACK_PATH || url.fragment().is_some() {
        return Err("Wrong callback path");
    }
    let params = url.query_pairs().collect::<Vec<_>>();
    for name in ["state", "code", "client_id", "error", "scope"] {
        if params.iter().filter(|(key, _)| key == name).count() > 1 {
            return Err("Duplicated callback parameter");
        }
    }
    let one = |name: &str| {
        params
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, v)| v.to_string())
    };
    let actual = one("state").ok_or("OAuth callback lacks state")?;
    if !constant_time_equal(&actual, expected_state) {
        return Err("State mismatch");
    }
    if one("error").is_some() {
        return Ok(CallbackOutcome::Denied);
    }
    let code = one("code").ok_or("OAuth callback lacks code")?;
    if code.is_empty() || code.len() > 4096 || code.chars().any(|c| c.is_control()) {
        return Err("Invalid authorization code");
    }
    let provided_client = one("client_id");
    let client_id = match expected_client {
        Some(client) => {
            if provided_client.as_deref().is_some_and(|id| id != client) {
                return Err("Client mismatch");
            }
            Some(client.to_string())
        }
        None => {
            let client =
                provided_client.ok_or("New registration did not return an issued client ID")?;
            if !client.starts_with("oaiapp_")
                || client.len() < 15
                || client.len() > 180
                || !client
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return Err("Invalid issued client ID");
            }
            Some(client)
        }
    };
    Ok(CallbackOutcome::Authorized(CallbackGrant {
        code,
        client_id,
        returned_scope: one("scope"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> String {
        "a".repeat(43)
    }
    fn get(uri: &str, params: &str, method: &str, host_override: Option<&str>) -> String {
        let parsed = reqwest::Url::parse(uri).unwrap();
        let port = parsed.port().unwrap();
        let host = host_override
            .map(str::to_string)
            .unwrap_or_else(|| format!("127.0.0.1:{port}"));
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let request=format!("{method} /auth/callback?{params} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).unwrap();
        let mut output = String::new();
        stream.read_to_string(&mut output).unwrap();
        output
    }
    #[test]
    fn valid_callback_returns_one_authorization_and_never_leaks_code_into_html() {
        let attempt = bind_loopback(state(), None, Duration::from_secs(3)).unwrap();
        let r = get(
            &attempt.redirect_uri,
            &format!(
                "state={}&code=secret123&client_id=oaiapp_12345678901",
                state()
            ),
            "GET",
            None,
        );
        assert!(r.starts_with("HTTP/1.1 200 OK"));
        assert!(!r.contains("secret123"));
        assert!(!r.contains(&state()));
        assert_eq!(
            attempt.await_result(Duration::from_secs(1)).unwrap(),
            CallbackOutcome::Authorized(CallbackGrant {
                code: "secret123".into(),
                client_id: Some("oaiapp_12345678901".into()),
                returned_scope: None
            })
        );
    }
    #[test]
    fn invalid_state_host_method_duplicates_cannot_complete_attempt() {
        let attempt = bind_loopback(state(), None, Duration::from_secs(3)).unwrap();
        for (q, method, host) in [
            (
                "state=wrong&code=test&client_id=oaiapp_12345678901",
                "GET",
                None,
            ),
            (
                "state=wrong&code=test&client_id=oaiapp_12345678901",
                "POST",
                None,
            ),
            (
                "state=wrong&code=test&client_id=oaiapp_12345678901",
                "GET",
                Some("malicious.example"),
            ),
            (
                "state=wrong&state=wrong&code=test&client_id=oaiapp_12345678901",
                "GET",
                None,
            ),
        ] {
            assert!(get(&attempt.redirect_uri, q, method, host).starts_with("HTTP/1.1 400"));
        }
        assert!(get(
            &attempt.redirect_uri,
            &format!("state={}&code=ok&client_id=oaiapp_12345678901", state()),
            "GET",
            None
        )
        .starts_with("HTTP/1.1 200"));
        assert!(matches!(
            attempt.await_result(Duration::from_secs(1)),
            Ok(CallbackOutcome::Authorized(_))
        ));
    }
    #[test]
    fn returning_account_rejects_different_client_and_accepts_missing_client_id() {
        let attempt = bind_loopback(
            state(),
            Some("oaiapp_12345678901".into()),
            Duration::from_secs(3),
        )
        .unwrap();
        let bad = get(
            &attempt.redirect_uri,
            &format!("state={}&code=test&client_id=oaiapp_different1234", state()),
            "GET",
            None,
        );
        assert!(bad.starts_with("HTTP/1.1 400"));
        let good = get(
            &attempt.redirect_uri,
            &format!("state={}&code=ok", state()),
            "GET",
            None,
        );
        assert!(good.starts_with("HTTP/1.1 200"));
        assert!(matches!(
            attempt.await_result(Duration::from_secs(1)),
            Ok(CallbackOutcome::Authorized(_))
        ));
    }
    #[test]
    fn cancellation_and_expiration_are_bounded() {
        let a = bind_loopback(state(), None, Duration::from_millis(60)).unwrap();
        assert_eq!(
            a.await_result(Duration::from_secs(2)).unwrap(),
            CallbackOutcome::Expired
        );
        assert!(bind_loopback("short".to_owned(), None, Duration::from_secs(1)).is_err());
        assert!(bind_loopback(state(), None, Duration::from_secs(301)).is_err());
    }
    #[test]
    fn cancel_closes_pending_callback_quickly_and_never_yields_a_code() {
        let attempt = bind_loopback("b".repeat(43), None, Duration::from_secs(180)).unwrap();
        let handle = attempt.cancellation_handle();
        assert!(!handle.is_cancelled());
        handle.cancel();
        let start = Instant::now();
        assert_eq!(
            attempt.await_result(Duration::from_secs(180)).unwrap(),
            CallbackOutcome::Denied
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(handle.is_cancelled());
    }
}
