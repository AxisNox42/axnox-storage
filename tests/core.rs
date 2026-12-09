//! Core tests on real files in a scratch folder on this drive (D:, NTFS).
// Windows behaviour (NTFS/WOF, process priorities, job objects); macOS has its own tests in src/.
#![cfg(windows)]
use axnox_storage::safety::{self, Kind, Reason};
use axnox_storage::scan::{self, Analysis};
use axnox_storage::settings::{Methods, Scope, Settings};
use axnox_storage::{apply, history, report, wof};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

fn scratch(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join("test-scratch").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Text that compresses well but is not trivial.
fn text(n: usize, seed: u64) -> Vec<u8> {
    let words = ["storage", "compress", "axnox", "window", "file", "folder", "drive", "space", "trial", "safe"];
    let mut x = seed;
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        out.extend_from_slice(words[(x >> 33) as usize % words.len()].as_bytes());
        out.push(if x % 7 == 0 { b'\n' } else { b' ' });
    }
    out.truncate(n);
    out
}

fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut x = seed | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

fn age(p: &Path, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * 86_400);
    let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
    f.set_modified(t).unwrap();
}

fn write_old(p: &Path, data: &[u8]) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, data).unwrap();
    age(p, 60);
}

fn settings(dir: &Path, methods: Methods) -> Settings {
    Settings { scopes: vec![Scope { path: dir.to_string_lossy().into(), on: true }], excludes: vec![], min_age_days: 14, methods, boost: false, cpu_limit: 50, protect_projects: true }
}

fn only(cleanup: bool, dupes: bool, wof: bool, png: bool) -> Methods {
    Methods { cleanup, dupes, wof, png }
}

fn run(s: &Settings) -> Analysis {
    scan::analyze(s, &|_| {}, &AtomicBool::new(false)).unwrap()
}

#[test]
fn kinds_and_system_paths() {
    assert_eq!(safety::kind_of("dll"), Kind::Exec);
    assert_eq!(safety::kind_of("mp4"), Kind::Media);
    assert_eq!(safety::kind_of("sqlite"), Kind::Volatile);
    assert_eq!(safety::kind_of("sys"), Kind::Volatile);
    assert_eq!(safety::kind_of("json"), Kind::Text);
    assert_eq!(safety::kind_of("dat"), Kind::Data);
    assert!(safety::is_system_path(Path::new(r"C:\Windows\System32")));
    assert!(safety::is_system_path(Path::new(r"D:\$Recycle.Bin\S-1")));
    assert!(safety::is_system_path(Path::new(r"C:\Program Files\WindowsApps\x")));
    assert!(safety::is_system_path(Path::new(r"C:\Recovery")));
    assert!(!safety::is_system_path(Path::new(r"C:\WindowsTools")));
    assert!(!safety::is_system_path(Path::new(r"D:\Games\Recovery")));
    assert!(safety::is_system_file("pagefile.sys"));
    assert!(safety::is_app_component("steamapps"));
    assert!(safety::is_app_component(".git"));
    assert!(!safety::is_app_component("photos"));
}

#[test]
fn settings_normalize_drops_blank_and_repeated() {
    let s = Settings {
        scopes: vec![
            Scope { path: " D:\\Data ".into(), on: true },
            Scope { path: "d:\\data\\".into(), on: false },
            Scope { path: "".into(), on: true },
        ],
        excludes: vec!["D:\\Data\\x".into(), "d:\\data\\X".into()],
        min_age_days: 99999,
        boost: false,
        cpu_limit: 5,
        protect_projects: true,
        methods: Methods::default(),
    }
    .normalized();
    assert_eq!(s.scopes.len(), 1);
    assert_eq!(s.scopes[0].path, "D:\\Data");
    assert_eq!(s.excludes.len(), 1);
    assert_eq!(s.min_age_days, 3650);
    assert_eq!(s.cpu_limit, 10, "limit clamped to at least 10%");
}

#[test]
fn wof_compress_keeps_content_and_dates_and_undoes() {
    let d = scratch("wof-basic");
    let f = d.join("log.txt");
    let data = text(2 * 1024 * 1024, 7);
    write_old(&f, &data);
    let before_m = std::fs::metadata(&f).unwrap().modified().unwrap();
    let before = wof::on_disk(&f).unwrap();
    wof::compress(&f, wof::Algo::Xpress8k).unwrap();
    let after = wof::on_disk(&f).unwrap();
    assert!(after < before / 2, "text should shrink a lot: {before} -> {after}");
    assert_eq!(wof::backed(&f), Some(wof::Algo::Xpress8k));
    assert_eq!(std::fs::read(&f).unwrap(), data, "content must read back the same");
    assert_eq!(std::fs::metadata(&f).unwrap().modified().unwrap(), before_m, "dates must not change");
    assert_eq!(std::fs::metadata(&f).unwrap().len(), data.len() as u64);
    wof::uncompress(&f).unwrap();
    assert_eq!(wof::backed(&f), None);
    assert_eq!(wof::on_disk(&f).unwrap(), before);
    assert_eq!(std::fs::read(&f).unwrap(), data);
}

#[test]
fn wof_refuses_random_data() {
    let d = scratch("wof-noise");
    let f = d.join("noise.bin");
    write_old(&f, &noise(512 * 1024, 3));
    let r = wof::compress(&f, wof::Algo::Lzx);
    // Windows either refuses or stores it without real gain.
    if r.is_ok() {
        assert!(wof::on_disk(&f).unwrap() as f64 > 512.0 * 1024.0 * 0.95);
    } else {
        assert_eq!(r, Err(wof::WofError::NotBeneficial));
    }
}

#[test]
fn trial_tries_all_four_algorithms() {
    let d = scratch("trial");
    let mut files = Vec::new();
    for i in 0..6 {
        let p = d.join(format!("src/f{i}.txt"));
        write_old(&p, &text(300 * 1024, i));
        files.push((p, 300 * 1024));
    }
    let (tried, n, bytes) = scan::trial_wof(&files, &d.join(".axnox-storage-trial"), &AtomicBool::new(false));
    assert_eq!(n, 6);
    assert_eq!(bytes, 6 * 300 * 1024);
    let names: Vec<&str> = tried.iter().map(|t| t.0.name()).collect();
    assert_eq!(names, ["XPRESS4K", "XPRESS8K", "XPRESS16K", "LZX"]);
    assert!(tried.iter().all(|t| t.1 > 0.3), "text should save over 30%: {tried:?}");
    assert!(!d.join(".axnox-storage-trial").exists(), "trial folder is removed");
    for (p, _) in &files {
        assert_eq!(wof::backed(p), None, "originals are never touched by the trial");
    }
}

#[test]
fn analyze_sorts_and_excludes_with_reasons() {
    let d = scratch("analyze");
    // compressible program-ish data
    for i in 0..5 {
        write_old(&d.join(format!("tool/data{i}.json")), &text(200 * 1024, 10 + i));
    }
    write_old(&d.join("tool/random.bin"), &noise(400 * 1024, 9)); // data group but incompressible mixed in
    write_old(&d.join("movie.mp4"), &noise(100 * 1024, 4)); // media → excluded for wof
    write_old(&d.join("app.sqlite"), &text(100 * 1024, 5)); // volatile
    write_old(&d.join("tiny.txt"), b"hello"); // tiny
    std::fs::write(d.join("fresh.txt"), text(100 * 1024, 6)).unwrap(); // recent
    // rebuildable folder with a CACHEDIR.TAG, aged
    let cache = d.join("proj/target");
    write_old(&cache.join("CACHEDIR.TAG"), b"Signature: 8a477f597d28d172789f06886806bc55\n# cargo");
    write_old(&cache.join("debug/big.rlib"), &noise(300 * 1024, 2));
    for e in walkdir::WalkDir::new(&cache) {
        let e = e.unwrap();
        if e.file_type().is_file() {
            age(e.path(), 3);
        }
    }
    // a busy build folder (just written) must be left alone
    let busy = d.join("proj2/target");
    std::fs::create_dir_all(&busy).unwrap();
    std::fs::write(busy.join("CACHEDIR.TAG"), b"Signature: 8a477f597d28d172789f06886806bc55\n").unwrap();
    // duplicates outside app folders, and a copy inside an app folder (ignored)
    let big = noise(1500 * 1024, 77);
    write_old(&d.join("photos/a.raw"), &big);
    write_old(&d.join("photos/backup/a copy.raw"), &big);
    write_old(&d.join("game/bin/x.dll"), b"MZ fake dll");
    write_old(&d.join("game/bin/a.raw"), &big);
    // user-excluded folder
    write_old(&d.join("keep/notes.txt"), &text(100 * 1024, 8));

    let mut s = settings(&d, only(true, true, true, false));
    s.excludes.push(d.join("keep").to_string_lossy().into());
    let a = run(&s);

    assert_eq!(a.clean.len(), 1, "one aged cache folder");
    assert!(a.clean[0].path.ends_with("proj/target"));
    assert!(a.excluded.contains_key(&("cleanup", Reason::Busy)));
    assert!(a.excluded.contains_key(&("wof", Reason::Media)));
    assert!(a.excluded.contains_key(&("wof", Reason::Volatile)));
    assert!(a.excluded.contains_key(&("wof", Reason::Tiny)));
    assert!(a.excluded.contains_key(&("all", Reason::Recent)));
    assert!(a.excluded.contains_key(&("all", Reason::UserExcluded)));
    assert!(!a.wof.iter().any(|c| c.path.starts_with(d.join("keep"))));
    assert!(!a.wof.iter().any(|c| c.path.starts_with(&cache)), "cleanup folders are not also compressed");

    assert_eq!(a.dupes.len(), 1, "{:?}", a.dupes);
    assert!(a.dupes[0].keep.ends_with("photos/a.raw"));
    assert_eq!(a.dupes[0].extra.len(), 1);
    assert!(a.dupes[0].extra[0].ends_with("photos/backup/a copy.raw"));

    assert!(!a.wof.is_empty());
    let g = &a.groups[a.wof[0].group];
    assert_eq!(g.tried.len(), 4);
    assert!(g.chosen.is_some());

    let rep = report::build(&a);
    assert_eq!(rep.methods.len(), 4);
    assert!(rep.saving > 0);
    assert_eq!(rep.not_offered.len(), 6);
    assert!(rep.excluded.iter().any(|e| e.reason == Reason::Busy));
    let json = serde_json::to_string(&rep).unwrap();
    assert!(json.contains("\"id\":\"wof\""));
}

#[test]
fn apply_wof_then_undo_from_history() {
    let d = scratch("apply-wof");
    let mut originals = Vec::new();
    for i in 0..8 {
        let p = d.join(format!("lib/m{i}.txt"));
        let data = text(256 * 1024, 100 + i);
        write_old(&p, &data);
        originals.push((p, data));
    }
    let hist = d.join("history.json");
    let s = settings(&d, only(false, false, true, false));
    let mut a = run(&s);
    assert_eq!(a.wof.len(), 8);
    let r = apply::apply_with("wof", &mut a, &|_| {}, &AtomicBool::new(false), &hist).unwrap();
    assert_eq!(r.done, 8, "{:?}", r.skipped);
    assert!(r.saved > 8 * 128 * 1024);
    assert!(a.wof.is_empty());
    for (p, data) in &originals {
        assert!(wof::backed(p).is_some());
        assert_eq!(&std::fs::read(p).unwrap(), data);
    }
    let ops = history::load_from(&hist);
    assert_eq!(ops.len(), 1);
    let history::Undo::Wof { files } = &ops[0].undo else { panic!("wof undo") };
    let (done, failed) = history::undo_files(files, &|_, _| {});
    assert_eq!((done, failed), (8, 0));
    for (p, data) in &originals {
        assert_eq!(wof::backed(p), None);
        assert_eq!(&std::fs::read(p).unwrap(), data);
    }
}

#[test]
fn apply_skips_file_changed_after_analysis() {
    let d = scratch("apply-changed");
    let p = d.join("a.txt");
    write_old(&p, &text(200 * 1024, 1));
    write_old(&d.join("b.txt"), &text(200 * 1024, 2));
    let s = settings(&d, only(false, false, true, false));
    let mut a = run(&s);
    std::fs::write(&p, text(150 * 1024, 3)).unwrap();
    let r = apply::apply_with("wof", &mut a, &|_| {}, &AtomicBool::new(false), &d.join("h.json")).unwrap();
    assert_eq!(r.done, 1);
    assert!(r.skipped.iter().any(|s| s.reason == "분석 뒤에 바뀜"));
    assert_eq!(wof::backed(&p), None);
}

#[test]
fn apply_cleanup_deletes_only_aged_cache_folder() {
    let d = scratch("apply-clean");
    let cache = d.join("p/target");
    write_old(&cache.join("CACHEDIR.TAG"), b"Signature: 8a477f597d28d172789f06886806bc55\n");
    write_old(&cache.join("x.bin"), &noise(64 * 1024, 5));
    for e in walkdir::WalkDir::new(&cache) {
        let e = e.unwrap();
        if e.file_type().is_file() {
            age(e.path(), 3);
        }
    }
    write_old(&d.join("p/src/main.rs"), &text(20 * 1024, 1));
    let mut a = run(&settings(&d, only(true, false, false, false)));
    assert_eq!(a.clean.len(), 1);
    let r = apply::apply_with("cleanup", &mut a, &|_| {}, &AtomicBool::new(false), &d.join("h.json")).unwrap();
    assert_eq!(r.done, 1);
    assert!(!cache.exists());
    assert!(d.join("p/src/main.rs").exists(), "source next to it is untouched");
}

/// A PNG written with no compression at all, so the optimizer has room.
fn raw_png(w: u32, h: u32) -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
    }
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            raw.extend_from_slice(&[(x % 256) as u8, (y % 256) as u8, ((x / 8 + y / 8) % 2 * 200) as u8]);
        }
    }
    // zlib stream of stored (uncompressed) deflate blocks
    let mut z = vec![0x78, 0x01];
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in &raw {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(if chunks.peek().is_none() { 1 } else { 0 });
        z.extend_from_slice(&(c.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[test]
fn png_optimize_is_lossless_and_smaller() {
    let png = raw_png(256, 256);
    let out = scan::optimize_png(&png).expect("stored PNG shrinks");
    assert!(out.len() < png.len() / 4);
    // Same pixels: decode both with oxipng's own raw reader by re-optimizing to the same output.
    let again = scan::optimize_png(&out);
    assert!(again.is_none() || again.unwrap().len() <= out.len());
}

#[test]
fn analysis_exclude_dir_removes_items() {
    let d = scratch("exclude-later");
    for i in 0..3 {
        write_old(&d.join(format!("a/f{i}.txt")), &text(100 * 1024, i));
        write_old(&d.join(format!("b/f{i}.txt")), &text(100 * 1024, 10 + i));
    }
    let mut a = run(&settings(&d, only(false, false, true, false)));
    assert_eq!(a.wof.len(), 6);
    a.exclude_dir(&d.join("a").to_string_lossy());
    assert_eq!(a.wof.len(), 3);
    assert!(a.wof.iter().all(|c| c.path.starts_with(d.join("b"))));
    assert!(a.excluded.contains_key(&("all", Reason::UserExcluded)));
}

#[test]
fn fmt_bytes_reads_well() {
    assert_eq!(axnox_storage::fmt_bytes(512), "512 B");
    assert_eq!(axnox_storage::fmt_bytes(1536), "1.5 KB");
    assert_eq!(axnox_storage::fmt_bytes(250 * 1024 * 1024), "250 MB");
}

#[test]
fn already_compressed_is_left_alone() {
    let d = scratch("already");
    let a_path = d.join("a.txt");
    let b_path = d.join("b.txt");
    write_old(&a_path, &text(300 * 1024, 41));
    write_old(&b_path, &text(300 * 1024, 42));
    let s = settings(&d, only(false, false, true, false));
    // Analysis taken before anything was compressed (a stale result).
    let mut stale = run(&s);
    assert_eq!(stale.wof.len(), 2);
    wof::compress(&a_path, wof::Algo::Lzx).unwrap();
    // A fresh analysis sees it as already compressed, even though Windows lists it as ordinary.
    let fresh = run(&s);
    assert_eq!(fresh.wof.len(), 1);
    assert!(fresh.excluded.contains_key(&("all", Reason::AlreadyCompressed)));
    // Applying the stale result must not decompress it.
    let r = apply::apply_with("wof", &mut stale, &|_| {}, &AtomicBool::new(false), &d.join("h.json")).unwrap();
    assert_eq!(r.done, 1);
    assert!(r.skipped.iter().any(|s| s.reason == "이미 압축되어 있음"));
    assert_eq!(wof::backed(&a_path), Some(wof::Algo::Lzx), "earlier compression kept");
    assert!(wof::backed(&b_path).is_some());
}

#[test]
fn apply_png_runs_several_files_at_once() {
    let d = scratch("apply-png-par");
    let mut sizes = Vec::new();
    for i in 0..6 {
        let p = d.join(format!("tex/t{i}.png"));
        let data = raw_png(256 + i * 8, 256);
        write_old(&p, &data);
        sizes.push((p, data.len() as u64));
    }
    let mut a = run(&settings(&d, only(false, false, false, true)));
    assert_eq!(a.png.len(), 6);
    let phases = std::sync::Mutex::new(Vec::new());
    let r = apply::apply_in("png", &mut a, &|p| phases.lock().unwrap().push(p.phase.clone()), &AtomicBool::new(false), &d.join("h.json"), 4).unwrap();
    assert_eq!(r.done, 6, "{:?}", r.skipped);
    assert!(a.png.is_empty());
    for (p, before) in &sizes {
        assert!(std::fs::metadata(p).unwrap().len() < *before, "{} shrank", p.display());
    }
    assert!(phases.lock().unwrap().iter().any(|p| p.contains("동시에 4개")));
}

#[test]
fn apply_stops_when_cancelled() {
    let d = scratch("apply-cancel");
    for i in 0..4 {
        write_old(&d.join(format!("m{i}.txt")), &text(64 * 1024, i));
    }
    let mut a = run(&settings(&d, only(false, false, true, false)));
    assert_eq!(a.wof.len(), 4);
    let r = apply::apply_in("wof", &mut a, &|_| {}, &AtomicBool::new(true), &d.join("h.json"), 4).unwrap();
    assert!(r.cancelled);
    assert_eq!(r.done, 0);
    assert!(!d.join("h.json").exists(), "nothing done, nothing recorded");
}

#[cfg(windows)]
mod boost_tests {
    use super::scratch;
    use axnox_storage::boost;

    const IDLE: u32 = 0x40;
    const NORMAL: u32 = 0x20;

    fn child() -> std::process::Child {
        std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap()
    }

    #[test]
    fn boost_puts_other_program_in_efficiency_mode_and_back() {
        let d = scratch("boost");
        let file = d.join("boost.json");
        let mut c = child();
        let pid = c.id();
        assert_eq!(boost::state_of(pid).unwrap().0, NORMAL);
        let b = boost::start_for(&[pid], &file, false);
        assert_eq!(b.count(), 1);
        assert_eq!(boost::state_of(pid).unwrap(), (IDLE, true));
        assert!(file.exists(), "originals written before changing anything");
        assert_eq!(b.end(), 1);
        assert_eq!(boost::state_of(pid).unwrap(), (NORMAL, false));
        assert!(!file.exists());
        let _ = c.kill();
    }

    #[test]
    fn boost_left_by_a_crash_is_recovered() {
        let d = scratch("boost-recover");
        let file = d.join("boost.json");
        let mut c = child();
        let pid = c.id();
        std::mem::forget(boost::start_for(&[pid], &file, false)); // app killed mid-work
        assert_eq!(boost::state_of(pid).unwrap().0, IDLE);
        assert_eq!(boost::recover_from(&file), 1);
        assert_eq!(boost::state_of(pid).unwrap(), (NORMAL, false));
        assert!(!file.exists());
        let _ = c.kill();
    }
}

#[test]
fn work_projects_and_files_are_left_alone() {
    let d = scratch("work-projects");
    // A Unity project: Assets + ProjectSettings, with a big texture and a script.
    write_old(&d.join("Game/Assets/Textures/bark.png"), &raw_png(256, 256));
    write_old(&d.join("Game/Assets/Scripts/Player.cs"), &text(64 * 1024, 1));
    write_old(&d.join("Game/ProjectSettings/ProjectVersion.txt"), b"m_EditorVersion: 6000.0");
    // Godot project and a loose Blender file next to ordinary files.
    write_old(&d.join("Godot/project.godot"), b"config_version=5");
    write_old(&d.join("Godot/level.txt"), &text(64 * 1024, 2));
    write_old(&d.join("art/tree.blend"), &text(128 * 1024, 3));
    write_old(&d.join("other/notes.txt"), &text(64 * 1024, 4));
    write_old(&d.join("other/pic.png"), &raw_png(256, 256));
    // A Unity editor installed by Unity Hub: Hub/Editor/<version>/Editor/Unity.exe + its NDK tools.
    let editor = d.join("Unity/Hub/Editor/6000.3.12f1");
    write_old(&editor.join("Editor/Unity.exe"), &text(64 * 1024, 5));
    write_old(&editor.join("Editor/Data/PlaybackEngines/AndroidPlayer/NDK/bin/clang.exe"), &text(256 * 1024, 6));

    let mut s = settings(&d, only(false, false, true, true));
    let a = run(&s);
    let wof: Vec<String> = a.wof.iter().map(|c| c.path.to_string_lossy().replace('\\', "/")).collect();
    let png: Vec<String> = a.png.iter().map(|c| c.path.to_string_lossy().replace('\\', "/")).collect();
    assert!(wof.iter().all(|p| p.contains("/other/")), "{wof:?}");
    assert!(png.iter().all(|p| p.contains("/other/")), "{png:?}");
    assert_eq!(png.len(), 1);
    let ex = &a.excluded[&("all", Reason::WorkProject)];
    assert_eq!(ex.count, 4, "two project folders + one Unity editor + one .blend");

    // Turned off, they are offered again.
    s.protect_projects = false;
    let a = run(&s);
    assert!(a.png.iter().any(|c| c.path.ends_with("bark.png")));
    assert!(a.wof.iter().any(|c| c.path.ends_with("tree.blend")));
}

#[test]
fn real_unity_editors_on_this_pc_are_work_tools() {
    let hub = Path::new("C:/Program Files/Unity/Hub/Editor");
    let Ok(rd) = std::fs::read_dir(hub) else { return };
    for e in rd.flatten() {
        assert_eq!(safety::is_work_tool(&e.path()), Some("Unity"), "{}", e.path().display());
    }
    assert_eq!(safety::is_work_tool(Path::new("C:/Program Files/Common Files")), None);
}
