//! Read-only Windows recovery footprint observations. No journal or mutation
//! authority, no source replacement, no automatic recovery. Absence remains
//! provisional even when observed twice: a directory read handle does not
//! exclude another process from creating a previously absent name.
use super::{bounded,platform,relative_parts};
use crate::siwc_workspace_recovery::{expected_slot_names,FileIdentity,FileWitness,TransactionRecord,JOURNAL_SCHEMA_VERSION};
use sha2::{Digest,Sha256};
use std::{fs,path::{Path,PathBuf,Component,Prefix},ffi::{OsString,c_void}};
use std::os::windows::{fs::OpenOptionsExt,ffi::OsStringExt,io::AsRawHandle};

const DENIED:&str="DCH_RECOVERY_OBSERVATION_DENIED";
const MAX_BYTES:u64=1_048_576;
const FILE_ID_INFO_CLASS:i32=18;
const OPEN_REPARSE:u32=0x00200000;
const SHARE_READ:u32=1;
const ERROR_FILE_NOT_FOUND:i32=2;
#[repr(C)]
struct FileIdInfo{volume:u64,id:[u8;16]}
#[link(name="kernel32")]
unsafe extern "system"{
    fn GetFileInformationByHandleEx(handle:*mut c_void,class:i32,info:*mut c_void,size:u32)->i32;
    fn GetFinalPathNameByHandleW(handle:*mut c_void,path:*mut u16,capacity:u32,flags:u32)->u32;
}
fn identity(file:&fs::File)->Result<FileIdentity,&'static str>{
    let mut info=FileIdInfo{volume:0,id:[0;16]};
    let result=unsafe{GetFileInformationByHandleEx(file.as_raw_handle().cast(),FILE_ID_INFO_CLASS,
        (&mut info as *mut FileIdInfo).cast(),std::mem::size_of::<FileIdInfo>() as u32)};
    let file_index=u128::from_le_bytes(info.id);
    if result==0||info.volume==0||file_index==0{return Err(DENIED);}
    Ok(FileIdentity{volume:info.volume,file_index})
}
fn exact_handle_path(file:&fs::File,expected:&Path)->Result<(),&'static str>{
    // FILE_NAME_NORMALIZED | VOLUME_NAME_DOS (zero). Do not silently
    // normalize case, short aliases, different prefixes, or alternate names.
    let mut buf=vec![0u16;32768];
    let n=unsafe{GetFinalPathNameByHandleW(file.as_raw_handle().cast(),buf.as_mut_ptr(),buf.len() as u32,0)} as usize;
    if n==0||n>=buf.len(){return Err(DENIED);}
    let path=OsString::from_wide(&buf[..n]);
    if path.as_os_str()!=expected.as_os_str(){return Err(DENIED);}
    Ok(())
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) enum ObservedSlot{
    Present(FileWitness),
    /// ERROR_FILE_NOT_FOUND at two opens while existing files were held.
    /// Never a stable-absence or exclusive-directory witness.
    AbsentAtTwoOpens,
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct ObservedFootprint{
    pub root_identity:FileIdentity,
    pub current:ObservedSlot,
    pub staged:ObservedSlot,
    pub backup:ObservedSlot,
    pub present_handles_held_during_hashing:bool,
    pub absence_is_snapshot_only:bool,
    pub recovery_authority_granted:bool,
}
fn open_slot(path:&Path)->Result<Option<fs::File>,&'static str>{
    // Keep the same no-write/no-delete sharing and reparse policy as the
    // shared bounded reader; only exact FILE_NOT_FOUND denotes absence.
    match fs::OpenOptions::new().read(true).share_mode(SHARE_READ)
        .custom_flags(OPEN_REPARSE).open(path){
        Ok(file)=>{
            let info=platform::info(&file)?;
            if !info.regular()||info.size()>MAX_BYTES{return Err(DENIED);}
            exact_handle_path(&file,path)?;
            Ok(Some(file))
        }
        Err(e) if e.raw_os_error()==Some(ERROR_FILE_NOT_FOUND)=>Ok(None),
        Err(_)=>Err(DENIED),
    }
}
fn observe_open(file:&fs::File,path:&Path,root:&FileIdentity)->Result<FileWitness,&'static str>{
    let before=platform::info(file)?;
    let id=identity(file)?;
    if !before.regular()||before.size()>MAX_BYTES||id.volume!=root.volume||id==*root{return Err(DENIED);}
    exact_handle_path(file,path)?;
    let bytes=bounded(file,MAX_BYTES)?;
    let after=platform::info(file)?;
    if !before.unchanged(after)||bytes.len() as u64!=before.size()||identity(file)?!=id{return Err(DENIED);}
    exact_handle_path(file,path)?;
    Ok(FileWitness{identity:id,sha256:format!("{:x}",Sha256::digest(&bytes)),regular_file:true,reparse:false,hardlink_count:1})
}
fn observe_at(root:&Path,record:&TransactionRecord)->Result<ObservedFootprint,&'static str>{
    if record.version!=JOURNAL_SCHEMA_VERSION||!matches!(root.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::VerbatimDisk(_))){
        return Err(DENIED);
    }
    let (main,staged,backup)=expected_slot_names(record).ok_or(DENIED)?;
    if (main.as_str(),staged.as_str(),backup.as_str())!=(record.main_basename.as_str(),record.staged_basename.as_str(),record.backup_basename.as_str()){
        return Err(DENIED);
    }
    let parts=relative_parts(&record.relative_path)?;
    let mut locked=Vec::new();
    for p in root.ancestors().collect::<Vec<_>>().into_iter().rev(){locked.push(platform::dir_handle(p)?);}
    let root_file=locked.last().ok_or(DENIED)?;
    exact_handle_path(root_file,root)?;
    let root_identity=identity(root_file)?;
    if root_identity!=record.root_identity{return Err(DENIED);}
    let mut parent=root.to_path_buf();
    for part in &parts[..parts.len()-1]{
        parent.push(part);let h=platform::dir_handle(&parent)?;
        exact_handle_path(&h,&parent)?;locked.push(h);
    }
    let paths=[parent.join(main),parent.join(staged),parent.join(backup)];
    let handles=[open_slot(&paths[0])?,open_slot(&paths[1])?,open_slot(&paths[2])?];
    let mut observed=Vec::with_capacity(3);
    for (path,handle) in paths.iter().zip(handles.iter()){
        observed.push(match handle{
            Some(file)=>ObservedSlot::Present(observe_open(file,path,&root_identity)?),
            None=>ObservedSlot::AbsentAtTwoOpens,
        });
    }
    // All present handles remain held here. Reopen absent names once and
    // reject observed creation; never claim they cannot appear afterward.
    for (index,(path,handle)) in paths.iter().zip(handles.iter()).enumerate(){
        match handle{
            None=>{if open_slot(path)?.is_some(){return Err(DENIED);}},
            Some(file)=>{
                let ObservedSlot::Present(ref original)=observed[index] else{return Err(DENIED);};
                if identity(file)?!=original.identity||!platform::info(file)?.regular(){return Err(DENIED);}
                exact_handle_path(file,path)?;
            }
        }
    }
    let ids:Vec<_>=observed.iter().filter_map(|x|match x{ObservedSlot::Present(w)=>Some(&w.identity),_=>None}).collect();
    for (i,id) in ids.iter().enumerate(){if ids[..i].contains(id){return Err(DENIED);}}
    let root_file=locked.get(root.ancestors().count()-1).ok_or(DENIED)?;
    if identity(root_file)?!=root_identity{return Err(DENIED);}
    exact_handle_path(root_file,root)?;
    let [current,staged,backup]:[ObservedSlot;3]=observed.try_into().map_err(|_|DENIED)?;
    Ok(ObservedFootprint{root_identity,current,staged,backup,present_handles_held_during_hashing:true,
        absence_is_snapshot_only:true,recovery_authority_granted:false})
}
/// Prepare a native preview record from held handles, never from JSON identities.
/// The caller supplies the exact native preview hashes and nonce. Absence of
/// temporary files remains provisional; the returned record is unspent,
/// unpersisted, and is not permission to mutate anything.
pub(crate) fn capture_preview_candidate(expected_root:&Path,relative:&str,transaction_id:&str,
    before:&str,after:&str)->Result<TransactionRecord,&'static str>{
    capture_unspent_candidate(expected_root,relative,transaction_id,before,after,
        crate::siwc_workspace_recovery::Operation::Apply)
}
/// Capture the identity observed after apply, before offering an owner rollback.
/// This is an unspent observation, not proof of the previous rename's identity
/// continuity or a durable authorization.
pub(crate) fn capture_rollback_candidate(expected_root:&Path,relative:&str,transaction_id:&str,
    before:&str,after:&str)->Result<TransactionRecord,&'static str>{
    capture_unspent_candidate(expected_root,relative,transaction_id,before,after,
        crate::siwc_workspace_recovery::Operation::OwnerRollback)
}
fn capture_unspent_candidate(expected_root:&Path,relative:&str,transaction_id:&str,
    before:&str,after:&str,operation:crate::siwc_workspace_recovery::Operation)->Result<TransactionRecord,&'static str>{
    use crate::siwc_workspace_recovery::phase::{preview_candidate,PreviewInput};
    let root=crate::siwc_workspace_edits::workspace_root().map_err(|_|DENIED)?;
    if root!=expected_root||!matches!(root.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::VerbatimDisk(_))){
        return Err(DENIED);
    }
    let parts=relative_parts(relative)?;
    let mut locked=Vec::new();
    for p in root.ancestors().collect::<Vec<_>>().into_iter().rev(){locked.push(platform::dir_handle(p)?);}
    let root_index=locked.len().checked_sub(1).ok_or(DENIED)?;
    exact_handle_path(&locked[root_index],&root)?;
    let root_identity=identity(&locked[root_index])?;
    let mut parent=root.clone();
    for part in &parts[..parts.len()-1]{
        parent.push(part);
        let h=platform::dir_handle(&parent)?;
        exact_handle_path(&h,&parent)?;
        locked.push(h);
    }
    let path=parent.join(parts.last().ok_or(DENIED)?);
    let file=open_slot(&path)?.ok_or(DENIED)?;
    let source=observe_open(&file,&path,&root_identity)?;
    if source.sha256!=before{return Err(DENIED);}
    let r=preview_candidate(PreviewInput{transaction_id:transaction_id.into(),operation,
        root_identity:root_identity.clone(),original_identity:source.identity.clone(),
        source_sha256:before.into(),destination_sha256:after.into(),relative_path:relative.into()})
        .map_err(|_|DENIED)?;
    // Reject an already present temporary name, including aliases. The
    // subsequent legacy write still must not be described as crash-safe.
    for name in [&r.staged_basename,&r.backup_basename]{
        if open_slot(&parent.join(name))?.is_some(){return Err(DENIED);}
    }
    if identity(&file)?!=source.identity||identity(&locked[root_index])?!=root_identity{
        return Err(DENIED);
    }
    exact_handle_path(&file,&path)?;
    exact_handle_path(&locked[root_index],&root)?;
    Ok(r)
}
/// Validate the exact unspent preview against a fresh native footprint.
/// This closes the same-byte replacement-at-preview gap, not the rename
/// race after the observation handles have been released.
pub(crate) fn recheck_preview_candidate(record:&TransactionRecord)->Result<(),&'static str>{
    recheck_unspent_candidate(record,crate::siwc_workspace_recovery::Operation::Apply)
}
pub(crate) fn recheck_rollback_candidate(record:&TransactionRecord)->Result<(),&'static str>{
    recheck_unspent_candidate(record,crate::siwc_workspace_recovery::Operation::OwnerRollback)
}
fn recheck_unspent_candidate(record:&TransactionRecord,operation:crate::siwc_workspace_recovery::Operation)
    ->Result<(),&'static str>{
    use crate::siwc_workspace_recovery::JournalPhase;
    if record.phase!=JournalPhase::PreviewOnly||record.operation!=operation
        ||record.owner_approval_digest.is_some()||record.token_spend_sequence.is_some(){
        return Err(DENIED);
    }
    let observed=observe_recovery_footprint(record)?;
    if !matches!(&observed.current,ObservedSlot::Present(w)
        if w.identity==record.original_identity&&w.sha256==record.source_sha256)
        ||observed.staged!=ObservedSlot::AbsentAtTwoOpens
        ||observed.backup!=ObservedSlot::AbsentAtTwoOpens{
        return Err(DENIED);
    }
    Ok(())
}
/// Only a trusted native caller may request observation, and the root is
/// resolved internally. A record from JSON is NOT independent journal proof.
/// Do not convert this into a trusted Scan until journal/token and quiescence
/// gates have separately been implemented and verified.
pub(crate) fn observe_recovery_footprint(record:&TransactionRecord)->Result<ObservedFootprint,&'static str>{
    let root:PathBuf=crate::siwc_workspace_edits::workspace_root().map_err(|_|DENIED)?;
    observe_at(&root,record)
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::siwc_workspace_recovery::{Operation,JournalPhase};
    #[test]
    fn real_windows_identity_and_provisional_missing_slots(){
        let temp=std::env::temp_dir().canonicalize().unwrap();
        let root=temp.join(format!("dch-t136-observe-{}",std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
        let _cleanup=Cleanup(root.clone());
        let root=root.canonicalize().unwrap();
        let relative="apps/campaign-helper-desktop/src/fixture.ts";
        let mut target=root.clone();
        for part in relative.split('/'){target.push(part);}
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target,b"fixture bytes").unwrap();
        let root_identity=identity(&platform::dir_handle(&root).unwrap()).unwrap();
        let original_identity=identity(&open_slot(&target).unwrap().unwrap()).unwrap();
        let mut record=TransactionRecord{version:JOURNAL_SCHEMA_VERSION,transaction_id:"a".repeat(32),
            monotonic_sequence:1,operation:Operation::Apply,phase:JournalPhase::PreviewOnly,
            root_identity:root_identity.clone(),original_identity:original_identity.clone(),
            staged_identity:None,source_sha256:format!("{:x}",Sha256::digest(b"fixture bytes")),
            destination_sha256:"b".repeat(64),owner_approval_digest:None,token_spend_sequence:None,
            token_spend_entry_sha256:None,relative_path:relative.to_owned(),main_basename:String::new(),
            staged_basename:String::new(),backup_basename:String::new(),journal_previous_sha256:None};
        let (main,stage,backup)=expected_slot_names(&record).unwrap();
        record.main_basename=main;record.staged_basename=stage;record.backup_basename=backup;
        let footprint=observe_at(&root,&record).unwrap();
        assert_eq!(footprint.root_identity,root_identity);
        assert!(matches!(footprint.current,ObservedSlot::Present(ref w) if w.identity==original_identity&&w.sha256==record.source_sha256));
        assert_eq!(footprint.staged,ObservedSlot::AbsentAtTwoOpens);
        assert_eq!(footprint.backup,ObservedSlot::AbsentAtTwoOpens);
        assert!(footprint.present_handles_held_during_hashing&&footprint.absence_is_snapshot_only&&!footprint.recovery_authority_granted);
        record.staged_basename.push('x');
        assert!(observe_at(&root,&record).is_err());
    }
}

#[path="siwc_workspace_held_replace.rs"]
pub(crate) mod held_replace;
