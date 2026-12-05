//! Bounded read-only summary of the exact owner-pinned fixed compiler operation.
//! This is a lookup, never a build, approval, shell or promotion.
use serde_json::{json,Value};
use std::path::Path;
use crate::siwc_fixed_build as build;
pub(crate) const TOOL:&str="fixed_build_status_read";
const OP:&str="dicebox.development.fixed-build-status-read";
const SRC:&str="native-owner-pinned-fixed-build-receipt";
const SCHEMA:&str="dch.fixed-build-status-read.v1";
const SCOPE:&str="dch-frontend-typescript-emit";
const INVALID:&str="DCH_FIXED_BUILD_STATUS_RECEIPT_INVALID";
const COMPILER:&str="50d4c0aeea605618d7a1b7e9888fcdfcc8af5556072f9c0ad16ffaa304d0d81a";
const NODE:&str="9a4eb5f1c29c6a2e93852ead46b999e284a6a5ca8bab4d4e241d587d025a52de";
use crate::siwc_fixed_build::RUNNER_SHA as RUNNER;
const MAX_DIAGNOSTICS:usize=16;
fn exact(v:&Value,k:&[&str])->bool{v.as_object().is_some_and(|m|m.len()==k.len()&&k.iter().all(|x|m.contains_key(*x)))}
fn hex(v:&Value,n:usize)->bool{v.as_str().is_some_and(|s|s.len()==n&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)))}
fn int(v:&Value,lo:u64,hi:u64)->bool{v.as_u64().is_some_and(|n|n>=lo&&n<=hi)}
fn diagnostic_path(s:&str)->bool{
 s.len()<=180&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._/-".contains(&b))&&!s.split('/').any(|x|x.is_empty()||x=="."||x==".."||x.starts_with('.'))&&build::source_input_path(s)&&(s.ends_with(".ts")||s.ends_with(".tsx"))
}
fn envelope(status:&str,lookup:&str,reason:Option<&str>,result:Value)->Value{
 json!({"schemaVersion":SCHEMA,"operation":OP,"source":SRC,"scope":SCOPE,"status":status,"lookupStatus":lookup,"reason":reason,
 "receiptVerified":!result.is_null(),"result":result,"noWrite":true,"noShell":true,"noSend":true,"noFoundryWrite":true,
 "executionAuthorized":false,"productionPromotion":false,"runnableBundle":false})
}
fn unavailable()->Value{envelope("UNAVAILABLE","UNAVAILABLE",Some("PINNED_BUILD_SCOPE_UNAVAILABLE"),Value::Null)}
fn uncertain()->Value{envelope("RECONCILIATION_REQUIRED","RECONCILIATION_REQUIRED",Some("PINNED_OPERATION_INTEGRITY_UNVERIFIED"),Value::Null)}
fn summary(v:&Value)->Result<Value,&'static str>{
 // This is private and called only on a native-verified full receipt, not
 // model output, a saved chat, or an arbitrary path.
 let r=&v["record"];let c=&r["compilerResult"];
 let mut ds=Vec::new();
 if let Some(a)=c["diagnostics"].as_array(){
  for d in a.iter().take(MAX_DIAGNOSTICS){
   let path=d["path"].as_str().filter(|s|diagnostic_path(s));
   ds.push(json!({"code":d["code"],"category":d["category"],"path":path,"line":if path.is_some(){d["line"].clone()}else{Value::Null}}));
  }
 }
 let count=c["diagnostics"].as_array().map_or(0,|a|a.len());
 let result=json!({"operationId":r["operationId"],"intentSha256":r["intentSha256"],"sourceTreeSha256":r["sourceTreeSha256"],"recordSha256":v["recordSha256"],"artifactTreeSha256":r["artifactTreeSha256"],"nodeSha256":NODE,"runnerSha256":RUNNER,"compilerTreeSha256":r["compilerTreeSha256"],
 "buildStatus":r["status"],"exitCode":r["exitCode"],"durationMs":r["durationMs"],"ownerApprovedRecordedOperation":r["ownerApproved"],"approvalConsumed":r["approvalConsumed"],
 "sourceFiles":c["sourceFiles"],"emittedFiles":c["emittedFiles"],"emittedBytes":c["emittedBytes"],"diagnosticCount":count,"diagnostics":ds,"diagnosticsTruncated":count>MAX_DIAGNOSTICS});
 let out=envelope("PASS","TERMINAL",None,result);validate_receipt(&out)?;Ok(out)
}
pub(crate) fn inspect_pinned(root:&Path,pin:&str)->Value{
 let p=match build::load(root,pin){Ok(p)=>p,Err(_)=>return unavailable()};
 let v=match build::lookup(&p){Ok(None)=>envelope("PASS","ABSENT",None,Value::Null),Ok(Some(v))=>summary(&v).unwrap_or_else(|_|uncertain()),Err(_)=>uncertain()};
 // Source drift during a read invalidates the observation; never claim a
 // receipt verified against a different currently pinned input.
 if build::load(root,pin).ok().as_ref()!=Some(&p){return uncertain();}
 v
}
pub(crate) fn inspect_configured(app_data:Option<&Path>,owner_scope_enabled:bool,pin:Option<&str>)->Value{
 if !cfg!(windows)||!owner_scope_enabled{return unavailable();}
 match (app_data,pin){
  (Some(root),Some(pin))=>inspect_pinned(&root.join("fixed-build-execution"),pin),
  _=>unavailable()
 }
}
pub(crate) fn validate_receipt(v:&Value)->Result<(),&'static str>{
 if !exact(v,&["schemaVersion","operation","source","scope","status","lookupStatus","reason","receiptVerified","result","noWrite","noShell","noSend","noFoundryWrite","executionAuthorized","productionPromotion","runnableBundle"])||v["schemaVersion"]!=SCHEMA||v["operation"]!=OP||v["source"]!=SRC||v["scope"]!=SCOPE
 ||!["noWrite","noShell","noSend","noFoundryWrite"].iter().all(|k|v[*k]==true)||!["executionAuthorized","productionPromotion","runnableBundle"].iter().all(|k|v[*k]==false){return Err(INVALID);}
 let lookup=v["lookupStatus"].as_str().ok_or(INVALID)?;
 if lookup!="TERMINAL"{
  let expected=match lookup{"ABSENT"=>envelope("PASS","ABSENT",None,Value::Null),"UNAVAILABLE"=>unavailable(),"RECONCILIATION_REQUIRED"=>uncertain(),_=>return Err(INVALID)};
  return if *v==expected{Ok(())}else{Err(INVALID)};
 }
 let r=&v["result"];
 if v["status"]!="PASS"||v["receiptVerified"]!=true||!v["reason"].is_null()||
 !exact(r,&["operationId","intentSha256","sourceTreeSha256","recordSha256","artifactTreeSha256","nodeSha256","runnerSha256","compilerTreeSha256","buildStatus","exitCode","durationMs","ownerApprovedRecordedOperation","approvalConsumed","sourceFiles","emittedFiles","emittedBytes","diagnosticCount","diagnostics","diagnosticsTruncated"])||
 !hex(&r["operationId"],32)||!["intentSha256","sourceTreeSha256","recordSha256","artifactTreeSha256"].iter().all(|k|hex(&r[*k],64))||r["nodeSha256"]!=NODE||r["runnerSha256"]!=RUNNER||r["compilerTreeSha256"]!=COMPILER||r["ownerApprovedRecordedOperation"]!=true||r["approvalConsumed"]!=true||!int(&r["durationMs"],0,300000){return Err(INVALID);}
 let n=r["diagnosticCount"].as_u64().ok_or(INVALID)?;
 let ds=r["diagnostics"].as_array().ok_or(INVALID)?;
 if n>128||ds.len()!=n.min(MAX_DIAGNOSTICS as u64)as usize||r["diagnosticsTruncated"]!=json!(n>MAX_DIAGNOSTICS as u64){return Err(INVALID);}
 for d in ds{
  if !exact(d,&["code","category","path","line"])||!int(&d["code"],0,9007199254740991)||!int(&d["category"],0,3)||
   !(d["path"].is_null()&&d["line"].is_null()||d["path"].as_str().is_some_and(diagnostic_path)&&(d["line"].is_null()||int(&d["line"],1,9007199254740991))){return Err(INVALID);}
 }
 match r["buildStatus"].as_str(){
  Some("PASS"|"FAIL")=>{
   if r["exitCode"]!=if r["buildStatus"]=="PASS"{json!(0)}else{json!(2)}||!int(&r["sourceFiles"],0,12000)||!int(&r["emittedFiles"],0,5000)||!int(&r["emittedBytes"],0,24*1024*1024)||r["buildStatus"]=="PASS"&&(r["sourceFiles"]==0||r["emittedFiles"]==0||ds.iter().any(|d|d["category"]==1)){return Err(INVALID);}
  },
  Some("START_DENIED"|"TIMED_OUT"|"LIMIT_EXCEEDED"|"PROCESS_FAILED")=>{
   if !["sourceFiles","emittedFiles","emittedBytes"].iter().all(|k|r[*k].is_null())||n!=0{return Err(INVALID);}
   if r["buildStatus"]=="PROCESS_FAILED"{if !int(&r["exitCode"],1,u32::MAX as u64)||r["exitCode"]==2{return Err(INVALID);}}else if !r["exitCode"].is_null(){return Err(INVALID);}
  },
  _=>return Err(INVALID)
 }
 Ok(())
}
pub(crate) fn display(v:&Value)->Result<String,&'static str>{
 validate_receipt(v)?;
 let s=match v["lookupStatus"].as_str(){
  Some("ABSENT")=>"Native fixed-build status: ABSENT. No operation is recorded for the exact pinned intent. No build was started by this read.".to_owned(),
  Some("UNAVAILABLE")=>"Native fixed-build status: UNAVAILABLE. The required owner-pinned scope is unavailable. No build result or execution authority is established.".to_owned(),
  Some("RECONCILIATION_REQUIRED")=>"Native fixed-build status: RECONCILIATION_REQUIRED. Exact operation integrity could not be verified. Do not retry or infer a result.".to_owned(),
  Some("TERMINAL")=>{
   let r=&v["result"];
   let mut s=format!("Recorded isolated compiler outcome: {}\nNative fixed-build receipt lookup: PASS\nOperation: {}\nExit code: {}\nSource/declaration files: {}\nEmitted JavaScript files: {}\nEmitted bytes: {}\nDiagnostic count: {}\nIntent SHA-256: {}\nSource tree SHA-256: {}\nArtifact tree SHA-256: {}\nReceipt record SHA-256: {}\nRecorded approval was consumed for this operation only.",
    r["buildStatus"].as_str().unwrap_or("UNKNOWN"),r["operationId"].as_str().unwrap_or(""),r["exitCode"],r["sourceFiles"],r["emittedFiles"],r["emittedBytes"],r["diagnosticCount"],r["intentSha256"].as_str().unwrap_or(""),r["sourceTreeSha256"].as_str().unwrap_or(""),r["artifactTreeSha256"].as_str().unwrap_or(""),r["recordSha256"].as_str().unwrap_or(""));
   if let Some(ds)=r["diagnostics"].as_array(){for d in ds{s.push_str(&format!("\nDiagnostic {} category {} at {}:{}",d["code"],d["category"],d["path"].as_str().unwrap_or("redacted"),d["line"]));}}
   if r["diagnosticsTruncated"]==true{s.push_str("\nDiagnostic list bounded to 16 entries.");}
   s.push_str("\nRead-only verification of an isolated TypeScript compiler receipt, not a runnable application, owner authorization for a new build, or production promotion.");
   s
  },
  _=>return Err(INVALID)
 };
 Ok(s)
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn invalid_status_or_claim_denied(){
  for mut v in [unavailable(),uncertain(),envelope("PASS","ABSENT",None,Value::Null)]{
   assert!(validate_receipt(&v).is_ok());v["receiptVerified"]=true.into();assert!(validate_receipt(&v).is_err());
  }
 }
 #[test]fn diagnostic_paths_do_not_expose_dependencies_or_secret_names(){
  assert!(diagnostic_path("apps/campaign-helper-desktop/src/App.tsx"));
  for p in ["node_modules/a/a.d.ts","C:/Users/a/secret.ts","apps/campaign-helper-desktop/src/.env.ts","apps/campaign-helper-desktop/src/credentials.ts","apps/campaign-helper-desktop/src/../x.ts"]{assert!(!diagnostic_path(p),"{p}");}
 }
}
