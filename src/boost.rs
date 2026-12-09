//! 고속 모드: while Storage applies, every other program in this login session runs in
//! efficiency mode (the same thing Task Manager does: EcoQoS + idle priority). Storage stays at
//! normal priority and inside its CPU 사용 한도 (`cpu`), so the PC stays usable. Everything goes
//! back to how it was when the work ends.
//!
//! The original values are written to `boost.json` before anything changes, so a crash or a
//! forced close is undone the next time Storage starts ([`recover`]).
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One process changed by boost, with what to put back.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Saved {
    pub pid: u32,
    /// Process start time (FILETIME); a different value means the pid was reused.
    pub created: u64,
    pub priority: u32,
    /// (ControlMask, StateMask) of the power throttling state; None = not readable, left alone.
    pub throttle: Option<(u32, u32)>,
}

/// Processes that draw the desktop, take input or let you stop things: slowing them makes the
/// PC feel frozen, so boost leaves them alone.
const KEEP: &[&str] = &[
    "explorer.exe",
    "dwm.exe",
    "csrss.exe",
    "winlogon.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "ctfmon.exe",
    "textinputhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "applicationframehost.exe",
    "taskmgr.exe",
    "audiodg.exe",
    "lockapp.exe",
    "logonui.exe",
];

pub fn path() -> PathBuf {
    crate::data_dir().join("boost.json")
}

/// Active boost. Ending it (or dropping it) restores every process.
pub struct Boost {
    saved: Vec<Saved>,
    file: PathBuf,
    own_priority: Option<u32>,
    ended: bool,
}

impl Boost {
    /// How many other programs were put in efficiency mode.
    pub fn count(&self) -> usize {
        self.saved.len()
    }

    /// Restores everything. Returns how many processes were put back.
    pub fn end(mut self) -> usize {
        self.restore()
    }

    fn restore(&mut self) -> usize {
        if self.ended {
            return 0;
        }
        self.ended = true;
        let n = self.saved.iter().filter(|s| sys::restore(s)).count();
        if let Some(p) = self.own_priority {
            sys::set_own_priority(p);
        }
        let _ = std::fs::remove_file(&self.file);
        n
    }
}

impl Drop for Boost {
    fn drop(&mut self) {
        self.restore();
    }
}

/// Processes boost would slow down: this session, minus this app, its children and [`KEEP`].
pub fn candidates() -> Vec<u32> {
    sys::candidates(KEEP)
}

/// Puts every eligible process of this session in efficiency mode.
pub fn start() -> Boost {
    start_for(&candidates(), &path(), false)
}

/// Puts the given processes in efficiency mode, recording the originals in `file` first.
/// `raise_self` also runs this process above normal.
pub fn start_for(pids: &[u32], file: &Path, raise_self: bool) -> Boost {
    // A leftover from a crash is put back first, so its originals are not lost.
    recover_from(file);
    let saved: Vec<Saved> = pids.iter().filter_map(|&pid| sys::read(pid)).filter(|s| !sys::already_efficient(s)).collect();
    if !saved.is_empty() {
        if let Some(d) = file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(file, serde_json::to_string(&saved).unwrap_or_default());
    }
    let saved: Vec<Saved> = saved.into_iter().filter(sys::make_efficient).collect();
    let own_priority = if raise_self { sys::raise_self() } else { None };
    Boost { saved, file: file.to_path_buf(), own_priority, ended: false }
}

/// Undoes a boost the app could not end (crash, forced close). Returns how many were put back.
pub fn recover() -> usize {
    recover_from(&path())
}

pub fn recover_from(file: &Path) -> usize {
    let Ok(text) = std::fs::read_to_string(file) else { return 0 };
    let saved: Vec<Saved> = serde_json::from_str(&text).unwrap_or_default();
    let n = saved.iter().filter(|s| sys::restore(s)).count();
    let _ = std::fs::remove_file(file);
    n
}

/// Current priority class and whether EcoQoS is on, for tests and checks.
pub fn state_of(pid: u32) -> Option<(u32, bool)> {
    sys::state_of(pid)
}

#[cfg(windows)]
mod sys {
    use super::Saved;
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetPriorityClass, GetProcessInformation, GetProcessTimes, OpenProcess, ProcessPowerThrottling, SetPriorityClass,
        SetProcessInformation, ABOVE_NORMAL_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    };

    struct H(HANDLE);
    impl Drop for H {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    fn open(pid: u32) -> Option<H> {
        let h = unsafe { OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        (!h.is_null()).then_some(H(h))
    }

    fn created(h: &H) -> Option<u64> {
        let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut c, mut e, mut k, mut u) = (z, z, z, z);
        (unsafe { GetProcessTimes(h.0, &mut c, &mut e, &mut k, &mut u) } != 0).then(|| ((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64)
    }

    fn throttle(h: &H) -> Option<(u32, u32)> {
        let mut s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: 0, StateMask: 0 };
        let ok = unsafe { GetProcessInformation(h.0, ProcessPowerThrottling, &mut s as *mut _ as *mut _, std::mem::size_of_val(&s) as u32) } != 0;
        ok.then_some((s.ControlMask, s.StateMask))
    }

    fn set_throttle(h: &H, control: u32, state: u32) -> bool {
        let s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: control, StateMask: state };
        unsafe { SetProcessInformation(h.0, ProcessPowerThrottling, &s as *const _ as *const _, std::mem::size_of_val(&s) as u32) != 0 }
    }

    /// Processes of this session other than this one, its descendants (WebView2) and `keep`.
    pub fn candidates(keep: &[&str]) -> Vec<u32> {
        let mut all = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return Vec::new();
            }
            let snap = H(snap);
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap.0, &mut e) != 0;
            while ok {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                all.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase()));
                ok = Process32NextW(snap.0, &mut e) != 0;
            }
        }
        let me = unsafe { GetCurrentProcessId() };
        let session = |pid: u32| {
            let mut s = u32::MAX;
            (unsafe { ProcessIdToSessionId(pid, &mut s) } != 0).then_some(s)
        };
        let Some(my_session) = session(me) else { return Vec::new() };
        // This process and everything it started (parents can be gone, so walk with a depth limit).
        let mut mine = vec![me];
        loop {
            let more: Vec<u32> = all.iter().filter(|(p, pp, _)| mine.contains(pp) && !mine.contains(p) && *p != 0).map(|(p, ..)| *p).collect();
            if more.is_empty() || mine.len() > 4096 {
                break;
            }
            mine.extend(more);
        }
        all.iter()
            .filter(|(p, _, name)| *p > 4 && !mine.contains(p) && !keep.contains(&name.as_str()) && session(*p) == Some(my_session))
            .map(|(p, ..)| *p)
            .collect()
    }

    pub fn read(pid: u32) -> Option<Saved> {
        let h = open(pid)?;
        let priority = unsafe { GetPriorityClass(h.0) };
        if priority == 0 {
            return None;
        }
        Some(Saved { pid, created: created(&h)?, priority, throttle: throttle(&h) })
    }

    pub fn already_efficient(s: &Saved) -> bool {
        s.priority == IDLE_PRIORITY_CLASS && s.throttle.is_some_and(|(c, st)| c & st & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0)
    }

    pub fn make_efficient(s: &Saved) -> bool {
        let Some(h) = open(s.pid) else { return false };
        if created(&h) != Some(s.created) {
            return false;
        }
        let p = unsafe { SetPriorityClass(h.0, IDLE_PRIORITY_CLASS) } != 0;
        let t = s.throttle.is_some() && set_throttle(&h, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_EXECUTION_SPEED);
        p || t
    }

    pub fn restore(s: &Saved) -> bool {
        let Some(h) = open(s.pid) else { return false };
        if created(&h) != Some(s.created) {
            return false; // pid reused by another program
        }
        let p = unsafe { SetPriorityClass(h.0, if s.priority == 0 { NORMAL_PRIORITY_CLASS } else { s.priority }) } != 0;
        if let Some((c, st)) = s.throttle {
            set_throttle(&h, c, st);
        }
        p
    }

    pub fn raise_self() -> Option<u32> {
        unsafe {
            let h = GetCurrentProcess();
            let old = GetPriorityClass(h);
            (old != 0 && SetPriorityClass(h, ABOVE_NORMAL_PRIORITY_CLASS) != 0).then_some(old)
        }
    }

    pub fn set_own_priority(p: u32) {
        unsafe { SetPriorityClass(GetCurrentProcess(), p) };
    }

    pub fn state_of(pid: u32) -> Option<(u32, bool)> {
        let h = open(pid)?;
        let p = unsafe { GetPriorityClass(h.0) };
        let eco = throttle(&h).is_some_and(|(c, st)| c & st & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0);
        Some((p, eco))
    }
}

#[cfg(not(windows))]
mod sys {
    use super::Saved;
    pub fn candidates(_: &[&str]) -> Vec<u32> {
        Vec::new()
    }
    pub fn read(_: u32) -> Option<Saved> {
        None
    }
    pub fn already_efficient(_: &Saved) -> bool {
        true
    }
    pub fn make_efficient(_: &Saved) -> bool {
        false
    }
    pub fn restore(_: &Saved) -> bool {
        false
    }
    pub fn raise_self() -> Option<u32> {
        None
    }
    pub fn set_own_priority(_: u32) {}
    pub fn state_of(_: u32) -> Option<(u32, bool)> {
        None
    }
}
