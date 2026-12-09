//! CPU 사용 한도: the whole app (every thread, including the PNG optimizer's own threads) is put
//! in a Windows job object with a hard CPU cap, so it never takes more than the chosen share of
//! the PC. Transparent compression runs inside Windows (it shows as "System"), which the cap
//! cannot reach, so [`workers`] also limits how many files are compressed at once.
use std::sync::OnceLock;

/// Limits the user can pick (percent of the whole CPU). 100 = no limit.
pub const CHOICES: [u32; 4] = [25, 50, 75, 100];
pub const DEFAULT: u32 = 50;

pub fn clamp(pct: u32) -> u32 {
    if pct == 0 {
        DEFAULT
    } else {
        pct.clamp(10, 100)
    }
}

pub fn cores() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4)
}

/// Files handled at the same time under a `pct` limit: that share of the cores, at least one.
/// `AXNOX_STORAGE_WORKERS` overrides it (tests, benchmarks).
pub fn workers(pct: u32) -> usize {
    if let Some(n) = std::env::var("AXNOX_STORAGE_WORKERS").ok().and_then(|v| v.parse::<usize>().ok()) {
        return n.clamp(1, 64);
    }
    let pct = clamp(pct) as usize;
    (cores() * pct).div_ceil(100).clamp(1, 64)
}

static JOB: OnceLock<usize> = OnceLock::new();

/// Caps this process at `pct` percent of the whole CPU (100 removes the cap).
/// Returns false when Windows refused (the app then runs without a cap).
pub fn limit(pct: u32) -> bool {
    sys::limit(&JOB, clamp(pct))
}

#[cfg(windows)]
mod sys {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectCpuRateControlInformation, SetInformationJobObject, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION,
        JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    pub fn limit(job: &OnceLock<usize>, pct: u32) -> bool {
        let h = *job.get_or_init(|| unsafe {
            let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if h.is_null() || AssignProcessToJobObject(h, GetCurrentProcess()) == 0 {
                return 0;
            }
            h as usize
        });
        if h == 0 {
            return false;
        }
        let info = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
            ControlFlags: if pct >= 100 { 0 } else { JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP },
            // In 1/100 of a percent of the whole machine.
            Anonymous: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0 { CpuRate: pct.min(100) * 100 },
        };
        unsafe { SetInformationJobObject(h as _, JobObjectCpuRateControlInformation, &info as *const _ as *const _, std::mem::size_of_val(&info) as u32) != 0 }
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn limit(_: &std::sync::OnceLock<usize>, _: u32) -> bool {
        false
    }
}
