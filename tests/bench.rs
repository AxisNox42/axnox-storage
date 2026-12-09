//! Speed check (run by hand): `cargo test --release --test bench -- --ignored --nocapture`
//! with AXNOX_BENCH_SRC set to a folder of real files (copied, never touched).
// Windows behaviour (NTFS/WOF, process priorities, job objects); macOS has its own tests in src/.
#![cfg(windows)]
use axnox_storage::scan;
use axnox_storage::settings::{Methods, Scope, Settings};
use axnox_storage::{apply, wof};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime};

#[test]
#[ignore]
fn wof_parallel_speed() {
    let src = PathBuf::from(std::env::var("AXNOX_BENCH_SRC").expect("AXNOX_BENCH_SRC"));
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join("bench");
    let _ = std::fs::remove_dir_all(&base);
    let old = SystemTime::now() - Duration::from_secs(60 * 86_400);
    let mut total = 0u64;
    for e in std::fs::read_dir(&src).unwrap().flatten() {
        if total > 300 << 20 { break; }
        let p = e.path();
        if p.extension().is_some_and(|x| x == "dll") && e.metadata().map(|m| m.len() > 64 << 10).unwrap_or(false) {
            for run in ["seq", "par"] {
                let d = base.join(run);
                std::fs::create_dir_all(&d).unwrap();
                let t = d.join(p.file_name().unwrap());
                if std::fs::copy(&p, &t).is_ok() {
                    std::fs::OpenOptions::new().write(true).open(&t).unwrap().set_modified(old).unwrap();
                }
            }
            total += e.metadata().unwrap().len();
        }
    }
    for (run, workers) in [("seq", "1"), ("par", "")] {
        let d = base.join(run);
        let s = Settings { scopes: vec![Scope { path: d.to_string_lossy().into(), on: true }], excludes: vec![], min_age_days: 14, methods: Methods { cleanup: false, dupes: false, wof: true, png: false }, ..Default::default() };
        let mut a = scan::analyze(&s, &|_| {}, &AtomicBool::new(false)).unwrap();
        for g in a.groups.iter_mut() { g.chosen = Some(wof::Algo::Lzx); g.ratio = 0.3; }
        if workers.is_empty() { std::env::remove_var("AXNOX_STORAGE_WORKERS") } else { std::env::set_var("AXNOX_STORAGE_WORKERS", workers) }
        let n = a.wof.len();
        let t = Instant::now();
        let r = apply::apply_with("wof", &mut a, &|_| {}, &AtomicBool::new(false), &base.join("h.json")).unwrap();
        let secs = t.elapsed().as_secs_f64();
        println!("{run}: workers={} files={n} done={} saved={} MB in {:.1}s → {:.0} MB/s input", if workers.is_empty() { axnox_storage::cpu::workers(100) } else { 1 }, r.done, r.saved >> 20, secs, (total >> 20) as f64 / secs);
    }
    let _ = std::fs::remove_dir_all(&base);
}
