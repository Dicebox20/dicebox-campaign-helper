//! Debug-only DCH developer harness isolation. Never active in a release build.
//!
//! A clean WebView profile is not enough: both Tauri app directories and
//! Windows Credential Manager service names must be isolated.
#[cfg(debug_assertions)]
use std::path::{Path, PathBuf};
#[cfg(all(debug_assertions, windows))]
#[path = "dev_sandbox_windows.rs"]
mod windows_path;

#[cfg(debug_assertions)]
pub(crate) const DEBUG_IDENTIFIER: &str = "com.dicebox.campaign-helper.debug-harness";
#[cfg(debug_assertions)]
pub(crate) const DEBUG_CREDENTIAL_SERVICE: &str = "com.dicebox.campaign-helper.siwc.debug-harness-v1";
/// A source-current relay candidate can run beside the signed-in debug app.
/// It gets a different native app identifier and credential service; neither
/// instance should load the other's saved OAuth account or Tauri app data.
#[cfg(debug_assertions)]
pub(crate) const RELAY_IDENTIFIER: &str = "com.dicebox.campaign-helper.debug-relay-v1";
#[cfg(debug_assertions)]
pub(crate) const RELAY_CREDENTIAL_SERVICE: &str = "com.dicebox.campaign-helper.siwc.debug-relay-v1";
#[cfg(debug_assertions)]
pub(crate) fn is_relay_candidate() -> bool {
    cfg!(feature = "relay-debug-candidate") &&
    std::env::var("DCH_DEV_RELAY_CANDIDATE").as_deref() == Ok("1")
}
#[cfg(debug_assertions)]
pub(crate) fn credential_service() -> &'static str {
    if is_relay_candidate() { RELAY_CREDENTIAL_SERVICE } else { DEBUG_CREDENTIAL_SERVICE }
}
#[cfg(debug_assertions)]
pub(crate) fn api_key_credential_service() -> &'static str {
    if is_relay_candidate() { "com.dicebox.campaign-helper.debug-relay-v1" }
    else { "com.dicebox.campaign-helper.debug-harness" }
}

#[cfg(debug_assertions)]
fn validated_root(raw: &str, owned_output: &Path) -> Result<PathBuf, &'static str> {
    let proposed = Path::new(raw);
    if !proposed.is_absolute() || proposed.file_name().is_none_or(|name| {
        !name.to_string_lossy().starts_with("dch-debug-appdata-")
    }) {
        return Err("DCH_DEBUG_SANDBOX_PATH_INVALID");
    }
    // Canonicalize BOTH paths: reject symlink/junction escape and traversal.
    let base_result = owned_output.canonicalize();
    let target_result = proposed.canonicalize();
    #[cfg(windows)]
    if base_result.is_err() || target_result.is_err() {
        return windows_path::recover(owned_output, proposed, &base_result, &target_result)
            .map_err(|_| "DCH_DEBUG_SANDBOX_ROOT_UNAVAILABLE");
    }
    let base = base_result.map_err(|_| "DCH_DEBUG_SANDBOX_ROOT_UNAVAILABLE")?;
    let target = target_result.map_err(|_| "DCH_DEBUG_SANDBOX_ROOT_UNAVAILABLE")?;
    if target.parent() != Some(base.as_path()) || !target.is_dir() {
        return Err("DCH_DEBUG_SANDBOX_PATH_INVALID");
    }
    Ok(target)
}

/// The opt-in relay development profile persists across restarts. Its exact
/// name is allowlisted and only the local developer-relay identity can use it.
#[cfg(debug_assertions)]
pub(crate) const PERSISTENT_RELAY_DATA_DIR: &str = "dch-debug-appdata-4f3bbca8-86dc-4f5a-b6f0-cee86c0cd122";
#[cfg(debug_assertions)]
fn choose_validated_root(
    raw: &str,
    owned_output: &Path,
    local_appdata: Option<&Path>,
    relay_candidate: bool,
) -> Result<PathBuf, &'static str> {
    let wants_persistent = Path::new(raw).file_name().is_some_and(|name|
        name == std::ffi::OsStr::new(PERSISTENT_RELAY_DATA_DIR)
    );
    if relay_candidate && wants_persistent {
        let user_base=local_appdata.ok_or("DCH_DEBUG_PERSISTENT_PROFILE_UNAVAILABLE")?;
        if !user_base.is_absolute() {
            return Err("DCH_DEBUG_PERSISTENT_PROFILE_INVALID");
        }
        let parent=user_base.join("DiceBox Campaign Helper").join("Relay Dev Profile v1");
        return validated_root(raw,&parent);
    }
    validated_root(raw,owned_output)
}

#[cfg(debug_assertions)]
pub(crate) fn root_from_environment() -> Result<PathBuf, &'static str> {
    let raw = match std::env::var("DCH_DEV_SANDBOX_ROOT") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => return Err("DCH_DEBUG_SANDBOX_REQUIRED"),
        Err(_) => return Err("DCH_DEBUG_SANDBOX_PATH_INVALID"),
    };
    let executable = std::env::current_exe().map_err(|_| "DCH_DEBUG_SANDBOX_EXE_UNAVAILABLE")?;
    let debug_dir = executable.parent().ok_or("DCH_DEBUG_SANDBOX_EXE_UNAVAILABLE")?;
    let mut root = debug_dir.to_path_buf();
    // target/debug/exe -> target -> src-tauri -> campaign-helper-desktop -> apps -> workspace root
    for _ in 0..5 {
        root = root.parent().ok_or("DCH_DEBUG_SANDBOX_EXE_UNAVAILABLE")?.to_path_buf();
    }
    let owned_output = root.join("outputs").join("desktop-utility-harness");
    let local=std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    choose_validated_root(&raw, &owned_output, local.as_deref(), is_relay_candidate())
}

/// DCH uses Tauri 2.11 which has no runtime appDirectoriesOverride config API.
/// Runtime identifier separation isolates default Tauri/WebView app folders;
/// the explicit sandbox root isolates project-store data as a second boundary.
#[cfg(debug_assertions)]
pub(crate) fn configure_debug_context(context: &mut tauri::Context) -> Result<(), &'static str> {
    let _ = root_from_environment()?;
    context.config_mut().identifier = (if is_relay_candidate() { RELAY_IDENTIFIER } else { DEBUG_IDENTIFIER }).to_string();
    Ok(())
}
#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    #[test]
    fn debug_root_is_not_any_relative_or_shared_path() {
        let dir = std::env::temp_dir().join(format!("dch-debug-scope-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let target = dir.join("dch-debug-appdata-test");
        std::fs::create_dir_all(&target).unwrap();
        assert_eq!(validated_root(target.to_str().unwrap(), &dir).unwrap(), target.canonicalize().unwrap());
        for bad in [".", "..", "C:\\\\Users", "C:/Windows", "dch-debug-appdata-evil", ""] {
            assert!(validated_root(bad, &dir).is_err(), "{bad}");
        }
        let alien = dir.join("other").join("dch-debug-appdata-evil");
        std::fs::create_dir_all(&alien).unwrap();
        assert!(validated_root(alien.to_str().unwrap(), &dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn persistent_relay_profile_is_allowed_only_for_exact_debug_relay_identity_and_local_appdata_parent() {
        let temp=std::env::temp_dir().join(format!("dch-persistent-relay-test-{}",std::process::id()));
        let output=temp.join("owned-scratch");
        let local=temp.join("LocalAppData");
        std::fs::create_dir_all(&output).unwrap();
        let owned=local.join("DiceBox Campaign Helper").join("Relay Dev Profile v1");
        std::fs::create_dir_all(&owned).unwrap();
        let persistent=owned.join(PERSISTENT_RELAY_DATA_DIR);
        std::fs::create_dir_all(&persistent).unwrap();
        let raw=persistent.to_str().unwrap();
        assert_eq!(choose_validated_root(raw,&output,Some(&local),true).unwrap(),persistent.canonicalize().unwrap());
        assert!(choose_validated_root(raw,&output,Some(&local),false).is_err());
        assert!(choose_validated_root(raw,&output,None,true).is_err());
        assert!(choose_validated_root(raw,&output,Some(Path::new("relative")),true).is_err());
        let misleading=owned.join("dch-debug-appdata-other");
        std::fs::create_dir_all(&misleading).unwrap();
        assert!(choose_validated_root(misleading.to_str().unwrap(),&output,Some(&local),true).is_err());
        std::fs::remove_dir_all(&temp).unwrap();
    }

    #[test]
    fn debug_identifier_differs_from_production_id_and_credential_service() {
        assert_ne!(RELAY_IDENTIFIER, DEBUG_IDENTIFIER);
        assert_ne!(RELAY_CREDENTIAL_SERVICE, DEBUG_CREDENTIAL_SERVICE);
        assert_ne!(DEBUG_IDENTIFIER, "com.dicebox.campaign-helper");
        assert_ne!(DEBUG_CREDENTIAL_SERVICE, "com.dicebox.campaign-helper.siwc");
    }
}