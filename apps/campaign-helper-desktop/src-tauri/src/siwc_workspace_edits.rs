//! DCH internal chat self-development bootstrap.
//! A model may read one bounded source file and propose an exact replacement.
//! Only a separate, explicit UI approval invokes the one-use native write.
//! The configured debug/isolated app is the ONLY eligible host.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::{Component, Path, PathBuf}, sync::{Mutex, OnceLock}};

const MAX_FILE: usize = 65_536;
const MAX_FIND: usize = 6_000;
const MAX_NEW: usize = 8_000;
const BLOCKED: &str = "DCH_SELFDEV_WORKSPACE_BLOCKED";

#[derive(Clone)]
struct Pending {
    id: String,
    range: bool,
    root: PathBuf,
    path: PathBuf,
    relative: String,
    before_hash: String,
    after_hash: String,
    old_text: String,
    new_text: String,
    // Windows scoped source previews retain an unspent, non-persistent
    // native identity record. Never expose it or treat it as journal proof.
    recovery_preview: Option<crate::siwc_workspace_recovery::TransactionRecord>,
}
/// Single-session reversible source edit, never an unbounded snapshot archive.
#[derive(Clone)]
struct Applied {
    rollback_id: String,
    range: bool,
    root: PathBuf,
    path: PathBuf,
    relative: String,
    before_hash: String,
    after_hash: String,
    original_text: String,
    // Observed installed identity bound to this exact one-use rollback.
    // In-memory only; not durable journal authority.
    recovery_rollback: Option<crate::siwc_workspace_recovery::TransactionRecord>,
}
static PENDING: OnceLock<Mutex<Option<Pending>>> = OnceLock::new();
static APPLIED: OnceLock<Mutex<Option<Applied>>> = OnceLock::new();
static MUTATION: OnceLock<Mutex<()>> = OnceLock::new();
fn pending() -> &'static Mutex<Option<Pending>> {
    PENDING.get_or_init(|| Mutex::new(None))
}
fn applied() -> &'static Mutex<Option<Applied>> {
    APPLIED.get_or_init(|| Mutex::new(None))
}
fn mutation() -> &'static Mutex<()> {
    MUTATION.get_or_init(|| Mutex::new(()))
}
fn sha(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
fn nonce() -> Result<String, &'static str> {
    let mut value=[0u8;16];
    getrandom::fill(&mut value).map_err(|_| BLOCKED)?;
    Ok(value.iter().map(|b|format!("{b:02x}")).collect())
}
fn valid_nonce(value:&str) -> bool {
    value.len()==32 && value.bytes().all(|b|b.is_ascii_hexdigit())
}

/// Owner-enrolled release mode never permits a model-supplied checkout.
/// It requires both an explicit local opt-in and an exact canonical match
/// against the checkout baked into this executable at compile time.
fn development_host_allowed(
    canonical_root: &Path,
    sandbox: Option<&std::ffi::OsStr>,
    owner_release: Option<&std::ffi::OsStr>,
    debug: bool,
) -> bool {
    if debug { return sandbox.is_some(); }
    owner_release == Some(std::ffi::OsStr::new("enabled"))
        && sandbox.and_then(|path| PathBuf::from(path).canonicalize().ok())
            .is_some_and(|selected| selected == canonical_root)
}

/// The private release build may bind only the explicitly verified owner
/// canonical source. A normal unbound release cannot enroll its build clone.
/// Debug harness behavior remains unchanged.
fn compiled_workspace_root(debug: bool, manifest_dir: &Path, owner_root: Option<&str>, owner_head: Option<&str>) -> Result<PathBuf, &'static str> {
    if debug {
        return manifest_dir.join("../../..").canonicalize().map_err(|_| BLOCKED);
    }
    let head = owner_head.ok_or(BLOCKED)?;
    if head.len() != 40 || !head.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(BLOCKED);
    }
    let root = PathBuf::from(owner_root.ok_or(BLOCKED)?);
    if !root.is_absolute() { return Err(BLOCKED); }
    // Reject changed symlink/junction ancestors before any source operation.
    for path in root.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        let meta = fs::symlink_metadata(path).map_err(|_| BLOCKED)?;
        if meta.file_type().is_symlink() { return Err(BLOCKED); }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 { return Err(BLOCKED); }
        }
    }
    root.canonicalize().map_err(|_| BLOCKED)
}

/// Private release tools accept only the build-operator-pinned simple branch
/// and its exact loose revision. No Git process, model-selected refs, packed
/// refs, detached HEAD, or linked worktree fallback. This checks identity,
/// not whole-tree cleanliness; approved same-HEAD edits remain possible.
fn verify_owner_revision(root: &Path, branch: &str, head: &str) -> Result<(), &'static str> {
    const STALE: &str = "DCH_SELFDEV_SOURCE_REVISION_CHANGED";
    if branch.is_empty() || branch.len() > 128
        || !branch.as_bytes()[0].is_ascii_alphanumeric()
        || !branch.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        || head.len() != 40
        || !head.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(STALE);
    }
    fn exact_line(bytes: &[u8], expected: &str) -> bool {
        let line = bytes.strip_suffix(b"\r\n").or_else(|| bytes.strip_suffix(b"\n")).unwrap_or(bytes);
        line == expected.as_bytes()
    }
    let reference = format!("refs/heads/{branch}");
    let expected = format!("ref: {reference}");
    let path = format!(".git/{reference}");
    // The existing guarded reader refuses linked directories, reparse
    // points, hardlinks, oversized files and non-regular paths.
    // Read only these two internal metadata files; never expose their
    // contents or allow the model to supply either path.
    let read = |name: &str, max: u64| {
        crate::siwc_build_inventory_read::read_fixed_file(root, name, max).map_err(|_| STALE)
    };
    let first = read(".git/HEAD", 256)?;
    let revision = read(&path, 64)?;
    if !exact_line(&first, &expected) || !exact_line(&revision, head)
        || first != read(".git/HEAD", 256)? || revision != read(&path, 64)? {
        return Err(STALE);
    }
    Ok(())
}

/// Compile-time bound source checkout. Never model-supplied or chosen from a URL.
pub(crate) fn workspace_root() -> Result<PathBuf, &'static str> {
    let root = compiled_workspace_root(
        cfg!(debug_assertions), Path::new(env!("CARGO_MANIFEST_DIR")),
        option_env!("DCH_BUILD_OWNER_CANONICAL_ROOT"),
        option_env!("DCH_BUILD_OWNER_CANONICAL_HEAD"))?;
    let sandbox = std::env::var_os("DCH_DEV_SANDBOX_ROOT");
    let enrolled = std::env::var_os("DCH_OWNER_SELFDEV_RELEASE");
    if !development_host_allowed(&root, sandbox.as_deref(), enrolled.as_deref(), cfg!(debug_assertions)) {
        return Err(BLOCKED);
    }
    if !root.join("package.json").is_file()
        || !root.join("apps/campaign-helper-desktop/src-tauri/Cargo.toml").is_file()
        || !root.join(".git").exists() { return Err(BLOCKED); }
    if !cfg!(debug_assertions) {
        verify_owner_revision(&root,
            option_env!("DCH_BUILD_OWNER_CANONICAL_BRANCH").ok_or(BLOCKED)?,
            option_env!("DCH_BUILD_OWNER_CANONICAL_HEAD").ok_or(BLOCKED)?)?;
    }
    Ok(root)
}
pub(crate) fn configured() -> bool { workspace_root().is_ok() }

fn relative_path(input: &str) -> Result<PathBuf, &'static str> {
    if input.is_empty() || input.len() > 180 || input.contains('\\') || input.contains('\0')
        || !input.is_ascii() || input.starts_with('/') { return Err("DCH_SELFDEV_PATH_INVALID"); }
    let p=Path::new(input);
    let mut count=0;
    for component in p.components() {
        let Component::Normal(name)=component else { return Err("DCH_SELFDEV_PATH_INVALID"); };
        let s=name.to_str().ok_or("DCH_SELFDEV_PATH_INVALID")?.to_ascii_lowercase();
        if s.is_empty() || s.starts_with('.') || s.ends_with(' ') || s.ends_with('.')
            || s.contains(':') || s=="node_modules" || s=="target" || s=="dist"
            || s=="build" || s=="coverage" || s=="vendor" || s=="backups"
            || s=="snapshots" || s=="database" || s=="assets" || s=="worlds"
            || s=="data" || s=="generated" || s=="secrets" || s=="gen"
            || s=="package-lock.json" || s=="cargo.lock" || s=="pnpm-lock.yaml"
            || s=="package.json" || s=="tauri.conf.json" || s=="bun.lockb" {
            return Err("DCH_SELFDEV_PATH_DENIED");
        }
        count += 1;
    }
    if count < 1 || count > 12 { return Err("DCH_SELFDEV_PATH_INVALID"); }
    let extension=p.extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase();
    if !["md","txt","ts","tsx","rs","css","mjs","json"].contains(&extension.as_str()) {
        return Err("DCH_SELFDEV_PATH_DENIED");
    }
    Ok(p.to_path_buf())
}

fn file_path(root: &Path, relative: &str) -> Result<PathBuf, &'static str> {
    let rel=relative_path(relative)?;
    let mut current=root.to_path_buf();
    for component in rel.components() {
        current.push(component.as_os_str());
        let meta=fs::symlink_metadata(&current).map_err(|_| "DCH_SELFDEV_FILE_MISSING")?;
        if meta.file_type().is_symlink() { return Err("DCH_SELFDEV_REPARSE_DENIED"); }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 { return Err("DCH_SELFDEV_REPARSE_DENIED"); }
        }
    }
    let canon=current.canonicalize().map_err(|_| BLOCKED)?;
    if !canon.starts_with(root) || !canon.is_file() { return Err(BLOCKED); }
    Ok(canon)
}
#[cfg(test)]
fn read_file(path: &Path) -> Result<String, &'static str> {
    let metadata=fs::metadata(path).map_err(|_| "DCH_SELFDEV_FILE_MISSING")?;
    if metadata.len() > MAX_FILE as u64 { return Err("DCH_SELFDEV_FILE_TOO_LARGE"); }
    let bytes=fs::read(path).map_err(|_| "DCH_SELFDEV_READ_FAILED")?;
    if bytes.len()>MAX_FILE { return Err("DCH_SELFDEV_FILE_TOO_LARGE"); }
    String::from_utf8(bytes).map_err(|_| "DCH_SELFDEV_UTF8_REQUIRED")
}
pub(crate) fn read(input: &Value) -> Result<Value, &'static str> {
    let obj=input.as_object().ok_or("DCH_SELFDEV_ARGUMENTS_INVALID")?;
    if obj.len()!=1 { return Err("DCH_SELFDEV_ARGUMENTS_INVALID"); }
    let relative=obj.get("relativePath").and_then(Value::as_str).ok_or("DCH_SELFDEV_ARGUMENTS_INVALID")?;
    let root=workspace_root()?;
    let content=read_edit_file(&root,relative,false)?;
    Ok(json!({
        "operation":"dicebox.development.workspace-file-read","status":"PASS",
        "source":"native-debug-workspace-file","relativePath":relative,
        "sha256":sha(content.as_bytes()),
        "excerpt":content.chars().take(8000).collect::<String>(),
        "truncated":content.chars().count()>8000,
        "noWrite":true,"liveFoundryVerified":false
    }))
}

// Bounded source paging. The legacy read/edit limit remains unchanged.
const MAX_RANGE_SOURCE: usize = 1_048_576;
const MAX_RANGE_PAGE: usize = 8_000;
const RANGE_INVALID: &str = "DCH_SELFDEV_RANGE_ARGUMENTS_INVALID";
const RANGE_CHANGED: &str = "DCH_SELFDEV_RANGE_SOURCE_CHANGED";
const RANGE_SOURCE: &str = "native-owner-enrolled-workspace-range";

fn range_hash_valid(s:&str)->bool {
    s.len()==64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn range_path_allowed(relative:&str)->bool {
    let scoped=relative.starts_with("apps/campaign-helper-desktop/src/")
        || relative.starts_with("apps/campaign-helper-desktop/src-tauri/src/");
    scoped && !relative.contains("..")
        && relative.bytes().all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b))
        && matches!(Path::new(relative).extension().and_then(|s|s.to_str()),Some("rs"|"ts"|"tsx"|"css"))
        && relative_path(relative).is_ok()
}
fn range_args(input:&Value)->Result<(&str,usize,usize,&str),&'static str> {
    let obj=input.as_object().ok_or(RANGE_INVALID)?;
    if obj.len()!=4 {return Err(RANGE_INVALID);}
    let relative=obj.get("relativePath").and_then(Value::as_str).ok_or(RANGE_INVALID)?;
    let start=obj.get("startByte").and_then(Value::as_u64).ok_or(RANGE_INVALID)?;
    let max=obj.get("maxBytes").and_then(Value::as_u64).ok_or(RANGE_INVALID)?;
    let expected=obj.get("expectedSha256").and_then(Value::as_str).ok_or(RANGE_INVALID)?;
    if !range_path_allowed(relative) || start>MAX_RANGE_SOURCE as u64
        || !(4..=MAX_RANGE_PAGE as u64).contains(&max)
        || !(range_hash_valid(expected) || (start==0 && expected.is_empty())) {
        return Err(RANGE_INVALID);
    }
    Ok((relative,start as usize,max as usize,expected))
}
pub(crate) fn validate_range_args(input:&Value)->Result<(),&'static str> {
    range_args(input).map(|_|())
}
fn make_range_receipt(input:&Value,bytes:&[u8])->Result<Value,&'static str>{
    let(relative,start,max,expected)=range_args(input)?;
    if bytes.len()>MAX_RANGE_SOURCE {return Err("DCH_SELFDEV_RANGE_FILE_TOO_LARGE");}
    let content=std::str::from_utf8(bytes).map_err(|_|"DCH_SELFDEV_UTF8_REQUIRED")?;
    if bytes.contains(&0) {return Err("DCH_SELFDEV_RANGE_NUL_DENIED");}
    let digest=sha(bytes);
    if !expected.is_empty() && expected!=digest {return Err(RANGE_CHANGED);}
    if start>content.len() || !content.is_char_boundary(start){return Err(RANGE_INVALID);}
    let mut end=(start+max).min(content.len());
    while !content.is_char_boundary(end){end-=1;}
    if end==start && start<content.len(){return Err(RANGE_INVALID);}
    let next=if end<content.len(){Some(end)}else{None};
    Ok(json!({
        "operation":"dicebox.development.workspace-file-read-range","status":"PASS",
        "source":RANGE_SOURCE,"relativePath":relative,"sha256":digest,
        "startByte":start,"endByte":end,"totalBytes":content.len(),"nextByte":next,
        "excerpt":&content[start..end],"truncated":next.is_some(),
        "noWrite":true,"liveFoundryVerified":false
    }))
}
/// Keep the existing path/size preflight for clear diagnostics. Authority
/// for bytes comes exclusively from the shared bounded handle reader opened
/// from the enrolled root and original relative path, not this preflight.
fn read_workspace_bytes(root:&Path,relative:&str,range:bool)->Result<Vec<u8>,&'static str>{
    if range && !range_path_allowed(relative){return Err(RANGE_INVALID);}
    let path=file_path(root,relative)?;
    let max=edit_limit(range) as u64;
    let meta=fs::metadata(&path).map_err(|_|"DCH_SELFDEV_FILE_MISSING")?;
    if meta.len()>max {
        return Err(if range{"DCH_SELFDEV_RANGE_FILE_TOO_LARGE"}else{"DCH_SELFDEV_FILE_TOO_LARGE"});
    }
    crate::siwc_build_inventory_read::read_fixed_file(root,relative,max)
        .map_err(|_|"DCH_SELFDEV_GUARDED_READ_FAILED")
}
pub(crate) fn read_range(input:&Value)->Result<Value,&'static str>{
    let(relative,_,_,_)=range_args(input)?;
    let root=workspace_root()?;
    let bytes=read_workspace_bytes(&root,relative,true)?;
    make_range_receipt(input,&bytes)
}
fn edit_source(range:bool)->&'static str {
    if range{RANGE_SOURCE}else{"native-debug-workspace-file"}
}
fn edit_limit(range:bool)->usize {
    if range{MAX_RANGE_SOURCE}else{MAX_FILE}
}
fn read_edit_file(root:&Path,relative:&str,range:bool)->Result<String,&'static str>{
    let bytes=read_workspace_bytes(root,relative,range)?;
    if range && bytes.contains(&0){return Err("DCH_SELFDEV_RANGE_NUL_DENIED");}
    String::from_utf8(bytes).map_err(|_|"DCH_SELFDEV_UTF8_REQUIRED")
}
fn range_edit_args(input:&Value)->Result<(&str,&str,&str,&str),&'static str>{
    let obj=input.as_object().ok_or(RANGE_INVALID)?;
    if obj.len()!=4{return Err(RANGE_INVALID);}
    let relative=obj.get("relativePath").and_then(Value::as_str).ok_or(RANGE_INVALID)?;
    let old=obj.get("oldText").and_then(Value::as_str).ok_or(RANGE_INVALID)?;
    let new=obj.get("newText").and_then(Value::as_str).ok_or(RANGE_INVALID)?;
    let expected=obj.get("expectedSha256").and_then(Value::as_str).ok_or(RANGE_INVALID)?;
    if !range_path_allowed(relative) || !range_hash_valid(expected)
        || old.is_empty() || old.len()>MAX_FIND || new.len()>MAX_NEW
        || old==new || old.contains('\0') || new.contains('\0'){return Err(RANGE_INVALID);}
    Ok((relative,old,new,expected))
}
pub(crate) fn validate_range_edit_args(input:&Value)->Result<(),&'static str>{
    range_edit_args(input).map(|_|())
}
pub(crate) fn validate_range_edit_receipt(receipt:&Value,input:&Value)->Result<(),&'static str>{
    const BAD:&str="SIWC_APP_TOOL_RECEIPT_INVALID";
    let(relative,old,new,expected)=range_edit_args(input)?;
    let obj=receipt.as_object().ok_or(BAD)?;
    let keys=["operation","status","source","relativePath","proposalId","beforeSha256",
        "afterSha256","oldText","newText","noWrite","requiresOwnerApproval","liveFoundryVerified"];
    if obj.len()!=keys.len() || !keys.iter().all(|key|obj.contains_key(*key)){return Err(BAD);}
    let after=receipt["afterSha256"].as_str().ok_or(BAD)?;
    let id=receipt["proposalId"].as_str().ok_or(BAD)?;
    if receipt["operation"]!="dicebox.development.workspace-edit-preview"
        || receipt["status"]!="PASS" || receipt["source"]!=RANGE_SOURCE
        || receipt["relativePath"]!=relative || receipt["beforeSha256"]!=expected
        || !range_hash_valid(after) || after==expected || !valid_nonce(id)
        || !id.bytes().all(|b|b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || receipt["oldText"]!=old || receipt["newText"]!=new
        || receipt["noWrite"].as_bool()!=Some(true)
        || receipt["requiresOwnerApproval"].as_bool()!=Some(true)
        || receipt["liveFoundryVerified"].as_bool()!=Some(false){return Err(BAD);}
    Ok(())
}
pub(crate) fn validate_range_receipt(receipt:&Value,input:&Value)->Result<(),&'static str>{
    const BAD:&str="SIWC_APP_TOOL_RECEIPT_INVALID";
    let(relative,start,max,expected)=range_args(input)?;
    let obj=receipt.as_object().ok_or(BAD)?;
    let keys=["operation","status","source","relativePath","sha256","startByte",
        "endByte","totalBytes","nextByte","excerpt","truncated","noWrite","liveFoundryVerified"];
    if obj.len()!=keys.len() || !keys.iter().all(|key|obj.contains_key(*key)){return Err(BAD);}
    let end=obj.get("endByte").and_then(Value::as_u64).ok_or(BAD)?;
    let total=obj.get("totalBytes").and_then(Value::as_u64).ok_or(BAD)?;
    let digest=obj.get("sha256").and_then(Value::as_str).ok_or(BAD)?;
    let excerpt=obj.get("excerpt").and_then(Value::as_str).ok_or(BAD)?;
    let more=end<total;
    let next=if more{json!(end)}else{Value::Null};
    if receipt["operation"]!="dicebox.development.workspace-file-read-range"
        || receipt["status"]!="PASS" || receipt["source"]!=RANGE_SOURCE
        || receipt["relativePath"]!=relative || !range_hash_valid(digest)
        || (!expected.is_empty() && expected!=digest)
        || receipt["startByte"].as_u64()!=Some(start as u64)
        || total>MAX_RANGE_SOURCE as u64 || end<start as u64 || end>total
        || end-(start as u64)>max as u64
        || (more && end==start as u64)
        || excerpt.len() as u64!=end-(start as u64) || excerpt.contains('\0')
        || receipt["nextByte"]!=next || receipt["truncated"].as_bool()!=Some(more)
        || receipt["noWrite"].as_bool()!=Some(true)
        || receipt["liveFoundryVerified"].as_bool()!=Some(false) {return Err(BAD);}
    Ok(())
}

#[cfg(test)]
mod range_candidate_tests {
    use super::*;
    const FILE:&str="apps/campaign-helper-desktop/src/App.tsx";
    fn request(start:usize,max:usize,expected:&str)->Value{
        json!({"relativePath":FILE,"startByte":start,"maxBytes":max,"expectedSha256":expected})
    }
    #[test]
    fn pages_reconstruct_utf8_without_split_or_gap() {
        let content="abc\u{1f680}e\u{301}\r\n".repeat(9000);
        let digest=sha(content.as_bytes());
        let(mut offset,mut got)=(0usize,String::new());
        loop {
            let args=request(offset,7999,if offset==0{""}else{&digest});
            let r=make_range_receipt(&args,content.as_bytes()).unwrap();
            validate_range_receipt(&r,&args).unwrap();
            assert_eq!(r["sha256"],digest);
            got.push_str(r["excerpt"].as_str().unwrap());
            match r["nextByte"].as_u64(){Some(next)=>{assert!(next as usize>offset);offset=next as usize;},None=>break}
        }
        assert_eq!(got,content);
    }
    #[test]
    fn rejects_changed_snapshot_and_nonboundary() {
        let bytes="a\u{1f680}z".as_bytes();
        let digest=sha(bytes);
        assert_eq!(make_range_receipt(&request(1,4,&digest),b"changed"),Err(RANGE_CHANGED));
        assert_eq!(make_range_receipt(&request(2,4,&digest),bytes),Err(RANGE_INVALID));
        assert!(make_range_receipt(&request(1,4,""),bytes).is_err());
    }
    #[test]
    fn rejects_bad_scope_extra_keys_and_bounds() {
        let mut a=request(0,8000,"");
        a["relativePath"]=json!("apps/campaign-helper-desktop/src/../package.json");
        assert!(validate_range_args(&a).is_err());
        a["relativePath"]=json!("database/private.json");
        assert!(validate_range_args(&a).is_err());
        assert!(validate_range_args(&request(0,8001,"")).is_err());
        let mut a=request(0,4,"");a["extra"]=json!(true);
        assert!(validate_range_args(&a).is_err());
    }
    #[test]
    fn empty_eof_binary_and_oversize() {
        let args=request(0,4,"");
        let r=make_range_receipt(&args,b"").unwrap();
        assert!(r["nextByte"].is_null());validate_range_receipt(&r,&args).unwrap();
        assert!(make_range_receipt(&args,&[0xff]).is_err());
        assert!(make_range_receipt(&args,b"a\0b").is_err());
        assert!(make_range_receipt(&args,&vec![b'a';MAX_RANGE_SOURCE+1]).is_err());
    }
    #[test]
    fn range_edit_requires_snapshot_and_keeps_old_cap() {
        let content=format!("{}unique-anchor", "x".repeat(MAX_FILE+32));
        assert!(replaced(&content,"unique-anchor","replacement").is_err());
        let next=replaced_with_limit(&content,"unique-anchor","replacement",MAX_RANGE_SOURCE).unwrap();
        assert!(next.ends_with("replacement"));
        let mut args=json!({"relativePath":FILE,"oldText":"unique-anchor","newText":"replacement",
            "expectedSha256":sha(content.as_bytes())});
        validate_range_edit_args(&args).unwrap();
        args["expectedSha256"]=json!("");
        assert!(validate_range_edit_args(&args).is_err());
        args["expectedSha256"]=json!(sha(content.as_bytes()));
        args["relativePath"]=json!("database/secret.json");
        assert!(validate_range_edit_args(&args).is_err());
        let oversized="x".repeat(MAX_RANGE_SOURCE);
        assert!(replaced_with_limit(&oversized,"x","xx",MAX_RANGE_SOURCE).is_err());
    }
    #[test]
    fn range_preview_receipt_binds_source_and_hash_to_exact_call(){
        let args=json!({"relativePath":FILE,"oldText":"before","newText":"after","expectedSha256":"a".repeat(64)});
        let receipt=json!({"operation":"dicebox.development.workspace-edit-preview","status":"PASS",
            "source":RANGE_SOURCE,"relativePath":FILE,"proposalId":"b".repeat(32),
            "beforeSha256":"a".repeat(64),"afterSha256":"c".repeat(64),"oldText":"before",
            "newText":"after","noWrite":true,"requiresOwnerApproval":true,"liveFoundryVerified":false});
        validate_range_edit_receipt(&receipt,&args).unwrap();
        for (key,value) in [("beforeSha256",json!("d".repeat(64))),("oldText",json!("other")),
            ("requiresOwnerApproval",json!(false)),("source",json!("native-debug-workspace-file"))]{
            let mut forged=receipt.clone();forged[key]=value;
            assert!(validate_range_edit_receipt(&forged,&args).is_err());
        }
    }
    #[test]
    fn forged_receipt_fields_fail() {
        let args=request(0,4,"");
        let original=make_range_receipt(&args,b"abcdef").unwrap();
        for (key,value) in [("nextByte",json!(3)),("startByte",json!(1)),("excerpt",json!("abcde")),
            ("truncated",json!(false)),("noWrite",json!(false)),("relativePath",json!("other"))]{
            let mut r=original.clone();r[key]=value;
            assert!(validate_range_receipt(&r,&args).is_err());
        }
    }
}

fn replaced(source:&str, find:&str, replacement:&str)->Result<String,&'static str>{
    replaced_with_limit(source,find,replacement,MAX_FILE)
}
fn replaced_with_limit(source:&str,find:&str,replacement:&str,limit:usize)->Result<String,&'static str>{
    if source.len()>limit{return Err("DCH_SELFDEV_FILE_TOO_LARGE");}
    if find.is_empty() || find.len()>MAX_FIND || replacement.len()>MAX_NEW
        || find==replacement || find.contains('\0') || replacement.contains('\0') {
        return Err("DCH_SELFDEV_PATCH_INVALID");
    }
    if source.matches(find).count()!=1 { return Err("DCH_SELFDEV_MATCH_NOT_UNIQUE"); }
    let changed=source.replacen(find,replacement,1);
    if changed.len()>limit { return Err("DCH_SELFDEV_FILE_TOO_LARGE"); }
    Ok(changed)
}
pub(crate) fn preview(input: &Value) -> Result<Value, &'static str> {
    preview_impl(input,false)
}
pub(crate) fn preview_range(input:&Value)->Result<Value,&'static str>{
    validate_range_edit_args(input)?;
    preview_impl(input,true)
}
fn preview_impl(input:&Value,range:bool)->Result<Value,&'static str>{
    let obj=input.as_object().ok_or("DCH_SELFDEV_ARGUMENTS_INVALID")?;
    if obj.len()!=if range{4}else{3} {return Err("DCH_SELFDEV_ARGUMENTS_INVALID");}
    let relative=obj.get("relativePath").and_then(Value::as_str).ok_or("DCH_SELFDEV_ARGUMENTS_INVALID")?;
    let old=obj.get("oldText").and_then(Value::as_str).ok_or("DCH_SELFDEV_ARGUMENTS_INVALID")?;
    let new=obj.get("newText").and_then(Value::as_str).ok_or("DCH_SELFDEV_ARGUMENTS_INVALID")?;
    let root=workspace_root()?;
    let path=file_path(&root,relative)?;
    let contents=read_edit_file(&root,relative,range)?;
    let before=sha(contents.as_bytes());
    if range && obj.get("expectedSha256").and_then(Value::as_str)!=Some(before.as_str()){
        return Err(RANGE_CHANGED);
    }
    let next=replaced_with_limit(&contents,old,new,edit_limit(range))?;
    let id=nonce()?;
    let after=sha(next.as_bytes());
    #[cfg(windows)]
    let recovery_preview=if range_path_allowed(relative){
        Some(crate::siwc_build_inventory_read::recovery_observe::capture_preview_candidate(
            &root,relative,&id,&before,&after)?)
    }else{None};
    #[cfg(not(windows))]
    let recovery_preview=None;
    let proposal=Pending {
        id:id.clone(),range,root,path,relative:relative.to_owned(),
        before_hash:before,after_hash:after,
        old_text:old.to_owned(),new_text:new.to_owned(),recovery_preview
    };
    let mut slot=pending().lock().map_err(|_| BLOCKED)?;
    *slot=Some(proposal.clone());
    Ok(json!({
        "operation":"dicebox.development.workspace-edit-preview","status":"PASS",
        "source":edit_source(range),"relativePath":relative,
        "proposalId":id,"beforeSha256":proposal.before_hash,"afterSha256":proposal.after_hash,
        "oldText":old,"newText":new,"noWrite":true,"requiresOwnerApproval":true,
        "liveFoundryVerified":false
    }))
}

// T131 scratch candidate: Rust-owned, non-Clone, request-bound native evidence.
// Plain JSON field validation is not proof of native result provenance.
const NATIVE_RANGE_PROVENANCE_INVALID:&str="SIWC_NATIVE_RANGE_RECEIPT_UNPROVEN";
pub(crate) struct NativeRangeReceiptProof {
    tool: &'static str,
    call_id: String,
    input: Value,
    result_sha256: [u8;32],
}
fn bound_receipt_sha256(tool:&str,call_id:&str,input:&Value,receipt:&Value)
  ->Result<[u8;32],&'static str>{
    let payload=serde_json::to_vec(&(tool,call_id,input,receipt))
        .map_err(|_|NATIVE_RANGE_PROVENANCE_INVALID)?;
    let digest=Sha256::digest(&payload);
    let mut result=[0u8;32];
    result.copy_from_slice(&digest);
    Ok(result)
}
impl NativeRangeReceiptProof {
    // Only the two native source producers below can call this private constructor.
    fn new(tool:&'static str,call_id:&str,input:&Value,receipt:&Value)
      ->Result<Self,&'static str>{
        if !matches!(tool,"workspace_file_read_range"|"workspace_edit_range_preview")
            || call_id.is_empty() || call_id.len()>128
            || !call_id.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'){
            return Err(NATIVE_RANGE_PROVENANCE_INVALID);
        }
        Ok(Self{tool,call_id:call_id.to_owned(),input:input.clone(),
            result_sha256:bound_receipt_sha256(tool,call_id,input,receipt)?})
    }
    // By-value verification is single-use. Proof binds exact validated call,
    // parsed arguments and the entire trusted native result (including page bytes).
    pub(crate) fn verify_once(self,tool:&str,call_id:&str,input:&Value,receipt:&Value)
      ->Result<(),&'static str>{
        if self.tool!=tool || self.call_id!=call_id || self.input!=*input
          || self.result_sha256!=bound_receipt_sha256(tool,call_id,input,receipt)?{
            return Err(NATIVE_RANGE_PROVENANCE_INVALID);
        }
        Ok(())
    }
}
pub(crate) fn read_range_proven(input:&Value,call_id:&str)
    ->Result<(Value,NativeRangeReceiptProof),&'static str>{
    let receipt=read_range(input)?;
    let proof=NativeRangeReceiptProof::new("workspace_file_read_range",call_id,input,&receipt)?;
    Ok((receipt,proof))
}
pub(crate) fn preview_range_proven(input:&Value,call_id:&str)
    ->Result<(Value,NativeRangeReceiptProof),&'static str>{
    let receipt=preview_range(input)?;
    // If proof construction fails, the locally created preview is never publishable.
    let unpublished=UnpublishedEditPreview::from_native_receipt(&receipt)?;
    let proof=NativeRangeReceiptProof::new("workspace_edit_range_preview",call_id,input,&receipt)?;
    unpublished.publish()?;
    Ok((receipt,proof))
}

/// Only a separate human-controlled UI operation can ask native DCH to swap source bytes.
/// The old file is temporarily kept in a nearby .bak while the replacement is installed.
fn swap_file(path:&Path, next:&str, token:&str, action:&str)->Result<PathBuf,&'static str>{
    if !valid_nonce(token) || !matches!(action,"edit"|"undo") { return Err(BLOCKED); }
    let file_name=path.file_name().and_then(|s|s.to_str()).ok_or(BLOCKED)?;
    let tmp=path.with_file_name(format!(".{file_name}.dch-{action}-{token}.tmp"));
    let bak=path.with_file_name(format!(".{file_name}.dch-{action}-{token}.bak"));
    let mut newfile=fs::OpenOptions::new().write(true).create_new(true).open(&tmp)
        .map_err(|_|"DCH_SELFDEV_TEMP_CREATE_FAILED")?;
    let write_result=newfile.write_all(next.as_bytes()).and_then(|_|newfile.sync_all());
    drop(newfile);
    if write_result.is_err(){
        // Retain the partial stage for inspection. A failed filesystem call
        // does not establish the transaction's complete footprint.
        return Err("DCH_SELFDEV_WRITE_FAILED");
    }
    if fs::rename(path,&bak).is_err(){
        return Err("DCH_SELFDEV_ATOMIC_PREPARE_FAILED");
    }
    if fs::rename(&tmp,path).is_err(){
        // Do not automatically rename the backup over a possibly new main
        // file. Preserve the footprint and let the process-local HOLD stand.
        return Err("DCH_SELFDEV_ATOMIC_APPLY_FAILED");
    }
    // Leave the backup available until the caller verifies installed bytes.
    Ok(bak)
}
/// Consume only an exact matching pending proposal. Approval and cancellation
/// share the same one-use slot; stale requests never clear a newer preview.
fn take_matching_pending(slot:&Mutex<Option<Pending>>,proposal_id:&str)->Result<Pending,&'static str>{
    if !valid_nonce(proposal_id) { return Err("DCH_SELFDEV_APPROVAL_INVALID"); }
    let mut slot=slot.lock().map_err(|_|BLOCKED)?;
    let Some(current)=slot.as_ref() else { return Err("DCH_SELFDEV_NO_PENDING_PROPOSAL"); };
    if current.id != proposal_id { return Err("DCH_SELFDEV_APPROVAL_INVALID"); }
    slot.take().ok_or(BLOCKED)
}
/// Native-only lifetime guard for a locally produced edit preview while its chat
/// continuation is pending. A failed or cancelled response consumes only that preview.
/// It does not read or write files and must never discard a newer proposal.
pub(crate) struct UnpublishedEditPreview<'a> {
    slot:&'a Mutex<Option<Pending>>,
    proposal_id:Option<String>,
}
impl UnpublishedEditPreview<'static>{
    pub(crate) fn from_native_receipt(receipt:&Value)->Result<Self,&'static str>{
        if receipt["operation"]!="dicebox.development.workspace-edit-preview"
            || receipt["status"]!="PASS" || receipt["noWrite"]!=true
            || receipt["requiresOwnerApproval"]!=true {
            return Err(BLOCKED);
        }
        let id=receipt["proposalId"].as_str().ok_or(BLOCKED)?;
        Self::from_slot(pending(),id)
    }
}
impl<'a> UnpublishedEditPreview<'a>{
    fn from_slot(slot:&'a Mutex<Option<Pending>>,id:&str)->Result<Self,&'static str>{
        if !valid_nonce(id){return Err("DCH_SELFDEV_APPROVAL_INVALID");}
        let current=slot.lock().map_err(|_|BLOCKED)?;
        if current.as_ref().map(|p|p.id.as_str())!=Some(id){
            return Err("DCH_SELFDEV_APPROVAL_INVALID");
        }
        Ok(Self{slot,proposal_id:Some(id.to_owned())})
    }
    /// Release the guard only when the exact preview is still pending.
    pub(crate) fn publish(mut self)->Result<(),&'static str>{
        let current=self.slot.lock().map_err(|_|BLOCKED)?;
        if current.as_ref().map(|p|p.id.as_str())!=self.proposal_id.as_deref(){
            return Err("DCH_SELFDEV_APPROVAL_INVALID");
        }
        self.proposal_id=None;
        Ok(())
    }
}
impl Drop for UnpublishedEditPreview<'_>{
    fn drop(&mut self){
        if let Some(id)=self.proposal_id.take(){
            let _=take_matching_pending(self.slot,&id);
        }
    }
}
/// UI-only cancellation. Consumes a proposal without reading or changing source files.
pub(crate) fn dismiss(proposal_id:&str)->Result<Value,&'static str>{
    let proposal=take_matching_pending(pending(),proposal_id)?;
    Ok(json!({"operation":"dicebox.development.workspace-edit-dismiss","status":"DISMISSED",
        "proposalId":proposal.id,"approvalConsumed":true,"editExecutionAuthorized":false}))
}
/// Called ONLY from an explicit Approve button in the native React UI, never a model function.
pub(crate) fn apply(proposal_id:&str)->Result<Value,&'static str>{
    if !valid_nonce(proposal_id) { return Err("DCH_SELFDEV_APPROVAL_INVALID"); }
    let _mutating=mutation().lock().map_err(|_|BLOCKED)?;
    let proposal=take_matching_pending(pending(),proposal_id)?;
    if workspace_root()? != proposal.root
        || file_path(&proposal.root,&proposal.relative)? != proposal.path {
        return Err("DCH_SELFDEV_ROOT_CHANGED");
    }
    let original=read_edit_file(&proposal.root,&proposal.relative,proposal.range)?;
    if sha(original.as_bytes())!=proposal.before_hash { return Err("DCH_SELFDEV_CONCURRENT_EDIT_DENIED"); }
    let after=replaced_with_limit(&original,&proposal.old_text,&proposal.new_text,edit_limit(proposal.range))?;
    if sha(after.as_bytes())!=proposal.after_hash { return Err(BLOCKED); }
    // Existing one-use approval has already been consumed. For scoped
    // Windows previews, reject a different file identity even if its bytes
    // match. This observation is not a durable token spend or rename guard.
    #[cfg(windows)]
    if range_path_allowed(&proposal.relative){
        let record=proposal.recovery_preview.as_ref().ok_or(BLOCKED)?;
        if record.transaction_id!=proposal.id||record.relative_path!=proposal.relative
            ||record.source_sha256!=proposal.before_hash||record.destination_sha256!=proposal.after_hash{
            return Err(BLOCKED);
        }
        crate::siwc_build_inventory_read::recovery_observe::recheck_preview_candidate(record)?;
    }
    let rollback_id=nonce()?;
    let mut last=applied().lock().map_err(|_|BLOCKED)?;
    let observation=crate::siwc_workspace_recovery::advisory::WriteObservation::begin()?;
    let backup=swap_file(&proposal.path,&after,&proposal.id,"edit")?;
    let installed=read_edit_file(&proposal.root,&proposal.relative,proposal.range)
        .map_err(|_|"DCH_SELFDEV_APPLY_VERIFICATION_FAILED")?;
    if sha(installed.as_bytes())!=proposal.after_hash{
        return Err("DCH_SELFDEV_APPLY_VERIFICATION_FAILED");
    }
    // Bind rollback to the file identity observed after verified apply, before
    // deleting the backup. Failure retains the backup and enters HOLD.
    #[cfg(windows)]
    let recovery_rollback=if range_path_allowed(&proposal.relative){
        Some(crate::siwc_build_inventory_read::recovery_observe::capture_rollback_candidate(
            &proposal.root,&proposal.relative,&rollback_id,&proposal.after_hash,&proposal.before_hash)?)
    }else{None};
    #[cfg(not(windows))]
    let recovery_rollback=None;
    // Existing best-effort backup removal only AFTER guarded readback.
    // Pathname-based legacy rename/cleanup races are not solved here.
    let backup_removed=fs::remove_file(&backup).is_ok();
    *last=Some(Applied {
        rollback_id:rollback_id.clone(),range:proposal.range,root:proposal.root,path:proposal.path,
        relative:proposal.relative.clone(),
        before_hash:proposal.before_hash.clone(),after_hash:proposal.after_hash.clone(),
        original_text:original,recovery_rollback,
    });
    observation.verified(backup_removed);
    Ok(json!({
        "operation":"dicebox.development.workspace-edit-apply","status":"APPLIED",
        "source":edit_source(proposal.range),"relativePath":proposal.relative,
        "beforeSha256":proposal.before_hash,"afterSha256":proposal.after_hash,
        "rollbackId":rollback_id,"rollbackAvailable":true,
        "ownerApproved":true,"noFoundryWrite":true,"backupRemoved":backup_removed
    }))
}
fn verified_restore_text<'a>(last:&'a Applied, current_text:&str)->Result<&'a str,&'static str>{
    if sha(current_text.as_bytes())!=last.after_hash {
        return Err("DCH_SELFDEV_ROLLBACK_CONCURRENT_EDIT_DENIED");
    }
    if sha(last.original_text.as_bytes())!=last.before_hash {
        return Err("DCH_SELFDEV_ROLLBACK_SOURCE_INTEGRITY_FAILED");
    }
    Ok(&last.original_text)
}/// Consume a one-use rollback token created by the last approved source edit in this process.
/// Never invoked by the model: the interface requires a second explicit human confirmation.
pub(crate) fn rollback(rollback_id:&str)->Result<Value,&'static str>{
    if !valid_nonce(rollback_id) { return Err("DCH_SELFDEV_ROLLBACK_INVALID"); }
    let _mutating=mutation().lock().map_err(|_|BLOCKED)?;
    let mut slot=applied().lock().map_err(|_|BLOCKED)?;
    let Some(current)=slot.as_ref() else { return Err("DCH_SELFDEV_NO_ROLLBACK_AVAILABLE"); };
    if current.rollback_id != rollback_id { return Err("DCH_SELFDEV_ROLLBACK_INVALID"); }
    let last=slot.take().ok_or(BLOCKED)?;
    drop(slot);
    if workspace_root()? != last.root
        || file_path(&last.root,&last.relative)? != last.path {
        return Err("DCH_SELFDEV_ROOT_CHANGED");
    }
    let current_text=read_edit_file(&last.root,&last.relative,last.range)?;
    let restored_text=verified_restore_text(&last,&current_text)?;
    #[cfg(windows)]
    if range_path_allowed(&last.relative){
        let record=last.recovery_rollback.as_ref().ok_or(BLOCKED)?;
        if record.transaction_id!=last.rollback_id||record.relative_path!=last.relative
            ||record.source_sha256!=last.after_hash||record.destination_sha256!=last.before_hash{
            return Err(BLOCKED);
        }
        crate::siwc_build_inventory_read::recovery_observe::recheck_rollback_candidate(record)?;
    }
    let observation=crate::siwc_workspace_recovery::advisory::WriteObservation::begin()?;
    let backup=swap_file(&last.path,restored_text,&last.rollback_id,"undo")?;
    let restored=read_edit_file(&last.root,&last.relative,last.range)
        .map_err(|_|"DCH_SELFDEV_ROLLBACK_VERIFICATION_FAILED")?;
    if sha(restored.as_bytes())!=last.before_hash {
        return Err("DCH_SELFDEV_ROLLBACK_VERIFICATION_FAILED");
    }
    let backup_removed=fs::remove_file(&backup).is_ok();
    observation.verified(backup_removed);
    Ok(json!({
        "operation":"dicebox.development.workspace-edit-rollback","status":"REVERTED",
        "source":edit_source(last.range),"relativePath":last.relative,
        "beforeSha256":last.after_hash,"afterSha256":last.before_hash,
        "ownerApproved":true,"noFoundryWrite":true,"backupRemoved":backup_removed,
        "rollbackConsumed":true
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn private_release_source_binding_is_explicit_and_debug_unchanged() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let debug_root = manifest.join("../../..").canonicalize().unwrap();
        assert_eq!(compiled_workspace_root(true, manifest, Some("unrelated"), None).unwrap(), debug_root);
        assert!(compiled_workspace_root(false, manifest, None, None).is_err());
        assert!(compiled_workspace_root(false, manifest, Some("relative"), Some(&"a".repeat(40))).is_err());
        let absolute = std::env::current_dir().unwrap();
        let raw = absolute.to_str().unwrap();
        assert!(compiled_workspace_root(false, manifest, Some(raw), Some("invalid")).is_err());
        assert_eq!(compiled_workspace_root(false, manifest, Some(raw), Some(&"a".repeat(40))).unwrap(), absolute.canonicalize().unwrap());
        // Runtime selection still needs both exact local owner opt-in values.
        let root = compiled_workspace_root(false, manifest, Some(raw), Some(&"a".repeat(40))).unwrap();
        assert!(!development_host_allowed(&root, None, Some(std::ffi::OsStr::new("enabled")), false));
        assert!(!development_host_allowed(&root, Some(root.as_os_str()), None, false));
    }
    #[test] fn release_revision_guard_denies_drift_and_allows_same_head_worktree_edits() {
        let dir = std::env::temp_dir().canonicalize().unwrap().join(format!("dch-revision-guard-{}", nonce().unwrap()));
        fs::create_dir(&dir).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
        let _cleanup = Cleanup(dir.clone());
        let dir = dir.canonicalize().unwrap();
        fs::create_dir_all(dir.join(".git/refs/heads")).unwrap();
        let head = "a".repeat(40);
        let reference = dir.join(".git/refs/heads/canonical");
        let git_head = dir.join(".git/HEAD");
        fs::write(&git_head, b"ref: refs/heads/canonical\n").unwrap();
        fs::write(&reference, format!("{head}\n")).unwrap();
        assert!(verify_owner_revision(&dir, "canonical", &head).is_ok());
        fs::write(dir.join("synthetic.txt"), b"approved same-HEAD edit").unwrap();
        assert!(verify_owner_revision(&dir, "canonical", &head).is_ok());
        fs::write(&reference, format!("{}\n", "b".repeat(40))).unwrap();
        assert!(verify_owner_revision(&dir, "canonical", &head).is_err());
        fs::write(&reference, format!("{head}\n")).unwrap();
        fs::write(&git_head, format!("{head}\n")).unwrap();
        assert!(verify_owner_revision(&dir, "canonical", &head).is_err());
        fs::write(&git_head, b"ref: refs/heads/foreign\n").unwrap();
        assert!(verify_owner_revision(&dir, "canonical", &head).is_err());
        fs::write(&git_head, b"ref: refs/heads/canonical\n").unwrap();
        for branch in ["", "../canonical", "feature/branch", ".git", "bad branch"] {
            assert!(verify_owner_revision(&dir, branch, &head).is_err());
        }
        assert!(verify_owner_revision(&dir, "canonical", "invalid").is_err());
        fs::remove_file(&reference).unwrap();
        fs::write(dir.join(".git/packed-refs"), format!("{head} refs/heads/canonical\n")).unwrap();
        assert!(verify_owner_revision(&dir, "canonical", &head).is_err());
        fs::write(&reference, vec![b'a'; 65]).unwrap();
        assert!(verify_owner_revision(&dir, "canonical", &head).is_err());
        fs::write(&reference, format!("{head}\n")).unwrap();
        assert!(verify_owner_revision(&dir, "canonical", &head).is_ok());
    }
    #[test] fn release_enrollment_requires_two_exact_owner_flags() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
            .canonicalize().unwrap();
        let exact = root.as_os_str();
        let enabled = std::ffi::OsStr::new("enabled");
        let unrelated = std::env::temp_dir();
        assert!(!development_host_allowed(&root, None, Some(enabled), false));
        assert!(!development_host_allowed(&root, Some(exact), None, false));
        assert!(!development_host_allowed(&root, Some(exact), Some(std::ffi::OsStr::new("yes")), false));
        assert!(!development_host_allowed(&root, Some(unrelated.as_os_str()), Some(enabled), false));
        assert!(development_host_allowed(&root, Some(exact), Some(enabled), false));
        // Existing isolated debug builds keep their explicit sandbox signal.
        assert!(development_host_allowed(&root, Some(std::ffi::OsStr::new("debug")), None, true));
        assert!(!development_host_allowed(&root, None, Some(enabled), true));
    }
    #[test] fn rejects_traversal_and_sensitive_files(){
        for p in ["../secret.md","/etc/passwd","src\\lib.rs",".git/config","target/x.rs",
                  "node_modules/x.ts","docs/.env","Cargo.lock","package.json",
                  "database/state.json","src/index.exe","a/../../b.md"]{
            assert!(relative_path(p).is_err(),"{p}");
        }
        assert!(relative_path("apps/campaign-helper-desktop/src/ChatPanel.tsx").is_ok());
    }
    #[test] fn exact_unique_patch_only(){
        assert_eq!(replaced("alpha beta","beta","gamma"),Ok("alpha gamma".to_owned()));
        assert!(replaced("alpha alpha","alpha","beta").is_err());
        assert!(replaced("alpha","none","beta").is_err());
        assert!(replaced("alpha","alpha","alpha").is_err());
        assert!(replaced("alpha","","beta").is_err());
    }
    #[test] fn exact_text_roundtrip_and_rejects_invalid_swap_action(){
        let dir=std::env::temp_dir().join(format!("dch-selfdev-rollback-rusttest-{}",nonce().unwrap()));
        fs::create_dir(&dir).unwrap();
        let path=dir.join("one-disposable-test.md");
        let old="proof_state: BEFORE\nThis file is disposable.\n";
        let new="proof_state: AFTER\nThis file is disposable.\n";
        fs::write(&path,old).unwrap();
        assert!(swap_file(&path,new,"not-a-token","edit").is_err());
        assert!(swap_file(&path,new,&nonce().unwrap(),"delete").is_err());
        assert_eq!(read_file(&path).unwrap(),old);
        let next_token=nonce().unwrap();
        let backup=swap_file(&path,new,&next_token,"edit").unwrap();
        assert_eq!(sha(read_file(&path).unwrap().as_bytes()),sha(new.as_bytes()));
        assert_eq!(read_file(&backup).unwrap(),old);
        fs::remove_file(&backup).unwrap();
        let applied=Applied{
            rollback_id:nonce().unwrap(),range:false,root:dir.clone(),
            path:path.clone(),relative:"one-disposable-test.md".to_owned(),
            before_hash:sha(old.as_bytes()),after_hash:sha(new.as_bytes()),
            original_text:old.to_owned(),recovery_rollback:None,
        };
        assert_eq!(verified_restore_text(&applied,new),Ok(old));
        assert_eq!(verified_restore_text(&applied,"concurrent change"),
            Err("DCH_SELFDEV_ROLLBACK_CONCURRENT_EDIT_DENIED"));
        let mut corrupted=applied.clone();
        corrupted.original_text.push('!');
        assert_eq!(verified_restore_text(&corrupted,new),
            Err("DCH_SELFDEV_ROLLBACK_SOURCE_INTEGRITY_FAILED"));
        let backup=swap_file(&path,verified_restore_text(&applied,new).unwrap(),&applied.rollback_id,"undo").unwrap();
        assert_eq!(read_file(&path).unwrap(),old);
        assert_eq!(read_file(&backup).unwrap(),new);
        fs::remove_file(&backup).unwrap();
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
    #[test] fn rollback_requires_oneuse_receipt_and_denies_guessing(){
        assert!(!valid_nonce("not-a-token"));
        assert!(!valid_nonce("g0000000000000000000000000000000"));
        assert!(!valid_nonce(""));
        assert!(valid_nonce(&"a".repeat(32)));
        assert_eq!(rollback("not-a-token"),Err("DCH_SELFDEV_ROLLBACK_INVALID"));
        // This Rust unit test never installs a real last-applied receipt.
        assert_eq!(rollback(&"a".repeat(32)),Err("DCH_SELFDEV_NO_ROLLBACK_AVAILABLE"));
    }    #[test] fn cannot_preview_or_apply_without_isolated_debug_app(){
        // No environment mutation in tests: only assert no unapproved proposal.
        assert!(apply("not-a-token").is_err());
        assert!(read(&json!({"relativePath":"../../.env"})).is_err());
        assert!(preview(&json!({"relativePath":"target/a.rs","oldText":"x","newText":"y"})).is_err());
    }
}
#[cfg(test)]
mod workspace_preview_dismiss_tests {
    use super::*;
    const A:&str="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B:&str="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    fn proposal(id:&str)->Pending {
        Pending {id:id.into(),range:false,root:PathBuf::new(),path:PathBuf::new(),
            relative:String::new(),before_hash:String::new(),after_hash:String::new(),
            old_text:String::new(),new_text:String::new(),recovery_preview:None}
    }
    #[test] fn exact_consumption_and_stale_refusal(){
        let slot=Mutex::new(Some(proposal(B)));
        assert!(matches!(take_matching_pending(&slot,A),Err("DCH_SELFDEV_APPROVAL_INVALID")));
        assert!(matches!(take_matching_pending(&slot,"bad"),Err("DCH_SELFDEV_APPROVAL_INVALID")));
        assert_eq!(take_matching_pending(&slot,B).unwrap().id,B);
        assert!(matches!(take_matching_pending(&slot,B),Err("DCH_SELFDEV_NO_PENDING_PROPOSAL")));
    }
    #[test] fn unpublished_preview_drop_consumes_exact_slot(){
        let slot=Mutex::new(Some(proposal(A)));
        {let _guard=UnpublishedEditPreview::from_slot(&slot,A).unwrap();}
        assert!(slot.lock().unwrap().is_none());
    }
    #[test] fn dropped_or_stale_guard_preserves_newer_proposal(){
        let slot=Mutex::new(Some(proposal(A)));
        let guard=UnpublishedEditPreview::from_slot(&slot,A).unwrap();
        *slot.lock().unwrap()=Some(proposal(B));
        assert!(matches!(guard.publish(),Err("DCH_SELFDEV_APPROVAL_INVALID")));
        assert_eq!(take_matching_pending(&slot,B).unwrap().id,B);
    }
    #[test] fn published_preview_remains_available_for_exact_owner_action(){
        let slot=Mutex::new(Some(proposal(A)));
        UnpublishedEditPreview::from_slot(&slot,A).unwrap().publish().unwrap();
        assert_eq!(take_matching_pending(&slot,A).unwrap().id,A);
    }
    #[test] fn competing_consumers_cannot_both_win(){
        let slot=std::sync::Arc::new(Mutex::new(Some(proposal(A))));
        let barrier=std::sync::Arc::new(std::sync::Barrier::new(3));
        let handles:Vec<_>=(0..2).map(|_|{
            let slot=slot.clone();let barrier=barrier.clone();
            std::thread::spawn(move||{barrier.wait();take_matching_pending(&slot,A).is_ok()})
        }).collect();
        barrier.wait();
        assert_eq!(handles.into_iter().map(|h|h.join().unwrap()).filter(|v|*v).count(),1);
    }
}
