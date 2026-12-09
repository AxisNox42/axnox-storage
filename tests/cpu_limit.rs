//! The CPU limit caps this whole process (own test binary, so the cap does not slow other tests).
// Windows behaviour (NTFS/WOF, process priorities, job objects); macOS has its own tests in src/.
#![cfg(windows)]
use axnox_storage::cpu;
use std::time::{Duration, Instant};

fn cpu_time() -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut c, mut e, mut k, mut u) = (z, z, z, z);
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
    let t = |f: FILETIME| (((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64) as f64 / 1e7;
    t(k) + t(u)
}

/// Busy threads on every core for `secs`; returns the share of the whole CPU used (0..1).
fn burn(secs: f64) -> f64 {
    let n = cpu::cores();
    let (t0, w0) = (cpu_time(), Instant::now());
    std::thread::scope(|s| {
        for _ in 0..n {
            s.spawn(|| {
                let mut x = 1u64;
                while w0.elapsed() < Duration::from_secs_f64(secs) {
                    x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                }
                std::hint::black_box(x);
            });
        }
    });
    (cpu_time() - t0) / w0.elapsed().as_secs_f64() / n as f64
}

#[test]
fn limit_caps_the_whole_process_and_lifts() {
    assert_eq!(cpu::workers(25), cpu::cores().div_ceil(4));
    assert!(cpu::limit(25));
    let capped = burn(2.0);
    assert!(cpu::limit(100));
    let free = burn(1.0);
    println!("cores={} capped={capped:.2} free={free:.2}", cpu::cores());
    assert!(capped < 0.32, "25% cap held: {capped:.2}");
    assert!(free > 0.6, "no cap after lifting: {free:.2}");
}
