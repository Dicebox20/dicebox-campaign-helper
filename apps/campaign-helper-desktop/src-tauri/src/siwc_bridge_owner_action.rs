//! Owner-facing enrollment preparation; not an assistant tool or grant issuer.
//! Native opt-in and exact intent pin are established outside the webview.
use serde_json::{json,Value};
use std::{path::{Path,PathBuf},sync::atomic::{AtomicBool,Ordering}};
use tauri::Manager;
use crate::siwc_bridge_context_enrollment as enrollment;
const DENIED:&str="DCH_CONTEXT_OWNER_PREPARATION_DENIED";
const BUSY:&str="DCH_CONTEXT_OWNER_PREPARATION_BUSY";
const ROOT_NAME:&str="bridge-context-enrollment";
const INTENT_NAME:&str="owner-intent.json";
static ACTIVE:AtomicBool=AtomicBool::new(false);
struct BusyGuard;
impl BusyGuard{
 fn enter()->Result<Self,&'static str>{ACTIVE.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).map(|_|Self).map_err(|_|BUSY)}
}
impl Drop for BusyGuard{fn drop(&mut self){ACTIVE.store(false,Ordering::Release);}}
#[derive(Clone)]
struct PinnedIntent{root:PathBuf,sha256:String,value:Value}
fn valid_sha(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn exact_dir_tree(root:&Path)->Result<(),&'static str>{
 if !root.is_absolute(){return Err(DENIED);}
 for p in root.ancestors(){enrollment::regular_dir(p).map_err(|_|DENIED)?;}
 Ok(())
}
fn review_message(v:&Value)->Result<String,&'static str>{
 enrollment::validate_intent(v).map_err(|_|DENIED)?;
 let text=|k:&str|v[k].as_str().ok_or(DENIED);
 let reference=text("authorityReference")?;
 // Native modal must show the entire literal authority reference and task set.
 // Exclude invisible/control/bidi text and reject oversized review, never truncate.
 if reference.len()>180||!reference.bytes().all(|b|(0x20..=0x7e).contains(&b)){return Err(DENIED);}
 let p=&v["principal"];
 let tasks=v["taskIds"].as_array().ok_or(DENIED)?.iter().map(|x|x.as_str().ok_or(DENIED)).collect::<Result<Vec<_>,_>>()?;
 let msg=format!("Prepare one read-only DCH Bridge credential?\n\nProject: {}\nRegistry version: {}\nGrant ID: {}\nOperation ID: {}\nApplication reader: {}\nLifetime after grant issue: {} seconds\nOwner reference: {}\n\nExact permitted tasks:\n{}\n\nThis stores a new or previously prepared credential in Windows Credential Manager. It returns ONLY a digest and grant request for the registry administrator. It does NOT grant access, send a message, or authorize Foreman work.\n\nChoose No unless you approved this exact scope.",
 text("projectKey")?,v["expectedVersion"],text("grantId")?,text("operationId")?,p["conversationId"].as_str().ok_or(DENIED)?,v["ttlSeconds"],reference,tasks.join("\n"));
 if msg.encode_utf16().count()>2300{return Err(DENIED);}
 Ok(msg)
}
fn load_pinned(root:&Path,pin:&str)->Result<PinnedIntent,&'static str>{
 if !valid_sha(pin){return Err(DENIED);}
 exact_dir_tree(root)?;
 let root=root.canonicalize().map_err(|_|DENIED)?;
 let raw=enrollment::read(&root.join(INTENT_NAME)).map_err(|_|DENIED)?.ok_or(DENIED)?;
 if enrollment::hash(&raw)!=pin{return Err(DENIED);}
 let value:Value=serde_json::from_slice(&raw).map_err(|_|DENIED)?;
 // Canonical compact JSON disallows duplicate keys, BOM, whitespace ambiguity.
 if serde_json::to_vec(&value).map_err(|_|DENIED)?!=raw{return Err(DENIED);}
 review_message(&value)?;
 Ok(PinnedIntent{root,sha256:pin.to_owned(),value})
}
fn prepare_after_review<F,R,P>(first:PinnedIntent,confirm:F,reload:R,prepare:P)->Result<Value,&'static str>
where F:FnOnce(&str)->Result<bool,&'static str>,R:FnOnce()->Result<PinnedIntent,&'static str>,P:FnOnce(&Path,&Value)->Result<Value,&'static str>{
 let message=review_message(&first.value)?;
 if !confirm(&message)?{
  return Ok(json!({"schemaVersion":"dch.context-enrollment-preparation.v1","status":"CANCELLED_NO_WRITE","noWrite":true,"grantRecorded":false,"noMessageSent":true}));
 }
 let second=reload()?;
 if second.root!=first.root||second.sha256!=first.sha256||second.value!=first.value{return Err(DENIED);}
 prepare(&second.root,&second.value)
}
fn owner_intent(window:&tauri::WebviewWindow)->Result<PinnedIntent,&'static str>{
 if window.label()!="main"||std::env::var("DCH_BRIDGE_CONTEXT_PREPARATION").as_deref()!=Ok("enabled"){return Err(DENIED);}
 crate::siwc_workspace_edits::workspace_root().map_err(|_|DENIED)?;
 let pin=std::env::var("DCH_BRIDGE_CONTEXT_INTENT_SHA256").map_err(|_|DENIED)?;
 let root=window.app_handle().path().app_local_data_dir().map_err(|_|DENIED)?.join(ROOT_NAME);
 load_pinned(&root,&pin)
}
#[cfg(windows)]
fn native_confirmation(window:&tauri::WebviewWindow,message:&str)->Result<bool,&'static str>{
 if !window.is_visible().map_err(|_|DENIED)?||!window.is_focused().map_err(|_|DENIED)?{return Err(DENIED);}
 let hwnd=window.hwnd().map_err(|_|DENIED)?;
 if hwnd.0.is_null(){return Err(DENIED);}
 #[link(name="user32")]
 unsafe extern "system"{
  fn MessageBoxW(hwnd:*mut std::ffi::c_void,text:*const u16,caption:*const u16,flags:u32)->i32;
 }
 let title:Vec<u16>="DiceBox Campaign Helper - Owner enrollment review".encode_utf16().chain(std::iter::once(0)).collect();
 let body:Vec<u16>=message.encode_utf16().chain(std::iter::once(0)).collect();
 // MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2. Native owner window, No default.
 let answer=unsafe{MessageBoxW(hwnd.0.cast(),body.as_ptr(),title.as_ptr(),0x0000_0004|0x0000_0030|0x0000_0100)};
 match answer{6=>Ok(true),7=>Ok(false),_=>Err(DENIED)}
}
#[cfg(not(windows))]
fn native_confirmation(_window:&tauri::WebviewWindow,_message:&str)->Result<bool,&'static str>{Err(DENIED)}
#[tauri::command]
pub(crate) fn siwc_bridge_owner_preparation_available(window:tauri::WebviewWindow)->bool{
 cfg!(windows)&&owner_intent(&window).is_ok()
}
#[tauri::command]
pub(crate) fn prepare_siwc_bridge_owner_enrollment(window:tauri::WebviewWindow)->Result<Value,String>{
 let _guard=BusyGuard::enter().map_err(str::to_owned)?;
 let first=owner_intent(&window).map_err(str::to_owned)?;
 prepare_after_review(first,|message|native_confirmation(&window,message),||owner_intent(&window),enrollment::prepare_owner_enrollment).map_err(str::to_owned)
}
#[cfg(test)]
mod tests{
 use super::*;
 use std::{cell::Cell,fs};
 fn intent()->Value{json!({"schemaVersion":"dch.context-enrollment-intent.v1","projectKey":"synthetic-project","expectedVersion":2,"operationId":"issue-once","grantId":"synthetic-grant","principal":{"platform":"other","projectId":"synthetic-project","conversationId":format!("dch-install-{}","a".repeat(32)),"actorId":"dch-context-reader"},"taskIds":["task-a","task-b"],"ttlSeconds":120,"authorityReference":"Synthetic test only"})}
 fn pinned()->PinnedIntent{let value=intent();PinnedIntent{root:PathBuf::from("synthetic"),sha256:enrollment::hash(&serde_json::to_vec(&value).unwrap()),value}}
 #[test]fn exact_scope_is_displayed_and_no_default_is_native(){let s=review_message(&intent()).unwrap();for k in ["synthetic-project","synthetic-grant","issue-once","task-a","task-b","120 seconds","Synthetic test only","does NOT grant access","Choose No"]{assert!(s.contains(k),"{k}");}}
 #[test]fn cancel_never_reloads_or_prepares(){let p=pinned();let result=prepare_after_review(p,|_|Ok(false),||panic!("no reload"),|_,_|panic!("no prepare")).unwrap();assert_eq!(result["status"],"CANCELLED_NO_WRITE");assert_eq!(result["noWrite"],true);}
 #[test]fn confirm_error_never_prepares(){assert!(prepare_after_review(pinned(),|_|Err(DENIED),||panic!("no reload"),|_,_|panic!("no prepare")).is_err());}
 #[test]fn changed_intent_after_review_is_denied(){let first=pinned();for i in 0..3{let mut second=first.clone();match i{0=>second.root=PathBuf::from("other"),1=>second.sha256="b".repeat(64),_=>second.value["ttlSeconds"]=360.into()};assert!(prepare_after_review(first.clone(),|_|Ok(true),||Ok(second),|_,_|panic!("no prepare")).is_err());}}
 #[test]fn exact_review_prepares_once(){let p=pinned();let n=Cell::new(0);let result=prepare_after_review(p.clone(),|_|Ok(true),||Ok(p.clone()),|root,value|{n.set(n.get()+1);assert_eq!(root,p.root);assert_eq!(value,&p.value);Ok(json!({"status":"PREPARED_NOT_GRANTED"}))}).unwrap();assert_eq!(n.get(),1);assert_eq!(result["status"],"PREPARED_NOT_GRANTED");}
 #[test]fn rejects_invisible_or_oversized_review_text(){let mut v=intent();for a in ["synthetic\nApprove now","synthetic\u{202e}","synthetic\u{0000}"]{v["authorityReference"]=a.into();assert!(review_message(&v).is_err());}v["authorityReference"]="x".repeat(181).into();assert!(review_message(&v).is_err());}
 #[test]fn pinned_file_must_be_canonical_and_exact(){let mut bytes=vec![0u8;16];getrandom::fill(&mut bytes).unwrap();let suffix=bytes.iter().map(|x|format!("{x:02x}")).collect::<String>();let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("t117-intent-{suffix}"));fs::create_dir(&root).unwrap();
 struct Remove(PathBuf);impl Drop for Remove{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
 let _r=Remove(root.clone());let path=root.join(INTENT_NAME);let data=serde_json::to_vec(&intent()).unwrap();fs::write(&path,&data).unwrap();let pin=enrollment::hash(&data);assert!(load_pinned(&root,&pin).is_ok());assert!(load_pinned(&root,&"a".repeat(64)).is_err());let mut changed=data;changed.push(b'\n');fs::write(&path,&changed).unwrap();assert!(load_pinned(&root,&enrollment::hash(&changed)).is_err());
 let mut duplicate=serde_json::to_vec(&intent()).unwrap();assert_eq!(duplicate.pop(),Some(b'}'));
 duplicate.extend_from_slice(br#","ttlSeconds":120}"#);fs::write(&path,&duplicate).unwrap();
 assert!(load_pinned(&root,&enrollment::hash(&duplicate)).is_err());}
 #[test]fn owner_review_helper_matches_native_canonical_intent_and_full_dialog_text(){
  let mut v=intent();v["authorityReference"]="Synthetic owner review only".into();
  assert_eq!(enrollment::hash(&serde_json::to_vec(&v).unwrap()),"9c3ab782c98af669a1c972e587274acf884292c114ac980ee424adce25f42813");
  assert_eq!(enrollment::hash(review_message(&v).unwrap().as_bytes()),"e32891eefb7f68efe93086dc13655ee674798c1723aebbe02534ee4481cb9b06");
 }
 #[test]fn rejects_oversized_exact_task_review(){
  let mut v=intent();v["taskIds"]=json!((0..16).map(|i|format!("{}{:04}","a".repeat(124),i)).collect::<Vec<_>>());
  assert!(review_message(&v).is_err());
 }
 #[test]fn native_action_busy_guard_releases(){let a=BusyGuard::enter().unwrap();assert!(BusyGuard::enter().is_err());drop(a);assert!(BusyGuard::enter().is_ok());}
}
