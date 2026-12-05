//! Fixed-path bounded source read for the eight-file inventory.
//! On Windows hold every directory and the file handle without delete
//! sharing; file handle shares only reads. Reject hardlinks and reparse
//! points before reading. This is not a hostile same-user sandbox.
use std::{fs,io::Read,path::{Path,PathBuf}};
const DENIED:&str="DCH_BUILD_INVENTORY_DENIED";
const ABSOLUTE_MAX:u64=2_000_000;

fn relative_parts(s:&str)->Result<Vec<&str>,&'static str>{
    if s.is_empty()||s.len()>300||!s.is_ascii(){return Err(DENIED);}
    let parts:Vec<_>=s.split('/').collect();
    if parts.iter().any(|p|{
        if p.is_empty()||*p=="."||*p==".."||p.ends_with('.')||p.ends_with(' ')||
          p.bytes().any(|b|b<32||b==127||b"<>:\"\\|?*".contains(&b)){return true;}
        let base=p.split('.').next().unwrap_or("").to_ascii_uppercase();
        ["CON","PRN","AUX","NUL","COM1","COM2","COM3","COM4","COM5","COM6","COM7","COM8","COM9","LPT1","LPT2","LPT3","LPT4","LPT5","LPT6","LPT7","LPT8","LPT9"].contains(&base.as_str())
    }){return Err(DENIED);}
    Ok(parts)
}
fn bounded(mut f:&fs::File,max:u64)->Result<Vec<u8>,&'static str>{
    let mut b=Vec::new();
    f.by_ref().take(max+1).read_to_end(&mut b).map_err(|_|DENIED)?;
    if b.len() as u64>max{return Err(DENIED);}
    Ok(b)
}

#[cfg(windows)]
mod platform{
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use crate::windows_file_info::FileInfo;
    const SHARE_READ:u32=1;
    const SHARE_WRITE:u32=2;
    const OPEN_REPARSE:u32=0x00200000;
    const BACKUP_SEMANTICS:u32=0x02000000;
    const READ_ATTRIBUTES:u32=0x80;
    const LIST_DIRECTORY:u32=1;
    const SYNCHRONIZE:u32=0x00100000;
    pub(super) fn info(f:&fs::File)->Result<FileInfo,&'static str>{
        crate::windows_file_info::read(f).map_err(|_|DENIED)
    }
    pub(super) fn dir_handle(path:&Path)->Result<fs::File,&'static str>{
        // FILE_LIST_DIRECTORY is necessary for share-access participation;
        // attribute-only handles do not exclude directory rename.
        let f=fs::OpenOptions::new().access_mode(READ_ATTRIBUTES|LIST_DIRECTORY|SYNCHRONIZE)
          .share_mode(SHARE_READ|SHARE_WRITE)
          .custom_flags(OPEN_REPARSE|BACKUP_SEMANTICS).open(path).map_err(|_|DENIED)?;
        let i=info(&f)?;
        if !i.directory(){return Err(DENIED);}
        Ok(f)
    }
    pub(super) fn file_handle(path:&Path,max:u64)->Result<fs::File,&'static str>{
        // An existing writer/deleter conflicts with this sharing mode.
        let f=fs::OpenOptions::new().read(true).share_mode(SHARE_READ)
          .custom_flags(OPEN_REPARSE).open(path).map_err(|_|DENIED)?;
        let i=info(&f)?;
        if !i.regular()||i.size()>max{return Err(DENIED);}
        Ok(f)
    }
    pub(super) fn read(root:&Path,parts:&[&str],max:u64)->Result<Vec<u8>,&'static str>{
        if !root.is_absolute(){return Err(DENIED);}
        // Root path must already be the trusted, compile-bound workspace;
        // open all its ancestors in root-to-leaf order without following links.
        let mut locked=Vec::new();
        for p in root.ancestors().collect::<Vec<_>>().into_iter().rev(){
            locked.push(dir_handle(p)?);
        }
        let mut target=root.to_path_buf();
        for p in &parts[..parts.len()-1]{
            target.push(p);locked.push(dir_handle(&target)?);
        }
        target.push(parts[parts.len()-1]);
        let f=file_handle(&target,max)?;
        let before=info(&f)?;
        let bytes=bounded(&f,max)?;
        let after=info(&f)?;
        if !before.unchanged(after)||bytes.len() as u64!=before.size(){return Err(DENIED);}
        // Keep all directory/file handles alive through the final check.
        drop(f);drop(locked);
        Ok(bytes)
    }
}

#[cfg(unix)]
mod platform{
    use super::*;
    use std::os::unix::fs::MetadataExt;
    fn dirs(root:&Path,parts:&[&str])->Result<PathBuf,&'static str>{
        if !root.is_absolute(){return Err(DENIED);}
        for p in root.ancestors(){
            if !fs::symlink_metadata(p).map_err(|_|DENIED)?.file_type().is_dir(){return Err(DENIED);}
        }
        let mut target=root.to_path_buf();
        for p in &parts[..parts.len()-1]{
            target.push(p);
            if !fs::symlink_metadata(&target).map_err(|_|DENIED)?.file_type().is_dir(){return Err(DENIED);}
        }
        target.push(parts[parts.len()-1]);Ok(target)
    }
    fn good(m:&fs::Metadata,max:u64)->bool{m.file_type().is_file()&&m.nlink()==1&&m.len()<=max}
    fn same(a:&fs::Metadata,b:&fs::Metadata,max:u64)->bool{
        good(a,max)&&good(b,max)&&a.dev()==b.dev()&&a.ino()==b.ino()&&a.len()==b.len()&&
          a.mtime()==b.mtime()&&a.mtime_nsec()==b.mtime_nsec()&&a.ctime()==b.ctime()&&a.ctime_nsec()==b.ctime_nsec()
    }
    // Portable fallback observes path/handle identity and drift; unlike the
    // Windows implementation it does not claim directory rename exclusion.
    pub(super) fn read(root:&Path,parts:&[&str],max:u64)->Result<Vec<u8>,&'static str>{
        let target=dirs(root,parts)?;
        let before=fs::symlink_metadata(&target).map_err(|_|DENIED)?;
        if !good(&before,max){return Err(DENIED);}
        let f=fs::File::open(&target).map_err(|_|DENIED)?;
        let opened=f.metadata().map_err(|_|DENIED)?;
        if !same(&before,&opened,max){return Err(DENIED);}
        let bytes=bounded(&f,max)?;
        let after=f.metadata().map_err(|_|DENIED)?;
        let path_after=fs::symlink_metadata(dirs(root,parts)?).map_err(|_|DENIED)?;
        if !same(&before,&after,max)||!same(&before,&path_after,max)||bytes.len() as u64!=before.len(){return Err(DENIED);}
        Ok(bytes)
    }
}
pub(super) fn read_fixed_file(root:&Path,relative:&str,max:u64)->Result<Vec<u8>,&'static str>{
    if max>ABSOLUTE_MAX{return Err(DENIED);}
    let parts=relative_parts(relative)?;
    #[cfg(any(windows,unix))]
    {platform::read(root,&parts,max)}
    #[cfg(not(any(windows,unix)))]
    {let _=(root,parts,max);Err(DENIED)}
}

#[cfg(windows)]
#[path = "siwc_workspace_recovery_observe.rs"]
pub(super) mod recovery_observe;

#[cfg(test)]
mod tests{
    use super::*;
    use std::sync::atomic::{AtomicUsize,Ordering};
    static SERIAL:AtomicUsize=AtomicUsize::new(0);
    struct Fixture(PathBuf);
    impl Fixture{
        fn new()->Self{
            let base=std::env::temp_dir().canonicalize().unwrap();
            let p=base.join(format!("dch-t127-inventory-read-{}-{}",std::process::id(),SERIAL.fetch_add(1,Ordering::SeqCst)));
            fs::create_dir(&p).unwrap();
            fs::create_dir(p.join("input")).unwrap();
            fs::write(p.join("input/data.txt"),b"fixed").unwrap();
            Self(p)
        }
    }
    impl Drop for Fixture{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    #[test]fn exact_bytes_and_bound(){
        let x=Fixture::new();assert_eq!(read_fixed_file(&x.0,"input/data.txt",5).unwrap(),b"fixed");
        assert!(read_fixed_file(&x.0,"input/data.txt",4).is_err());
        fs::write(x.0.join("input/empty"),b"").unwrap();
        assert_eq!(read_fixed_file(&x.0,"input/empty",0).unwrap(),b"");
        assert!(read_fixed_file(&x.0,"input/data.txt",ABSOLUTE_MAX+1).is_err());
    }
    #[test]fn unsafe_paths_fail(){
        let x=Fixture::new();
        for p in ["","../x","input/../data.txt","input//data.txt","input/./data.txt","input/data.txt:stream","C:/x","/x","input\\data.txt","input/data.txt.","input/data.txt ","input/NUL","input/CON.txt","input/\u{007f}"]{
            assert!(read_fixed_file(&x.0,p,20).is_err(),"{p}");
        }
        assert!(read_fixed_file(Path::new("."),"input/data.txt",20).is_err());
    }
    #[test]fn missing_and_directory_denied(){
        let x=Fixture::new();assert!(read_fixed_file(&x.0,"input/missing",20).is_err());
        assert!(read_fixed_file(&x.0,"input",20).is_err());
    }
    #[test]fn real_hardlink_denied_and_recovered(){
        let x=Fixture::new();let a=x.0.join("input/data.txt");let b=x.0.join("alias");
        fs::hard_link(&a,&b).unwrap();
        assert!(read_fixed_file(&x.0,"input/data.txt",20).is_err());
        assert!(read_fixed_file(&x.0,"alias",20).is_err());
        fs::remove_file(b).unwrap();
        assert_eq!(read_fixed_file(&x.0,"input/data.txt",20).unwrap(),b"fixed");
    }
    #[cfg(windows)]
    #[test]fn existing_writer_denied(){
        use std::os::windows::fs::OpenOptionsExt;
        let x=Fixture::new();
        let writer=fs::OpenOptions::new().write(true).share_mode(7).open(x.0.join("input/data.txt")).unwrap();
        assert!(read_fixed_file(&x.0,"input/data.txt",20).is_err());
        drop(writer);
        assert_eq!(read_fixed_file(&x.0,"input/data.txt",20).unwrap(),b"fixed");
    }
    #[cfg(windows)]
    #[test]fn held_file_denies_write_and_rename(){
        use std::os::windows::fs::OpenOptionsExt;
        let x=Fixture::new();let p=x.0.join("input/data.txt");let q=x.0.join("input/renamed");
        let f=platform::file_handle(&p,20).unwrap();
        assert!(fs::OpenOptions::new().write(true).share_mode(7).open(&p).is_err());
        assert!(fs::rename(&p,&q).is_err());
        drop(f);fs::rename(&p,&q).unwrap();
    }
    #[cfg(windows)]
    #[test]fn held_directory_denies_rename(){
        let x=Fixture::new();let p=x.0.join("input");let q=x.0.join("renamed");
        let f=platform::dir_handle(&p).unwrap();
        assert!(fs::rename(&p,&q).is_err());drop(f);fs::rename(p,q).unwrap();
    }
    #[cfg(windows)]
    #[test]fn real_junction_rejected_without_traversal(){
        use std::os::windows::{fs::{OpenOptionsExt,MetadataExt},io::AsRawHandle};
        use std::ffi::c_void;
        #[link(name="kernel32")]
        unsafe extern "system"{
            fn DeviceIoControl(h:*mut c_void,code:u32,input:*mut c_void,input_len:u32,
                output:*mut c_void,output_len:u32,returned:*mut u32,overlapped:*mut c_void)->i32;
        }
        let x=Fixture::new();let target=x.0.join("input");let link=x.0.join("junction");
        // Only this newly created empty test directory is made a junction.
        fs::create_dir(&link).unwrap();
        let target_str=target.to_str().unwrap();
        let plain=target_str.strip_prefix(r"\\?\").unwrap_or(target_str);
        assert_eq!(plain.as_bytes().get(1),Some(&b':'));
        let sub:Vec<u16>=format!(r"\??\{plain}").encode_utf16().collect();
        let print:Vec<u16>=plain.encode_utf16().collect();
        let data_len=8+2*(sub.len()+print.len()+2);
        assert!(data_len<16000);
        let mut data=Vec::with_capacity(8+data_len);
        data.extend_from_slice(&0xa0000003u32.to_le_bytes());
        for v in [data_len as u16,0,0,(sub.len()*2) as u16,((sub.len()+1)*2) as u16,(print.len()*2) as u16]{
            data.extend_from_slice(&v.to_le_bytes());
        }
        for v in sub.into_iter().chain(Some(0)).chain(print).chain(Some(0)){
            data.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(data.len(),8+data_len);
        let h=fs::OpenOptions::new().write(true).share_mode(0)
            .custom_flags(0x02200000).open(&link).unwrap();
        let mut returned=0u32;
        let ok=unsafe{DeviceIoControl(h.as_raw_handle().cast(),0x000900a4,
            data.as_mut_ptr().cast(),data.len() as u32,std::ptr::null_mut(),0,
            &mut returned,std::ptr::null_mut())};
        let error=std::io::Error::last_os_error();
        drop(h);
        assert_ne!(ok,0,"test junction creation failed: {error}");
        assert_ne!(fs::symlink_metadata(&link).unwrap().file_attributes()&0x400,0);
        let file_denied=read_fixed_file(&x.0,"junction/data.txt",20).is_err();
        let root_denied=read_fixed_file(&link,"data.txt",20).is_err();
        // Delete only the junction entry before checking the assertions.
        fs::remove_dir(&link).unwrap();
        assert!(file_denied&&root_denied);
        assert_eq!(fs::read(target.join("data.txt")).unwrap(),b"fixed");
    }

    #[cfg(unix)]
    #[test]fn symlink_denied(){
        use std::os::unix::fs::symlink;
        let x=Fixture::new();let link=x.0.join("alias");
        symlink(x.0.join("input"),&link).unwrap();
        assert!(read_fixed_file(&x.0,"alias/data.txt",20).is_err());
        fs::remove_file(link).unwrap();
    }
}
