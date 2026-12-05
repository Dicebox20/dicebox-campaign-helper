//! Owner-side enrollment preparation, called only by the native owner action; not a model tool.
//! Only an independently verified owner-facing enrollment action may call this.
//! A receipt prepares a grant request; it does not enroll, authorize or send it.
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{fs,io::{Read,Write},path::{Path,PathBuf}};
const DENIED:&str="DCH_CONTEXT_ENROLLMENT_DENIED";
const SERVICE:&str="com.dicebox.campaign-helper.bridge-context";
const MAX:usize=16_384;
pub(crate) fn hash(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
fn id(s:&str)->bool{!s.is_empty()&&s.len()<=128&&s.as_bytes()[0].is_ascii_alphanumeric()&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._:-".contains(&b))}
fn field<'a>(v:&'a Value,k:&str)->Result<&'a str,&'static str>{v[k].as_str().ok_or(DENIED)}
fn exact(v:&Value,k:&[&str])->bool{v.as_object().is_some_and(|o|o.len()==k.len()&&k.iter().all(|x|o.contains_key(*x)))}
fn valid_token(b:&[u8])->bool{b.len()==71&&b.starts_with(b"dchctx_")&&b[7..].iter().all(|x|x.is_ascii_digit()||(b'a'..=b'f').contains(x))}
pub(crate) fn validate_intent(v:&Value)->Result<(),&'static str>{
 if !exact(v,&["schemaVersion","projectKey","expectedVersion","operationId","grantId","principal","taskIds","ttlSeconds","authorityReference"])||v["schemaVersion"]!="dch.context-enrollment-intent.v1"{return Err(DENIED);}
 for k in ["projectKey","operationId","grantId"]{if !id(field(v,k)?){return Err(DENIED);}}
 let p=&v["principal"];
 if !exact(p,&["platform","projectId","conversationId","actorId"])||p["platform"]!="other"||p["projectId"]!=v["projectKey"]||p["actorId"]!="dch-context-reader"{return Err(DENIED);}
 let installation=field(p,"conversationId")?;
 if installation.len()!=44||!installation.starts_with("dch-install-")||!installation.as_bytes()[12..].iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b)){return Err(DENIED);}
 if !v["expectedVersion"].as_u64().is_some_and(|n|(1..=9_007_199_254_740_991).contains(&n))||
 !v["ttlSeconds"].as_u64().is_some_and(|n|(60..=86400).contains(&n)){return Err(DENIED);}
 let a=field(v,"authorityReference")?;
 if a.trim()!=a||a.is_empty()||a.chars().count()>500{return Err(DENIED);}
 let tasks=v["taskIds"].as_array().ok_or(DENIED)?;
 if tasks.is_empty()||tasks.len()>16{return Err(DENIED);}
 let mut prior="";
 for t in tasks{let t=t.as_str().ok_or(DENIED)?;if !id(t)||t<=prior{return Err(DENIED);}prior=t;}
 Ok(())
}
fn normal(m:&fs::Metadata)->bool{
 if m.file_type().is_symlink(){return false;}
 #[cfg(windows)]{use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return false;}}
 true
}
pub(crate) fn regular_dir(p:&Path)->Result<(),&'static str>{let m=fs::symlink_metadata(p).map_err(|_|DENIED)?;if !m.is_dir()||!normal(&m){return Err(DENIED);}Ok(())}
pub(crate) fn read(p:&Path)->Result<Option<Vec<u8>>,&'static str>{
 let m=match fs::symlink_metadata(p){Ok(m)=>m,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),Err(_)=>return Err(DENIED)};
 if !m.is_file()||!normal(&m)||m.len()>MAX as u64{return Err(DENIED);}
 let mut o=fs::OpenOptions::new();o.read(true);
 #[cfg(windows)]{use std::os::windows::fs::OpenOptionsExt;o.custom_flags(0x00200000);}
 let f=o.open(p).map_err(|_|DENIED)?;let m=f.metadata().map_err(|_|DENIED)?;
 if !m.is_file()||!normal(&m)||m.len()>MAX as u64{return Err(DENIED);}
 let mut b=Vec::new();f.take((MAX+1)as u64).read_to_end(&mut b).map_err(|_|DENIED)?;
 if b.len()>MAX{return Err(DENIED);}Ok(Some(b))
}
fn write_new(p:&Path,b:&[u8])->Result<(),&'static str>{
 if b.len()>MAX{return Err(DENIED);}
 let mut f=fs::OpenOptions::new().write(true).create_new(true).open(p).map_err(|_|DENIED)?;
 f.write_all(b).map_err(|_|DENIED)?;f.sync_all().map_err(|_|DENIED)
}
struct Lock{path:PathBuf,marker:Vec<u8>}
impl Drop for Lock{fn drop(&mut self){if read(&self.path).ok().flatten().as_deref()==Some(self.marker.as_slice()){let _=fs::remove_file(&self.path);}}}
fn random_hex(n:usize)->Result<String,&'static str>{
 let mut b=vec![0u8;n];getrandom::fill(&mut b).map_err(|_|DENIED)?;
 let s=b.iter().map(|x|format!("{:02x}",x)).collect::<String>();b.fill(0);Ok(s)
}
trait Vault{fn get(&self,slot:&str)->Result<Option<Vec<u8>>,&'static str>;fn put(&self,slot:&str,token:&[u8])->Result<(),&'static str>;}
struct OsVault{service:&'static str}
impl Vault for OsVault{
 fn get(&self,slot:&str)->Result<Option<Vec<u8>>,&'static str>{
  let e=keyring::v1::Entry::new(self.service,slot).map_err(|_|DENIED)?;
  match e.get_password(){Ok(x)=>Ok(Some(x.into_bytes())),Err(keyring::v1::Error::NoEntry)=>Ok(None),Err(_)=>Err(DENIED)}
 }
 fn put(&self,slot:&str,token:&[u8])->Result<(),&'static str>{
  if self.get(slot)?.is_some(){return Err(DENIED);}
  let e=keyring::v1::Entry::new(self.service,slot).map_err(|_|DENIED)?;
  e.set_password(std::str::from_utf8(token).map_err(|_|DENIED)?).map_err(|_|DENIED)
 }
}
// Trusted native caller supplies the fixed app-owned enrollment directory and
// verified owner intent. No public command, model, HTTP or arbitrary-file hook.
fn prepare(root:&Path,intent:&Value,vault:&impl Vault)->Result<Value,&'static str>{
 validate_intent(intent)?;
 regular_dir(root)?;
 let root=root.canonicalize().map_err(|_|DENIED)?;
 let grant=field(intent,"grantId")?;
 let dir=root.join(hash(grant.as_bytes()));
 match fs::create_dir(&dir){Ok(())=>{},Err(e)if e.kind()==std::io::ErrorKind::AlreadyExists=>{},Err(_)=>return Err(DENIED)}
 regular_dir(&dir)?;
 if dir.canonicalize().map_err(|_|DENIED)?.parent()!=Some(root.as_path()){return Err(DENIED);}
 let lock=dir.join("prepare.lock");
 let marker=random_hex(16)?.into_bytes();write_new(&lock,&marker)?;let _lock=Lock{path:lock,marker};
 let intent_path=dir.join("intent.json");let receipt_path=dir.join("receipt.json");
 let bytes=serde_json::to_vec(intent).map_err(|_|DENIED)?;
 let known=read(&intent_path)?;
 let prior=read(&receipt_path)?;
 let mut current=vault.get(grant)?;
 if let Some(ref b)=current{if !valid_token(b){if let Some(x)=&mut current{x.fill(0);}return Err(DENIED);}}
 match known{
  Some(ref b) if b!=&bytes=>{if let Some(x)=&mut current{x.fill(0);}return Err(DENIED);},
  Some(_)=>{},
  None=>{
   if current.is_some()||prior.is_some(){if let Some(x)=&mut current{x.fill(0);}return Err(DENIED);}
   write_new(&intent_path,&bytes)?;
  }
 }
 if current.is_none(){
  if prior.is_some(){return Err(DENIED);} // Never regenerate a previously published digest.
  let mut token=format!("dchctx_{}",random_hex(32)?).into_bytes();
  let write=vault.put(grant,&token);let expected=hash(&token);token.fill(0);write?;
  current=vault.get(grant)?;
  if !current.as_ref().is_some_and(|b|valid_token(b)&&hash(b)==expected){
   if let Some(x)=&mut current{x.fill(0);}return Err(DENIED);
  }
 }
 let mut token=current.ok_or(DENIED)?;let digest=hash(&token);token.fill(0);
 let mut request=intent.clone();let o=request.as_object_mut().ok_or(DENIED)?;
 o.remove("schemaVersion");o.insert("tokenSha256".into(),digest.into());
 let receipt=json!({"schemaVersion":"dch.context-enrollment-preparation.v1","status":"PREPARED_NOT_GRANTED",
  "intentSha256":hash(&bytes),"credentialStoredInOsVault":true,"rawCredentialReturned":false,
  "grantRecorded":false,"foremanAuthorityGranted":false,"noMessageSent":true,"grantRequest":request});
 let r=serde_json::to_vec(&receipt).map_err(|_|DENIED)?;
 if let Some(prior)=prior{if prior!=r{return Err(DENIED);}}else{write_new(&receipt_path,&r)?;}
 Ok(receipt)
}
#[allow(dead_code)]
pub(crate) fn prepare_owner_enrollment(root:&Path,intent:&Value)->Result<Value,&'static str>{
 prepare(root,intent,&OsVault{service:SERVICE})
}
#[cfg(test)]
mod tests{
 use super::*;
 use std::{cell::RefCell,collections::HashMap};
 #[derive(Default)]struct MemoryVault{values:RefCell<HashMap<String,Vec<u8>>>,writes:RefCell<u32>}
 impl Vault for MemoryVault{
  fn get(&self,s:&str)->Result<Option<Vec<u8>>,&'static str>{Ok(self.values.borrow().get(s).cloned())}
  fn put(&self,s:&str,b:&[u8])->Result<(),&'static str>{if self.values.borrow().contains_key(s){return Err(DENIED);}self.values.borrow_mut().insert(s.into(),b.to_vec());*self.writes.borrow_mut()+=1;Ok(())}
 }
 struct Dir(PathBuf);impl Drop for Dir{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
 fn temp()->Dir{let p=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("synthetic-enroll-{}",random_hex(8).unwrap()));fs::create_dir(&p).unwrap();Dir(p)}
 fn intent()->Value{json!({"schemaVersion":"dch.context-enrollment-intent.v1","projectKey":"synthetic-project","expectedVersion":2,"operationId":"issue","grantId":"synthetic-grant","principal":{"platform":"other","projectId":"synthetic-project","conversationId":format!("dch-install-{}","a".repeat(32)),"actorId":"dch-context-reader"},"taskIds":["task-a","task-b"],"ttlSeconds":120,"authorityReference":"Synthetic owner action"})}
 #[test]fn exact_resume_preserves_one_credential(){let d=temp();let v=MemoryVault::default();let i=intent();let a=prepare(&d.0,&i,&v).unwrap();let b=prepare(&d.0,&i,&v).unwrap();assert_eq!(a,b);assert_eq!(*v.writes.borrow(),1);let secret=v.get("synthetic-grant").unwrap().unwrap();assert!(!a.to_string().contains(std::str::from_utf8(&secret).unwrap()));assert_eq!(a["status"],"PREPARED_NOT_GRANTED");assert_eq!(a["grantRecorded"],false);}
 #[test]fn different_intent_same_grant_denied(){let d=temp();let v=MemoryVault::default();let mut i=intent();prepare(&d.0,&i,&v).unwrap();i["ttlSeconds"]=360.into();assert!(prepare(&d.0,&i,&v).is_err());assert_eq!(*v.writes.borrow(),1);}
 #[test]fn existing_unknown_credential_never_overwritten(){let d=temp();let v=MemoryVault::default();v.put("synthetic-grant",format!("dchctx_{}","b".repeat(64)).as_bytes()).unwrap();assert!(prepare(&d.0,&intent(),&v).is_err());assert_eq!(*v.writes.borrow(),1);}
 #[test]fn missing_credential_after_receipt_never_regenerated(){let d=temp();let v=MemoryVault::default();let i=intent();prepare(&d.0,&i,&v).unwrap();v.values.borrow_mut().remove("synthetic-grant");assert!(prepare(&d.0,&i,&v).is_err());assert_eq!(*v.writes.borrow(),1);}
 #[test]fn resume_after_intent_and_credential_before_receipt(){let d=temp();let v=MemoryVault::default();let i=intent();let g=d.0.join(hash(b"synthetic-grant"));fs::create_dir(&g).unwrap();write_new(&g.join("intent.json"),&serde_json::to_vec(&i).unwrap()).unwrap();v.put("synthetic-grant",format!("dchctx_{}","b".repeat(64)).as_bytes()).unwrap();let r=prepare(&d.0,&i,&v).unwrap();assert_eq!(*v.writes.borrow(),1);assert_eq!(r["grantRequest"]["tokenSha256"],hash(format!("dchctx_{}","b".repeat(64)).as_bytes()));}
 #[test]fn unknown_lock_never_stolen(){let d=temp();let v=MemoryVault::default();let i=intent();let g=d.0.join(hash(b"synthetic-grant"));fs::create_dir(&g).unwrap();write_new(&g.join("prepare.lock"),b"existing").unwrap();assert!(prepare(&d.0,&i,&v).is_err());assert_eq!(read(&g.join("prepare.lock")).unwrap().unwrap(),b"existing");}
 #[test]fn denies_native_chat_identity_extra_fields_and_unsorted_scope(){let d=temp();let v=MemoryVault::default();let mut i=intent();i["principal"]["platform"]="chatgpt".into();assert!(prepare(&d.0,&i,&v).is_err());let mut i=intent();i["taskIds"]=json!(["task-b","task-a"]);assert!(prepare(&d.0,&i,&v).is_err());let mut i=intent();i["token"]="private".into();assert!(prepare(&d.0,&i,&v).is_err());}
 #[test]#[ignore="explicit synthetic Windows credential entry only; never real DCH slot"]
 fn synthetic_os_vault_prepare_and_cleanup(){
  let d=temp();let mut i=intent();let slot=format!("synthetic-{}",random_hex(12).unwrap());i["grantId"]=slot.clone().into();
  let service="com.dicebox.campaign-helper.bridge-context.synthetic.t115";
  let e=keyring::v1::Entry::new(service,&slot).unwrap();
  assert!(matches!(e.get_password(),Err(keyring::v1::Error::NoEntry)));
  struct Cleanup(keyring::v1::Entry);impl Drop for Cleanup{fn drop(&mut self){let _=self.0.delete_credential();}}
  let guard=Cleanup(e);
  let v=OsVault{service};let a=prepare(&d.0,&i,&v).unwrap();let b=prepare(&d.0,&i,&v).unwrap();assert_eq!(a,b);
  assert_eq!(a["rawCredentialReturned"],false);guard.0.delete_credential().unwrap();
  assert!(matches!(guard.0.get_password(),Err(keyring::v1::Error::NoEntry)));
 }
}
