//! Native bounded read of the exact enrolled DCH source checkout.
//! The model cannot choose paths, Git flags, shell commands or files.
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{
    fs::File,
    io::Read,
    path::Path,
    process::{Command,Stdio},
    time::{Duration,Instant},
};
const MAX_OUTPUT:usize=196_608;
const TIME_LIMIT:Duration=Duration::from_secs(6);
const PINNED_GIT_SHA256:&str=
    "11ce9bfcb40927767c474326ee87477079e1cc24a9782e69936b3351b6c3c205";

fn unavailable(reason:&'static str)->Value{
    json!({"operation":"dicebox.development.git-status-read",
        "status":"UNAVAILABLE","reason":reason,
        "scope":"compile-time-bound-DCH-source-checkout",
        "untrackedFilesIncluded":false,"noWrite":true,"noShell":true})
}

fn verified_git_binary()->Result<&'static Path,&'static str>{
    #[cfg(windows)]
    let git=Path::new(r"C:\Program Files\Git\mingw64\bin\git.exe");
    #[cfg(not(windows))]
    return Err("DCH_GIT_PLATFORM_NOT_ENROLLED");
    #[cfg(windows)]
    {
        let mut file=File::open(git).map_err(|_|"DCH_GIT_BINARY_UNAVAILABLE")?;
        let mut digest=Sha256::new();
        let mut chunk=[0u8;32768];
        loop{
            let n=file.read(&mut chunk).map_err(|_|"DCH_GIT_BINARY_READ_DENIED")?;
            if n==0{break;}
            digest.update(&chunk[..n]);
        }
        if format!("{:x}",digest.finalize())!=PINNED_GIT_SHA256{
            return Err("DCH_GIT_BINARY_PIN_MISMATCH");
        }
        Ok(git)
    }
}

fn captured_porcelain(root:&Path,git:&Path)->Result<Vec<u8>,&'static str>{
    // Fixed no-write Git invocation, never cmd.exe or user-provided arguments.
    let mut cmd=Command::new(git);
    cmd.args(["--no-optional-locks","-c","core.fsmonitor=false",
        "-c","core.untrackedCache=false","-c","core.hooksPath=NUL",
        "-c","status.relativePaths=false"])
        .arg("-C").arg(root)
        .args(["status","--porcelain=v1","-z","--untracked-files=no","--no-renames"])
        .stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped())
        .env_clear().env("GIT_OPTIONAL_LOCKS","0")
        .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","NUL");
    #[cfg(windows)]{
        cmd.env("PATH",r"C:\Program Files\Git\cmd;C:\Program Files\Git\mingw64\bin;C:\Windows\System32");
        for key in ["SystemRoot","WINDIR","TEMP","TMP"]{
            if let Some(value)=std::env::var_os(key){cmd.env(key,value);}
        }
    }
    let mut child=cmd.spawn().map_err(|_|"DCH_GIT_STATUS_SPAWN_DENIED")?;
    let mut stdout=child.stdout.take().ok_or("DCH_GIT_STATUS_PIPE_DENIED")?;
    let reader=std::thread::spawn(move ||{
        let mut captured=Vec::new();
        let mut exceeded=false;
        let mut chunk=[0u8;8192];
        loop{
            match stdout.read(&mut chunk){
                Ok(0)=>break,
                Ok(n)=>{
                    if captured.len().saturating_add(n)<=MAX_OUTPUT{
                        captured.extend_from_slice(&chunk[..n]);
                    }else{exceeded=true;}
                }
                Err(_)=>return Err("DCH_GIT_STATUS_READ_FAILED"),
            }
        }
        if exceeded{Err("DCH_GIT_STATUS_OUTPUT_LIMIT")}else{Ok(captured)}
    });
    let deadline=Instant::now()+TIME_LIMIT;
    let status=loop{
        match child.try_wait(){
            Ok(Some(code))=>break code,
            Ok(None) if Instant::now()<deadline=>
                std::thread::sleep(Duration::from_millis(25)),
            _=>{
                let _=child.kill();let _=child.wait();
                return Err("DCH_GIT_STATUS_TIME_LIMIT");
            }
        }
    };
    let output=reader.join().map_err(|_|"DCH_GIT_STATUS_READ_FAILED")??;
    if !status.success(){return Err("DCH_GIT_STATUS_EXIT_DENIED");}
    Ok(output)
}

pub(crate) fn read_status()->Result<Value,&'static str>{
    let root=match crate::siwc_workspace_edits::workspace_root(){
        Ok(path)=>path,
        Err(_)=>return Ok(unavailable("DCH_GIT_SOURCE_NOT_OWNER_ENROLLED")),
    };
    let git=match verified_git_binary(){
        Ok(path)=>path,
        Err(reason)=>return Ok(unavailable(reason)),
    };
    let output=match captured_porcelain(&root,git){
        Ok(bytes)=>bytes,
        Err(reason)=>return Ok(unavailable(reason)),
    };
    let(mut tracked,mut staged,mut unstaged,mut conflicts)=(0usize,0usize,0usize,0usize);
    // -z + --no-renames: one record per tracked path, even newline filenames.
    for entry in output.split(|b|*b==0).filter(|b|!b.is_empty()){
        if entry.len()<4 || entry[2]!=b' '{
            return Ok(unavailable("DCH_GIT_STATUS_PORCELAIN_INVALID"));
        }
        let(x,y)=(entry[0],entry[1]);
        if x==b'?' || y==b'?'{
            return Ok(unavailable("DCH_GIT_STATUS_UNTRACKED_UNEXPECTED"));
        }
        tracked+=1;
        if x!=b' '{staged+=1;}
        if y!=b' '{unstaged+=1;}
        if x==b'U'||y==b'U'||(x==b'A'&&y==b'A')||(x==b'D'&&y==b'D'){
            conflicts+=1;
        }
    }
    Ok(json!({"operation":"dicebox.development.git-status-read",
        "status":"PASS","source":"native-pinned-git-read-only",
        "scope":"compile-time-bound-DCH-source-checkout",
        "trackedChangeEntries":tracked,"stagedEntries":staged,
        "unstagedEntries":unstaged,"conflictedEntries":conflicts,
        "untrackedFilesIncluded":false,"noFileNamesOrContents":true,
        "noWrite":true,"noShell":true}))
}
