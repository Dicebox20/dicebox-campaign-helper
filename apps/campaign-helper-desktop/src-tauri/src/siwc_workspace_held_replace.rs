#![allow(unsafe_code,dead_code)]
//! Windows held-source no-replace adapter, ported from the verified T139 scratch.
//! Native scope resolution and by-handle checks reuse the actual product observer.
//! The production entrypoint is unconditionally HOLD. The private mutation
//! implementation requires an uninhabited authority type: no safe caller can
//! acquire it until an independently verified durable owner ledger is wired.
//! Do not treat a typed record or synthetic phase chain as authority.
use crate::siwc_workspace_recovery::{FileIdentity,FileWitness,TransactionRecord,JournalPhase,phase};
use super::{
 relative_parts,platform,exact_handle_path,identity,observe_open,open_slot,
 observe_recovery_footprint,ObservedSlot,
};
use std::{ffi::c_void,fs,path::{Path,PathBuf},io::{Seek,SeekFrom},ptr};
use std::os::windows::{fs::OpenOptionsExt,io::AsRawHandle,ffi::OsStrExt};
const DENIED:&str="DCH_RECOVERY_HELD_RENAME_DENIED";
const SHARE_READ:u32=1;
const OPEN_REPARSE:u32=0x00200000;
const GENERIC_READ:u32=0x80000000;
const DELETE:u32=0x00010000;
const FILE_RENAME_INFO_CLASS:i32=3;
#[repr(C)]
struct RenameInfo{
    flags:u32,
    root_directory:*mut c_void,
    filename_length:u32,
    filename:[u16;1],
}
#[link(name="kernel32")]
unsafe extern "system"{
    fn SetFileInformationByHandle(handle:*mut c_void,class:i32,buffer:*const c_void,size:u32)->i32;
}
fn exact_native_root()->Result<PathBuf,&'static str>{
    // Native code owns root resolution; a transaction record cannot select it.
    let root=crate::siwc_workspace_edits::workspace_root().map_err(|_|DENIED)?;
    if !matches!(root.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::VerbatimDisk(_))){return Err(DENIED);}
    let handle=platform::dir_handle(&root)?;
    exact_handle_path(&handle,&root)?;
    Ok(root)
}
#[derive(Debug,PartialEq,Eq)]
enum RenameResult{
    Observed{identity:FileIdentity},
    Hold{win32_error:Option<i32>},
}
struct HeldRename{
    _ancestry:Vec<fs::File>,
    source:fs::File,
    from:PathBuf,
    to:PathBuf,
    expected:FileWitness,
    root_identity:FileIdentity,
}
impl HeldRename{
    fn prepare(records:&[TransactionRecord])->Result<Self,&'static str>{
        let root=exact_native_root()?;
        phase::validate_stream(records).map_err(|_|DENIED)?;
        let r=records.last().ok_or(DENIED)?;
        // Only the exact two typed rename intents. No replacement.
        let (source,target,id,hash)=match r.phase{
            JournalPhase::BackupRenameIntent=>(&r.main_basename,&r.backup_basename,&r.original_identity,&r.source_sha256),
            JournalPhase::InstallRenameIntent=>(&r.staged_basename,&r.main_basename,r.staged_identity.as_ref().ok_or(DENIED)?,&r.destination_sha256),
            _=>return Err(DENIED),
        };
        let parts=relative_parts(&r.relative_path)?;
        let mut ancestry=Vec::new();
        for p in root.ancestors().collect::<Vec<_>>().into_iter().rev(){ancestry.push(platform::dir_handle(p)?);}
        let root_file=ancestry.last().ok_or(DENIED)?;
        exact_handle_path(root_file,&root)?;
        let root_identity=identity(root_file)?;
        if root_identity!=r.root_identity{return Err(DENIED);}
        let mut parent=root.clone();
        for part in &parts[..parts.len()-1]{
            parent.push(part);let h=platform::dir_handle(&parent)?;
            exact_handle_path(&h,&parent)?;ancestry.push(h);
        }
        let from=parent.join(source);let to=parent.join(target);
        // Double-open absence is provisional; flags=0 enforces no-replace.
        if open_slot(&to)?.is_some()||open_slot(&to)?.is_some(){return Err(DENIED);}
        // Hold DELETE on the exact source object; deny competing writers/deleters.
        let file=fs::OpenOptions::new().read(true).access_mode(GENERIC_READ|DELETE)
            .share_mode(SHARE_READ).custom_flags(OPEN_REPARSE).open(&from).map_err(|_|DENIED)?;
        let expected=observe_open(&file,&from,&root_identity)?;
        if expected.identity!=*id||expected.sha256!=*hash{return Err(DENIED);}
        Ok(Self{_ancestry:ancestry,source:file,from,to,expected,root_identity})
    }
    /// Consumes the held operation exactly once. No fallback, overwrite, retry,
    /// deletion or restoration. On uncertain failure preserve the footprint.
    fn rename_once(mut self)->RenameResult{
        if self.source.seek(SeekFrom::Start(0)).is_err()
            ||observe_open(&self.source,&self.from,&self.root_identity).ok().as_ref()!=Some(&self.expected){
            return RenameResult::Hold{win32_error:None};
        }
        let wide:Vec<u16>=self.to.as_os_str().encode_wide().collect();
        if wide.is_empty()||wide.contains(&0)||wide.len()>32766{return RenameResult::Hold{win32_error:None};}
        let offset=std::mem::offset_of!(RenameInfo,filename);
        let name_bytes=wide.len()*2;
        let size=(offset+name_bytes+2).max(std::mem::size_of::<RenameInfo>());
        // Pointer-aligned, zero-filled allocation: ReplaceIfExists FALSE;
        // RootDirectory NULL; exact absolute path under held ancestors.
        let mut buffer=vec![0usize;size.div_ceil(std::mem::size_of::<usize>())];
        unsafe{
            let info=buffer.as_mut_ptr().cast::<RenameInfo>();
            (*info).flags=0;
            (*info).root_directory=ptr::null_mut();
            (*info).filename_length=name_bytes as u32;
            ptr::copy_nonoverlapping(wide.as_ptr(),buffer.as_mut_ptr().cast::<u8>().add(offset).cast::<u16>(),wide.len());
        }
        let ok=unsafe{SetFileInformationByHandle(self.source.as_raw_handle().cast(),FILE_RENAME_INFO_CLASS,
            buffer.as_ptr().cast(),size as u32)};
        if ok==0{return RenameResult::Hold{win32_error:std::io::Error::last_os_error().raw_os_error()};}
        if self.source.seek(SeekFrom::Start(0)).is_err()
            ||observe_open(&self.source,&self.to,&self.root_identity).ok().as_ref()!=Some(&self.expected){
            return RenameResult::Hold{win32_error:None};
        }
        RenameResult::Observed{identity:self.expected.identity.clone()}
    }
}



/// Native observation only, not owner approval or a durable commit.
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) enum NativeReplaceOutcome{
    Hold{reason:&'static str,win32_error:Option<i32>},
    Observed{identity:FileIdentity},
}
/// Deliberately uninhabited. No constructor, feature switch, environment
/// variable, JSON field, model command or fixture capability can mint this.
/// A later separately reviewed implementation must connect actual durable
/// owner approval, authoritative journal enrollment and transaction locking.
enum DurableJournalAuthority {}
/// No caller can activate the mutation via the product-facing boundary.
pub(crate) fn attempt_held_no_replace(_records:&[TransactionRecord])->NativeReplaceOutcome{
    NativeReplaceOutcome::Hold{reason:"durable native approval/journal authority unavailable",win32_error:None}
}
/// Compiled private primitive, unreachable in safe production code until
/// the owner/ledger boundary is implemented. No automatic repair or retry.
fn execute_authorized_held_no_replace(records:&[TransactionRecord],_authority:&DurableJournalAuthority)
    ->NativeReplaceOutcome{
        let handle=match HeldRename::prepare(records){
            Ok(v)=>v,
            Err(_)=>return NativeReplaceOutcome::Hold{
                reason:"held source/root/phase/target denied",win32_error:None},
        };
        let phase=records.last().map(|r|r.phase);
        let expected_id=handle.expected.identity.clone();
        match handle.rename_once(){
            RenameResult::Hold{win32_error}=>NativeReplaceOutcome::Hold{
                reason:"rename failed/uncertain; preserve backup",win32_error},
            RenameResult::Observed{identity} if identity==expected_id=>{
                let Some(last)=records.last() else {
                    return NativeReplaceOutcome::Hold{
                        reason:"missing journal phase; preserve backup",win32_error:None};
                };
                let Ok(footprint)=observe_recovery_footprint(last) else {
                    return NativeReplaceOutcome::Hold{
                        reason:"uncertain post-rename footprint; preserve backup",win32_error:None};
                };
                let slot=|x:&ObservedSlot,id:&FileIdentity,hash:&str|{
                    matches!(x,ObservedSlot::Present(w) if &w.identity==id&&w.sha256==hash)
                };
                let backup_ok=slot(&footprint.backup,
                    &last.original_identity,&last.source_sha256);
                let stage_ok=last.staged_identity.as_ref().is_some_and(|id|
                    slot(&footprint.staged,id,&last.destination_sha256));
                let current_ok=last.staged_identity.as_ref().is_some_and(|id|
                    slot(&footprint.current,id,&last.destination_sha256));
                let verified=match phase{
                    Some(JournalPhase::BackupRenameIntent)=>
                        backup_ok&&stage_ok&&
                          footprint.current==ObservedSlot::AbsentAtTwoOpens,
                    Some(JournalPhase::InstallRenameIntent)=>
                        backup_ok&&current_ok&&
                          footprint.staged==ObservedSlot::AbsentAtTwoOpens,
                    _=>false,
                };
                if verified {NativeReplaceOutcome::Observed{identity}}
                else{NativeReplaceOutcome::Hold{
                    reason:"uncertain slot identity/hash; preserve backup",win32_error:None}}
            }
            _=>NativeReplaceOutcome::Hold{
                reason:"rename identity mismatch; preserve backup",win32_error:None},
        }

}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn product_adapter_refuses_without_durable_native_authority(){
        assert_eq!(attempt_held_no_replace(&[]),NativeReplaceOutcome::Hold{
            reason:"durable native approval/journal authority unavailable",win32_error:None
        });
    }
}
