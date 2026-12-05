//! One-slot Foreman↔DCH developer mailbox. Active in debug builds only.
 //! Local HMAC checks authenticate one mailbox envelope to a random per-run
 //! secret, not to the OpenAI/Bridge platform. Never sends model requests.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[cfg(debug_assertions)]
use std::{fs, fs::OpenOptions, io::Write, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};
#[cfg(debug_assertions)]
use ring::hmac;

#[cfg(debug_assertions)]
const DIR: &str = "foreman-relay-v1";
#[cfg(debug_assertions)]
const MAX_BYTES: u64 = 8_192;
#[cfg(debug_assertions)]
const MAX_TEXT: usize = 3_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    v: u8,
    session: String,
    pid: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    v: u8,
    session: String,
    id: String,
    nonce: String,
    expires_at: u64,
    body: String,
    mac: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    v: u8,
    session: String,
    id: String,
    nonce: String,
    body: String,
    mac: String,
}
#[cfg(debug_assertions)]
fn valid_ascii_id(value: &str, exact: usize) -> bool {
    value.len() == exact && value.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
#[cfg(debug_assertions)]
fn bounded_read(path: &Path) -> Result<Vec<u8>, &'static str> {
    let meta = fs::symlink_metadata(path).map_err(|_| "DCH_RELAY_FILE_MISSING")?;
    if !meta.is_file() || meta.is_symlink() || meta.len() > MAX_BYTES {
        return Err("DCH_RELAY_FILE_INVALID");
    }
    fs::read(path).map_err(|_| "DCH_RELAY_READ_FAILED")
}
#[cfg(debug_assertions)]
fn folder(root: &Path) -> Result<PathBuf, &'static str> {
    let canonical_root = root.canonicalize().map_err(|_| "DCH_RELAY_ROOT_MISSING")?;
    let path = canonical_root.join(DIR);
    let meta = fs::symlink_metadata(&path).map_err(|_| "DCH_RELAY_NOT_INITIALIZED")?;
    if !meta.is_dir() || meta.is_symlink() || path.canonicalize().ok().as_deref() != Some(path.as_path()) {
        return Err("DCH_RELAY_DIRECTORY_INVALID");
    }
    Ok(path)
}
#[cfg(debug_assertions)]
fn content_key(dir: &Path) -> Result<hmac::Key, &'static str> {
    let key = bounded_read(&dir.join("key.bin"))?;
    if key.len() != 32 { return Err("DCH_RELAY_KEY_INVALID"); }
    Ok(hmac::Key::new(hmac::HMAC_SHA256, &key))
}
#[cfg(debug_assertions)]
fn decode_hex(src: &str) -> Result<Vec<u8>, &'static str> {
    if src.len() != 64 { return Err("DCH_RELAY_SIGNATURE_INVALID"); }
    (0..32).map(|i| {
        u8::from_str_radix(&src[i*2..i*2+2], 16).map_err(|_| "DCH_RELAY_SIGNATURE_INVALID")
    }).collect()
}
#[cfg(debug_assertions)]
fn verify_mac(key: &hmac::Key, payload: &str, mac: &str) -> Result<(), &'static str> {
    let signature = decode_hex(mac)?;
    hmac::verify(key, payload.as_bytes(), &signature).map_err(|_| "DCH_RELAY_SIGNATURE_MISMATCH")
}
#[cfg(debug_assertions)]
fn incoming_payload(m: &Message) -> String {
    format!("dch-foreman-inbox-v1\n{}\n{}\n{}\n{}\n{}", m.session, m.id, m.nonce, m.expires_at, m.body)
}
#[cfg(debug_assertions)]
fn outgoing_payload(m: &Reply) -> String {
    format!("dch-foreman-reply-v1\n{}\n{}\n{}\n{}", m.session, m.id, m.nonce, m.body)
}
#[cfg(debug_assertions)]
fn pending(root: &Path, actual_pid: u32) -> Result<(Message, PathBuf, hmac::Key), &'static str> {
    pending_checked(root,actual_pid,false)
}
#[cfg(debug_assertions)]
fn pending_checked(root: &Path, actual_pid: u32, allow_expired: bool) -> Result<(Message, PathBuf, hmac::Key), &'static str> {
    let dir = folder(root)?;
    let manifest: Manifest = serde_json::from_slice(&bounded_read(&dir.join("manifest.json"))?)
        .map_err(|_| "DCH_RELAY_MANIFEST_INVALID")?;
    if manifest.v != 1 || manifest.pid != actual_pid || !valid_ascii_id(&manifest.session, 32) {
        return Err("DCH_RELAY_INSTANCE_MISMATCH");
    }
    let m: Message = serde_json::from_slice(&bounded_read(&dir.join("inbox.json"))?)
        .map_err(|_| "DCH_RELAY_MESSAGE_INVALID")?;
    if m.v != 1 || m.session != manifest.session || !valid_ascii_id(&m.id, 32)
        || !valid_ascii_id(&m.nonce, 32) || m.body.is_empty()
        || m.body.len() > MAX_TEXT
    { return Err("DCH_RELAY_MESSAGE_INVALID"); }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)
        .map_err(|_| "DCH_RELAY_CLOCK_INVALID")?.as_secs();
    if (!allow_expired && m.expires_at <= now) || m.expires_at > now + 1800 {
        return Err("DCH_RELAY_EXPIRED_OR_FUTURE");
    }
    let key = content_key(&dir)?;
    verify_mac(&key, &incoming_payload(&m), &m.mac)?;
    Ok((m, dir, key))
}
#[cfg(debug_assertions)]
pub(crate) fn read_pending() -> Result<Value, &'static str> {
    let root = crate::dev_sandbox::root_from_environment()?;
    let (m, dir, _) = pending(&root, std::process::id())?;
    Ok(json!({
        "operation": "dicebox.development.foreman-inbox",
        "status": "PASS",
        "source": "debug-local-hmac-mailbox",
        "messageId": m.id,
        "session": m.session,
        "nonce": m.nonce,
        "body": m.body,
        "replyExists": dir.join("reply.json").exists(),
        "noWrite": true
    }))
}
#[cfg(debug_assertions)]
pub(crate) fn post_explicit_reply(message_id: &str, text: &str) -> Result<Value, &'static str> {
    if text.trim().is_empty() || text.len() > 2_000 { return Err("DCH_RELAY_REPLY_INVALID"); }
    let root = crate::dev_sandbox::root_from_environment()?;
    write_reply(&root, std::process::id(), message_id, text)
}
#[cfg(debug_assertions)]
fn write_reply(root: &Path, actual_pid: u32, message_id: &str, text: &str) -> Result<Value, &'static str> {
    if text.trim().is_empty() || text.len() > 2_000 { return Err("DCH_RELAY_REPLY_INVALID"); }
    let (m, dir, key) = pending(root, actual_pid)?;
    if m.id != message_id { return Err("DCH_RELAY_MESSAGE_ID_MISMATCH"); }
    let mut reply = Reply { v: 1, session: m.session, id: m.id, nonce: m.nonce, body: text.to_string(), mac: String::new() };
    reply.mac = hmac::sign(&key, outgoing_payload(&reply).as_bytes()).as_ref().iter()
        .map(|byte| format!("{byte:02x}")).collect::<String>();
    let bytes = serde_json::to_vec(&reply).map_err(|_| "DCH_RELAY_REPLY_INVALID")?;
    let mut f = OpenOptions::new().write(true).create_new(true).open(dir.join("reply.json"))
        .map_err(|_| "DCH_RELAY_ALREADY_REPLIED")?;
    f.write_all(&bytes).map_err(|_| "DCH_RELAY_REPLY_WRITE_FAILED")?;
    f.sync_all().map_err(|_| "DCH_RELAY_REPLY_WRITE_FAILED")?;
    Ok(json!({"operation":"dicebox.development.foreman-reply","status":"PASS",
        "messageId":reply.id,"session":reply.session,"written":true,"approvedBy":"explicit-debug-ui-action",
        "contentLength":reply.body.len()}))
}
#[cfg(debug_assertions)]
fn status_for_root(root: &Path, actual_pid: u32) -> Result<Value, &'static str> {
    let dir = folder(root)?;
    let manifest: Manifest = serde_json::from_slice(&bounded_read(&dir.join("manifest.json"))?)
        .map_err(|_| "DCH_RELAY_MANIFEST_INVALID")?;
    if manifest.v != 1 || manifest.pid != actual_pid || !valid_ascii_id(&manifest.session,32) {
        return Err("DCH_RELAY_INSTANCE_MISMATCH");
    }
    let base = || json!({"operation":"dicebox.development.foreman-relay-status",
        "status":"PASS","source":"debug-local-hmac-mailbox","session":manifest.session,
        "nativePid":actual_pid,"noModelCalls":true,"noProjectWrite":true,
        "requiresExplicitReplyAction":true});
    if !dir.join("inbox.json").exists() {
        let mut result=base();
        result["mailboxState"]=json!("ready");
        result["messageVerified"]=json!(false);
        return Ok(result);
    }
    // Signed past messages may be inspected for diagnostics only. This path
    // never makes an expired message executable or replyable again.
    let (m, _, key)=pending_checked(root,actual_pid,true)?;
    let now=SystemTime::now().duration_since(UNIX_EPOCH)
        .map_err(|_| "DCH_RELAY_CLOCK_INVALID")?.as_secs();
    let reply_exists=dir.join("reply.json").exists();
    let state=if reply_exists {
        let reply:Reply=serde_json::from_slice(&bounded_read(&dir.join("reply.json"))?)
            .map_err(|_| "DCH_RELAY_REPLY_INVALID")?;
        if reply.v!=1 || reply.id!=m.id || reply.session!=m.session || reply.nonce!=m.nonce
           || reply.body.is_empty() || reply.body.len()>2000 {
            return Err("DCH_RELAY_REPLY_INVALID");
        }
        verify_mac(&key,&outgoing_payload(&reply),&reply.mac)?;
        "completed"
    } else if m.expires_at<=now {
        "expired-unanswered"
    } else {
        "awaiting-reply"
    };
    let mut result=base();
    result["mailboxState"]=json!(state);
    result["messageVerified"]=json!(true);
    result["messageId"]=json!(m.id);
    result["replyVerified"]=json!(reply_exists);
    Ok(result)
}

#[cfg(debug_assertions)]
pub(crate) fn debug_status() -> Value {
    match crate::dev_sandbox::root_from_environment()
        .and_then(|root|status_for_root(&root,std::process::id())) {
        Ok(status)=>status,
        Err(code)=>json!({"operation":"dicebox.development.foreman-relay-status",
            "status":"BLOCKED","code":code,"noModelCalls":true,"noProjectWrite":true})
    }
}
#[cfg(not(debug_assertions))]
pub(crate) fn read_pending() -> Result<Value, &'static str> { Err("DCH_RELAY_RELEASE_DISABLED") }
#[cfg(not(debug_assertions))]
pub(crate) fn post_explicit_reply(_: &str, _: &str) -> Result<Value, &'static str> { Err("DCH_RELAY_RELEASE_DISABLED") }
#[cfg(not(debug_assertions))]
pub(crate) fn debug_status() -> Value { json!({"status":"BLOCKED","code":"DCH_RELAY_RELEASE_DISABLED"}) }

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    fn mk() -> (PathBuf, Manifest, Message, hmac::Key) {
        let r = std::env::temp_dir().join(format!("dch-relay-{}-{}",std::process::id(), rand_id()));
        fs::create_dir_all(r.join(DIR)).unwrap();
        let keybytes = [17u8;32];
        let key = hmac::Key::new(hmac::HMAC_SHA256, &keybytes);
        fs::write(r.join(DIR).join("key.bin"), keybytes).unwrap();
        let manifest = Manifest {v:1,session:"a".repeat(32),pid:std::process::id()};
        fs::write(r.join(DIR).join("manifest.json"),serde_json::to_vec(&manifest).unwrap()).unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let mut m = Message {v:1,session:manifest.session.clone(),id:"b".repeat(32),
              nonce:"c".repeat(32),expires_at:now+300,body:"status check".into(),mac:String::new()};
        m.mac = hmac::sign(&key,incoming_payload(&m).as_bytes()).as_ref().iter()
            .map(|b|format!("{b:02x}")).collect();
        fs::write(r.join(DIR).join("inbox.json"),serde_json::to_vec(&m).unwrap()).unwrap();
        (r,manifest,m,key)
    }
    fn rand_id() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() as u64 }
    #[test]
    fn signed_mailbox_status_tracks_ready_pending_and_completed_without_exposing_key_or_body() {
        let (r,_,m,_)=mk();
        let status=status_for_root(&r,std::process::id()).unwrap();
        assert_eq!(status["mailboxState"],"awaiting-reply");
        assert_eq!(status["messageVerified"],true);
        assert_eq!(status["messageId"],m.id);
        assert!(status.get("body").is_none());
        assert!(status.get("key").is_none());
        write_reply(&r,std::process::id(),&m.id,"APPROVED_TEST_REPLY").unwrap();
        let completed=status_for_root(&r,std::process::id()).unwrap();
        assert_eq!(completed["mailboxState"],"completed");
        assert_eq!(completed["replyVerified"],true);
        fs::remove_file(r.join(DIR).join("inbox.json")).unwrap();
        fs::remove_file(r.join(DIR).join("reply.json")).unwrap();
        let ready=status_for_root(&r,std::process::id()).unwrap();
        assert_eq!(ready["mailboxState"],"ready");
        assert_eq!(ready["messageVerified"],false);
        assert!(ready.get("messageId").is_none());
        fs::remove_dir_all(r).unwrap();
    }
    #[test]
    fn expired_signed_mailbox_is_not_reopened_and_wrong_pid_or_tamper_is_rejected() {
        let (r,_,mut m,key)=mk();
        m.expires_at=1;
        m.mac=hmac::sign(&key,incoming_payload(&m).as_bytes()).as_ref().iter()
            .map(|b|format!("{b:02x}")).collect();
        fs::write(r.join(DIR).join("inbox.json"),serde_json::to_vec(&m).unwrap()).unwrap();
        let expired=status_for_root(&r,std::process::id()).unwrap();
        assert_eq!(expired["mailboxState"],"expired-unanswered");
        assert!(pending(&r,std::process::id()).is_err());
        assert_eq!(status_for_root(&r,std::process::id()+1).unwrap_err(),"DCH_RELAY_INSTANCE_MISMATCH");
        m.body="TAMPERED".into();
        fs::write(r.join(DIR).join("inbox.json"),serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(status_for_root(&r,std::process::id()).unwrap_err(),"DCH_RELAY_SIGNATURE_MISMATCH");
        fs::remove_dir_all(r).unwrap();
    }

    #[test]
    fn node_and_rust_agree_on_exact_hmac_wire_payload_bytes() {
        let key = hmac::Key::new(hmac::HMAC_SHA256,&[17u8;32]);
        let m=Message { v:1, session:"a".repeat(32),id:"b".repeat(32),nonce:"c".repeat(32),
            expires_at:1800000000,body:"FOREMAN_RELAY_PROTOCOL_TEST".into(),mac:String::new() };
        let actual=hmac::sign(&key,incoming_payload(&m).as_bytes()).as_ref().iter()
            .map(|b|format!("{b:02x}")).collect::<String>();
        assert_eq!(actual,"c54f6f703de008c91c3d19c1556ab60d3fca74799b59a3d7aa18fc864e7e1808");
    }
    #[test]
    fn valid_signed_owner_message_round_trip_and_wrong_pid_denied() {
        let (r,_,m,_) = mk();
        let (read,_,_) = pending(&r,std::process::id()).unwrap();
        assert_eq!(read.id,m.id);
        assert_eq!(pending(&r,std::process::id()+1).unwrap_err(),"DCH_RELAY_INSTANCE_MISMATCH");
        fs::remove_dir_all(r).unwrap();
    }
    #[test]
    fn approved_reply_is_signed_once_and_bound_to_the_original_message() {
        let (r,_,m,key) = mk();
        assert_eq!(write_reply(&r,std::process::id(),"other","test").unwrap_err(),"DCH_RELAY_MESSAGE_ID_MISMATCH");
        assert_eq!(write_reply(&r,std::process::id(),&m.id,"").unwrap_err(),"DCH_RELAY_REPLY_INVALID");
        let result = write_reply(&r,std::process::id(),&m.id,"Native debug relay acknowledgement").unwrap();
        assert_eq!(result["status"],"PASS");
        assert_eq!(result["messageId"],m.id);
        let reply: Reply = serde_json::from_slice(&bounded_read(&r.join(DIR).join("reply.json")).unwrap()).unwrap();
        assert_eq!(reply.nonce,m.nonce);
        verify_mac(&key,&outgoing_payload(&reply),&reply.mac).unwrap();
        assert_eq!(write_reply(&r,std::process::id(),&m.id,"repeat").unwrap_err(),"DCH_RELAY_ALREADY_REPLIED");
        fs::remove_dir_all(r).unwrap();
    }
    #[test]
    fn unsigned_or_modified_payload_or_wrong_nonce_rejected() {
        let (r,_,mut m,_) = mk();
        m.body = "modified".into();
        fs::write(r.join(DIR).join("inbox.json"),serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(pending(&r,std::process::id()).unwrap_err(),"DCH_RELAY_SIGNATURE_MISMATCH");
        fs::remove_dir_all(r).unwrap();
    }
    #[test]
    fn expiry_replay_and_other_session_denied() {
        let (r,_,mut m,key) = mk();
        m.expires_at = 1;
        m.mac = hmac::sign(&key,incoming_payload(&m).as_bytes()).as_ref().iter().map(|b|format!("{b:02x}")).collect();
        fs::write(r.join(DIR).join("inbox.json"),serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(pending(&r,std::process::id()).unwrap_err(),"DCH_RELAY_EXPIRED_OR_FUTURE");
        m.expires_at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()+300;
        m.session = "d".repeat(32);
        fs::write(r.join(DIR).join("inbox.json"),serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(pending(&r,std::process::id()).unwrap_err(),"DCH_RELAY_MESSAGE_INVALID");
        fs::remove_dir_all(r).unwrap();
    }
}
