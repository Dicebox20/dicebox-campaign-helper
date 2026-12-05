//! Fixed Windows process fence. No shell, no inherited handles or environment.
//! Job membership is established while the child is suspended, before any code executes.
#[cfg(windows)]
mod imp{
 use std::{ffi::c_void,mem::size_of,os::windows::ffi::OsStrExt,path::Path,ptr::null,time::{Duration,Instant}};
 const DENIED:&str="DCH_FIXED_BUILD_PROCESS_DENIED";
 #[repr(C)]struct StartupInfo{cb:u32,reserved:*mut u16,desktop:*mut u16,title:*mut u16,x:u32,y:u32,x_size:u32,y_size:u32,x_chars:u32,y_chars:u32,fill:u32,flags:u32,show:u16,reserved2:u16,reserved2_ptr:*mut u8,stdin:*mut c_void,stdout:*mut c_void,stderr:*mut c_void}
 #[repr(C)]struct ProcessInfo{process:*mut c_void,thread:*mut c_void,pid:u32,tid:u32}
 #[repr(C)]#[derive(Default)]struct BasicLimit{process_time:i64,job_time:i64,flags:u32,min_ws:usize,max_ws:usize,active:u32,affinity:usize,priority:u32,scheduling:u32}
 #[repr(C)]#[derive(Default)]struct IoCounters{read_ops:u64,write_ops:u64,other_ops:u64,read_bytes:u64,write_bytes:u64,other_bytes:u64}
 #[repr(C)]#[derive(Default)]struct ExtendedLimit{basic:BasicLimit,io:IoCounters,process_memory:usize,job_memory:usize,peak_process:usize,peak_job:usize}
 #[link(name="kernel32")]unsafe extern "system"{
  fn CreateJobObjectW(a:*const c_void,n:*const u16)->*mut c_void;
  fn SetInformationJobObject(j:*mut c_void,c:i32,i:*const c_void,l:u32)->i32;
  fn AssignProcessToJobObject(j:*mut c_void,p:*mut c_void)->i32;
  fn TerminateJobObject(j:*mut c_void,c:u32)->i32;
  fn CloseHandle(h:*mut c_void)->i32;
  fn CreateProcessW(app:*const u16,cmd:*mut u16,pa:*const c_void,ta:*const c_void,inherit:i32,flags:u32,env:*const c_void,cwd:*const u16,si:*mut StartupInfo,pi:*mut ProcessInfo)->i32;
  fn ResumeThread(t:*mut c_void)->u32;
  fn WaitForSingleObject(h:*mut c_void,ms:u32)->u32;
  fn GetExitCodeProcess(p:*mut c_void,code:*mut u32)->i32;
  fn TerminateProcess(p:*mut c_void,code:u32)->i32;
 }
 struct Handle(*mut c_void);
 impl Drop for Handle{fn drop(&mut self){if !self.0.is_null(){unsafe{CloseHandle(self.0);}}}}
 fn wide(p:&Path)->Vec<u16>{p.as_os_str().encode_wide().chain(Some(0)).collect()}
 fn ordinary(p:&Path)->Result<String,&'static str>{
  let s=p.to_str().ok_or(DENIED)?;let s=s.strip_prefix(r"\\?\").unwrap_or(s);
  let b=s.as_bytes();if b.len()<4||!b[0].is_ascii_alphabetic()||b[1]!=b':'||b[2]!=b'\\'||s.ends_with('\\')||s.chars().any(|c|c=='"'||c=='\0'||c.is_control()){return Err(DENIED);}
  Ok(s.to_owned())
 }
 #[derive(Debug,PartialEq,Eq)]pub(crate) enum Outcome{Exited(u32),TimedOut,LimitExceeded,Uncertain,StartDenied}
 // Called only by the fixed compiler executor; no external caller can supply
 // an arbitrary program or argument list. The executable, runner and input
 // hashes are validated by that executor independently.
 pub(crate) fn run<F>(node:&Path,runner:&Path,input:&Path,output:&Path,scratch:&Path,deadline:Duration,mut within_limit:F)->Outcome
 where F:FnMut()->bool{
  let args=match [node,runner,input,output].iter().map(|p|ordinary(p)).collect::<Result<Vec<_>,_>>(){Ok(a)=>a,Err(_)=>return Outcome::StartDenied};
  let scratch=match ordinary(scratch){Ok(s)=>s,Err(_)=>return Outcome::StartDenied};
  let command=args.iter().map(|s|format!("\"{s}\"")).collect::<Vec<_>>().join(" ");
  let mut command:Vec<u16>=command.encode_utf16().chain(Some(0)).collect();
  // Double NUL termination. Sorted fixed keys; no PATH, HOME, bearer or API tokens.
  let env=format!("SystemRoot=C:\\Windows\0TEMP={scratch}\0TMP={scratch}\0WINDIR=C:\\Windows\0\0");
  let env:Vec<u16>=env.encode_utf16().collect();
  let job=Handle(unsafe{CreateJobObjectW(null(),null())});if job.0.is_null(){return Outcome::StartDenied;}
  let mut limits=ExtendedLimit::default();
  // KILL_ON_JOB_CLOSE | ACTIVE_PROCESS | JOB_MEMORY. Exactly one process.
  limits.basic.flags=0x2000|0x8|0x200;limits.basic.active=1;limits.job_memory=1024*1024*1024;
  if unsafe{SetInformationJobObject(job.0,9,&limits as *const _ as _,size_of::<ExtendedLimit>() as u32)}==0{return Outcome::StartDenied;}
  let mut si:StartupInfo=unsafe{std::mem::zeroed()};si.cb=size_of::<StartupInfo>() as u32;
  let mut pi:ProcessInfo=unsafe{std::mem::zeroed()};
  // CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT.
  // bInheritHandles=FALSE. No output handles: fixed runner produces bounded
  // result and artifact files; no unbounded stdout/stderr pipes or logs.
  if unsafe{CreateProcessW(wide(node).as_ptr(),command.as_mut_ptr(),null(),null(),0,0x4|0x08000000|0x400,env.as_ptr() as _,wide(input).as_ptr(),&mut si,&mut pi)}==0{return Outcome::StartDenied;}
  let process=Handle(pi.process);let thread=Handle(pi.thread);
  let terminate_unattached=||{
   let killed=unsafe{TerminateProcess(process.0,1)}!=0;
   let done=unsafe{WaitForSingleObject(process.0,5000)}==0;
   if killed&&done{Outcome::StartDenied}else{Outcome::Uncertain}
  };
  if unsafe{AssignProcessToJobObject(job.0,process.0)}==0{return terminate_unattached();}
  let terminate=|reason|{
   let killed=unsafe{TerminateJobObject(job.0,1)}!=0;
   let done=unsafe{WaitForSingleObject(process.0,5000)}==0;
   if killed&&done{reason}else{Outcome::Uncertain}
  };
  if unsafe{ResumeThread(thread.0)}!=1{return terminate(Outcome::StartDenied);}
  drop(thread);
  let start=Instant::now();
  loop{
   if !within_limit(){return terminate(Outcome::LimitExceeded);}
   if start.elapsed()>=deadline{return terminate(Outcome::TimedOut);}
   match unsafe{WaitForSingleObject(process.0,50)}{
    0=>{let mut code=0;if unsafe{GetExitCodeProcess(process.0,&mut code)}==0{return Outcome::Uncertain;}return Outcome::Exited(code);},
    258=>{},
    _=>return terminate(Outcome::Uncertain)
   }
  }
 }
}
#[cfg(windows)]pub(crate) use imp::{run,Outcome};

#[cfg(all(test,windows))]
mod tests{
 use super::*;
 use std::{fs,path::{Path,PathBuf},time::{Duration,SystemTime,UNIX_EPOCH}};
 struct Temp(PathBuf);
 impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
 fn fixture(script:&str)->(Temp,PathBuf,PathBuf,PathBuf,PathBuf){
  let base=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("synthetic-job-{}-{}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
  fs::create_dir(&base).unwrap();let input=base.join("input");let output=base.join("output");let scratch=base.join("scratch");for d in [&input,&output,&scratch]{fs::create_dir(d).unwrap();}
  let runner=base.join("runner.mjs");fs::write(&runner,script).unwrap();(Temp(base),runner,input,output,scratch)
 }
 fn node()->PathBuf{PathBuf::from(r"C:\Program Files\nodejs\node.exe")}
 #[test]fn environment_isolated_and_child_process_creation_denied(){
  let (_t,r,i,o,s)=fixture(r#"import fs from 'node:fs';import path from 'node:path';import {spawnSync} from 'node:child_process';const out=process.argv[3];const x=spawnSync(process.execPath,['-e','process.exit(0)'],{timeout:1000});const denied=!!x.error||x.status!==0;const env=Object.keys(process.env).map(x=>x.toUpperCase()).sort();fs.writeFileSync(path.join(out,'report.json'),JSON.stringify({denied,env}));process.exitCode=denied?0:1;"#);
  let result=run(&node(),&r,&i,&o,&s,Duration::from_secs(12),||true);assert_eq!(result,Outcome::Exited(0));
  let report:serde_json::Value=serde_json::from_slice(&fs::read(o.join("report.json")).unwrap()).unwrap();
  assert_eq!(report["denied"],true);
  let keys=report["env"].as_array().unwrap();assert!(keys.iter().all(|k|matches!(k.as_str(),Some("SYSTEMROOT"|"WINDIR"|"TEMP"|"TMP"))),"{keys:?}");
 }
 #[test]fn actual_timeout_terminates_job_before_late_write(){
  let (_t,r,i,o,s)=fixture(r#"import fs from 'node:fs';import path from 'node:path';setTimeout(()=>fs.writeFileSync(path.join(process.argv[3],'late.txt'),'bad'),1500);"#);
  assert_eq!(run(&node(),&r,&i,&o,&s,Duration::from_millis(250),||true),Outcome::TimedOut);
  std::thread::sleep(Duration::from_millis(1700));assert!(!o.join("late.txt").exists());
 }
 #[test]fn output_limit_cancellation_terminates_job(){
  let (_t,r,i,o,s)=fixture(r#"import fs from 'node:fs';import path from 'node:path';fs.writeFileSync(path.join(process.argv[3],'big.txt'),'x'.repeat(2048));setTimeout(()=>fs.writeFileSync(path.join(process.argv[3],'late.txt'),'bad'),1500);"#);
  assert_eq!(run(&node(),&r,&i,&o,&s,Duration::from_secs(10),||!o.join("big.txt").metadata().is_ok_and(|m|m.len()>1024)),Outcome::LimitExceeded);
  std::thread::sleep(Duration::from_millis(1700));assert!(!o.join("late.txt").exists());
 }
 #[test]fn rejects_nonordinary_command_paths_before_process_creation(){
  assert_eq!(run(Path::new("node.exe"),Path::new("runner.mjs"),Path::new("input"),Path::new("output"),Path::new("scratch"),Duration::from_secs(1),||true),Outcome::StartDenied);
 }
}
