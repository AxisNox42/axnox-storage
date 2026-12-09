//! Real 고속 모드 on this PC's running programs, for about a second. Run by hand:
//!   cargo test --test boost_live -- --ignored --nocapture
// Windows behaviour (NTFS/WOF, process priorities, job objects); macOS has its own tests in src/.
#![cfg(windows)]
use axnox_storage::boost;

#[test]
#[ignore]
fn boost_whole_session_and_back() {
    let pids = boost::candidates();
    let before: Vec<(u32, Option<(u32, bool)>)> = pids.iter().map(|&p| (p, boost::state_of(p))).collect();
    let dir = std::env::temp_dir().join("axnox-boost-live");
    let file = dir.join("boost.json");
    let b = boost::start_for(&pids, &file, true);
    let n = b.count();
    let idle = pids.iter().filter(|&&p| boost::state_of(p).is_some_and(|s| s == (0x40, true))).count();
    std::thread::sleep(std::time::Duration::from_millis(800));
    let back = b.end();
    // A program may exit meanwhile (then it reads as None); every one still running must be as before.
    let differ: Vec<_> = before.iter().filter_map(|(p, s)| boost::state_of(*p).filter(|now| Some(*now) != *s).map(|now| (*p, *s, now))).collect();
    println!("candidates={} changed={n} idle+eco during={idle} restored={back} differ={differ:?}", pids.len());
    assert!(n > 0, "some programs were slowed");
    assert!(idle >= n.saturating_sub(2), "changed ones are in efficiency mode");
    assert!(differ.is_empty(), "everything is back as it was");
    assert!(!file.exists());
}
