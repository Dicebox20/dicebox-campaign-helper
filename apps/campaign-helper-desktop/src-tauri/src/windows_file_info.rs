//! Shared, read-only Windows file-handle metadata ABI. No path authority.
use std::{ffi::c_void, fs::File, io, os::windows::io::AsRawHandle};

const DIRECTORY: u32 = 0x10;
const REPARSE: u32 = 0x400;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct FileInfo {
    attrs: u32,
    creation: [u32; 2],
    access: [u32; 2],
    write: [u32; 2],
    volume: u32,
    size_high: u32,
    size_low: u32,
    links: u32,
    index_high: u32,
    index_low: u32,
}

// BY_HANDLE_FILE_INFORMATION consists of 13 DWORDs.
const _: () = {
    assert!(std::mem::size_of::<FileInfo>() == 52);
    assert!(std::mem::align_of::<FileInfo>() == 4);
    assert!(std::mem::offset_of!(FileInfo, links) == 40);
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetFileInformationByHandle(handle: *mut c_void, info: *mut FileInfo) -> i32;
}

pub(crate) fn read(f: &File) -> io::Result<FileInfo> {
    let mut info = FileInfo::default();
    // The File owns a valid handle, and info is writable and ABI-sized.
    if unsafe { GetFileInformationByHandle(f.as_raw_handle().cast(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}

impl FileInfo {
    pub(crate) fn size(self) -> u64 {
        ((self.size_high as u64) << 32) | self.size_low as u64
    }
    pub(crate) fn directory(self) -> bool {
        self.attrs & DIRECTORY != 0 && self.attrs & REPARSE == 0
    }
    pub(crate) fn regular(self) -> bool {
        self.attrs & (DIRECTORY | REPARSE) == 0 && self.links == 1
    }
    pub(crate) fn unchanged(self, other: Self) -> bool {
        self.regular() && other.regular() && self.volume == other.volume
            && self.index_high == other.index_high && self.index_low == other.index_low
            && self.size() == other.size() && self.write == other.write
            && self.creation == other.creation
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "dch-file-info-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn real_file_size_identity_and_link_count() {
        let fixture = Fixture::new();
        let a = fixture.0.join("a.txt");
        let b = fixture.0.join("b.txt");
        fs::write(&a, b"synthetic").unwrap();
        let f = File::open(&a).unwrap();
        let before = read(&f).unwrap();
        assert!(before.regular());
        assert_eq!(before.size(), 9);
        assert!(before.unchanged(read(&f).unwrap()));
        drop(f);
        fs::hard_link(&a, &b).unwrap();
        let both = read(&File::open(&a).unwrap()).unwrap();
        assert!(!both.regular());
        assert!(!before.unchanged(both));
        fs::remove_file(&b).unwrap();
        assert!(read(&File::open(&a).unwrap()).unwrap().regular());
    }

    #[test]
    fn same_size_different_file_identity_is_not_unchanged() {
        let fixture = Fixture::new();
        let a = fixture.0.join("a");
        let b = fixture.0.join("b");
        fs::write(&a, b"same").unwrap();
        fs::write(&b, b"same").unwrap();
        assert!(!read(&File::open(a).unwrap()).unwrap().unchanged(read(&File::open(b).unwrap()).unwrap()));
    }

    #[test]
    fn directory_and_reparse_flags_fail_closed() {
        let info = FileInfo { attrs: DIRECTORY, links: 1, ..Default::default() };
        assert!(info.directory());
        assert!(!info.regular());
        let info = FileInfo { attrs: DIRECTORY | REPARSE, ..info };
        assert!(!info.directory());
        assert!(!info.regular());
        let info = FileInfo { attrs: REPARSE, links: 1, ..info };
        assert!(!info.regular());
    }
}
