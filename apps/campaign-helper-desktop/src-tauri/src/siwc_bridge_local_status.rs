//! Owner-enrolled, fixed local Bridge status adapter for SIWC native functions.
//! No hosted MCP tool, user-provided endpoint, shell, arbitrary paths, or identity transfer.
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{fs,io::{Read,Write},net::{Ipv4Addr,SocketAddrV4,TcpStream},time::{Duration,Instant}};
const DENIED:&str="DCH_LOCAL_BRIDGE_STATUS_DENIED";
const MAX_BODY:usize=65_536;
const MAX_WIRE:usize=262_144;
const MAX_HEADER:usize=8_192;
const PORT:u16=39471;
pub(crate) const TOOL:&str="bridge_status_read";
const OP:&str="dicebox.development.bridge-status-read";
const SOURCE:&str="native-owner-enrolled-loopback-bridge-status";

#[cfg(windows)]
mod peer {
    use super::DENIED;
    use std::ffi::c_void;
    #[repr(C)]
    struct FileTime{low:u32,high:u32}
    #[link(name="iphlpapi")]
    extern "system" {
        fn GetExtendedTcpTable(table:*mut c_void,size:*mut u32,order:i32,af:u32,class:u32,reserved:u32)->u32;
    }
    #[link(name="kernel32")]
    extern "system" {
        fn OpenProcess(access:u32,inherit:i32,pid:u32)->*mut c_void;
        fn GetProcessTimes(handle:*mut c_void,created:*mut FileTime,exit:*mut FileTime,kernel:*mut FileTime,user:*mut FileTime)->i32;
        fn CloseHandle(handle:*mut c_void)->i32;
    }
    fn creation(pid:u32)->Result<u64,&'static str>{
        let handle=unsafe{OpenProcess(0x1000,0,pid)};
        if handle.is_null(){return Err(DENIED);}
        let mut c=FileTime{low:0,high:0};let mut e=FileTime{low:0,high:0};let mut k=FileTime{low:0,high:0};let mut u=FileTime{low:0,high:0};
        let ok=unsafe{GetProcessTimes(handle,&mut c,&mut e,&mut k,&mut u)};
        unsafe{CloseHandle(handle)};
        if ok==0{return Err(DENIED);}
        Ok(((c.high as u64)<<32)|c.low as u64)
    }
    // Identify the established server-side socket, not just a listener queried
    // before a fresh HTTP request. Credential bytes use that same TcpStream.
    pub(super) fn connected_owner(local_port:u16,server_port:u16,pid:u32,created:u64)->Result<(),&'static str>{
        for _ in 0..3{
            let mut size=0u32;
            let first=unsafe{GetExtendedTcpTable(std::ptr::null_mut(),&mut size,0,2,5,0)};
            if first!=122||size<4||size>4_194_304{return Err(DENIED);}
            let mut buf=vec![0u32;(size as usize+3)/4];
            let status=unsafe{GetExtendedTcpTable(buf.as_mut_ptr().cast(),&mut size,0,2,5,0)};
            if status==122{continue;}
            if status!=0||size as usize>buf.len()*4{return Err(DENIED);}
            let n=buf[0] as usize;
            if n>(size as usize/4).saturating_sub(1)/6{return Err(DENIED);}
            let loopback=u32::from_ne_bytes([127,0,0,1]);
            let rows=buf[1..1+n*6].chunks_exact(6);
            let hits:Vec<_>=rows.filter(|r|r[0]==5&&r[1]==loopback&&u16::from_be(r[2] as u16)==server_port&&r[3]==loopback&&u16::from_be(r[4] as u16)==local_port).collect();
            if hits.len()==1 {
                if hits[0][5]!=pid||creation(pid)?!=created{return Err(DENIED);}
                return Ok(());
            }
            if !hits.is_empty(){return Err(DENIED);}
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(DENIED)
    }
}
#[cfg(not(windows))]
mod peer {
    pub(super) fn connected_owner(_:u16,_:u16,_:u32,_:u64)->Result<(),&'static str>{Err(super::DENIED)}
}
fn normal(meta:&fs::Metadata)->bool{
    if meta.file_type().is_symlink(){return false;}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if meta.file_attributes()&0x400!=0{return false;}}
    true
}
fn enrolled()->Result<(u32,u64),&'static str>{
    crate::siwc_workspace_edits::workspace_root().map_err(|_|DENIED)?;
    if std::env::var("DCH_BRIDGE_LOCAL_READONLY").as_deref()!=Ok("enabled"){return Err(DENIED);}
    let pid=std::env::var("DCH_BRIDGE_LOCAL_PEER_PID").map_err(|_|DENIED)?.parse::<u32>().map_err(|_|DENIED)?;
    let created=std::env::var("DCH_BRIDGE_LOCAL_PEER_CREATED").map_err(|_|DENIED)?.parse::<u64>().map_err(|_|DENIED)?;
    if pid==0||created==0{return Err(DENIED);}
    Ok((pid,created))
}
pub(crate) fn check_enrollment()->Result<(),&'static str>{enrolled().map(|_|())}
fn token_bytes()->Result<Vec<u8>,&'static str>{
    // Fixed documented owner-local credential location. Never log, expose or
    // copy the token to a model, artifact, process command line or environment.
    let base=std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(DENIED)?);
    if !base.is_absolute(){return Err(DENIED);}
    let mut p=base;
    for name in ["","Codex","dicebox-bridge"]{
        if !name.is_empty(){p.push(name);}
        let m=fs::symlink_metadata(&p).map_err(|_|DENIED)?;
        if !m.is_dir()||!normal(&m){return Err(DENIED);}
    }
    p.push("access-token");
    let m=fs::symlink_metadata(&p).map_err(|_|DENIED)?;
    if !m.is_file()||!normal(&m)||!(64..=66).contains(&m.len()){return Err(DENIED);}
    let mut opts=fs::OpenOptions::new();opts.read(true);
    #[cfg(windows)] {use std::os::windows::fs::OpenOptionsExt;opts.custom_flags(0x00200000);}
    let file=opts.open(&p).map_err(|_|DENIED)?;
    let m=file.metadata().map_err(|_|DENIED)?;
    if !normal(&m)||!m.is_file()||!(64..=66).contains(&m.len()){return Err(DENIED);}
    let mut bytes=Vec::new();file.take(67).read_to_end(&mut bytes).map_err(|_|DENIED)?;
    if bytes.ends_with(b"\r\n"){bytes.truncate(bytes.len()-2);}else if bytes.ends_with(b"\n"){bytes.pop();}
    if bytes.len()!=64||!bytes.iter().all(u8::is_ascii_hexdigit){bytes.fill(0);return Err(DENIED);}
    Ok(bytes)
}
fn read_http(wire:&[u8])->Result<Vec<u8>,&'static str>{
    let end=wire.windows(4).position(|x|x==b"\r\n\r\n").ok_or(DENIED)?;
    if end>MAX_HEADER||wire.len()>MAX_WIRE{return Err(DENIED);}
    let header=std::str::from_utf8(&wire[..end]).map_err(|_|DENIED)?;
    let mut lines=header.split("\r\n");
    let status=lines.next().ok_or(DENIED)?;
    if !status.starts_with("HTTP/1.1 200 ")&&!status.starts_with("HTTP/1.0 200 "){return Err("DCH_LOCAL_BRIDGE_STATUS_HTTP_DENIED");}
    let mut length=None;let mut chunked=false;let mut json_type=false;let mut encoding=false;
    for line in lines{
        let (k,v)=line.split_once(':').ok_or(DENIED)?;let v=v.trim();
        if k.eq_ignore_ascii_case("Content-Length"){
            if length.is_some(){return Err(DENIED);}
            length=Some(v.parse::<usize>().map_err(|_|DENIED)?);
        }else if k.eq_ignore_ascii_case("Transfer-Encoding"){
            if chunked||!v.eq_ignore_ascii_case("chunked"){return Err(DENIED);}chunked=true;
        }else if k.eq_ignore_ascii_case("Content-Type"){
            if json_type||!v.to_ascii_lowercase().starts_with("application/json"){return Err(DENIED);}json_type=true;
        }else if k.eq_ignore_ascii_case("Content-Encoding"){
            if encoding||!v.eq_ignore_ascii_case("identity"){return Err(DENIED);}encoding=true;
        }
    }
    if !json_type||chunked==length.is_some(){return Err(DENIED);}
    let mut body=&wire[end+4..];
    if let Some(n)=length{
        if n>MAX_BODY||body.len()!=n{return Err(DENIED);}
        return Ok(body.to_vec());
    }
    let mut out=Vec::new();
    loop{
        let i=body.windows(2).position(|x|x==b"\r\n").ok_or(DENIED)?;
        if i==0||i>8||!body[..i].iter().all(u8::is_ascii_hexdigit){return Err(DENIED);}
        let n=usize::from_str_radix(std::str::from_utf8(&body[..i]).map_err(|_|DENIED)?,16).map_err(|_|DENIED)?;
        body=&body[i+2..];
        if n==0{if body!=b"\r\n"{return Err(DENIED);}return Ok(out);}
        if n>MAX_BODY.saturating_sub(out.len())||body.len()<n+2||&body[n..n+2]!=b"\r\n"{return Err(DENIED);}
        out.extend_from_slice(&body[..n]);body=&body[n+2..];
    }
}
pub(crate) fn redact_status(raw:&[u8])->Result<Value,&'static str>{
    if raw.is_empty()||raw.len()>MAX_BODY{return Err(DENIED);}
    let v:Value=serde_json::from_slice(raw).map_err(|_|DENIED)?;
    if v["schemaVersion"]!="1.0.0"||v["service"]!="dicebox-bridge"||v["mode"]!="local-first"||
       !matches!(v["transport"].as_str(),Some("loopback-only"|"mcp-stdio+loopback-companion"))||
       v.pointer("/privacy/cloudTransport")!=Some(&json!(false))||
       v.pointer("/privacy/automaticApply")!=Some(&json!(false))||
       v.pointer("/privacy/defaultAuditPayload")!=Some(&json!("redacted")){return Err(DENIED);}
    let ok=v.pointer("/journalIntegrity/ok").and_then(Value::as_bool).ok_or(DENIED)?;
    let safe=v["safeOperation"].as_bool().ok_or(DENIED)?;
    if safe!=ok{return Err(DENIED);}
    let result=json!({"operation":OP,"status":"PASS","source":SOURCE,
        "authenticatedReadCompleted":true,"pinnedLocalPeer":true,"journalIntegrityOk":ok,"safeOperation":safe,
        "responseSha256":format!("{:x}",Sha256::digest(raw)),
        "dchCallerEnrolled":false,"foremanAuthorityGranted":false,"partnerDeliveryVerified":false,
        "noWrite":true,"noShell":true,"noSend":true});
    validate_receipt(&result)?;
    Ok(result)
}
pub(crate) fn validate_receipt(v:&Value)->Result<(),&'static str>{
    let o=v.as_object().ok_or(DENIED)?;
    let keys=["operation","status","source","authenticatedReadCompleted","pinnedLocalPeer","journalIntegrityOk","safeOperation","responseSha256",
        "dchCallerEnrolled","foremanAuthorityGranted","partnerDeliveryVerified","noWrite","noShell","noSend"];
    if o.len()!=keys.len()||keys.iter().any(|k|!o.contains_key(*k))||v["operation"]!=OP||v["status"]!="PASS"||v["source"]!=SOURCE||
       v["authenticatedReadCompleted"]!=true||v["pinnedLocalPeer"]!=true||!v["journalIntegrityOk"].is_boolean()||
       v["safeOperation"]!=v["journalIntegrityOk"]||v["dchCallerEnrolled"]!=false||v["foremanAuthorityGranted"]!=false||
       v["partnerDeliveryVerified"]!=false||v["noWrite"]!=true||v["noShell"]!=true||v["noSend"]!=true||
       !v["responseSha256"].as_str().is_some_and(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))){return Err(DENIED);}
    Ok(())
}
#[derive(Clone,Copy)]
pub(crate) enum LocalRoute{Status,ProjectContext}
pub(crate) fn authenticated_get<F>(route:LocalRoute,pid:u32,created:u64,credential:F)->Result<Vec<u8>,&'static str>
where F:FnOnce()->Result<Vec<u8>,&'static str>{
    get_inner(PORT,route,pid,created,credential)
}
#[cfg(test)]
pub(crate) fn synthetic_get<F>(port:u16,route:LocalRoute,pid:u32,created:u64,credential:F)->Result<Vec<u8>,&'static str>
where F:FnOnce()->Result<Vec<u8>,&'static str>{
    if port==PORT||port==0{return Err(DENIED);}
    get_inner(port,route,pid,created,credential)
}
fn get_inner<F>(port:u16,route:LocalRoute,pid:u32,created:u64,credential:F)->Result<Vec<u8>,&'static str>
where F:FnOnce()->Result<Vec<u8>,&'static str>{
    let addr=SocketAddrV4::new(Ipv4Addr::LOCALHOST,port);
    let mut socket=TcpStream::connect_timeout(&addr.into(),Duration::from_secs(3)).map_err(|_|DENIED)?;
    if socket.peer_addr().map_err(|_|DENIED)?!=addr.into(){return Err(DENIED);}
    let local=socket.local_addr().map_err(|_|DENIED)?;
    if local.ip()!=std::net::IpAddr::V4(Ipv4Addr::LOCALHOST){return Err(DENIED);}
    peer::connected_owner(local.port(),port,pid,created)?;
    let mut token=credential()?;
    let (path,valid)=match route{
        LocalRoute::Status=>("/v1/status",token.len()==64&&token.iter().all(u8::is_ascii_hexdigit)),
        LocalRoute::ProjectContext=>("/v1/dch/project-context",token.len()==71&&token.starts_with(b"dchctx_")&&token[7..].iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b)))
    };
    if !valid{token.fill(0);return Err(DENIED);}
    let mut request=format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept: application/json\r\nAuthorization: Bearer ").into_bytes();
    request.extend_from_slice(&token);request.extend_from_slice(b"\r\n\r\n");token.fill(0);
    socket.set_write_timeout(Some(Duration::from_secs(3))).map_err(|_|DENIED)?;
    let sent=socket.write_all(&request);request.fill(0);sent.map_err(|_|DENIED)?;
    let started=Instant::now();let mut wire=Vec::new();let mut buf=[0u8;4096];
    loop {
        let remaining=Duration::from_secs(25).checked_sub(started.elapsed()).ok_or(DENIED)?;
        if remaining.is_zero(){return Err(DENIED);}
        socket.set_read_timeout(Some(remaining)).map_err(|_|DENIED)?;
        let n=socket.read(&mut buf).map_err(|_|DENIED)?;
        if n==0{break;}
        if n>MAX_WIRE.saturating_sub(wire.len()){return Err(DENIED);}
        wire.extend_from_slice(&buf[..n]);
    }
    read_http(&wire)
}
pub(crate) fn inspect()->Result<Value,&'static str>{
    let (pid,created)=enrolled()?;
    redact_status(&authenticated_get(LocalRoute::Status,pid,created,token_bytes)?)
}
#[cfg(test)]
mod tests{
    use super::*;
    fn raw(ok:bool)->Value{json!({"schemaVersion":"1.0.0","service":"dicebox-bridge","mode":"local-first","transport":"loopback-only",
     "journalIntegrity":{"ok":ok},"safeOperation":ok,"dataRoot":"private-root","tokenPath":"private-token-path",
     "privateMessage":"never forward","privacy":{"cloudTransport":false,"automaticApply":false,"defaultAuditPayload":"redacted"}})}
    fn plain(body:&[u8])->Vec<u8>{let mut v=format!("HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).into_bytes();v.extend_from_slice(body);v}
    fn chunk(body:&[u8])->Vec<u8>{let mut v=format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n",body.len()).into_bytes();v.extend_from_slice(body);v.extend_from_slice(b"\r\n0\r\n\r\n");v}
    #[test]fn parses_fixed_content_length(){let b=raw(true).to_string();assert_eq!(read_http(&plain(b.as_bytes())).unwrap(),b.as_bytes());}
    #[test]fn parses_node_chunked(){let b=raw(true).to_string();assert_eq!(read_http(&chunk(b.as_bytes())).unwrap(),b.as_bytes());}
    #[test]fn rejects_extra_or_truncated_content(){let mut b=plain(b"{}");b.push(b'x');assert!(read_http(&b).is_err());let mut b=chunk(b"{}");b.pop();assert!(read_http(&b).is_err());}
    #[test]fn denies_non200_and_redirect(){for s in [401,403,302,500]{let b=format!("HTTP/1.1 {s} FAIL\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}");assert!(read_http(b.as_bytes()).is_err());}}
    #[test]fn denies_ambiguous_headers_and_size(){let b=b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nTransfer-Encoding: chunked\r\n\r\n{}";assert!(read_http(b).is_err());assert!(read_http(&plain(&vec![b'x';MAX_BODY+1])).is_err());}
    #[test]fn status_redacted_not_authority(){let r=redact_status(raw(true).to_string().as_bytes()).unwrap();assert_eq!(r["safeOperation"],true);assert_eq!(r["dchCallerEnrolled"],false);assert_eq!(r["foremanAuthorityGranted"],false);assert!(!r.to_string().contains("private"));}
    #[test]fn truthful_unsafe_journal_accepted(){let r=redact_status(raw(false).to_string().as_bytes()).unwrap();assert_eq!(r["safeOperation"],false);}
    #[test]fn denies_mismatched_status_and_privacy(){let mut v=raw(true);v["safeOperation"]=false.into();assert!(redact_status(v.to_string().as_bytes()).is_err());let mut v=raw(true);v["privacy"]["automaticApply"]=true.into();assert!(redact_status(v.to_string().as_bytes()).is_err());}
    #[test]fn denies_forged_authority_and_extra_fields(){let r=redact_status(raw(true).to_string().as_bytes()).unwrap();for k in ["dchCallerEnrolled","foremanAuthorityGranted","partnerDeliveryVerified"]{let mut x=r.clone();x[k]=true.into();assert!(validate_receipt(&x).is_err());}let mut x=r;x["token"]=json!("private");assert!(validate_receipt(&x).is_err());}
}
