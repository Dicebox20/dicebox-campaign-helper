//! Owner-pinned, isolated DCH TypeScript build execution. No general shell,
//! package scripts, production writes, promotion or model-callable action.
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},fs,io::{Read,Write},path::{Path,PathBuf},time::{Duration,Instant}};
const DENIED:&str="DCH_FIXED_BUILD_DENIED";
const UNKNOWN:&str="DCH_FIXED_BUILD_RECONCILIATION_REQUIRED";
const SCOPE:&str="dch-frontend-typescript-emit";
const NODE_SHA:&str="9a4eb5f1c29c6a2e93852ead46b999e284a6a5ca8bab4d4e241d587d025a52de";
const COMPILER_PREFIX:&str="apps/campaign-helper-desktop/node_modules/typescript/";
const COMPILER_TREE_SHA:&str="50d4c0aeea605618d7a1b7e9888fcdfcc8af5556072f9c0ad16ffaa304d0d81a";
pub(crate) const RUNNER_SHA:&str="182a17072f4bba6c51d8aa7ba0ea0484f0d1619bef6d73b0278a63c22292ebdc";
const RUNNER:&[u8]=include_bytes!("fixed-typescript-runner.mjs");
const MAX_INPUT:u64=128*1024*1024;
const MAX_OUTPUT:u64=24*1024*1024+64*1024;
const MAX_FILES:usize=12000;
const MAX_INTENT:u64=4*1024*1024;
const DEADLINE:Duration=Duration::from_secs(120);
const RECEIPT:&str="receipt.json";
#[derive(Clone,Debug,PartialEq,Eq)]pub(crate) struct PinnedBuild{root:PathBuf,input:PathBuf,pin:String,intent:Value}
fn hash(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
fn canonical(v:&Value)->Result<Vec<u8>,&'static str>{serde_json::to_vec(v).map_err(|_|DENIED)}
fn exact(v:&Value,keys:&[&str])->bool{v.as_object().is_some_and(|m|m.len()==keys.len()&&keys.iter().all(|k|m.contains_key(*k)))}
fn hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn str_field<'a>(v:&'a Value,k:&str)->Result<&'a str,&'static str>{v[k].as_str().ok_or(DENIED)}
fn valid_relative(s:&str)->bool{
 !s.is_empty()&&s.len()<=300&&s.is_ascii()&&!s.starts_with('/')&&s.split('/').all(|p|{
  if p.is_empty()||p=="."||p==".."||p.ends_with('.')||p.ends_with(' ')||p.bytes().any(|b|b<32||b==127||b"<>:\"\\|?*".contains(&b)){return false;}
  let base=p.split('.').next().unwrap_or("").to_ascii_uppercase();
  !["CON","PRN","AUX","NUL","COM1","COM2","COM3","COM4","COM5","COM6","COM7","COM8","COM9","LPT1","LPT2","LPT3","LPT4","LPT5","LPT6","LPT7","LPT8","LPT9"].contains(&base.as_str())
 })
}
fn safe_input_name(s:&str)->bool{
 // These two declaration-only SDK examples occur in the pinned reviewed
 // T118 input. They are not credential stores; no other credential-named
 // input is allowed. Declaration data is parsed, not executed.
 if matches!(s,"node_modules/@modelcontextprotocol/sdk/dist/cjs/examples/client/simpleClientCredentials.d.ts"|"node_modules/@modelcontextprotocol/sdk/dist/esm/examples/client/simpleClientCredentials.d.ts"){return true;}
 valid_relative(s)&&!s.split('/').any(|part|{
  let q=part.to_ascii_lowercase();q.starts_with('.')||q.contains("credential")||q.contains("private-key")||q.contains("private_key")||["api-key","api_key","apikey","password","secret-token","secret_token","secret-key","secret_key","access-token","access_token","refresh-token","refresh_token"].iter().any(|x|q.contains(x))||q=="secrets"||q=="secret"||q.starts_with("secret.")||q.starts_with("secrets.")||q.ends_with(".pem")||q.ends_with(".key")||q.ends_with(".pfx")||q.ends_with(".p12")||q=="profiles"||q=="profile"||q=="tokens.json"
 })
}
pub(crate) fn source_input_path(s:&str)->bool{
 if !safe_input_name(s){return false;}
 let source=s.starts_with("apps/campaign-helper-desktop/src/")||["bridge","codex-adapter","compiler","core","director","scene","storage","foundry"].iter().any(|k|s.starts_with(&format!("packages/dicebox-{k}/src/")));
 source&&[".ts",".tsx",".css",".js"].iter().any(|e|s.ends_with(e))
}
fn allowed_input(s:&str)->bool{
 if !safe_input_name(s){return false;}
 if source_input_path(s)||s=="package.json"||s=="apps/campaign-helper-desktop/tsconfig.json"||["bridge","codex-adapter","compiler","core","director","scene","storage","foundry"].iter().any(|k|s==format!("packages/dicebox-{k}/package.json"))||s.starts_with(COMPILER_PREFIX){return true;}
 (s.starts_with("node_modules/")||s.starts_with("apps/campaign-helper-desktop/node_modules/"))&&(s.ends_with("/package.json")||[".d.ts",".d.mts",".d.cts"].iter().any(|e|s.ends_with(e)))
}
fn single_link(f:&fs::File)->bool{
 #[cfg(windows)]{
  return crate::windows_file_info::read(f).is_ok_and(|i|i.regular());
 }
 #[cfg(unix)]{use std::os::unix::fs::MetadataExt;return f.metadata().is_ok_and(|m|m.nlink()==1);}
 #[cfg(not(any(windows,unix)))]{let _=f;false}
}
fn normal(m:&fs::Metadata)->bool{
 if m.file_type().is_symlink(){return false;}
 #[cfg(windows)]{use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return false;}}
 true
}
fn dir(p:&Path)->Result<(),&'static str>{let m=fs::symlink_metadata(p).map_err(|_|DENIED)?;if !m.is_dir()||!normal(&m){return Err(DENIED);}Ok(())}
fn ancestors(p:&Path)->Result<(),&'static str>{if !p.is_absolute(){return Err(DENIED);}for q in p.ancestors(){dir(q)?;}Ok(())}
fn open(p:&Path,max:u64)->Result<fs::File,&'static str>{
 let m=fs::symlink_metadata(p).map_err(|_|DENIED)?;if !m.is_file()||!normal(&m)||m.len()>max{return Err(DENIED);}
 let mut o=fs::OpenOptions::new();o.read(true);
 #[cfg(windows)]{use std::os::windows::fs::OpenOptionsExt;o.custom_flags(0x00200000);}
 let f=o.open(p).map_err(|_|DENIED)?;let m=f.metadata().map_err(|_|DENIED)?;if !m.is_file()||!normal(&m)||m.len()>max||!single_link(&f){return Err(DENIED);}Ok(f)
}
fn read(p:&Path,max:u64)->Result<Vec<u8>,&'static str>{let f=open(p,max)?;let mut b=Vec::new();f.take(max+1).read_to_end(&mut b).map_err(|_|DENIED)?;if b.len()as u64>max{return Err(DENIED);}Ok(b)}
fn file_hash(p:&Path,max:u64)->Result<(u64,String),&'static str>{
 let mut f=open(p,max)?;let mut h=Sha256::new();let mut n=0u64;let mut b=[0u8;65536];
 loop{let len=f.read(&mut b).map_err(|_|DENIED)?;if len==0{break;}n=n.checked_add(len as u64).ok_or(DENIED)?;if n>max{return Err(DENIED);}h.update(&b[..len]);}
 Ok((n,format!("{:x}",h.finalize())))
}
fn write_once(p:&Path,b:&[u8])->Result<(),&'static str>{
 let mut f=fs::OpenOptions::new().create_new(true).write(true).open(p).map_err(|_|DENIED)?;
 f.write_all(b).map_err(|_|DENIED)?;f.sync_all().map_err(|_|DENIED)?;
 if read(p,b.len()as u64)?!=b{return Err(DENIED);}Ok(())
}
fn tree(root:&Path,max:u64,hash_files:bool)->Result<Vec<Value>,&'static str>{
 dir(root)?;let mut todo=vec![root.to_owned()];let mut rows=BTreeMap::new();let mut names=BTreeSet::new();let mut total=0u64;let mut entries=0usize;let mut folders=BTreeSet::new();let mut occupied=BTreeSet::new();
 while let Some(folder)=todo.pop(){
  for e in fs::read_dir(folder).map_err(|_|DENIED)?{let e=e.map_err(|_|DENIED)?;let p=e.path();entries+=1;if entries>MAX_FILES*2{return Err(DENIED);}
   let m=fs::symlink_metadata(&p).map_err(|_|DENIED)?;if !normal(&m){return Err(DENIED);}
   let name=p.strip_prefix(root).map_err(|_|DENIED)?.to_str().ok_or(DENIED)?.replace('\\',"/");
   if !valid_relative(&name)||!names.insert(name.to_ascii_lowercase()){return Err(DENIED);}
   if m.is_dir(){folders.insert(name.clone());todo.push(p);}else if m.is_file(){
    for (i,_) in name.match_indices('/'){occupied.insert(name[..i].to_owned());}
    if rows.len()>=MAX_FILES{return Err(DENIED);}
    let (n,h)=if hash_files{file_hash(&p,max)?}else{(m.len(),String::new())};
    total=total.checked_add(n).ok_or(DENIED)?;if total>max{return Err(DENIED);}
    rows.insert(name.clone(),json!({"path":name,"bytes":n,"sha256":h}));
   }else{return Err(DENIED);}
  }
 }
 if max==MAX_INPUT&&folders!=occupied{return Err(DENIED);}
 Ok(rows.into_values().collect())
}
fn runner_matches_pin(bytes:&[u8])->bool{hash(bytes)==RUNNER_SHA}
fn validate_intent(v:&Value)->Result<(),&'static str>{
 if !runner_matches_pin(RUNNER){return Err(DENIED);}
 if !exact(v,&["schemaVersion","operationId","scope","authorityReference","nodeSha256","runnerSha256","sourceTreeSha256","files"])
 ||v["schemaVersion"]!="dch.fixed-build-intent.v1"||v["scope"]!=SCOPE||v["nodeSha256"]!=NODE_SHA||v["runnerSha256"]!=RUNNER_SHA
 ||!hex(str_field(v,"operationId")?,32)||!hex(str_field(v,"sourceTreeSha256")?,64){return Err(DENIED);}
 let a=str_field(v,"authorityReference")?;if a.is_empty()||a.len()>180||a.trim()!=a||!a.bytes().all(|b|(32..=126).contains(&b)){return Err(DENIED);}
 let files=v["files"].as_array().ok_or(DENIED)?;if files.is_empty()||files.len()>MAX_FILES{return Err(DENIED);}
 let mut prior="";let mut total=0u64;let mut names=BTreeSet::new();
 for f in files{
  if !exact(f,&["path","bytes","sha256"]){return Err(DENIED);}
  let p=str_field(f,"path")?;
  if !allowed_input(p)||p<=prior||!names.insert(p.to_ascii_lowercase())||!hex(str_field(f,"sha256")?,64){return Err(DENIED);}
  prior=p;total=total.checked_add(f["bytes"].as_u64().ok_or(DENIED)?).ok_or(DENIED)?;if total>MAX_INPUT{return Err(DENIED);}
 }
 if hash(&canonical(&v["files"])?)!=v["sourceTreeSha256"]{return Err(DENIED);}
 Ok(())
}
fn compiler_tree(files:&[Value])->Result<(),&'static str>{
 let rows=files.iter().filter(|f|f["path"].as_str().is_some_and(|p|p.starts_with(COMPILER_PREFIX))).cloned().collect::<Vec<_>>();
 if rows.len()!=132||hash(&canonical(&json!(rows))?)!=COMPILER_TREE_SHA{return Err(DENIED);}Ok(())
}
fn node()->Result<PathBuf,&'static str>{
 let p=PathBuf::from(r"C:\Program Files\nodejs\node.exe");
 ancestors(p.parent().ok_or(DENIED)?)?;
 if file_hash(&p,128*1024*1024)?.1!=NODE_SHA{return Err(DENIED);}
 Ok(p)
}
pub(crate) fn load(root:&Path,pin:&str)->Result<PinnedBuild,&'static str>{
 if !hex(pin,64){return Err(DENIED);}ancestors(root)?;
 let root=root.canonicalize().map_err(|_|DENIED)?;
 let raw=read(&root.join("owner-build-intent.json"),MAX_INTENT)?;
 if hash(&raw)!=pin{return Err(DENIED);}
 let intent:Value=serde_json::from_slice(&raw).map_err(|_|DENIED)?;if canonical(&intent)?!=raw{return Err(DENIED);}
 validate_intent(&intent)?;
 compiler_tree(intent["files"].as_array().ok_or(DENIED)?)?;
 let input=root.join("input");let ops=root.join("operations");dir(&input)?;dir(&ops)?;
 if input.canonicalize().map_err(|_|DENIED)?.parent()!=Some(&root)||ops.canonicalize().map_err(|_|DENIED)?.parent()!=Some(&root){return Err(DENIED);}
 if Value::Array(tree(&input,MAX_INPUT,true)?)!=intent["files"]{return Err(DENIED);}
 node()?;
 Ok(PinnedBuild{root,input,pin:pin.into(),intent})
}
pub(crate) fn review(p:&PinnedBuild)->String{
 format!("Review one isolated DCH frontend compiler execution.\n\nOperation: {}\nOwner reference: {}\nExact intent SHA-256: {}\nFull input tree SHA-256: {}\nInput files: {}\nFixed Node SHA-256: {}\nFixed compiler runner SHA-256: {}\nFixed TypeScript package tree SHA-256: {}\n\nTypecheck and emit JavaScript only. This is NOT a Vite bundle, Tauri executable, production build or promotion. Runs the pinned compiler under a one-process Windows Job Object, with no inherited environment or handles. This is NOT a complete OS filesystem or network sandbox.\n\nMaximum 120 seconds; output limited to 24 MiB plus result. Durable one-use operation, no automatic retry after uncertainty. No production source or Foundry mutation is authorized.\n\nChoose No unless you reviewed the exact input manifest and approved this execution.",
 p.intent["operationId"].as_str().unwrap_or(""),p.intent["authorityReference"].as_str().unwrap_or(""),p.pin,p.intent["sourceTreeSha256"].as_str().unwrap_or(""),p.intent["files"].as_array().map_or(0,|f|f.len()),NODE_SHA,hash(RUNNER),COMPILER_TREE_SHA)
}
fn op(p:&PinnedBuild)->PathBuf{p.root.join("operations").join(p.intent["operationId"].as_str().expect("validated intent"))}
fn record(p:&PinnedBuild)->Value{json!({"schemaVersion":"dch.fixed-build-operation.v1","operationId":p.intent["operationId"],"intentSha256":p.pin,"sourceTreeSha256":p.intent["sourceTreeSha256"],"scope":SCOPE,"runnerSha256":hash(RUNNER),"compilerTreeSha256":COMPILER_TREE_SHA,"nodeSha256":NODE_SHA,"approvalConsumed":true,"productionPromotion":false})}
fn terminal(p:&PinnedBuild,status:&str,exit:Option<u32>,duration:u64,artifacts:&[Value],result:Value)->Result<Value,&'static str>{
 let payload=json!({"schemaVersion":"dch.fixed-build-receipt.v1","operationId":p.intent["operationId"],"intentSha256":p.pin,"sourceTreeSha256":p.intent["sourceTreeSha256"],"scope":SCOPE,"status":status,"exitCode":exit,"durationMs":duration,
 "artifacts":artifacts,"artifactTreeSha256":hash(&canonical(&json!(artifacts))?),"compilerTreeSha256":COMPILER_TREE_SHA,"compilerResult":result,"ownerApproved":true,"approvalConsumed":true,"productionPromotion":false,"runnableBundle":false,"noFoundryWriteAuthorized":true,"executionIsolation":"windows-single-process-job-not-os-filesystem-sandbox"});
 Ok(json!({"record":payload,"recordSha256":hash(&canonical(&payload)?)}))
}
fn verified_result(output:&Path,artifacts:&[Value],code:u32)->Result<Value,&'static str>{
 let raw=read(&output.join("result.json"),64*1024)?;
 let v:Value=serde_json::from_slice(&raw).map_err(|_|DENIED)?;
 if !exact(&v,&["schemaVersion","status","sourceFiles","emittedFiles","emittedBytes","diagnostics"])||v["schemaVersion"]!="dch.fixed-typescript-result.v1"{return Err(DENIED);}
 let state=str_field(&v,"status")?;if !((code==0&&state=="PASS")||(code==2&&state=="FAIL")){return Err(DENIED);}
 let src=v["sourceFiles"].as_u64().ok_or(DENIED)?;let count=v["emittedFiles"].as_u64().ok_or(DENIED)?;let bytes=v["emittedBytes"].as_u64().ok_or(DENIED)?;
 if src>MAX_FILES as u64||count>5000||bytes>24*1024*1024||state=="PASS"&&(src==0||count==0){return Err(DENIED);}
 let ds=v["diagnostics"].as_array().ok_or(DENIED)?;if ds.len()>128{return Err(DENIED);}
 for d in ds{if !exact(d,&["code","category","path","line"])||d["code"].as_u64().is_none()||!d["category"].as_u64().is_some_and(|c|c<=3)||!(d["path"].is_null()||d["path"].as_str().is_some_and(valid_relative))||!(d["line"].is_null()||d["line"].as_u64().is_some_and(|n|n>0)){return Err(DENIED);}}
 let mut emitted=0u64;let mut total=0u64;let mut results=0;
 for a in artifacts{
  let path=str_field(a,"path")?;if path=="result.json"{results+=1;continue;}
  if !(path.ends_with(".js")||path.ends_with(".jsx"))||!(path.starts_with("apps/campaign-helper-desktop/src/")||["bridge","codex-adapter","compiler","core","director","scene","storage"].iter().any(|k|path.starts_with(&format!("packages/dicebox-{k}/src/")))){return Err(DENIED);}
  emitted+=1;total=total.checked_add(a["bytes"].as_u64().ok_or(DENIED)?).ok_or(DENIED)?;
 }
 if results!=1||emitted!=count||total!=bytes{return Err(DENIED);}
 Ok(v)
}
pub(crate) fn lookup(p:&PinnedBuild)->Result<Option<Value>,&'static str>{
 let folder=op(p);match fs::symlink_metadata(&folder){Err(e)if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),Err(_)=>return Err(UNKNOWN),Ok(_)=>{}}
 // Existing directory = consumed operation even if intent creation was interrupted.
 dir(&folder).map_err(|_|UNKNOWN)?;
 if read(&folder.join("intent.json"),MAX_INTENT).map_err(|_|UNKNOWN)?!=canonical(&record(p)).map_err(|_|UNKNOWN)?{return Err(UNKNOWN);}
 let raw=read(&folder.join(RECEIPT),MAX_INTENT).map_err(|_|UNKNOWN)?;
 let v:Value=serde_json::from_slice(&raw).map_err(|_|UNKNOWN)?;
 if !exact(&v,&["record","recordSha256"])||hash(&canonical(&v["record"]).map_err(|_|UNKNOWN)?)!=v["recordSha256"]||canonical(&v).map_err(|_|UNKNOWN)?!=raw{return Err(UNKNOWN);}
 let r=&v["record"];
 if r["operationId"]!=p.intent["operationId"]||r["intentSha256"]!=p.pin||r["sourceTreeSha256"]!=p.intent["sourceTreeSha256"]||r["scope"]!=SCOPE||r["productionPromotion"]!=false||r["ownerApproved"]!=true||r["approvalConsumed"]!=true{return Err(UNKNOWN);}
 let a=tree(&folder.join("output"),MAX_OUTPUT,true).map_err(|_|UNKNOWN)?;
 if r["artifacts"]!=json!(a)||r["artifactTreeSha256"]!=hash(&canonical(&json!(a)).map_err(|_|UNKNOWN)?){return Err(UNKNOWN);}
 let result=match r["status"].as_str(){
  Some("PASS") if r["exitCode"]==0=>verified_result(&folder.join("output"),&a,0).map_err(|_|UNKNOWN)?,
  Some("FAIL") if r["exitCode"]==2=>verified_result(&folder.join("output"),&a,2).map_err(|_|UNKNOWN)?,
  Some("START_DENIED"|"TIMED_OUT"|"LIMIT_EXCEEDED") if r["exitCode"].is_null()=>Value::Null,
  Some("PROCESS_FAILED") if r["exitCode"].as_u64().is_some_and(|n|n!=0&&n!=2&&n<=u32::MAX as u64)=>Value::Null,
  _=>return Err(UNKNOWN)
 };
 if r["compilerResult"]!=result{return Err(UNKNOWN);}
 // Reconstruct the entire exact receipt rather than accepting extra or changed fields.
 let status=r["status"].as_str().ok_or(UNKNOWN)?;let exit=if r["exitCode"].is_null(){None}else{Some(u32::try_from(r["exitCode"].as_u64().ok_or(UNKNOWN)?).map_err(|_|UNKNOWN)?)};
 let duration=r["durationMs"].as_u64().ok_or(UNKNOWN)?;
 if terminal(p,status,exit,duration,&a,result).map_err(|_|UNKNOWN)?!=v{return Err(UNKNOWN);}
 Ok(Some(v))
}
#[cfg(windows)]
pub(crate) fn execute_after_review<F,R>(first:PinnedBuild,confirm:F,reload:R)->Result<Value,&'static str>
where F:FnOnce(&str)->Result<bool,&'static str>,R:FnOnce()->Result<PinnedBuild,&'static str>{
 if let Some(r)=lookup(&first)?{return Ok(r);}
 if !confirm(&review(&first))?{return Ok(json!({"schemaVersion":"dch.fixed-build-cancelled.v1","status":"CANCELLED_NO_WRITE","noWrite":true}));}
 let p=reload()?;if p!=first{return Err(DENIED);}
 let folder=op(&p);
 // Atomic create-directory claim across processes. Never steal or remove a
 // previous operation, even if its terminal receipt is missing.
 match fs::create_dir(&folder){Ok(())=>{},Err(e)if e.kind()==std::io::ErrorKind::AlreadyExists=>return lookup(&p)?.ok_or(UNKNOWN),Err(_)=>return Err(DENIED)}
 dir(&folder)?;
 write_once(&folder.join("intent.json"),&canonical(&record(&p))?).map_err(|_|UNKNOWN)?;
 let output=folder.join("output");let scratch=folder.join("scratch");
 fs::create_dir(&output).map_err(|_|UNKNOWN)?;fs::create_dir(&scratch).map_err(|_|UNKNOWN)?;
 let runner=folder.join("fixed-typescript-runner.mjs");write_once(&runner,RUNNER).map_err(|_|UNKNOWN)?;
 // Recheck exact source/runner/node immediately before creating suspended process.
 if load(&p.root,&p.pin).map_err(|_|UNKNOWN)?!=p||file_hash(&runner,RUNNER.len()as u64).map_err(|_|UNKNOWN)?.1!=hash(RUNNER){return Err(UNKNOWN);}
 let node=node().map_err(|_|UNKNOWN)?;
 let start=Instant::now();
 use crate::siwc_fixed_build_process::Outcome;
 let outcome=crate::siwc_fixed_build_process::run(&node,&runner,&p.input,&output,&scratch,DEADLINE,||tree(&output,MAX_OUTPUT,false).is_ok()&&tree(&scratch,2*1024*1024,false).is_ok());
 // If process termination or source integrity is uncertain, keep durable
 // consumed intent and do not create a success receipt or retry.
 if outcome==Outcome::Uncertain||load(&p.root,&p.pin).map_err(|_|UNKNOWN)?!=p{return Err(UNKNOWN);}
 let artifacts=tree(&output,MAX_OUTPUT,true).map_err(|_|UNKNOWN)?;
 let (status,exit,result)=match outcome{
  Outcome::Exited(c @ (0|2))=>{let r=verified_result(&output,&artifacts,c).map_err(|_|UNKNOWN)?;(if c==0{"PASS"}else{"FAIL"},Some(c),r)},
  Outcome::Exited(c)=>("PROCESS_FAILED",Some(c),Value::Null),
  Outcome::TimedOut=>("TIMED_OUT",None,Value::Null),
  Outcome::LimitExceeded=>("LIMIT_EXCEEDED",None,Value::Null),
  Outcome::StartDenied=>("START_DENIED",None,Value::Null),
  Outcome::Uncertain=>return Err(UNKNOWN)
 };
 let receipt=terminal(&p,status,exit,start.elapsed().as_millis()as u64,&artifacts,result)?;
 write_once(&folder.join(RECEIPT),&canonical(&receipt)?).map_err(|_|UNKNOWN)?;
 lookup(&p)?.ok_or(UNKNOWN)
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn paths_deny_traversal_alias_and_ads(){for x in ["","../x","a/../x","/x","a\\b","a:stream","a//b","a/CON.txt","a/NUL","a/x.","a/x ","a/COM1"]{assert!(!valid_relative(x),"{x}");}assert!(valid_relative("apps/campaign-helper-desktop/src/App.tsx"));}
 #[test]fn fixed_runner_and_node_are_pinned(){assert_eq!(hash(RUNNER),RUNNER_SHA);assert!(runner_matches_pin(RUNNER));let mut changed=RUNNER.to_vec();changed.push(10);assert!(!runner_matches_pin(&changed));assert_eq!(node().unwrap(),PathBuf::from(r"C:\Program Files\nodejs\node.exe"));}
 #[test]fn snapshot_allowlist_denies_secret_paths_and_executable_dependencies(){
 for p in ["apps/campaign-helper-desktop/src/.env.ts","apps/campaign-helper-desktop/src/credentials.ts","node_modules/x/index.js","node_modules/x/private_key.d.ts","foo.ts","apps/campaign-helper-desktop/src-tauri/src/lib.rs","profiles/package.json"]{assert!(!allowed_input(p),"{p}");}
 for p in ["apps/campaign-helper-desktop/src/App.tsx","node_modules/x/index.d.ts","packages/dicebox-foundry/src/index.js","apps/campaign-helper-desktop/tsconfig.json","package.json"]{assert!(allowed_input(p),"{p}");}
 }
 #[test]fn actual_hardlink_denied(){
 let root=std::env::temp_dir().join(format!("dch-t119-hardlink-{}",std::process::id()));std::fs::create_dir(&root).unwrap();
 let a=root.join("one");let b=root.join("two");std::fs::write(&a,b"synthetic").unwrap();
 assert!(file_hash(&a,128).is_ok());std::fs::hard_link(&a,&b).unwrap();
 assert!(file_hash(&a,128).is_err());assert!(file_hash(&b,128).is_err());
 std::fs::remove_file(&b).unwrap();assert!(file_hash(&a,128).is_ok());std::fs::remove_dir_all(&root).unwrap();
 }
 #[test]fn compiler_package_cannot_be_replaced_by_an_owner_manifest(){
  assert!(compiler_tree(&[]).is_err());
  assert!(compiler_tree(&[json!({"path":format!("{COMPILER_PREFIX}lib/typescript.js"),"bytes":12,"sha256":"a".repeat(64)})]).is_err());
 }
 #[test]fn full_intent_rejects_changed_rows_and_extra_commands(){
  let rows=json!([{"path":"apps/campaign-helper-desktop/src/a.ts","bytes":1,"sha256":"a".repeat(64)}]);let mut v=json!({"schemaVersion":"dch.fixed-build-intent.v1","operationId":"a".repeat(32),"scope":SCOPE,"authorityReference":"Synthetic","nodeSha256":NODE_SHA,"runnerSha256":hash(RUNNER),"sourceTreeSha256":hash(&canonical(&rows).unwrap()),"files":rows});
  assert!(validate_intent(&v).is_ok());v["command"]="cmd.exe".into();assert!(validate_intent(&v).is_err());v.as_object_mut().unwrap().remove("command");v["files"][0]["bytes"]=2.into();assert!(validate_intent(&v).is_err());
 }
}
