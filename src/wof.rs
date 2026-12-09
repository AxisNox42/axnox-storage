//! Windows transparent compression (WOF, the engine behind `compact /exe`).
//! Every program still reads the file normally; NTFS decompresses on read.
//! A program that rewrites the file stores it uncompressed again, which is harmless.
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Algo {
    Xpress4k,
    Xpress8k,
    Xpress16k,
    Lzx,
}

impl Algo {
    /// Fastest to read first.
    pub const ALL: [Algo; 4] = [Algo::Xpress4k, Algo::Xpress8k, Algo::Xpress16k, Algo::Lzx];

    pub fn name(self) -> &'static str {
        match self {
            Algo::Xpress4k => "XPRESS4K",
            Algo::Xpress8k => "XPRESS8K",
            Algo::Xpress16k => "XPRESS16K",
            Algo::Lzx => "LZX",
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn code(self) -> u32 {
        match self {
            Algo::Xpress4k => 0,
            Algo::Lzx => 1,
            Algo::Xpress8k => 2,
            Algo::Xpress16k => 3,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum WofError {
    /// Windows refused because the file would not get smaller.
    NotBeneficial,
    InUse,
    Denied,
    Other(String),
}

impl WofError {
    pub fn label(&self) -> String {
        match self {
            WofError::NotBeneficial => "압축해도 안 줄어듦".into(),
            WofError::InUse => "다른 프로그램이 쓰는 중".into(),
            WofError::Denied => "권한 없음(관리자 폴더)".into(),
            WofError::Other(e) => e.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Volume {
    pub root: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
}

#[cfg(windows)]
mod sys {
    use super::{Algo, Volume, WofError};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, FILETIME, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetCompressedFileSizeW, GetDiskFreeSpaceExW, GetDriveTypeW, GetFileInformationByHandle,
        GetFileTime, GetLogicalDrives, GetVolumeInformationW, GetVolumePathNameW, SetFileTime,
        BY_HANDLE_FILE_INFORMATION, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const FSCTL_SET_EXTERNAL_BACKING: u32 = 0x0009_030C;
    const FSCTL_GET_EXTERNAL_BACKING: u32 = 0x0009_0310;
    const FSCTL_DELETE_EXTERNAL_BACKING: u32 = 0x0009_0314;
    const WOF_CURRENT_VERSION: u32 = 1;
    const WOF_PROVIDER_FILE: u32 = 2;
    const FILE_PROVIDER_CURRENT_VERSION: u32 = 1;
    const ERROR_ACCESS_DENIED: u32 = 5;
    const ERROR_SHARING_VIOLATION: u32 = 32;
    const ERROR_LOCK_VIOLATION: u32 = 33;
    const ERROR_DISK_FULL: u32 = 112;
    const ERROR_OBJECT_NOT_EXTERNALLY_BACKED: u32 = 342;
    const ERROR_COMPRESSION_NOT_BENEFICIAL: u32 = 344;
    const ERROR_USER_MAPPED_FILE: u32 = 1224;
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    /// WOF_EXTERNAL_INFO followed by FILE_PROVIDER_EXTERNAL_INFO_V1.
    #[repr(C)]
    #[derive(Default)]
    struct Backing {
        wof_version: u32,
        provider: u32,
        fp_version: u32,
        algorithm: u32,
        flags: u32,
    }

    fn wide(p: &Path) -> Vec<u16> {
        let s = p.as_os_str();
        let long = s.len() > 240 && !s.to_string_lossy().starts_with(r"\\");
        let mut v: Vec<u16> = if long { r"\\?\".encode_utf16().collect() } else { Vec::new() };
        v.extend(s.encode_wide());
        v.push(0);
        v
    }

    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    fn map(code: u32) -> WofError {
        match code {
            ERROR_COMPRESSION_NOT_BENEFICIAL => WofError::NotBeneficial,
            ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION | ERROR_USER_MAPPED_FILE => WofError::InUse,
            ERROR_ACCESS_DENIED => WofError::Denied,
            ERROR_DISK_FULL => WofError::Other("디스크 공간이 부족해요".into()),
            c => WofError::Other(format!("Windows 오류 {c}")),
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Access {
        Read,
        Write,
    }

    fn open(p: &Path, how: Access) -> Result<Handle, WofError> {
        let w = wide(p);
        let (access, share) = match how {
            Access::Write => (GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ),
            Access::Read => (GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE),
        };
        let h = unsafe { CreateFileW(w.as_ptr(), access, share, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
        if h == INVALID_HANDLE_VALUE {
            return Err(map(unsafe { GetLastError() }));
        }
        Ok(Handle(h))
    }

    fn ioctl(h: &Handle, code: u32, input: Option<&Backing>, output: Option<&mut Backing>) -> Result<(), u32> {
        let mut got = 0u32;
        let (ip, il) = match input {
            Some(b) => (b as *const Backing as *const core::ffi::c_void, std::mem::size_of::<Backing>() as u32),
            None => (std::ptr::null(), 0),
        };
        let (op, ol) = match output {
            Some(b) => (b as *mut Backing as *mut core::ffi::c_void, std::mem::size_of::<Backing>() as u32),
            None => (std::ptr::null_mut(), 0),
        };
        let ok = unsafe { DeviceIoControl(h.0, code, ip, il, op, ol, &mut got, std::ptr::null_mut()) };
        if ok == 0 {
            Err(unsafe { GetLastError() })
        } else {
            Ok(())
        }
    }

    pub fn compress(p: &Path, algo: Algo) -> Result<(), WofError> {
        compress_with(p, algo, Access::Write)
    }

    fn compress_with(p: &Path, algo: Algo, how: Access) -> Result<(), WofError> {
        let h = open(p, how)?;
        // Keep the file's dates exactly as they were.
        let (mut c, mut a, mut m) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        let have_times = unsafe { GetFileTime(h.0, &mut c, &mut a, &mut m) } != 0;
        let input = Backing {
            wof_version: WOF_CURRENT_VERSION,
            provider: WOF_PROVIDER_FILE,
            fp_version: FILE_PROVIDER_CURRENT_VERSION,
            algorithm: algo.code(),
            flags: 0,
        };
        let r = ioctl(&h, FSCTL_SET_EXTERNAL_BACKING, Some(&input), None).map_err(map);
        if have_times {
            unsafe { SetFileTime(h.0, &c, &a, &m) };
        }
        r
    }

    pub fn uncompress(p: &Path) -> Result<(), WofError> {
        let h = open(p, Access::Write)?;
        let (mut c, mut a, mut m) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        let have_times = unsafe { GetFileTime(h.0, &mut c, &mut a, &mut m) } != 0;
        let r = match ioctl(&h, FSCTL_DELETE_EXTERNAL_BACKING, None, None) {
            Ok(()) | Err(ERROR_OBJECT_NOT_EXTERNALLY_BACKED) => Ok(()),
            Err(e) => Err(map(e)),
        };
        if have_times {
            unsafe { SetFileTime(h.0, &c, &a, &m) };
        }
        r
    }

    pub fn backed(p: &Path) -> Option<Algo> {
        let h = open(p, Access::Read).ok()?;
        let mut out = Backing::default();
        ioctl(&h, FSCTL_GET_EXTERNAL_BACKING, None, Some(&mut out)).ok()?;
        if out.provider != WOF_PROVIDER_FILE {
            return None;
        }
        Algo::ALL.into_iter().find(|a| a.code() == out.algorithm)
    }

    pub fn on_disk(p: &Path) -> Option<u64> {
        let w = wide(p);
        let mut high = 0u32;
        let low = unsafe { GetCompressedFileSizeW(w.as_ptr(), &mut high) };
        if low == u32::MAX && unsafe { GetLastError() } != 0 {
            return None;
        }
        Some(((high as u64) << 32) | low as u64)
    }

    pub fn link_count(p: &Path) -> u32 {
        let Ok(h) = open(p, Access::Read) else { return 1 };
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(h.0, &mut info) } == 0 {
            return 1;
        }
        info.nNumberOfLinks
    }

    fn from_wide(buf: &[u16]) -> String {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..n])
    }

    pub fn volume_root(p: &Path) -> Option<String> {
        let w = wide(p);
        let mut buf = [0u16; 512];
        if unsafe { GetVolumePathNameW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } == 0 {
            return None;
        }
        let s = from_wide(&buf);
        Some(s.trim_start_matches(r"\\?\").to_string())
    }

    pub fn volume(root: &str) -> Option<Volume> {
        let w: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
        let mut fs = [0u16; 64];
        let ok = unsafe {
            GetVolumeInformationW(
                w.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs.as_mut_ptr(),
                fs.len() as u32,
            )
        };
        if ok == 0 {
            return None;
        }
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) };
        Some(Volume { root: root.to_string(), fs: from_wide(&fs), total, free: avail })
    }

    pub fn volumes() -> Vec<Volume> {
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| format!("{}:\\", (b'A' + i) as char))
            .filter(|root| {
                let w: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
                let t = unsafe { GetDriveTypeW(w.as_ptr()) };
                t == DRIVE_FIXED || t == DRIVE_REMOVABLE
            })
            .filter_map(|r| volume(&r))
            .collect()
    }
}

#[cfg(not(windows))]
mod sys {
    use super::{Algo, Volume, WofError};
    use std::path::Path;
    pub fn compress(_: &Path, _: Algo) -> Result<(), WofError> {
        Err(WofError::Other("Windows에서만 돼요".into()))
    }
    pub fn uncompress(_: &Path) -> Result<(), WofError> {
        Ok(())
    }
    pub fn backed(_: &Path) -> Option<Algo> {
        None
    }
    pub fn on_disk(p: &Path) -> Option<u64> {
        std::fs::metadata(p).ok().map(|m| m.len())
    }
    pub fn link_count(_: &Path) -> u32 {
        1
    }
    pub fn volume_root(_: &Path) -> Option<String> {
        Some("/".into())
    }
    pub fn volume(_: &str) -> Option<Volume> {
        None
    }
    pub fn volumes() -> Vec<Volume> {
        Vec::new()
    }
}

/// Compress `p` in place with `algo`. Dates are kept.
pub fn compress(p: &Path, algo: Algo) -> Result<(), WofError> {
    sys::compress(p, algo)
}
/// Store `p` uncompressed again (no error if it was not compressed).
pub fn uncompress(p: &Path) -> Result<(), WofError> {
    sys::uncompress(p)
}
/// The algorithm `p` is compressed with, if any.
pub fn backed(p: &Path) -> Option<Algo> {
    sys::backed(p)
}
/// Bytes `p` takes on disk (smaller than its length when compressed).
pub fn on_disk(p: &Path) -> Option<u64> {
    sys::on_disk(p)
}
/// Number of hard links to the file (1 for an ordinary file).
pub fn link_count(p: &Path) -> u32 {
    sys::link_count(p)
}
/// `C:\` for any path on drive C.
pub fn volume_root(p: &Path) -> Option<String> {
    sys::volume_root(p)
}
pub fn volume(root: &str) -> Option<Volume> {
    sys::volume(root)
}
/// Local fixed and removable drives with their file system and free space.
pub fn volumes() -> Vec<Volume> {
    sys::volumes()
}
