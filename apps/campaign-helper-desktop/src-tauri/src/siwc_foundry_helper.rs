//! DCH-owned hidden Foundry bridge helper; no external user-facing app.
//! Fail closed unless the owner has selected a world and enrolled the helper.
//! The temporary pairing secret is owner-readable in the local app cache only,
//! is never model-visible, and is deleted on normal DCH shutdown.
//! This is not elected-GM or installed-module byte attestation.
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, OnceLock},
};
use tauri::Manager;
use sha2::{Digest, Sha256};

// Only the OpenJS Foundation-signed Node v24.18.0 byte identity which was
// independently verified on this owner's workstation may serve as sidecar.
// Future signed sidecar upgrades need a reviewed hash rebaseline.
const PINNED_NODE_SHA256: &str =
    "9a4eb5f1c29c6a2e93852ead46b999e284a6a5ca8bab4d4e241d587d025a52de";

#[cfg(windows)]
mod windows_native {
    use std::{
        ffi::c_void,
        fs::File,
        mem::size_of,
        os::windows::{ffi::OsStrExt, io::{AsRawHandle, FromRawHandle}},
        path::Path,
        process::Child,
        ptr::{null, null_mut},
    };

    // SECURITY_ATTRIBUTES applies a protected ACL atomically at file
    // creation, before the pairing secret or executable JS is written.
    #[repr(C)]
    struct SecurityAttributes {
        len: u32,
        descriptor: *mut c_void,
        inherit: i32,
    }
    #[link(name="advapi32")]
    unsafe extern "system" {
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            source: *const u16, revision: u32,
            descriptor: *mut *mut c_void, size: *mut u32
        ) -> i32;
    }
    #[link(name="kernel32")]
    unsafe extern "system" {
        fn CreateFileW(
            name: *const u16, access: u32, share: u32,
            attributes: *const SecurityAttributes, creation: u32,
            flags: u32, template: *mut c_void
        ) -> *mut c_void;
        fn LocalFree(pointer: *mut c_void) -> *mut c_void;
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(
            job: *mut c_void, class: i32, info: *const c_void, length: u32
        ) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    #[repr(C)]
    #[derive(Default)]
    struct BasicLimitInformation {
        process_time_limit: i64,
        job_time_limit: i64,
        flags: u32,
        min_working_set: usize,
        max_working_set: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        read_operations: u64,
        write_operations: u64,
        other_operations: u64,
        read_bytes: u64,
        written_bytes: u64,
        other_bytes: u64,
    }
    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimitInformation {
        basic: BasicLimitInformation,
        io: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    pub(super) fn create_owner_file(path: &Path) -> Result<File, &'static str> {
        // D:P disables inherited broad Users/Everyone ACLs. OW = OWNER RIGHTS,
        // SY = LOCAL SYSTEM; no Authenticated Users or Builtin Users.
        let sddl: Vec<u16> = "D:P(A;;FA;;;OW)(A;;FA;;;SY)"
            .encode_utf16().chain(Some(0)).collect();
        let filename: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut descriptor: *mut c_void = null_mut();
        let converted=unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),1,&mut descriptor,null_mut())
        };
        if converted==0 || descriptor.is_null(){
            return Err("DCH_HELPER_OWNER_ONLY_ACL_UNAVAILABLE");
        }
        let attrs=SecurityAttributes{
            len:size_of::<SecurityAttributes>() as u32,
            descriptor,inherit:0
        };
        // GENERIC_WRITE, CREATE_NEW, FILE_ATTRIBUTE_NORMAL; no shared handles.
        let handle=unsafe {
            CreateFileW(filename.as_ptr(),0x40000000,0,&attrs,1,0x80,null_mut())
        };
        unsafe {LocalFree(descriptor);}
        if handle.is_null() || handle as isize == -1{
            return Err("DCH_HELPER_OWNER_ONLY_FILE_CREATE_DENIED");
        }
        Ok(unsafe {File::from_raw_handle(handle as _)})
    }

    // The kernel closes a job's only handle when DCH exits abnormally.
    // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE kills attached helper even after a
    // crash (normal ManagedHelper Drop already kills and waits).
    pub(super) struct KillOnCloseJob(usize);
    impl KillOnCloseJob {
        pub(super) fn attach(child: &Child) -> Result<Self, &'static str> {
            let raw=unsafe {CreateJobObjectW(null(),null())};
            if raw.is_null(){return Err("DCH_HELPER_JOB_CREATE_DENIED");}
            let job=Self(raw as usize);
            let mut limits=ExtendedLimitInformation::default();
            limits.basic.flags=0x0000_2000;
            let configured=unsafe {SetInformationJobObject(
                raw,9,&limits as *const _ as *const c_void,
                size_of::<ExtendedLimitInformation>() as u32
            )};
            if configured==0{return Err("DCH_HELPER_KILL_ON_CLOSE_DENIED");}
            let attached=unsafe {AssignProcessToJobObject(
                raw,child.as_raw_handle() as *mut c_void
            )};
            if attached==0{return Err("DCH_HELPER_JOB_ASSIGN_DENIED");}
            Ok(job)
        }
    }
    impl Drop for KillOnCloseJob{
        fn drop(&mut self) {
            unsafe {CloseHandle(self.0 as *mut c_void);}
        }
    }
}

#[cfg(windows)]
fn create_private_file(path: &Path) -> Result<File, &'static str> {
    windows_native::create_owner_file(path)
}
#[cfg(not(windows))]
fn create_private_file(path: &Path) -> Result<File, &'static str> {
    use std::fs::OpenOptions;
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        return OpenOptions::new().write(true).create_new(true).mode(0o600)
            .open(path).map_err(|_|"DCH_HELPER_PRIVATE_FILE_DENIED");
    }
    #[cfg(not(unix))]
    OpenOptions::new().write(true).create_new(true)
        .open(path).map_err(|_|"DCH_HELPER_PRIVATE_FILE_DENIED")
}


static READ_TOKEN: OnceLock<String> = OnceLock::new();
const HOST_SCRIPT: &str = include_str!("../../../../tools/dicebox-foundry-live-bridge.mjs");

pub(crate) fn read_token() -> Option<&'static str> {
    READ_TOKEN.get().map(String::as_str)
}

fn fresh_hex(bytes: usize) -> Result<String, &'static str> {
    if bytes != 16 && bytes != 32 {return Err("DCH_HELPER_RANDOM_LENGTH_DENIED");}
    let mut secret=vec![0_u8;bytes];
    getrandom::fill(&mut secret).map_err(|_| "DCH_HELPER_RANDOM_UNAVAILABLE")?;
    let result=secret.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    secret.fill(0);
    Ok(result)
}

fn selected_world() -> Result<Option<String>, &'static str> {
    if std::env::var("DCH_FOUNDRY_HELPER_ENABLE").as_deref()!=Ok("1") {
        return Ok(None);
    }
    let world=std::env::var("DCH_FOUNDRY_WORLD_ID")
        .map_err(|_| "DCH_HELPER_SELECTED_WORLD_REQUIRED")?;
    if world.is_empty() || world.len()>120 ||
       !world.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte==b'-' || byte==b'_') {
        return Err("DCH_HELPER_SELECTED_WORLD_INVALID");
    }
    Ok(Some(world))
}

fn node_executable() -> Result<PathBuf, &'static str> {
    let app_exe=std::env::current_exe()
        .map_err(|_| "DCH_HELPER_EXE_PATH_UNAVAILABLE")?;
    let bundled=app_exe.parent().ok_or("DCH_HELPER_EXE_PATH_UNAVAILABLE")?
        .join("node.exe");
    let candidate=std::env::var_os("DCH_FOUNDRY_NODE_EXE")
        .map(PathBuf::from).unwrap_or(bundled);
    if !candidate.is_absolute() || !candidate.is_file() ||
       !candidate.file_name().and_then(|s|s.to_str())
           .is_some_and(|s|s.eq_ignore_ascii_case("node.exe")) {
        return Err("DCH_HELPER_SIGNED_NODE_SIDECAR_NOT_ENROLLED");
    }
    let canonical=candidate.canonicalize()
        .map_err(|_|"DCH_HELPER_NODE_PATH_INVALID")?;
    let mut file=File::open(&canonical)
        .map_err(|_|"DCH_HELPER_NODE_READ_DENIED")?;
    let mut hasher=Sha256::new();
    let mut chunk=[0_u8;32768];
    loop {
        let len=file.read(&mut chunk)
            .map_err(|_|"DCH_HELPER_NODE_READ_DENIED")?;
        if len==0 {break;}
        hasher.update(&chunk[..len]);
    }
    let actual=format!("{:x}",hasher.finalize());
    if actual!=PINNED_NODE_SHA256 {
        return Err("DCH_HELPER_NODE_SIGNED_BYTE_IDENTITY_MISMATCH");
    }
    Ok(canonical)
}

fn save_pair_secret(path: &Path, secret: &str) -> Result<(), &'static str> {
    let mut file=create_private_file(path)
        .map_err(|_|"DCH_HELPER_PAIR_FILE_DENIED")?;
    if file.write_all(secret.as_bytes()).is_err() || file.sync_all().is_err() {
        let _=fs::remove_file(path);
        return Err("DCH_HELPER_PAIR_FILE_WRITE_FAILED");
    }
    Ok(())
}

pub(crate) struct ManagedHelper {
    child: Mutex<Child>,
    script_path: PathBuf,
    pairing_path: PathBuf,
    #[cfg(windows)]
    job: windows_native::KillOnCloseJob,
}

impl Drop for ManagedHelper {
    fn drop(&mut self) {
        if let Ok(child)=self.child.get_mut() {
            let _=child.kill();
            let _=child.wait();
        }
        let _=fs::remove_file(&self.pairing_path);
        let _=fs::remove_file(&self.script_path);
    }
}

pub(crate) fn launch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>
) -> Result<Option<ManagedHelper>, &'static str> {
    let Some(world)=selected_world()? else{return Ok(None);};
    if READ_TOKEN.get().is_some() {return Err("DCH_HELPER_ALREADY_STARTED");}
    let node=node_executable()?;
    // Per-user app-cache folder, never the campaign world, KB or source tree.
    let cache=app.path().app_cache_dir()
        .map_err(|_| "DCH_HELPER_PRIVATE_CACHE_UNAVAILABLE")?
        .join("foundry-owned-helper-v1");
    fs::create_dir_all(&cache).map_err(|_| "DCH_HELPER_CACHE_CREATE_DENIED")?;
    let nonce=fresh_hex(16)?;
    let script_path=cache.join(format!("bridge-{nonce}.mjs"));
    let pairing_path=cache.join(format!("pair-key-{nonce}.txt"));
    let pair=fresh_hex(32)?;
    let token=fresh_hex(32)?;

    if script_path.exists() || pairing_path.exists() {
        return Err("DCH_HELPER_RANDOM_PATH_COLLISION");
    }
    let mut script_file=create_private_file(&script_path)
        .map_err(|_|"DCH_HELPER_SCRIPT_OWNER_ONLY_DENIED")?;
    if script_file.write_all(HOST_SCRIPT.as_bytes()).is_err() ||
       script_file.sync_all().is_err() {
        let _=fs::remove_file(&script_path);
        return Err("DCH_HELPER_SCRIPT_WRITE_FAILED");
    }
    if let Err(code)=save_pair_secret(&pairing_path,&pair) {
        let _=fs::remove_file(&script_path);
        return Err(code);
    }

    let mut command=Command::new(node);
    command.arg(&script_path)
        .current_dir(&cache)
        .env_clear()
        .env("DCH_FOUNDRY_PAIR_KEY",&pair)
        .env("DCH_FOUNDRY_READ_TOKEN",&token)
        .env("DICEBOX_MCP_WORLD_ID",&world)
        .env("DICEBOX_MCP_BRIDGE_PORT","8797")
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Windows Node sidecar needs system directories but never inherits
    // the desktop's OAuth / API keys, credentials or proxy environment.
    for name in ["SystemRoot","WINDIR","TEMP","TMP","LOCALAPPDATA"] {
        if let Some(value)=std::env::var_os(name) {command.env(name,value);}
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child=match command.spawn(){
        Ok(child)=>child,
        Err(_)=>{
            let _=fs::remove_file(&pairing_path);
            let _=fs::remove_file(&script_path);
            return Err("DCH_HELPER_SPAWN_FAILED");
        }
    };
    #[cfg(windows)]
    let job=match windows_native::KillOnCloseJob::attach(&child) {
        Ok(job)=>job,
        Err(code)=>{
            let _=child.kill();
            let _=child.wait();
            let _=fs::remove_file(&pairing_path);
            let _=fs::remove_file(&script_path);
            return Err(code);
        }
    };
    if matches!(child.try_wait(),Ok(Some(_))) {
        let _=fs::remove_file(&pairing_path);
        let _=fs::remove_file(&script_path);
        return Err("DCH_HELPER_EARLY_EXIT");
    }
    if READ_TOKEN.set(token).is_err() {
        let _=child.kill();
        let _=child.wait();
        let _=fs::remove_file(&pairing_path);
        let _=fs::remove_file(&script_path);
        return Err("DCH_HELPER_TOKEN_ALREADY_CLAIMED");
    }
    // Only an owner may open the pairing file and paste the ephemeral key
    // into the existing Foundry page-main pairWithDialog. Never print key.
    eprintln!("DCH_FOUNDRY_PAIRING_FILE={}",pairing_path.display());
    Ok(Some(ManagedHelper{
        child:Mutex::new(child),script_path,pairing_path,
        #[cfg(windows)]
        job,
    }))
}
