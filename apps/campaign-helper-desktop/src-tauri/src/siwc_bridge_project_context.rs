//! Scoped DCH application context. Separate credential, fixed local route, no
//! caller/project/task selectors from a model. Recorded text is lower trust.
use serde_json::Value;
use sha2::{Digest,Sha256};
use crate::siwc_bridge_local_status::{authenticated_get,LocalRoute};
const DENIED:&str="DCH_SCOPED_CONTEXT_DENIED";
pub(crate) const TOOL:&str="bridge_project_context";
const OP:&str="dicebox.development.bridge-project-context";
const SERVER_SOURCE:&str="scoped-local-bridge-project-registry";
const NATIVE_SOURCE:&str="native-owner-enrolled-loopback-bridge-context";
const CREDENTIAL_SERVICE:&str="com.dicebox.campaign-helper.bridge-context";
const MAX_SAFE:u64=9_007_199_254_740_991;
#[derive(Clone)]
struct Scope{grant:String,project:String,tasks:Vec<String>,pid:u32,created:u64}
fn id(s:&str)->bool{
 !s.is_empty()&&s.len()<=128&&s.as_bytes()[0].is_ascii_alphanumeric()&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._:-".contains(&b))
}
fn scope()->Result<Scope,&'static str>{
 crate::siwc_workspace_edits::workspace_root().map_err(|_|DENIED)?;
 if std::env::var("DCH_BRIDGE_CONTEXT_READONLY").as_deref()!=Ok("enabled"){return Err(DENIED);}
 let get=|k|std::env::var(k).map_err(|_|DENIED);
 let grant=get("DCH_BRIDGE_CONTEXT_GRANT")?;
 let project=get("DCH_BRIDGE_CONTEXT_PROJECT")?;
 let mut tasks:Vec<String>=get("DCH_BRIDGE_CONTEXT_TASKS")?.split(',').map(str::to_owned).collect();
 if !id(&grant)||!id(&project)||tasks.is_empty()||tasks.len()>16||tasks.iter().any(|t|!id(t)){return Err(DENIED);}
 tasks.sort();if tasks.windows(2).any(|x|x[0]==x[1]){return Err(DENIED);}
 let pid=get("DCH_BRIDGE_CONTEXT_PEER_PID")?.parse::<u32>().map_err(|_|DENIED)?;
 let created=get("DCH_BRIDGE_CONTEXT_PEER_CREATED")?.parse::<u64>().map_err(|_|DENIED)?;
 if pid==0||created==0{return Err(DENIED);}
 Ok(Scope{grant,project,tasks,pid,created})
}
pub(crate) fn check_enrollment()->Result<(),&'static str>{scope().map(|_|())}
fn credential(grant:&str)->Result<Vec<u8>,&'static str>{
 if !id(grant){return Err(DENIED);}
 let entry=keyring::v1::Entry::new(CREDENTIAL_SERVICE,grant).map_err(|_|DENIED)?;
 let mut bytes=entry.get_password().map_err(|_|DENIED)?.into_bytes();
 if !valid_token(&bytes){bytes.fill(0);return Err(DENIED);}
 Ok(bytes)
}
fn valid_token(b:&[u8])->bool{
 b.len()==71&&b.starts_with(b"dchctx_")&&b[7..].iter().all(|x|x.is_ascii_digit()||(b'a'..=b'f').contains(x))
}
fn exact(v:&Value,keys:&[&str])->bool{v.as_object().is_some_and(|o|o.len()==keys.len()&&keys.iter().all(|k|o.contains_key(*k)))}
fn safe_int(v:&Value,min:u64,max:u64)->bool{v.as_u64().is_some_and(|n|(min..=max).contains(&n))}
fn canonical(v:&Value)->Result<String,&'static str>{
 match v{
  Value::Object(o)=>{
   let mut keys:Vec<_>=o.keys().collect();keys.sort();
   let mut entries=Vec::with_capacity(keys.len());
   for k in keys{entries.push(format!("{}:{}",serde_json::to_string(k).map_err(|_|DENIED)?,canonical(&o[k])?));}
   Ok(format!("{{{}}}",entries.join(",")))
  },
  Value::Array(a)=>{let parts=a.iter().map(canonical).collect::<Result<Vec<_>,_>>()?;Ok(format!("[{}]",parts.join(",")))},
  _=>serde_json::to_string(v).map_err(|_|DENIED)
 }
}
fn validate_server(v:&Value,s:&Scope)->Result<(),&'static str>{
 let keys=["schemaVersion","operation","status","source","grantId","projectKey","projectVersion","snapshotSequence",
  "access","tasks","recordedClaimsOnly","untrustedText","noMessageBodies","noWrite","noShell","noSend","foremanAuthorityGranted","partnerDeliveryVerified","contextSha256"];
 if !exact(v,&keys)||v["schemaVersion"]!="dch.bridge-context.v1"||v["operation"]!=OP||v["status"]!="PASS"||
  v["source"]!=SERVER_SOURCE||v["grantId"]!=s.grant||v["projectKey"]!=s.project||
  !safe_int(&v["projectVersion"],1,MAX_SAFE)||!safe_int(&v["snapshotSequence"],1,MAX_SAFE)||v["access"]!="reader"||
  ["recordedClaimsOnly","untrustedText","noMessageBodies","noWrite","noShell","noSend"].iter().any(|k|v[*k]!=true)||
  ["foremanAuthorityGranted","partnerDeliveryVerified"].iter().any(|k|v[*k]!=false){return Err(DENIED);}
 let tasks=v["tasks"].as_array().ok_or(DENIED)?;
 if tasks.len()!=s.tasks.len(){return Err(DENIED);}
 for (t,id) in tasks.iter().zip(&s.tasks){
  if !exact(t,&["taskId","title","status","hasBlocker","evidenceCount"])||t["taskId"]!=*id||
   !t["title"].as_str().is_some_and(|x|!x.is_empty()&&x.chars().count()<=240)||
   !matches!(t["status"].as_str(),Some("planned"|"in_progress"|"blocked"|"implemented"|"verified"|"completed"))||
   !t["hasBlocker"].is_boolean()||!safe_int(&t["evidenceCount"],0,50){return Err(DENIED);}
 }
 let mut copy=v.clone();let digest=copy.as_object_mut().ok_or(DENIED)?.remove("contextSha256").ok_or(DENIED)?;
 if digest.as_str()!=Some(&format!("{:x}",Sha256::digest(canonical(&copy)?.as_bytes()))){return Err(DENIED);}
 Ok(())
}
fn from_server(raw:&[u8],s:&Scope)->Result<Value,&'static str>{
 let mut v:Value=serde_json::from_slice(raw).map_err(|_|DENIED)?;
 validate_server(&v,s)?;
 let o=v.as_object_mut().ok_or(DENIED)?;
 o.insert("nativeSource".into(),NATIVE_SOURCE.into());o.insert("pinnedLocalPeer".into(),true.into());o.insert("authenticatedReadCompleted".into(),true.into());
 Ok(v)
}
fn validate_native(v:&Value,s:&Scope)->Result<(),&'static str>{
 let mut v=v.clone();let o=v.as_object_mut().ok_or(DENIED)?;
 if o.remove("nativeSource")!=Some(NATIVE_SOURCE.into())||o.remove("pinnedLocalPeer")!=Some(true.into())||o.remove("authenticatedReadCompleted")!=Some(true.into()){return Err(DENIED);}
 validate_server(&v,s)
}
pub(crate) fn validate_receipt(v:&Value)->Result<(),&'static str>{validate_native(v,&scope()?)}
pub(crate) fn inspect()->Result<Value,&'static str>{
 let s=scope()?;
 let raw=authenticated_get(LocalRoute::ProjectContext,s.pid,s.created,||credential(&s.grant)).map_err(|_|DENIED)?;
 from_server(&raw,&s)
}
#[cfg(test)]
mod tests{
 use super::*;
 use serde_json::json;
 fn scope_test()->Scope{Scope{grant:"synthetic-grant".into(),project:"synthetic-project".into(),tasks:vec!["task-a".into(),"task-b".into()],pid:1,created:1}}
 fn sign(mut v:Value)->Value{v.as_object_mut().unwrap().remove("contextSha256");v["contextSha256"]=format!("{:x}",Sha256::digest(canonical(&v).unwrap().as_bytes())).into();v}
 fn body()->Value{sign(json!({"schemaVersion":"dch.bridge-context.v1","operation":OP,"status":"PASS","source":SERVER_SOURCE,
 "grantId":"synthetic-grant","projectKey":"synthetic-project","projectVersion":2,"snapshotSequence":2,"access":"reader",
 "tasks":[{"taskId":"task-a","title":"Allowed task \u{2013} \u{4f8b}","status":"in_progress","hasBlocker":false,"evidenceCount":1},
 {"taskId":"task-b","title":"Blocked task","status":"blocked","hasBlocker":true,"evidenceCount":0}],
 "recordedClaimsOnly":true,"untrustedText":true,"noMessageBodies":true,"noWrite":true,"noShell":true,"noSend":true,
 "foremanAuthorityGranted":false,"partnerDeliveryVerified":false}))}
 #[test]fn accepts_exact_scoped_receipt_and_native_flags(){let s=scope_test();let v=from_server(body().to_string().as_bytes(),&s).unwrap();assert!(validate_native(&v,&s).is_ok());}
 #[test]fn rejects_wrong_grant_project_and_task_even_if_resigned(){let s=scope_test();for k in ["grantId","projectKey"]{let mut v=body();v[k]="other".into();assert!(validate_server(&sign(v),&s).is_err());}let mut v=body();v["tasks"][0]["taskId"]="other".into();assert!(validate_server(&sign(v),&s).is_err());}
 #[test]fn rejects_extra_fields_and_incorrect_authority(){let s=scope_test();for k in ["foremanAuthorityGranted","partnerDeliveryVerified"]{let mut v=body();v[k]=true.into();assert!(validate_server(&sign(v),&s).is_err());}let mut v=body();v["privateMessage"]="hidden".into();assert!(validate_server(&sign(v),&s).is_err());}
 #[test]fn rejects_tampered_digest(){let mut v=body();v["tasks"][0]["title"]="different".into();assert!(validate_server(&v,&scope_test()).is_err());}
 #[test]fn rejects_missing_duplicate_reordered_tasks(){let s=scope_test();let mut v=body();v["tasks"].as_array_mut().unwrap().reverse();assert!(validate_server(&sign(v),&s).is_err());let mut v=body();v["tasks"].as_array_mut().unwrap().pop();assert!(validate_server(&sign(v),&s).is_err());}
 #[test]fn rejects_oversized_and_invalid_metadata(){let s=scope_test();let mut v=body();v["tasks"][0]["title"]="x".repeat(241).into();assert!(validate_server(&sign(v),&s).is_err());let mut v=body();v["snapshotSequence"]=json!(MAX_SAFE+1);assert!(validate_server(&sign(v),&s).is_err());}
 #[test]fn rejects_broad_credential_and_invalid_scoped_prefix(){assert!(valid_token(format!("dchctx_{}","a".repeat(64)).as_bytes()));assert!(!valid_token("a".repeat(64).as_bytes()));assert!(!valid_token(format!("dchctx_{}","A".repeat(64)).as_bytes()));}
 #[test]fn rejects_forged_native_source(){let s=scope_test();let mut v=from_server(body().to_string().as_bytes(),&s).unwrap();v["pinnedLocalPeer"]=false.into();assert!(validate_native(&v,&s).is_err());}
 #[test]#[ignore="requires exact synthetic Node test server; never production"]
 fn synthetic_cross_language(){
  use std::io::Read;
  let port=std::env::var("T115_SYNTHETIC_PORT").unwrap().parse::<u16>().unwrap();
  assert_ne!(port,39471);
  let mut s=scope_test();s.pid=std::env::var("T115_SYNTHETIC_PID").unwrap().parse().unwrap();s.created=std::env::var("T115_SYNTHETIC_CREATED").unwrap().parse().unwrap();
  let mut secret=Vec::new();std::io::stdin().take(72).read_to_end(&mut secret).unwrap();assert!(valid_token(&secret));
  let raw=crate::siwc_bridge_local_status::synthetic_get(port,LocalRoute::ProjectContext,s.pid,s.created,||Ok(secret)).unwrap();
  let v=from_server(&raw,&s).unwrap();validate_native(&v,&s).unwrap();
  assert_eq!(v["tasks"][0]["title"],"Allowed task \u{2013} \u{4f8b}");
  println!("T115_SYNTHETIC_NATIVE_HTTP_AND_CANONICAL_DIGEST_PASS");
 }
}
