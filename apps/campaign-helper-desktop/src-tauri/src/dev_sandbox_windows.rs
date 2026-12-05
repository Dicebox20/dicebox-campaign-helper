//! Experimental Windows debug-only path resolution for AppContainer.
//! Retains physical direct-parent validation. Never used by release builds.
//! NT device names are comparison evidence only and are never reopened.
use std::{ffi::c_void, fs::{File, OpenOptions}, io, path::{Path, PathBuf}, os::windows::{fs::OpenOptionsExt, io::AsRawHandle}};

type HandleRaw = *mut c_void;
#[repr(C)]
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct FileId { volume: u64, id: [u8; 16] }
#[repr(C)]
struct AttributeTag { attributes: u32, reparse_tag: u32 }

#[link(name = "kernel32")]
extern "system" {
    #[link_name = "GetFinalPathNameByHandleW"]
    fn final_name(h: HandleRaw, out: *mut u16, len: u32, flags: u32) -> u32;
    #[link_name = "GetFileInformationByHandleEx"]
    fn file_info(h: HandleRaw, class: i32, info: *mut c_void, size: u32) -> i32;
    #[link_name = "CloseHandle"]
    fn close_handle(h: HandleRaw) -> i32;
    #[link_name = "GetCurrentProcess"]
    fn current_process() -> HandleRaw;
}
#[link(name = "advapi32")]
extern "system" {
    #[link_name = "OpenProcessToken"]
    fn open_token(process: HandleRaw, access: u32, token: *mut HandleRaw) -> i32;
    #[link_name = "GetTokenInformation"]
    fn token_info(token: HandleRaw, class: i32, out: *mut c_void, size: u32, needed: *mut u32) -> i32;
}
struct Handle(HandleRaw);
impl Drop for Handle {
    fn drop(&mut self) { unsafe { close_handle(self.0); } }
}
fn invalid() -> io::Error { io::Error::new(io::ErrorKind::InvalidInput, "invalid physical debug sandbox path") }

/// The fallback must not be selected merely by an environment variable.
fn is_appcontainer() -> io::Result<bool> {
    let mut raw = std::ptr::null_mut();
    if unsafe { open_token(current_process(), 8, &mut raw) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = Handle(raw);
    let mut value = 0u32;
    let mut needed = 0u32;
    if unsafe { token_info(token.0, 29, (&mut value as *mut u32).cast(), 4, &mut needed) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(needed == 4 && value == 1)
}
fn drive_path(p: &Path) -> io::Result<&str> {
    let raw = p.to_str().ok_or_else(invalid)?;
    let s = raw.strip_prefix(r"\\?\").unwrap_or(raw);
    let b = s.as_bytes();
    if b.len() < 4 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\'
        || !valid_components(&s[3..]) { return Err(invalid()); }
    Ok(s)
}
fn valid_components(s: &str) -> bool {
    !s.is_empty() && s.split('\\').all(|v| !v.is_empty() && v != "." && v != ".."
        && !v.ends_with('.') && !v.ends_with(' ')
        && !v.chars().any(|c| c < ' ' || matches!(c, ':' | '/' | '<' | '>' | '"' | '|' | '?' | '*')))
}
fn open_directory(p: &Path) -> io::Result<File> {
    // Let std own the CreateFileW binding; no competing extern declaration.
    // No FILE_SHARE_DELETE: hold original and reopened directory handles.
    let file = OpenOptions::new().access_mode(0).share_mode(3)
        .custom_flags(0x02000000).open(p)?;
    let mut a = AttributeTag { attributes: 0, reparse_tag: 0 };
    if unsafe { file_info(file.as_raw_handle(), 9, (&mut a as *mut AttributeTag).cast(),
        std::mem::size_of::<AttributeTag>() as u32) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if a.attributes & 0x10 == 0 { return Err(invalid()); }
    Ok(file)
}
fn normalized_name(h: &File, flags: u32) -> io::Result<String> {
    let mut b = vec![0u16; 32768];
    let n = unsafe { final_name(h.as_raw_handle(), b.as_mut_ptr(), b.len() as u32, flags) } as usize;
    if n == 0 { return Err(io::Error::last_os_error()); }
    if n >= b.len() { return Err(invalid()); }
    String::from_utf16(&b[..n]).map_err(|_| invalid())
}
fn identity(h: &File) -> io::Result<FileId> {
    let mut id = FileId { volume: 0, id: [0; 16] };
    if unsafe { file_info(h.as_raw_handle(), 18, (&mut id as *mut FileId).cast(),
        std::mem::size_of::<FileId>() as u32) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if id.id == [0; 16] { return Err(invalid()); }
    Ok(id)
}
struct VerifiedDirectory { nt: String, id: FileId, dos: PathBuf, _original: File, _reopened: File }
fn resolve(p: &Path) -> io::Result<VerifiedDirectory> {
    let s = drive_path(p)?;
    let original = open_directory(p)?;
    let nt = normalized_name(&original, 2)?;
    let relative = normalized_name(&original, 4)?;
    let id = identity(&original)?;
    if !nt.starts_with(r"\Device\") || !relative.starts_with('\\')
        || relative.starts_with(r"\\") || !valid_components(&relative[1..]) {
        return Err(invalid());
    }
    let dos = PathBuf::from(format!(r"\\?\{}{}", &s[..2], relative));
    let reopened = open_directory(&dos)?;
    if identity(&reopened)? != id || normalized_name(&reopened, 2)? != nt {
        return Err(invalid());
    }
    if !std::fs::metadata(&dos)?.is_dir() { return Err(invalid()); }
    Ok(VerifiedDirectory { nt, id, dos, _original: original, _reopened: reopened })
}
fn compare(base: &Path, target: &Path) -> io::Result<PathBuf> {
    let base = resolve(base)?;
    let target = resolve(target)?;
    if target.id.volume != base.id.volume || target.id == base.id
        || target.nt.rsplit_once('\\').map(|x| x.0) != Some(base.nt.as_str())
        || target.dos.parent() != Some(base.dos.as_path()) {
        return Err(invalid());
    }
    Ok(target.dos.clone())
}
/// Only an actual AppContainer and exact access-denied canonicalization failure
/// can select this path. All other errors preserve the normal fail-closed guard.
pub(super) fn recover(base: &Path, target: &Path, base_result: &io::Result<PathBuf>,
    target_result: &io::Result<PathBuf>) -> io::Result<PathBuf> {
    let denied = |r: &io::Result<PathBuf>| r.as_ref().err().and_then(io::Error::raw_os_error) == Some(5);
    if !(denied(base_result) || denied(target_result))
        || !(base_result.is_ok() || denied(base_result))
        || !(target_result.is_ok() || denied(target_result))
        || !is_appcontainer()? {
        return Err(invalid());
    }
    compare(base, target)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grammar_rejects_ambiguous_paths() {
        for bad in [r"C:relative", r"C:\one\..\two", r"C:\one\.\two", r"C:\one:stream",
            r"\\server\share\one", r"\\?\GLOBALROOT\Device\one", r"C:\one.", r"C:\one ",
            r"C:\one\\two", r"C:\one\*", "C:\\one\0two", "C:/one"] {
            assert!(drive_path(Path::new(bad)).is_err(), "{bad:?}");
        }
        assert_eq!(drive_path(Path::new(r"C:\one\two")).unwrap(), r"C:\one\two");
        assert_eq!(drive_path(Path::new(r"\\?\C:\one\two")).unwrap(), r"C:\one\two");
    }
    #[test]
    fn errors_other_than_access_denied_never_recover() {
        let denied = Err(io::Error::from_raw_os_error(5));
        let missing = Err(io::Error::from_raw_os_error(2));
        assert!(recover(Path::new(r"C:\a"), Path::new(r"C:\b"), &denied, &missing).is_err());
    }
    #[test]
    fn host_cannot_select_fallback() {
        if !is_appcontainer().unwrap() {
            let denied = Err(io::Error::from_raw_os_error(5));
            assert!(recover(Path::new(r"C:\a"), Path::new(r"C:\b"), &denied, &denied).is_err());
        }
    }
}
