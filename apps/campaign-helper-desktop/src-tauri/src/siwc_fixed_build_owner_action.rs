//! Trusted owner-facing fixed-build action. No model-callable operation.
use serde_json::{json,Value};
use std::sync::atomic::{AtomicBool,Ordering};
use tauri::Manager;
use crate::siwc_fixed_build as build;
const DENIED:&str="DCH_FIXED_BUILD_OWNER_ACTION_DENIED";
static ACTIVE:AtomicBool=AtomicBool::new(false);
struct Busy;
impl Busy{fn enter()->Result<Self,&'static str>{ACTIVE.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).map(|_|Self).map_err(|_|"DCH_FIXED_BUILD_OWNER_ACTION_BUSY")}}
impl Drop for Busy{fn drop(&mut self){ACTIVE.store(false,Ordering::Release);}}
fn pinned(window:&tauri::WebviewWindow)->Result<build::PinnedBuild,&'static str>{
 if !cfg!(windows)||window.label()!="main"||std::env::var("DCH_FIXED_BUILD_EXECUTION").as_deref()!=Ok("enabled"){return Err(DENIED);}
 crate::siwc_workspace_edits::workspace_root().map_err(|_|DENIED)?;
 let pin=std::env::var("DCH_FIXED_BUILD_INTENT_SHA256").map_err(|_|DENIED)?;
 let root=window.app_handle().path().app_local_data_dir().map_err(|_|DENIED)?.join("fixed-build-execution");
 build::load(&root,&pin)
}
#[cfg(windows)]
fn confirmation(window:&tauri::WebviewWindow,message:&str)->Result<bool,&'static str>{
 if !window.is_visible().map_err(|_|DENIED)?||!window.is_focused().map_err(|_|DENIED)?||message.encode_utf16().count()>3000{return Err(DENIED);}
 let hwnd=window.hwnd().map_err(|_|DENIED)?;if hwnd.0.is_null(){return Err(DENIED);}
 #[link(name="user32")]unsafe extern "system"{fn MessageBoxW(hwnd:*mut std::ffi::c_void,text:*const u16,caption:*const u16,flags:u32)->i32;}
 let title:Vec<u16>="DiceBox Campaign Helper - Owner build review".encode_utf16().chain(Some(0)).collect();
 let body:Vec<u16>=message.encode_utf16().chain(Some(0)).collect();
 // Native main-window modal, Yes/No, warning icon, No default.
 match unsafe{MessageBoxW(hwnd.0.cast(),body.as_ptr(),title.as_ptr(),0x4|0x30|0x100)}{6=>Ok(true),7=>Ok(false),_=>Err(DENIED)}
}
#[tauri::command]
pub(crate) async fn siwc_fixed_build_owner_available(window:tauri::WebviewWindow)->bool{
 if std::env::var("DCH_FIXED_BUILD_EXECUTION").as_deref()!=Ok("enabled"){return false;}
 tauri::async_runtime::spawn_blocking(move||pinned(&window).is_ok()).await.unwrap_or(false)
}
#[tauri::command]
pub(crate) async fn lookup_siwc_fixed_build(window:tauri::WebviewWindow)->Result<Value,String>{
 tauri::async_runtime::spawn_blocking(move||{
  let p=pinned(&window).map_err(str::to_owned)?;
  Ok(build::lookup(&p).map_err(str::to_owned)?.unwrap_or(json!({"schemaVersion":"dch.fixed-build-lookup.v1","status":"ABSENT","noWrite":true})))
 }).await.map_err(|_|DENIED.to_owned())?
}
#[tauri::command]
pub(crate) async fn execute_siwc_fixed_build(window:tauri::WebviewWindow)->Result<Value,String>{
 #[cfg(windows)]{
  tauri::async_runtime::spawn_blocking(move||{
   let _busy=Busy::enter().map_err(str::to_owned)?;
   let p=pinned(&window).map_err(str::to_owned)?;
   build::execute_after_review(p,|m|confirmation(&window,m),||pinned(&window)).map_err(str::to_owned)
  }).await.map_err(|_|DENIED.to_owned())?
 }
 #[cfg(not(windows))]{let _=window;Err(DENIED.to_owned())}
}
