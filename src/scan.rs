//! Analysis: walk the scope, sort every file into a method or an exclusion reason,
//! then actually try each method on samples to see what it would save.
use crate::safety::{self, Kind, Reason};
use crate::settings::{Methods, Settings};
use crate::wof::{self, Algo};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};
use walkdir::WalkDir;

pub const MIN_WOF: u64 = 8 * 1024;
pub const MIN_PNG: u64 = 64 * 1024;
pub const MIN_DUPE: u64 = 1024 * 1024;
/// A method must save at least this share of a group to be offered.
pub const MIN_GAIN: f64 = 0.05;
/// Prefer a faster algorithm when it is within this much of the best one.
pub const SPEED_SLACK: f64 = 0.03;
pub const CANCELLED: &str = "취소했어요.";
const TEMP_AGE_DAYS: u32 = 7;
const BUSY_HOURS: u64 = 24;
const SAMPLE_FILES: usize = 40;
const SAMPLE_FILE_MAX: u64 = 16 * 1024 * 1024;
const SAMPLE_TOTAL: u64 = 64 * 1024 * 1024;
const TRIAL_DIR: &str = ".axnox-storage-trial";

const ATTR_HIDDEN: u32 = 0x2;
const ATTR_SYSTEM: u32 = 0x4;
const ATTR_COMPRESSED: u32 = 0x800;
const ATTR_OFFLINE: u32 = 0x1000;
const ATTR_ENCRYPTED: u32 = 0x4000;
const ATTR_SPARSE: u32 = 0x200;
const ATTR_REPARSE: u32 = 0x400;
const ATTR_RECALL_ON_OPEN: u32 = 0x40000;
const ATTR_RECALL_ON_DATA: u32 = 0x400000;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Progress {
    pub phase: String,
    pub files: u64,
    pub bytes: u64,
    pub done: u64,
    pub total: u64,
    pub current: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub enum Group {
    Exec,
    Text,
    Data,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Exec => "실행 파일·라이브러리",
            Group::Text => "텍스트·코드",
            Group::Data => "기타 데이터",
        }
    }
}

#[derive(Clone, Debug)]
pub struct WofCand {
    pub path: PathBuf,
    pub size: u64,
    pub group: usize,
}

#[derive(Clone, Debug)]
pub struct WofGroup {
    pub volume: String,
    pub group: Group,
    pub files: u64,
    pub bytes: u64,
    /// (algorithm, share saved, milliseconds) for every algorithm tried.
    pub tried: Vec<(Algo, f64, u64)>,
    pub sampled: u64,
    pub sample_bytes: u64,
    pub chosen: Option<Algo>,
    pub ratio: f64,
}

#[derive(Clone, Debug)]
pub struct PngCand {
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Clone, Debug, Default)]
pub struct PngTrial {
    pub sampled: u64,
    pub before: u64,
    pub after: u64,
    pub ratio: f64,
}

#[derive(Clone, Debug)]
pub struct DupeGroup {
    pub size: u64,
    pub keep: PathBuf,
    pub extra: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum CleanKind {
    CacheTag,
    Node,
    Pycache,
    Temp,
}

impl CleanKind {
    pub fn label(self) -> &'static str {
        match self {
            CleanKind::CacheTag => "캐시·빌드 폴더 (CACHEDIR.TAG)",
            CleanKind::Node => "node_modules",
            CleanKind::Pycache => "__pycache__",
            CleanKind::Temp => "7일 지난 임시 파일",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CleanCand {
    pub path: PathBuf,
    pub kind: CleanKind,
    pub size: u64,
    pub files: u64,
    pub temp_files: Vec<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct Excl {
    pub count: u64,
    pub bytes: u64,
    pub examples: Vec<String>,
}

/// Which method an exclusion applies to: "all", "cleanup", "dupes", "wof" or "png".
pub type ExKey = (&'static str, Reason);

#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub files: u64,
    pub bytes: u64,
    pub elapsed_ms: u64,
    pub methods: Methods,
    pub scopes: Vec<String>,
    pub wof: Vec<WofCand>,
    pub groups: Vec<WofGroup>,
    pub png: Vec<PngCand>,
    pub png_trial: Option<PngTrial>,
    pub dupes: Vec<DupeGroup>,
    pub dupe_checked: u64,
    pub clean: Vec<CleanCand>,
    pub excluded: BTreeMap<ExKey, Excl>,
}

impl Analysis {
    pub fn ex(&mut self, method: &'static str, reason: Reason, path: &Path, bytes: u64) {
        let e = self.excluded.entry((method, reason)).or_default();
        e.count += 1;
        e.bytes += bytes;
        if e.examples.len() < 3 {
            e.examples.push(path.to_string_lossy().into_owned());
        }
    }

    /// Drops everything under `dir` (a folder the user just excluded).
    pub fn exclude_dir(&mut self, dir: &str) {
        let d = safety::norm(dir);
        let mut gone = 0u64;
        let mut gone_bytes = 0u64;
        let mut count = |size: u64| {
            gone += 1;
            gone_bytes += size;
        };
        self.wof.retain(|c| !safety::path_under(&c.path, &d) || {
            count(c.size);
            false
        });
        self.png.retain(|c| !safety::path_under(&c.path, &d) || {
            count(c.size);
            false
        });
        self.clean.retain(|c| !safety::path_under(&c.path, &d) || {
            count(c.size);
            false
        });
        self.dupes.retain_mut(|g| {
            if safety::path_under(&g.keep, &d) {
                // The kept copy is now off limits: keep one of the others instead.
                if let Some(i) = g.extra.iter().position(|p| !safety::path_under(p, &d)) {
                    g.keep = g.extra.remove(i);
                } else {
                    return false;
                }
            }
            g.extra.retain(|p| !safety::path_under(p, &d));
            !g.extra.is_empty()
        });
        // Group totals follow the candidates that are left.
        for (i, g) in self.groups.iter_mut().enumerate() {
            let left: Vec<&WofCand> = self.wof.iter().filter(|c| c.group == i).collect();
            g.files = left.len() as u64;
            g.bytes = left.iter().map(|c| c.size).sum();
        }
        let e = self.excluded.entry(("all", Reason::UserExcluded)).or_default();
        e.count += gone.max(1);
        e.bytes += gone_bytes;
        if e.examples.len() < 3 {
            e.examples.push(dir.to_string());
        }
    }
}

struct Rec {
    path: PathBuf,
    size: u64,
    ext: String,
    scope: usize,
    vol: usize,
}

struct Vol {
    root: String,
    ntfs: bool,
}

fn attrs(md: &std::fs::Metadata) -> u32 {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        md.file_attributes()
    }
    // macOS: compressed files and iCloud "dataless" files (reading one downloads it)
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        let f = md.st_flags();
        let mut a = 0;
        if f & 0x20 != 0 {
            a |= ATTR_COMPRESSED;
        }
        if f & 0x4000_0000 != 0 {
            a |= ATTR_RECALL_ON_DATA;
        }
        a
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = md;
        0
    }
}

fn age_secs(md: &std::fs::Metadata, now: SystemTime) -> u64 {
    md.modified().ok().and_then(|m| now.duration_since(m).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn has_cachedir_tag(dir: &Path) -> bool {
    let Ok(mut f) = std::fs::File::open(dir.join("CACHEDIR.TAG")) else { return false };
    let mut head = [0u8; 43];
    f.read_exact(&mut head).is_ok() && &head == b"Signature: 8a477f597d28d172789f06886806bc55"
}

fn cleanup_kind(dir: &Path) -> Option<CleanKind> {
    let name = dir.file_name()?.to_string_lossy().to_lowercase();
    if name == "node_modules" && dir.parent().is_some_and(|p| p.join("package.json").is_file()) {
        return Some(CleanKind::Node);
    }
    if name == "__pycache__" {
        return Some(CleanKind::Pycache);
    }
    if has_cachedir_tag(dir) {
        return Some(CleanKind::CacheTag);
    }
    None
}

/// (bytes, files, seconds since the newest change) of a folder tree.
pub fn dir_size(dir: &Path, now: SystemTime, cancel: &AtomicBool) -> (u64, u64, u64) {
    let (mut bytes, mut files, mut newest) = (0u64, 0u64, u64::MAX);
    for e in WalkDir::new(dir).follow_links(false).into_iter().flatten() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(md) = e.metadata() else { continue };
        // Folder dates change when anything inside is listed or renamed; file dates tell real use.
        if md.is_file() {
            newest = newest.min(age_secs(&md, now));
            bytes += md.len();
            files += 1;
        }
    }
    (bytes, files, newest)
}

/// Removes scopes that sit inside another enabled scope.
fn top_scopes(settings: &Settings) -> Vec<PathBuf> {
    let on: Vec<String> = settings.scopes.iter().filter(|s| s.on).map(|s| s.path.clone()).collect();
    let mut out = Vec::new();
    for (i, s) in on.iter().enumerate() {
        let n = safety::norm(s);
        let inside = on.iter().enumerate().any(|(j, o)| {
            let m = safety::norm(o);
            j != i && n != m && safety::path_under(Path::new(s), &m)
        });
        let dup = on[..i].iter().any(|o| safety::norm(o) == n);
        if !inside && !dup {
            out.push(PathBuf::from(s));
        }
    }
    out
}

struct Ticker<'a> {
    on: &'a dyn Fn(&Progress),
    last: Instant,
    p: Progress,
}

impl Ticker<'_> {
    fn tick(&mut self, force: bool) {
        if force || self.last.elapsed() >= Duration::from_millis(120) {
            self.last = Instant::now();
            (self.on)(&self.p);
        }
    }
}

pub fn analyze(settings: &Settings, on: &dyn Fn(&Progress), cancel: &AtomicBool) -> Result<Analysis, String> {
    let started = Instant::now();
    let scopes = top_scopes(settings);
    if scopes.is_empty() {
        return Err("범위를 하나 이상 켜 주세요.".into());
    }
    let excludes: Vec<String> = settings.excludes.iter().map(|e| safety::norm(e)).collect();
    let m = settings.methods;
    let now = SystemTime::now();
    let temp = safety::temp_dir();
    let min_age = settings.min_age_days as u64 * 86_400;

    let mut a = Analysis { methods: m, scopes: scopes.iter().map(|s| s.to_string_lossy().into_owned()).collect(), ..Default::default() };
    let mut recs: Vec<Rec> = Vec::new();
    let mut dll_dirs: HashSet<PathBuf> = HashSet::new();
    let mut vols: Vec<Vol> = Vec::new();
    let mut vol_of_scope: Vec<usize> = Vec::new();
    let mut temp_old: Vec<(PathBuf, u64)> = Vec::new();
    let mut t = Ticker { on, last: Instant::now(), p: Progress { phase: "파일 살펴보는 중".into(), ..Default::default() } };

    for scope in &scopes {
        let root = wof::volume_root(scope).unwrap_or_default();
        let vi = match vols.iter().position(|v| v.root == root) {
            Some(i) => i,
            None => {
                let ntfs = wof::volume(&root).is_some_and(|v| wof::supports_fs(&v.fs));
                vols.push(Vol { root: root.clone(), ntfs });
                vols.len() - 1
            }
        };
        vol_of_scope.push(vi);
    }

    for (si, scope) in scopes.iter().enumerate() {
        if !scope.is_dir() {
            continue;
        }
        if safety::is_system_path(scope) {
            a.ex("all", Reason::System, scope, 0);
            continue;
        }
        if settings.protect_projects && (safety::is_work_project(scope).is_some() || safety::is_work_tool(scope).is_some()) {
            a.ex("all", Reason::WorkProject, scope, dir_size(scope, now, cancel).0);
            continue;
        }
        let mut it = WalkDir::new(scope).follow_links(false).into_iter();
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.into());
            }
            let entry = match it.next() {
                None => break,
                Some(Err(_)) => continue,
                Some(Ok(e)) => e,
            };
            let path = entry.path();
            let Ok(md) = entry.metadata() else { continue };
            let at = attrs(&md);
            if entry.file_type().is_dir() {
                if entry.depth() == 0 {
                    continue;
                }
                if path.file_name().is_some_and(|n| n == TRIAL_DIR) {
                    it.skip_current_dir();
                    continue;
                }
                if excludes.iter().any(|e| safety::path_under(path, e)) {
                    a.ex("all", Reason::UserExcluded, path, 0);
                    it.skip_current_dir();
                    continue;
                }
                if safety::is_system_path(path) {
                    a.ex("all", Reason::System, path, 0);
                    it.skip_current_dir();
                    continue;
                }
                if at & ATTR_REPARSE != 0 {
                    a.ex("all", Reason::Link, path, 0);
                    it.skip_current_dir();
                    continue;
                }
                if settings.protect_projects && (safety::is_work_project(path).is_some() || safety::is_work_tool(path).is_some()) {
                    t.p.current = path.to_string_lossy().into_owned();
                    t.tick(true);
                    let (size, files, _) = dir_size(path, now, cancel);
                    a.files += files;
                    a.bytes += size;
                    a.ex("all", Reason::WorkProject, path, size);
                    it.skip_current_dir();
                    continue;
                }
                if let Some(kind) = cleanup_kind(path) {
                    t.p.current = path.to_string_lossy().into_owned();
                    t.tick(true);
                    let (size, files, newest) = dir_size(path, now, cancel);
                    a.files += files;
                    a.bytes += size;
                    t.p.files = a.files;
                    t.p.bytes = a.bytes;
                    if m.cleanup {
                        if newest < BUSY_HOURS * 3600 {
                            a.ex("cleanup", Reason::Busy, path, size);
                        } else if size > 0 {
                            a.clean.push(CleanCand { path: path.to_path_buf(), kind, size, files, temp_files: Vec::new() });
                        }
                    }
                    it.skip_current_dir();
                }
                continue;
            }
            if entry.file_type().is_symlink() {
                a.ex("all", Reason::Link, path, 0);
                continue;
            }
            let size = md.len();
            a.files += 1;
            a.bytes += size;
            t.p.files = a.files;
            t.p.bytes = a.bytes;
            if t.last.elapsed() >= Duration::from_millis(120) {
                t.p.current = path.to_string_lossy().into_owned();
                t.tick(true);
            }
            let ext = ext_of(path);
            let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext == "dll" {
                if let Some(p) = path.parent() {
                    dll_dirs.insert(p.to_path_buf());
                }
            }
            if safety::is_system_file(&name) || at & (ATTR_HIDDEN | ATTR_SYSTEM) == ATTR_HIDDEN | ATTR_SYSTEM {
                a.ex("all", Reason::System, path, size);
                continue;
            }
            if at & (ATTR_OFFLINE | ATTR_RECALL_ON_OPEN | ATTR_RECALL_ON_DATA) != 0 {
                a.ex("all", Reason::Cloud, path, size);
                continue;
            }
            if at & ATTR_REPARSE != 0 {
                let r = if wof::backed(path).is_some() { Reason::AlreadyCompressed } else { Reason::Link };
                a.ex("all", r, path, size);
                continue;
            }
            if at & ATTR_ENCRYPTED != 0 {
                a.ex("all", Reason::Encrypted, path, size);
                continue;
            }
            if at & ATTR_COMPRESSED != 0 {
                a.ex("all", Reason::AlreadyCompressed, path, size);
                continue;
            }
            if at & ATTR_SPARSE != 0 {
                a.ex("all", Reason::Special, path, size);
                continue;
            }
            // WOF hides its reparse point from directory listings, so a transparently
            // compressed file looks ordinary here. It takes less room than its length, though.
            if size > 0 && wof::on_disk(path).is_some_and(|d| d < size) && wof::backed(path).is_some() {
                a.ex("all", Reason::AlreadyCompressed, path, size);
                continue;
            }
            if settings.protect_projects && safety::is_work_file(&ext) {
                a.ex("all", Reason::WorkProject, path, size);
                continue;
            }
            let age = age_secs(&md, now);
            if m.cleanup && safety::path_under(path, &temp) && age >= TEMP_AGE_DAYS as u64 * 86_400 {
                temp_old.push((path.to_path_buf(), size));
                continue;
            }
            if age < min_age {
                a.ex("all", Reason::Recent, path, size);
                continue;
            }
            recs.push(Rec { path: path.to_path_buf(), size, ext, scope: si, vol: vol_of_scope[si] });
        }
    }
    if !temp_old.is_empty() {
        let size = temp_old.iter().map(|(_, s)| s).sum();
        a.clean.push(CleanCand {
            path: std::env::temp_dir(),
            kind: CleanKind::Temp,
            size,
            files: temp_old.len() as u64,
            temp_files: temp_old.into_iter().map(|(p, _)| p).collect(),
        });
    }
    t.tick(true);

    // Sort files into methods.
    let mut app_memo: HashMap<PathBuf, bool> = HashMap::new();
    let mut group_idx: HashMap<(usize, Group), usize> = HashMap::new();
    let mut dupe_pool: Vec<(PathBuf, u64)> = Vec::new();
    for r in recs {
        let kind = safety::kind_of(&r.ext);
        let app = is_app(&r.path, &scopes[r.scope], &dll_dirs, &mut app_memo);
        if m.dupes && !app && r.size >= MIN_DUPE && !matches!(kind, Kind::Exec | Kind::Volatile) {
            dupe_pool.push((r.path.clone(), r.size));
        }
        if m.png && r.ext == "png" && r.size >= MIN_PNG {
            if app {
                a.ex("png", Reason::AppFolder, &r.path, r.size);
            } else {
                a.png.push(PngCand { path: r.path.clone(), size: r.size });
            }
        }
        if m.wof {
            let reason = match kind {
                Kind::Media => Some(Reason::Media),
                Kind::Volatile => Some(Reason::Volatile),
                _ if r.size < MIN_WOF => Some(Reason::Tiny),
                _ if !vols[r.vol].ntfs => Some(Reason::NotNtfs),
                _ => None,
            };
            match reason {
                Some(re) => a.ex("wof", re, &r.path, r.size),
                None => {
                    let g = match kind {
                        Kind::Exec => Group::Exec,
                        Kind::Text => Group::Text,
                        _ => Group::Data,
                    };
                    let gi = *group_idx.entry((r.vol, g)).or_insert_with(|| {
                        a.groups.push(WofGroup {
                            volume: vols[r.vol].root.clone(),
                            group: g,
                            files: 0,
                            bytes: 0,
                            tried: Vec::new(),
                            sampled: 0,
                            sample_bytes: 0,
                            chosen: None,
                            ratio: 0.0,
                        });
                        a.groups.len() - 1
                    });
                    a.groups[gi].files += 1;
                    a.groups[gi].bytes += r.size;
                    a.wof.push(WofCand { path: r.path, size: r.size, group: gi });
                }
            }
        }
    }

    // Try every compression algorithm on samples of each group.
    if m.wof {
        for gi in 0..a.groups.len() {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.into());
            }
            let vol = a.groups[gi].volume.clone();
            let si = scopes.iter().position(|s| wof::volume_root(s).as_deref() == Some(vol.as_str())).unwrap_or(0);
            let dir = scopes[si].join(TRIAL_DIR);
            let files: Vec<(PathBuf, u64)> = a.wof.iter().filter(|c| c.group == gi).map(|c| (c.path.clone(), c.size)).collect();
            t.p.phase = format!("압축 방식 시험 중 · {} {}", vol, a.groups[gi].group.label());
            t.p.done = gi as u64;
            t.p.total = a.groups.len() as u64;
            t.tick(true);
            let (tried, n, nb) = trial_wof(&files, &dir, cancel);
            let g = &mut a.groups[gi];
            g.sampled = n;
            g.sample_bytes = nb;
            g.tried = tried;
            let best = g.tried.iter().map(|x| x.1).fold(0.0, f64::max);
            g.chosen = if best >= MIN_GAIN {
                g.tried.iter().find(|x| x.1 >= best - SPEED_SLACK).map(|x| x.0)
            } else {
                None
            };
            g.ratio = g.chosen.and_then(|c| g.tried.iter().find(|x| x.0 == c)).map(|x| x.1).unwrap_or(0.0);
        }
        // Groups that do not shrink are dropped with a reason.
        let groups = a.groups.clone();
        let mut gone = Vec::new();
        a.wof.retain(|c| {
            if groups[c.group].chosen.is_none() {
                gone.push((c.path.clone(), c.size));
                false
            } else {
                true
            }
        });
        for (p, s) in gone {
            a.ex("wof", Reason::LowGain, &p, s);
        }
    }

    // Try lossless PNG optimizing on a sample.
    if m.png && !a.png.is_empty() {
        t.p.phase = "PNG 최적화 시험 중".into();
        t.tick(true);
        let trial = trial_png(&a.png, cancel);
        if trial.ratio < 0.02 {
            for c in std::mem::take(&mut a.png) {
                a.ex("png", Reason::LowGain, &c.path, c.size);
            }
        }
        a.png_trial = Some(trial);
    }

    // Find byte-identical copies.
    if m.dupes && dupe_pool.len() > 1 {
        a.dupe_checked = dupe_pool.len() as u64;
        a.dupes = find_dupes(dupe_pool, &mut t, cancel)?;
    }
    a.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(a)
}

fn is_app(path: &Path, scope: &Path, dll_dirs: &HashSet<PathBuf>, memo: &mut HashMap<PathBuf, bool>) -> bool {
    let Some(dir) = path.parent() else { return false };
    dir_is_app(dir, scope, dll_dirs, memo)
}

fn dir_is_app(dir: &Path, scope: &Path, dll_dirs: &HashSet<PathBuf>, memo: &mut HashMap<PathBuf, bool>) -> bool {
    if let Some(&v) = memo.get(dir) {
        return v;
    }
    let own = dll_dirs.contains(dir)
        || dir.file_name().is_some_and(|n| safety::is_app_component(&n.to_string_lossy().to_lowercase()));
    let v = own
        || match dir.parent() {
            Some(p) if dir != scope && p.starts_with(scope) => dir_is_app(p, scope, dll_dirs, memo),
            // At the scope root, look at the path above it by name only.
            _ => dir.components().any(|c| safety::is_app_component(&c.as_os_str().to_string_lossy().to_lowercase())),
        };
    memo.insert(dir.to_path_buf(), v);
    v
}

/// Picks up to SAMPLE_FILES files spread across the list, skipping huge ones.
fn sample<T>(items: &[T], size: impl Fn(&T) -> u64, max_files: usize, max_file: u64, max_total: u64) -> Vec<usize> {
    let small: Vec<usize> = (0..items.len()).filter(|&i| size(&items[i]) <= max_file).collect();
    if small.is_empty() {
        return Vec::new();
    }
    let step = (small.len() as f64 / max_files as f64).max(1.0);
    let mut out = Vec::new();
    let mut total = 0;
    let mut x = 0.0;
    while (x as usize) < small.len() && out.len() < max_files {
        let i = small[x as usize];
        if total + size(&items[i]) > max_total && !out.is_empty() {
            break;
        }
        total += size(&items[i]);
        out.push(i);
        x += step;
    }
    out
}

/// Copies a sample next to the files (same drive) and compresses the copies with every
/// algorithm. Returns ((algorithm, share saved, ms) per algorithm, files, bytes).
pub fn trial_wof(files: &[(PathBuf, u64)], dir: &Path, cancel: &AtomicBool) -> (Vec<(Algo, f64, u64)>, u64, u64) {
    let pick = sample(files, |f| f.1, SAMPLE_FILES, SAMPLE_FILE_MAX, SAMPLE_TOTAL);
    if pick.is_empty() || std::fs::create_dir_all(dir).is_err() {
        return (Vec::new(), 0, 0);
    }
    let mut copies: Vec<(PathBuf, u64)> = Vec::new();
    for (n, &i) in pick.iter().enumerate() {
        let dst = dir.join(format!("{n}.bin"));
        if let Ok(len) = std::fs::copy(&files[i].0, &dst) {
            copies.push((dst, len));
        }
    }
    let logical: u64 = copies.iter().map(|c| c.1).sum();
    let base: u64 = copies.iter().map(|c| wof::on_disk(&c.0).unwrap_or(c.1)).sum();
    let mut out = Vec::new();
    if base > 0 {
        for algo in Algo::ALL {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let t = Instant::now();
            let mut disk = 0;
            for (p, len) in &copies {
                let _ = wof::uncompress(p);
                let _ = wof::compress(p, algo);
                disk += wof::on_disk(p).unwrap_or(*len);
            }
            let ratio = 1.0 - disk as f64 / base as f64;
            out.push((algo, ratio.max(0.0), t.elapsed().as_millis() as u64));
        }
    }
    let _ = std::fs::remove_dir_all(dir);
    (out, copies.len() as u64, logical)
}

fn png_opts() -> oxipng::Options {
    let mut o = oxipng::Options::from_preset(2);
    o.strip = oxipng::StripChunks::None;
    o.timeout = Some(Duration::from_secs(20));
    o
}

/// Optimizes `data` losslessly. None when it would not get at least 3% smaller.
pub fn optimize_png(data: &[u8]) -> Option<Vec<u8>> {
    let out = oxipng::optimize_from_memory(data, &png_opts()).ok()?;
    (out.len() as f64 <= data.len() as f64 * 0.97).then_some(out)
}

pub fn trial_png(cands: &[PngCand], cancel: &AtomicBool) -> PngTrial {
    let pick = sample(cands, |c| c.size, 12, 4 * 1024 * 1024, 24 * 1024 * 1024);
    let mut t = PngTrial::default();
    for i in pick {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(data) = std::fs::read(&cands[i].path) else { continue };
        t.sampled += 1;
        t.before += data.len() as u64;
        t.after += optimize_png(&data).map(|o| o.len()).unwrap_or(data.len()) as u64;
    }
    if t.before > 0 {
        t.ratio = 1.0 - t.after as f64 / t.before as f64;
    }
    t
}

pub fn hash_file(p: &Path, limit: Option<u64>) -> Option<[u8; 32]> {
    let f = std::fs::File::open(p).ok()?;
    let mut h = blake3::Hasher::new();
    match limit {
        Some(n) => {
            let mut r = f.take(n);
            std::io::copy(&mut r, &mut h).ok()?;
        }
        None => {
            let mut r = std::io::BufReader::with_capacity(1 << 20, f);
            std::io::copy(&mut r, &mut h).ok()?;
        }
    }
    Some(*h.finalize().as_bytes())
}

fn find_dupes(pool: Vec<(PathBuf, u64)>, t: &mut Ticker, cancel: &AtomicBool) -> Result<Vec<DupeGroup>, String> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for (p, s) in pool {
        by_size.entry(s).or_default().push(p);
    }
    let same: Vec<(u64, Vec<PathBuf>)> = by_size.into_iter().filter(|(_, v)| v.len() > 1).collect();
    t.p.phase = "중복 확인 중".into();
    t.p.total = same.iter().map(|(s, v)| s * v.len() as u64).sum();
    t.p.done = 0;
    let mut out = Vec::new();
    for (size, paths) in same {
        let mut by_head: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
        for p in paths {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.into());
            }
            if let Some(h) = hash_file(&p, Some(64 * 1024)) {
                by_head.entry(h).or_default().push(p);
            }
        }
        for (_, paths) in by_head.into_iter().filter(|(_, v)| v.len() > 1) {
            let mut by_full: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
            for p in paths {
                if cancel.load(Ordering::Relaxed) {
                    return Err(CANCELLED.into());
                }
                t.p.current = p.to_string_lossy().into_owned();
                t.tick(false);
                // A hard link is the same file under two names: deleting one saves nothing.
                if wof::link_count(&p) > 1 {
                    continue;
                }
                if let Some(h) = hash_file(&p, None) {
                    by_full.entry(h).or_default().push(p);
                }
                t.p.done += size;
            }
            for (_, mut v) in by_full.into_iter().filter(|(_, v)| v.len() > 1) {
                // Keep the copy with the shortest path (usually the "real" one), then alphabetical.
                v.sort_by(|a, b| {
                    let (x, y) = (a.components().count(), b.components().count());
                    x.cmp(&y).then_with(|| a.cmp(b))
                });
                let keep = v.remove(0);
                out.push(DupeGroup { size, keep, extra: v });
            }
        }
    }
    t.tick(true);
    Ok(out)
}
