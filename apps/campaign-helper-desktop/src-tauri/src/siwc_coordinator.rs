/*!
 * Internal end-to-end SIWC controller. No Tauri command or UI currently calls
 * this function; only a later explicit user click may initiate browser consent.
 * No browser cookies or Chrome profile files are inspected or copied.
 */
use crate::siwc_accounts::{
    list_registrations, record_verified_registration, remove_unused_registration,
    select_registration,
};
use crate::siwc_credentials::{
    disconnect_account, plan_grant_enabled, read_optional_returning_hint, store_account,
    store_identity_only,
};
use crate::siwc_exchange::{exchange_signed_and_authorized, GrantedAccount, VerifiedPlanExchange};
use crate::siwc_identity::VerifiedIdentity;
use crate::siwc_loopback::CallbackCancelHandle;
use crate::siwc_pending;
use crate::siwc_transaction::{
    default_host_directory, prepare_native_sign_in, read_or_create_host_id,
};
use serde::Serialize;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

static ACTIVE_SIGN_IN: AtomicBool = AtomicBool::new(false);
static CANCEL_REQUESTED: AtomicBool = AtomicBool::new(false);
fn pending_handle() -> &'static Mutex<Option<CallbackCancelHandle>> {
    static PENDING: OnceLock<Mutex<Option<CallbackCancelHandle>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(None))
}
/// Internal cancellation boundary; a future user-click Cancel and window-close
/// hook may invoke this, but it is NOT exposed to frontend yet.
pub(crate) fn cancel_user_sign_in() -> Result<bool, &'static str> {
    let guard = pending_handle()
        .lock()
        .map_err(|_| "Sign-in cancellation lock unavailable")?;
    if !ACTIVE_SIGN_IN.load(Ordering::Acquire) {
        return Ok(false);
    }
    CANCEL_REQUESTED.store(true, Ordering::Release);
    if let Some(handle) = guard.as_ref() {
        handle.cancel()
    }
    Ok(true)
}
fn check_not_cancelled() -> Result<(), &'static str> {
    if CANCEL_REQUESTED.load(Ordering::Acquire) {
        return Err("ChatGPT sign-in was cancelled");
    }
    Ok(())
}

pub(crate) enum BrowserChoice {
    SystemDefault,
    GoogleChrome,
}

struct ExclusiveAttempt;
impl ExclusiveAttempt {
    fn begin() -> Result<Self, &'static str> {
        // Serialize beginning with cancellation, so a cancel request cannot
        // be lost between marking this attempt active and clearing stale flags.
        let _starting = pending_handle()
            .lock()
            .map_err(|_| "Sign-in transaction lock unavailable")?;
        ACTIVE_SIGN_IN
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "A ChatGPT sign-in is already underway")?;
        CANCEL_REQUESTED.store(false, Ordering::Release);
        Ok(Self)
    }
}
impl Drop for ExclusiveAttempt {
    fn drop(&mut self) {
        if let Ok(mut handle) = pending_handle().lock() {
            if let Some(pending) = handle.take() {
                pending.cancel()
            }
        }
        ACTIVE_SIGN_IN.store(false, Ordering::Release);
        CANCEL_REQUESTED.store(false, Ordering::Release);
    }
}

struct BrowserLaunch {
    executable: PathBuf,
    address: String,
}
fn verified_authorization_url(url: &reqwest::Url) -> Result<String, &'static str> {
    if url.scheme() != "https"
        || url.host_str() != Some("auth.openai.com")
        || url.path() != "/api/accounts/authorize"
        || url.port().is_some()
        || url.username() != ""
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("Sign-in browser address is not the trusted OpenAI issuer");
    }
    Ok(url.as_str().to_owned())
}
fn choose_browser(
    choice: &BrowserChoice,
    url: &reqwest::Url,
) -> Result<BrowserLaunch, &'static str> {
    let address = verified_authorization_url(url)?;
    let executable = match choice {
        BrowserChoice::SystemDefault => {
            let root = std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .ok_or("Windows system-browser launcher unavailable")?;
            let full = root.join("explorer.exe");
            if !root.is_absolute() || !full.is_file() {
                return Err("Windows system-browser launcher missing");
            }
            full
        }
        BrowserChoice::GoogleChrome => {
            // Explicit Chrome choice uses Chrome's OWN normal browser profile
            // and existing authentication state. Never copy its cookies.
            let mut candidates = Vec::new();
            for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
                if let Some(value) = std::env::var_os(var) {
                    let root = PathBuf::from(value);
                    if root.is_absolute() {
                        candidates.push(root.join("Google/Chrome/Application/chrome.exe"));
                    }
                }
            }
            candidates
                .into_iter()
                .find(|path| path.is_file())
                .ok_or("Google Chrome is not installed at a supported location")?
        }
    };
    Ok(BrowserLaunch {
        executable,
        address,
    })
}
fn launch_browser(spec: BrowserLaunch) -> Result<(), &'static str> {
    Command::new(spec.executable)
        .arg(spec.address)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|_| "Could not open the selected browser")
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SignInResult {
    Cancelled,
    Connected {
        client_id: String,
        subject: String,
        plan_enabled: bool,
    },
}
fn store_validated_grant(grant: VerifiedPlanExchange) -> Result<SignInResult, &'static str> {
    // Credential store is only touched after issuer signature, nonce,
    // issued-client, selected-account and grant checks have all passed.
    // Make cancellation and credential enrollment mutually exclusive: if
    // cancelled first, no writes; if enrollment began first, it completes.
    let _enrollment_guard = pending_handle()
        .lock()
        .map_err(|_| "Sign-in enrollment lock unavailable")?;
    check_not_cancelled()?;
    let plan_enabled = match &grant.credential {
        GrantedAccount::Plan(plan) => {
            store_account(&grant.identity, plan).map_err(|_| "SIWC_OS_STORE_FAILED")?;
            true
        }
        GrantedAccount::IdentityOnly(identity_only) => {
            // Overwrites the same OS vault slot as any former plan tokens.
            // A user revoking sharing cannot leave old plan access usable.
            store_identity_only(&grant.identity, identity_only)
                .map_err(|_| "SIWC_OS_STORE_FAILED")?;
            false
        }
    };
    // Preserve the issuer/client/subject registration only after verified credential storage.
    // A failure leaves the credential protected but does not activate a wrong account.
    record_verified_registration(&grant.identity).map_err(|_| "SIWC_CATALOG_SAVE_FAILED")?;
    Ok(SignInResult::Connected {
        client_id: grant.identity.client_id,
        subject: grant.identity.subject,
        plan_enabled,
    })
}

/// Must only be invoked from a future explicitly user-initiated login control.
/// Browser choice is explicit and there is no silent Edge/API-key fallback.
/// New and returning accounts remain separate until verified and stored.
pub(crate) async fn run_user_initiated_sign_in(
    browser: BrowserChoice,
    selected_client_id: Option<String>,
) -> Result<SignInResult, &'static str> {
    let _guard = ExclusiveAttempt::begin()?;
    let host = read_or_create_host_id(&default_host_directory()?)?;
    let catalog = list_registrations()?;
    let pending_client = siwc_pending::read(&host)?
        .filter(|id| !catalog.iter().any(|record| record.client_id == *id));
    let selected_account = match selected_client_id.as_deref() {
        Some(client) if catalog.iter().any(|a| a.client_id == client) => {
            Some(select_registration(client)?)
        }
        Some(client) if pending_client.as_deref() == Some(client) => None,
        Some(_) => return Err("SIWC_ACCOUNT_SELECTION_INVALID"),
        None if pending_client.is_some() => return Err("SIWC_PENDING_RETRY_REQUIRED"),
        None => None,
    };
    let retry_client = selected_client_id
        .as_deref()
        .filter(|id| pending_client.as_deref() == Some(*id) && selected_account.is_none());
    let mut attempt = prepare_native_sign_in(
        &host,
        selected_account
            .as_ref()
            .map(|value| value.client_id.as_str())
            .or(retry_client),
    )?;
    if let Some(selected) = selected_account.as_ref() {
        if let Some(hint) = read_optional_returning_hint(selected)? {
            attempt.attach_returning_id_token_hint(&hint)?;
        }
    }
    let spec = choose_browser(&browser, &attempt.authorization_url)?;
    {
        let mut guard = pending_handle()
            .lock()
            .map_err(|_| "Sign-in listener guard unavailable")?;
        check_not_cancelled()?;
        *guard = Some(attempt.cancellation_handle());
    }
    check_not_cancelled()?;
    launch_browser(spec)?;
    // The listener was started before the browser. Do not block Tauri's UI
    // thread waiting for the user to consent/cancel in their browser.
    let callback = tauri::async_runtime::spawn_blocking(move || {
        attempt.await_callback(Duration::from_secs(300))
    })
    .await
    .map_err(|_| "SIWC_CALLBACK_FAILED")?
    .map_err(|_| "SIWC_CALLBACK_FAILED")?;
    let Some(code) = callback else {
        return Ok(SignInResult::Cancelled);
    };
    check_not_cancelled()?;
    if selected_account.is_none() {
        siwc_pending::preserve(&host, &code.issued_client_id)
            .map_err(|_| "SIWC_PENDING_SAVE_FAILED")?;
    }
    let issued = code.issued_client_id.clone();
    let grant = exchange_signed_and_authorized(code, selected_account.as_ref()).await?;
    check_not_cancelled()?;
    let result = store_validated_grant(grant)?;
    if selected_account.is_none() {
        let _ = siwc_pending::clear_matching(&host, &issued);
    }
    Ok(result)
}
/// Account picker read model, never exposes verified subject or any tokens.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiwcAccountOption {
    client_id: String,
    label: String,
    status: &'static str,
}
/// UI reads only the selected issued-client ID, never token or subject.
#[tauri::command]
pub(crate) fn siwc_get_selected_chat_account() -> Result<Option<String>, String> {
    crate::siwc_chat_selection::selected_client().map_err(|err| err.to_owned())
}
/// User click only: fixed allowlisted account catalog and verified plan grant.
#[tauri::command]
pub(crate) fn siwc_select_chat_account(client_id: String) -> Result<(), String> {
    crate::siwc_chat_selection::select_client(&client_id).map_err(|err| err.to_owned())
}
/// User-confirmed bulk cleanup keeps exact selected, verified Plus account.
/// Native command takes no arbitrary client ID, never returns tokens. Each
/// obsolete entry is removed from protected vault, then catalog. Partial
/// failures leave remaining registrations intact and report a safe phase.
/// User-confirmed, exact selected ChatGPT account signout; never switches
/// to another saved account or copies credentials to the frontend.
#[tauri::command]
pub(crate) async fn siwc_sign_out_active_chat_account(confirm: bool) -> Result<bool, String> {
    if !confirm {
        return Err("SIWC_SIGNOUT_CONFIRM_REQUIRED".into());
    }
    if ACTIVE_SIGN_IN.load(Ordering::Acquire) {
        return Err("SIWC_SIGNOUT_SIGNIN_IN_PROGRESS".into());
    }
    let selected = crate::siwc_chat_selection::selected_client()
        .map_err(|_| "SIWC_SIGNOUT_SELECTION_UNAVAILABLE".to_owned())?
        .ok_or("SIWC_SIGNOUT_NO_ACTIVE_ACCOUNT".to_owned())?;
    let identity =
        select_registration(&selected).map_err(|_| "SIWC_SIGNOUT_SELECTION_INVALID".to_owned())?;
    crate::siwc_signout::sign_out(&identity)
        .await
        .map_err(|error| match error {
            "SIWC_SIGNOUT_REFRESH_IN_PROGRESS" => error.to_owned(),
            _ => "SIWC_SIGNOUT_LOCAL_FAILED".to_owned(),
        })
}
#[tauri::command]
pub(crate) fn siwc_remove_other_saved_accounts(confirm: bool) -> Result<usize, String> {
    if !confirm {
        return Err("SIWC_CLEANUP_CONFIRM_REQUIRED".into());
    }
    if ACTIVE_SIGN_IN.load(Ordering::Acquire) {
        return Err("SIWC_CLEANUP_SIGNIN_IN_PROGRESS".into());
    }
    let selected = crate::siwc_chat_selection::selected_client()
        .map_err(|_| "SIWC_CLEANUP_SELECTION_UNAVAILABLE".to_owned())?
        .ok_or("SIWC_CLEANUP_SELECT_PLUS_FIRST".to_owned())?;
    let catalog =
        list_registrations().map_err(|_| "SIWC_CLEANUP_CATALOG_UNAVAILABLE".to_owned())?;
    let selected_account = catalog
        .iter()
        .find(|r| r.client_id == selected)
        .ok_or("SIWC_CLEANUP_SELECTION_INVALID".to_owned())?;
    let identity = selected_account
        .to_pending_identity()
        .map_err(|_| "SIWC_CLEANUP_SELECTION_INVALID".to_owned())?;
    if !plan_grant_enabled(&identity).unwrap_or(false) {
        return Err("SIWC_CLEANUP_SELECT_PLUS_FIRST".into());
    }
    let mut count = 0;
    for account in catalog.iter().filter(|r| r.client_id != selected) {
        let other = account
            .to_pending_identity()
            .map_err(|_| "SIWC_CLEANUP_ACCOUNT_INVALID".to_owned())?;
        // Signed-out profiles have no token slot. Never create or read
        // account secrets outside the protected native credential boundary.
        let has_credential = read_optional_returning_hint(&other)
            .map_err(|_| "SIWC_CLEANUP_ACCOUNT_UNAVAILABLE".to_owned())?
            .is_some();
        if has_credential {
            disconnect_account(&other).map_err(|_| "SIWC_CLEANUP_VAULT_FAILED".to_owned())?;
        }
        remove_unused_registration(&account.client_id)
            .map_err(|_| "SIWC_CLEANUP_CATALOG_WRITE_FAILED".to_owned())?;
        count += 1;
    }
    // An unfinished registration contains no validated account token but is
    // also confusing in the picker. Clear only an unrelated host-bound pending
    // client, never the selected authenticated registration.
    let host = read_or_create_host_id(
        &default_host_directory().map_err(|_| "SIWC_CLEANUP_HOST_UNAVAILABLE".to_owned())?,
    )
    .map_err(|_| "SIWC_CLEANUP_HOST_UNAVAILABLE".to_owned())?;
    if let Some(pending_client) =
        siwc_pending::read(&host).map_err(|_| "SIWC_CLEANUP_PENDING_UNAVAILABLE".to_owned())?
    {
        if pending_client != selected {
            siwc_pending::clear_matching(&host, &pending_client)
                .map_err(|_| "SIWC_CLEANUP_PENDING_FAILED".to_owned())?;
            count += 1;
        }
    }
    Ok(count)
}
#[tauri::command]
pub(crate) fn siwc_list_account_options() -> Result<Vec<SiwcAccountOption>, String> {
    let catalog = list_registrations().map_err(|_| "ChatGPT catalog unavailable".to_owned())?;
    let host = read_or_create_host_id(&default_host_directory()?)
        .map_err(|_| "ChatGPT host unavailable".to_owned())?;
    let unfinished = siwc_pending::read(&host)
        .map_err(|_| "Unfinished registration storage unavailable".to_owned())?;
    let mut options = catalog
        .into_iter()
        .map(|record| {
            let identity = record
                .to_pending_identity()
                .map_err(|_| "Invalid ChatGPT account registration".to_owned())?;
            let hint = read_optional_returning_hint(&identity)
                .map_err(|_| "Protected account state inaccessible".to_owned())?;
            let status = if hint.is_none() {
                "signed_out"
            } else if plan_grant_enabled(&identity)
                .map_err(|_| "Invalid account permission status".to_owned())?
            {
                "plan_granted"
            } else {
                "identity_only"
            };
            Ok(SiwcAccountOption {
                client_id: record.client_id.clone(),
                label: record.display_label(),
                status,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    if let Some(client) = unfinished {
        if !options.iter().any(|r| r.client_id == client) {
            options.push(SiwcAccountOption {
                client_id: client,
                label: "Unfinished ChatGPT registration (retry)".into(),
                status: "registration_pending",
            });
        }
    }
    Ok(options)
}
/// Native-only/offline account-readiness summary, never a token or provider
/// availability claim. The separate catalog and selected ID remain protected.
#[tauri::command]
pub(crate) fn siwc_connection_readiness() -> Result<crate::siwc_readiness::Readiness, String> {
    if ACTIVE_SIGN_IN.load(Ordering::Acquire) {
        return Ok(crate::siwc_readiness::browser_authorization_in_progress());
    }
    let selected = crate::siwc_chat_selection::selected_client()
        .map_err(|_| "SIWC_READINESS_SELECTION_UNAVAILABLE".to_owned())?;
    let options = siwc_list_account_options()
        .map_err(|_| "SIWC_READINESS_CATALOG_UNAVAILABLE".to_owned())?;
    let entries: Vec<(&str,&str)> = options.iter()
        .map(|item| (item.client_id.as_str(),item.status))
        .collect();
    Ok(crate::siwc_readiness::classify(selected.as_deref(),&entries))
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiwcLoginStatus {
    client_id: String,
    status: &'static str,
}
/// Native command returns only allowlisted fixed phase identifiers.
fn redact_siwc_phase(reason: &str) -> &'static str {
    match reason {
        "SIWC_TOKEN_NETWORK" => "SIWC_TOKEN_NETWORK",
        "SIWC_TOKEN_REJECTED" => "SIWC_TOKEN_REJECTED",
        "SIWC_TOKEN_INVALID_GRANT" => "SIWC_TOKEN_INVALID_GRANT",
        "SIWC_TOKEN_INVALID_CLIENT" => "SIWC_TOKEN_INVALID_CLIENT",
        "SIWC_TOKEN_INVALID_REQUEST" => "SIWC_TOKEN_INVALID_REQUEST",
        "SIWC_TOKEN_UNAUTHORIZED_CLIENT" => "SIWC_TOKEN_UNAUTHORIZED_CLIENT",
        "SIWC_TOKEN_UNSUPPORTED_GRANT" => "SIWC_TOKEN_UNSUPPORTED_GRANT",
        "SIWC_TOKEN_ACCESS_DENIED" => "SIWC_TOKEN_ACCESS_DENIED",
        "SIWC_TOKEN_REDIRECT" => "SIWC_TOKEN_REDIRECT",
        "SIWC_TOKEN_RATE_LIMITED" => "SIWC_TOKEN_RATE_LIMITED",
        "SIWC_TOKEN_SERVER_ERROR" => "SIWC_TOKEN_SERVER_ERROR",
        "SIWC_PENDING_RETRY_REQUIRED" => "SIWC_PENDING_RETRY_REQUIRED",
        "SIWC_PENDING_SAVE_FAILED" => "SIWC_PENDING_SAVE_FAILED",
        "SIWC_ACCOUNT_SELECTION_INVALID" => "SIWC_ACCOUNT_SELECTION_INVALID",
        "SIWC_TOKEN_RESPONSE_INVALID" => "SIWC_TOKEN_RESPONSE_INVALID",
        "SIWC_JWKS_UNAVAILABLE" => "SIWC_JWKS_UNAVAILABLE",
        "SIWC_IDENTITY_UNVERIFIED" => "SIWC_IDENTITY_UNVERIFIED",
        "SIWC_CALLBACK_FAILED" => "SIWC_CALLBACK_FAILED",
        "SIWC_OS_STORE_FAILED" => "SIWC_OS_STORE_FAILED",
        "SIWC_CATALOG_SAVE_FAILED" => "SIWC_CATALOG_SAVE_FAILED",
        "ChatGPT sign-in was cancelled" => "SIWC_SIGNIN_CANCELLED",
        _ => "SIWC_SIGNIN_SETUP_FAILED",
    }
}
#[tauri::command]
pub(crate) async fn siwc_begin_sign_in(
    browser: String,
    selected_client_id: Option<String>,
) -> Result<SiwcLoginStatus, String> {
    let choice = match browser.as_str() {
        "chrome" => BrowserChoice::GoogleChrome,
        "default" => BrowserChoice::SystemDefault,
        _ => return Err("Choose Chrome or your system browser".into()),
    };
    let result = run_user_initiated_sign_in(choice, selected_client_id)
        .await
        .map_err(|reason| redact_siwc_phase(reason).to_owned())?;
    Ok(match result {
        SignInResult::Cancelled => SiwcLoginStatus {
            client_id: String::new(),
            status: "cancelled",
        },
        SignInResult::Connected {
            client_id,
            plan_enabled,
            ..
        } => SiwcLoginStatus {
            client_id,
            status: if plan_enabled {
                "plan_granted"
            } else {
                "identity_only"
            },
        },
    })
}
/// Owner-initiated action when an unfinished client is bound to another
/// user/workspace. Never delete verified registrations or OAuth credentials.
fn discard_unverified_registration() -> Result<bool, &'static str> {
    // Refuse mutation during a browser authorization or code exchange.
    let _exclusive = ExclusiveAttempt::begin()?;
    let host = read_or_create_host_id(&default_host_directory()?)?;
    let Some(client) = siwc_pending::read(&host)? else {
        return Ok(false);
    };
    siwc_pending::clear_matching(&host, &client)?;
    Ok(true)
}
#[tauri::command]
pub(crate) fn siwc_discard_unfinished_registration() -> Result<bool, String> {
    discard_unverified_registration().map_err(|_| "SIWC_PENDING_DISCARD_FAILED".to_owned())
}
#[tauri::command]
pub(crate) fn siwc_cancel_sign_in() -> Result<bool, String> {
    cancel_user_sign_in().map_err(str::to_owned)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allows_only_one_pending_sign_in_and_releases_after_drop() {
        let first = ExclusiveAttempt::begin().unwrap();
        assert!(cancel_user_sign_in().unwrap());
        assert!(check_not_cancelled().is_err());
        assert!(ExclusiveAttempt::begin().is_err());
        drop(first);
        let next = ExclusiveAttempt::begin().unwrap();
        assert!(check_not_cancelled().is_ok());
        drop(next);
        assert!(!cancel_user_sign_in().unwrap());
    }
    #[test]
    fn browser_launch_requires_real_trusted_issuer() {
        for bad in [
            "https://example.com/api/accounts/authorize",
            "http://auth.openai.com/api/accounts/authorize",
            "https://auth.openai.com.example.org/api/accounts/authorize",
            "https://auth.openai.com:444/api/accounts/authorize",
            "https://auth.openai.com/other",
            "https://auth.openai.com/api/accounts/authorize#fragment",
        ] {
            let parsed = reqwest::Url::parse(bad).unwrap();
            assert!(verified_authorization_url(&parsed).is_err());
        }
        let trusted = reqwest::Url::parse(
            "https://auth.openai.com/api/accounts/authorize?client_id=dynamic_agent_client",
        )
        .unwrap();
        assert!(verified_authorization_url(&trusted).is_ok());
    }
    #[cfg(target_os = "windows")]
    #[test]
    fn chrome_choice_is_bound_to_installed_executable_without_reading_profile() {
        let url = reqwest::Url::parse("https://auth.openai.com/api/accounts/authorize").unwrap();
        let exe = choose_browser(&BrowserChoice::GoogleChrome, &url).unwrap();
        assert_eq!(exe.executable.file_name().unwrap(), "chrome.exe");
        assert_eq!(exe.address, url.as_str());
        // No process launch or profile/cookie reads in this test.
        let default = choose_browser(&BrowserChoice::SystemDefault, &url).unwrap();
        assert_eq!(default.executable.file_name().unwrap(), "explorer.exe");
    }
    #[test]
    fn synthetic_connected_result_does_not_contain_credentials() {
        let fixture = SignInResult::Connected {
            client_id: "oaiapp_synthetic".into(),
            subject: "acct_synthetic".into(),
            plan_enabled: false,
        };
        let debug = format!("{fixture:?}");
        assert!(!debug.contains("access_token"));
        assert!(!debug.contains("refresh_token"));
        assert_ne!(fixture, SignInResult::Cancelled);
    }
    #[test]
    fn public_oauth_errors_are_allowlisted_and_have_no_secret_echo() {
        assert_eq!(
            redact_siwc_phase("SIWC_TOKEN_REJECTED"),
            "SIWC_TOKEN_REJECTED"
        );
        assert_eq!(
            redact_siwc_phase("SIWC_JWKS_UNAVAILABLE"),
            "SIWC_JWKS_UNAVAILABLE"
        );
        assert_eq!(
            redact_siwc_phase("SIWC_OS_STORE_FAILED"),
            "SIWC_OS_STORE_FAILED"
        );
        assert_eq!(
            redact_siwc_phase("access_token=secret&code=secret"),
            "SIWC_SIGNIN_SETUP_FAILED"
        );
        assert!(!redact_siwc_phase("refresh_token=TOPSECRET").contains("TOPSECRET"));
    }
}
