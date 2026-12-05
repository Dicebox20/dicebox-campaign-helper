//! Explicit, owner-approved, allowlisted DCH development tests.
//! The model may only preview one suite; it cannot start a process.
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{
 fs::{self,File,OpenOptions},
 io::{Read,Seek,SeekFrom},
 path::{Path,PathBuf},
 process::{Command,Stdio},
 sync::{Mutex,OnceLock},
 time::{Duration,Instant},
};
#[path="siwc_test_pending.rs"]
mod pending_contract;
const DENIED:&str="DCH_TEST_RUNNER_NOT_AVAILABLE";
const MAX_MS:u128=75_000;
const MAX_LOG:u64=48*1024;
#[derive(Clone)]
struct Pending {id:String,suite:&'static str,relative:&'static str,hash:String,runner_hash:String,runner_path:PathBuf,node_hash:String,root:PathBuf}
static PENDING:OnceLock<Mutex<Option<Pending>>>=OnceLock::new();
fn slot()->&'static Mutex<Option<Pending>>{PENDING.get_or_init(||Mutex::new(None))}
fn hash(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
fn token()->Result<String,&'static str>{
    let mut data=[0u8;16];
    getrandom::fill(&mut data).map_err(|_|DENIED)?;
    Ok(data.iter().map(|b|format!("{b:02x}")).collect())
}
fn selected(id:&str)->Result<(&'static str,&'static str),&'static str>{
    match id{
        "selfdev-contracts"=>Ok(("selfdev-contracts","tests/siwc-selfdev-workspace-tools.test.ts")),
        "usability-shell"=>Ok(("usability-shell","tests/dch-usability-shell-20261117.test.ts")),
        _=>Err("DCH_TEST_SUITE_NOT_ALLOWLISTED")
    }
}
fn root()->Result<PathBuf,&'static str>{
    // Use the same owner-enrolled, exact-checkout gate as source reads/edits.
    let base=crate::siwc_workspace_edits::workspace_root().map_err(|_|DENIED)?;
    if !base.join(".git").exists() || !base.join("package.json").is_file() {return Err(DENIED);}
    Ok(base)
}
pub(crate) fn configured()->bool{root().is_ok()}
fn known_file(base:&Path,relative:&str,max:u64)->Result<PathBuf,&'static str>{
    let p=base.join(relative);
    let meta=fs::symlink_metadata(&p).map_err(|_|DENIED)?;
    if !meta.file_type().is_file() || meta.file_type().is_symlink() || meta.len()==0 || meta.len()>max {return Err(DENIED);}
    let canon=p.canonicalize().map_err(|_|DENIED)?;
    if !canon.starts_with(base) {return Err(DENIED);}
    Ok(canon)
}
/// The repository's node_modules may be a junction to the owner's existing shared dependency
/// installation. Only the fixed Vitest CLI entry is eligible for this exception; all
/// developer source/test paths remain inside the canonical DCH workspace.
fn trusted_vitest_entry(base:&Path)->Result<PathBuf,&'static str>{
    let modules=base.join("node_modules");
    let link=fs::symlink_metadata(&modules).map_err(|_|DENIED)?;
    if !link.file_type().is_dir() && !link.file_type().is_symlink(){return Err(DENIED);}
    let modules_canon=modules.canonicalize().map_err(|_|DENIED)?;
    if !modules_canon.is_dir() ||
        modules_canon.file_name().and_then(|s|s.to_str())!=Some("node_modules"){
        return Err(DENIED);
    }
    let candidate=modules.join("vitest/vitest.mjs");
    let meta=fs::symlink_metadata(&candidate).map_err(|_|DENIED)?;
    if !meta.file_type().is_file() || meta.file_type().is_symlink() ||
        meta.len()==0 || meta.len()>128*1024{return Err(DENIED);}
    let real=candidate.canonicalize().map_err(|_|DENIED)?;
    if !real.starts_with(&modules_canon){return Err(DENIED);}
    Ok(real)
}fn file_hash(p:&Path)->Result<String,&'static str>{
    let bytes=fs::read(p).map_err(|_|DENIED)?;
    Ok(hash(&bytes))
}
/// Rust Windows canonicalize returns extended-length DOS paths (\\?\C:\...).
/// Node.js v24 cannot accept those as CLI script arguments. Convert ONLY a
/// previously authenticated canonical drive path; never allow UNC or relative.
fn safe_node_cli_path(path:&Path)->Result<PathBuf,&'static str>{
    let s=path.to_str().ok_or(DENIED)?;
    let ordinary=if let Some(rest)=s.strip_prefix(r"\\?\"){rest}else{s};
    let bytes=ordinary.as_bytes();
    if bytes.len()<4 || !bytes[0].is_ascii_alphabetic() ||
        bytes[1]!=b':' || bytes[2]!=b'\\' ||
        ordinary.starts_with(r"\\") {return Err(DENIED);}
    Ok(PathBuf::from(ordinary))
}fn node_executable()->Result<PathBuf,&'static str>{
    let p=PathBuf::from(r"C:\Program Files\nodejs\node.exe");
    let meta=fs::symlink_metadata(&p).map_err(|_|DENIED)?;
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {return Err(DENIED);}
    let canon=p.canonicalize().map_err(|_|DENIED)?;
    if !canon.is_file(){return Err(DENIED);}
    Ok(canon)
}
pub(crate) fn preview(args:&Value)->Result<Value,&'static str>{
    let map=args.as_object().ok_or(DENIED)?;
    if map.len()!=1 || !map.contains_key("suiteId"){return Err("DCH_TEST_ARGUMENTS_INVALID");}
    let suite_id=map.get("suiteId").and_then(Value::as_str).ok_or("DCH_TEST_ARGUMENTS_INVALID")?;
    let (suite,relative)=selected(suite_id)?;
    let base=root()?;
    let test=known_file(&base,relative,128*1024)?;
    let runner=trusted_vitest_entry(&base)?;
    let node=node_executable()?;
    let proposal=Pending{id:token()?,suite,relative,hash:file_hash(&test)?,
        runner_hash:file_hash(&runner)?,runner_path:runner,node_hash:file_hash(&node)?,root:base};
    let receipt=json!({"operation":"dicebox.development.test-run-preview",
       "status":"PASS","source":"native-debug-test-allowlist","suiteId":suite,
       "testFile":relative,"testSha256":proposal.hash,
       "proposalId":proposal.id,"noWrite":true,"requiresOwnerApproval":true,
       "maxSeconds":75,"executionIsolation":"allowlisted-debug-test-not-os-sandboxed"});
    *slot().lock().map_err(|_|DENIED)?=Some(proposal);
    Ok(receipt)
}
fn bounded_read(path:&Path)->String{
    let Ok(mut f)=File::open(path) else{return String::new()};
    let len=f.metadata().map(|m|m.len()).unwrap_or(0);
    let start=len.saturating_sub(3000);
    if f.seek(SeekFrom::Start(start)).is_err(){return String::new();}
    let mut bytes=Vec::new();
    let _=f.take(3000).read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}
/// UI-only cancellation; shares the atomic single-use slot with approval.
pub(crate) fn dismiss(proposal_id:&str)->Result<Value,&'static str>{
    let p=pending_contract::take_matching(slot(),proposal_id,|p|p.id.as_str())?;
    Ok(json!({"operation":"dicebox.development.test-run-dismiss","status":"DISMISSED",
       "proposalId":p.id,"approvalConsumed":true,"testExecutionAuthorized":false}))
}
pub(crate) fn run(proposal_id:&str)->Result<Value,&'static str>{
    let pending=pending_contract::take_matching(slot(),proposal_id,|p|p.id.as_str())?;
    let base=root()?;
    if base!=pending.root{return Err("DCH_TEST_ROOT_CHANGED");}
    let (suite,relative)=selected(pending.suite)?;
    if suite!=pending.suite || relative!=pending.relative{return Err(DENIED);}
    let test=known_file(&base,relative,128*1024)?;
    let runner=trusted_vitest_entry(&base)?;
    let node=node_executable()?;
    if runner!=pending.runner_path || file_hash(&test)?!=pending.hash || file_hash(&runner)?!=pending.runner_hash
       || file_hash(&node)?!=pending.node_hash {return Err("DCH_TEST_CONCURRENT_CHANGE_DENIED");}
    let log=std::env::temp_dir().join(format!("dch-approved-test-{}.log",pending.id));
    let log_out=OpenOptions::new().write(true).create_new(true).open(&log)
        .map_err(|_|"DCH_TEST_LOG_UNAVAILABLE")?;
    let log_err=log_out.try_clone().map_err(|_|"DCH_TEST_LOG_UNAVAILABLE")?;
    // No cmd.exe, PowerShell, shells, arbitrary scripts, user-supplied args or inherited secrets.
    let mut command=Command::new(node);
    command.current_dir(&base)
        .arg(safe_node_cli_path(&runner)?).arg("run").arg(relative)
        .arg("--reporter=dot").arg("--no-color")
        .arg("--no-file-parallelism").arg("--pool=threads")
        .arg("--maxWorkers=1").arg("--minWorkers=1")
        .env_clear().env("SYSTEMROOT",r"C:\Windows")
        .env("PATH",r"C:\Program Files\nodejs;C:\Windows\System32")
        .env("TEMP",std::env::temp_dir()).env("TMP",std::env::temp_dir())
        .env("CI","true")
        .stdin(Stdio::null()).stdout(Stdio::from(log_out)).stderr(Stdio::from(log_err));
    let start=Instant::now();
    let mut child=match command.spawn(){
        Ok(child)=>child,
        Err(_)=>{let _=fs::remove_file(&log);return Err("DCH_TEST_PROCESS_START_FAILED");}
    };
    let (code,timed_out,limit_exceeded)=loop {
        if let Ok(m)=fs::metadata(&log) {if m.len()>MAX_LOG{
            let _=child.kill();let _=child.wait();break (None,false,true);
        }}
        match child.try_wait(){
            Ok(Some(status))=>break (status.code(),false,false),
            Ok(None) if start.elapsed().as_millis()>MAX_MS=>{
                let _=child.kill();let _=child.wait();break (None,true,false);
            },
            Ok(None)=>std::thread::sleep(Duration::from_millis(60)),
            Err(_)=>{let _=child.kill();let _=child.wait();break (None,false,true);}
        }
    };
    let excerpt=bounded_read(&log);
    let _=fs::remove_file(&log);
    let status=if timed_out{"TIMED_OUT"}else if !limit_exceeded&&code==Some(0){"PASS"}else{"FAIL"};
    Ok(json!({"operation":"dicebox.development.test-run",
        "status":status,"source":"native-debug-test-allowlist",
        "suiteId":suite,"testFile":relative,"testSha256":pending.hash,
        "ownerApproved":true,"approvalConsumed":true,
        "timedOut":timed_out,"outputLimitExceeded":limit_exceeded,
        "exitCode":code,"durationMs":start.elapsed().as_millis() as u64,
        "outputExcerpt":excerpt,
        "executionIsolation":"allowlisted-debug-test-not-os-sandboxed",
        "foundryWritesVerified":false}))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn node_v24_accepts_only_normalized_dos_script_arguments(){
        let ext=PathBuf::from(r"\\?\C:\Program Files\shared\node_modules\vitest\vitest.mjs");
        let normal=PathBuf::from(r"C:\Program Files\shared\node_modules\vitest\vitest.mjs");
        assert_eq!(safe_node_cli_path(&ext),Ok(normal.clone()));
        assert_eq!(safe_node_cli_path(&normal),Ok(normal));
        assert!(safe_node_cli_path(Path::new(r"\\?\UNC\server\share\vitest.mjs")).is_err());
        assert!(safe_node_cli_path(Path::new(r"..\node_modules\vitest\vitest.mjs")).is_err());
        assert!(safe_node_cli_path(Path::new(r"\\server\share\vitest.mjs")).is_err());
    }    #[test]fn only_two_named_suites(){
        assert!(selected("selfdev-contracts").is_ok());
        assert!(selected("usability-shell").is_ok());
        for name in ["","all","../../secret","npm test","selfdev-contracts --watch","foundry-worlds"] {
            assert!(selected(name).is_err());
        }
    }
    #[test]fn approval_format_rejects_invalid_and_unissued(){
        assert_eq!(run("bad"),Err("DCH_TEST_APPROVAL_INVALID"));
        assert_eq!(run(&"0".repeat(32)),Err("DCH_TEST_NO_PENDING_APPROVAL"));
    }
    #[test]fn preview_requires_debug_context_and_strict_suite(){
        assert!(preview(&json!({"suiteId":"anything"})).is_err());
        assert!(preview(&json!({"suiteId":"selfdev-contracts","command":"rm"})).is_err());
    }
}