//! Applies one method to what the analysis found. Every file is checked again right
//! before it is touched; anything that changed, is in use or would not shrink is skipped.
use crate::history::{self, Op, Undo};
use crate::scan::{self, Analysis, CleanKind, Progress};
use crate::wof::{self, WofError};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize)]
pub struct Skip {
    pub reason: String,
    pub count: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ApplyResult {
    pub method: String,
    pub done: u64,
    pub saved: u64,
    pub skipped: Vec<Skip>,
    pub cancelled: bool,
}

pub(crate) struct Run<'a> {
    on: &'a (dyn Fn(&Progress) + Sync),
    p: Progress,
    last: Instant,
    skipped: BTreeMap<String, u64>,
    done: u64,
    saved: u64,
}

impl Run<'_> {
    fn step(&mut self, path: &Path) {
        self.p.done += 1;
        if self.last.elapsed() >= Duration::from_millis(250) || self.p.done == self.p.total {
            self.last = Instant::now();
            self.p.current = path.to_string_lossy().into_owned();
            (self.on)(&self.p);
        }
    }
    fn skip(&mut self, reason: impl Into<String>) {
        *self.skipped.entry(reason.into()).or_default() += 1;
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn now_id() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Applies `method` ("cleanup", "dupes", "wof", "png") to every candidate the analysis holds,
/// then removes them from the analysis and records the work in the history.
/// `n` files are handled at once (see `cpu::workers`).
pub fn apply(method: &str, a: &mut Analysis, on: &(dyn Fn(&Progress) + Sync), cancel: &AtomicBool, n: usize) -> Result<ApplyResult, String> {
    apply_in(method, a, on, cancel, &history::path(), n)
}

pub fn apply_with(method: &str, a: &mut Analysis, on: &(dyn Fn(&Progress) + Sync), cancel: &AtomicBool, history_file: &Path) -> Result<ApplyResult, String> {
    apply_in(method, a, on, cancel, history_file, crate::cpu::workers(crate::cpu::DEFAULT))
}

pub fn apply_in(method: &str, a: &mut Analysis, on: &(dyn Fn(&Progress) + Sync), cancel: &AtomicBool, history_file: &Path, n: usize) -> Result<ApplyResult, String> {
    let mut r = Run { on, p: Progress::default(), last: Instant::now(), skipped: BTreeMap::new(), done: 0, saved: 0 };
    let at_once = |what: &str| if n > 1 { format!("{what} · 동시에 {n}개") } else { what.to_string() };
    let (title, undo) = match method {
        "cleanup" => {
            r.p.phase = at_once("지우는 중");
            let c = std::mem::take(&mut a.clean);
            r.p.total = c.len() as u64;
            par(&mut r, &c, n, cancel, |c| &c.path, |c| cleanup_one(c, cancel));
            ("다시 생기는 폴더 정리", Undo::None)
        }
        "dupes" => {
            r.p.phase = at_once("사본을 휴지통으로 보내는 중");
            let g = std::mem::take(&mut a.dupes);
            r.p.total = g.len() as u64;
            par(&mut r, &g, n, cancel, |g| &g.keep, dupe_one);
            ("중복 파일", Undo::RecycleBin)
        }
        "wof" => {
            r.p.phase = at_once("투명 압축하는 중");
            let c = std::mem::take(&mut a.wof);
            r.p.total = c.len() as u64;
            let groups = &a.groups;
            let files = par(&mut r, &c, n, cancel, |c| &c.path, |c| match groups[c.group].chosen {
                Some(algo) => compress_one(c, algo),
                None => Out::default(),
            });
            ("투명 압축", Undo::Wof { files })
        }
        "png" => {
            r.p.phase = at_once("PNG 최적화하는 중");
            let c = std::mem::take(&mut a.png);
            r.p.total = c.len() as u64;
            par(&mut r, &c, n, cancel, |c| &c.path, |c| match png_one(&c.path) {
                Ok(Some(saved)) => Out::saved(saved),
                Ok(None) => Out::skip("3% 넘게 줄지 않음"),
                Err(e) => Out::skip(e),
            });
            ("PNG 무손실 최적화", Undo::RecycleBin)
        }
        _ => return Err(format!("모르는 방법이에요: {method}")),
    };
    let cancelled = cancel.load(Ordering::Relaxed);
    if r.done > 0 {
        let mut ops = history::load_from(history_file);
        ops.push(Op { id: now_id(), time: now_secs(), method: method.into(), title: title.into(), count: r.done, saved: r.saved, undo, undone: false });
        history::save_to(history_file, &ops)?;
    }
    Ok(ApplyResult {
        method: method.into(),
        done: r.done,
        saved: r.saved,
        skipped: r.skipped.into_iter().map(|(reason, count)| Skip { reason, count }).collect(),
        cancelled,
    })
}

/// What one item came to.
#[derive(Default)]
pub struct Out {
    pub saved: u64,
    pub done: bool,
    pub skips: Vec<String>,
    /// Recorded for undo (compressed files).
    pub file: Option<String>,
}

impl Out {
    fn saved(n: u64) -> Out {
        Out { saved: n, done: true, ..Default::default() }
    }
    fn skip(why: impl Into<String>) -> Out {
        Out { skips: vec![why.into()], ..Default::default() }
    }
}

/// Runs `work` on every item with `n` threads, stopping early on cancel.
/// Returns the `file`s the work reported, for undo.
pub(crate) fn par<T: Sync>(
    r: &mut Run,
    items: &[T],
    n: usize,
    cancel: &AtomicBool,
    path: impl Fn(&T) -> &Path + Sync,
    work: impl Fn(&T) -> Out + Sync,
) -> Vec<String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let files = std::sync::Mutex::new(Vec::new());
    let shared = std::sync::Mutex::new(&mut *r);
    std::thread::scope(|s| {
        for _ in 0..n.clamp(1, items.len().max(1)) {
            s.spawn(|| loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(it) = items.get(i) else { break };
                let out = work(it);
                let mut r = shared.lock().unwrap();
                r.saved += out.saved;
                if out.done {
                    r.done += 1;
                }
                for why in out.skips {
                    r.skip(why);
                }
                if let Some(f) = out.file {
                    files.lock().unwrap().push(f);
                }
                r.step(path(it));
            });
        }
    });
    files.into_inner().unwrap()
}

fn cleanup_one(c: &scan::CleanCand, cancel: &AtomicBool) -> Out {
    let mut o = Out::default();
    if c.kind == CleanKind::Temp {
        for f in &c.temp_files {
            let len = std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
            if std::fs::remove_file(f).is_ok() {
                o.saved += len;
                o.done = true;
            } else if f.exists() {
                o.skips.push("임시 파일이 쓰이는 중".into());
            }
        }
        return o;
    }
    if !c.path.is_dir() {
        return Out::skip("이미 없어짐");
    }
    let (_, _, newest) = scan::dir_size(&c.path, SystemTime::now(), cancel);
    if newest < 24 * 3600 {
        return Out::skip("방금 바뀜 (빌드 중일 수 있음)");
    }
    o.done = true;
    match std::fs::remove_dir_all(&c.path) {
        Ok(()) => o.saved = c.size,
        Err(_) => {
            let left = if c.path.exists() { scan::dir_size(&c.path, SystemTime::now(), cancel).0 } else { 0 };
            o.saved = c.size.saturating_sub(left);
            if left > 0 {
                o.skips.push("일부 파일이 쓰이는 중이라 남음".into());
            }
        }
    }
    o
}

fn same_content(a: &Path, b: &Path) -> bool {
    match (scan::hash_file(a, None), scan::hash_file(b, None)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

fn dupe_one(g: &scan::DupeGroup) -> Out {
    if std::fs::metadata(&g.keep).map(|m| m.len()).ok() != Some(g.size) {
        return Out::skip("남길 파일이 바뀜");
    }
    // Check again, byte for byte, right before deleting.
    let extra: Vec<&PathBuf> = g
        .extra
        .iter()
        .filter(|p| std::fs::metadata(p).map(|m| m.len()).ok() == Some(g.size) && same_content(&g.keep, p))
        .collect();
    if extra.is_empty() {
        return Out::skip("사본이 바뀌었거나 없어짐");
    }
    match trash::delete_all(&extra) {
        Ok(()) => Out::saved(g.size * extra.len() as u64),
        Err(_) => Out::skip("휴지통으로 보내지 못함 (쓰는 중일 수 있음)"),
    }
}

fn compress_one(c: &scan::WofCand, algo: wof::Algo) -> Out {
    match std::fs::metadata(&c.path) {
        Ok(m) if m.len() == c.size => {}
        _ => return Out::skip("분석 뒤에 바뀜"),
    }
    // Never touch a file that is already compressed: re-compressing gains nothing, and the
    // "not worth it" rule below would decompress it.
    let before = wof::on_disk(&c.path).unwrap_or(c.size);
    if before < c.size && wof::backed(&c.path).is_some() {
        return Out::skip("이미 압축되어 있음");
    }
    match wof::compress(&c.path, algo) {
        Ok(()) => {
            let after = wof::on_disk(&c.path).unwrap_or(before);
            // Not worth it: put it back the way it was.
            if after + c.size / 50 >= before {
                let _ = wof::uncompress(&c.path);
                Out::skip("압축해도 거의 안 줄어듦")
            } else {
                Out { file: Some(c.path.to_string_lossy().into_owned()), ..Out::saved(before - after) }
            }
        }
        Err(WofError::NotBeneficial) => Out::skip("압축해도 거의 안 줄어듦"),
        Err(e) => Out::skip(e.label()),
    }
}

/// Optimizes one PNG. The original goes to the Recycle Bin. Returns bytes saved.
pub fn png_one(path: &Path) -> Result<Option<u64>, String> {
    let data = std::fs::read(path).map_err(|_| "읽지 못함 (쓰는 중일 수 있음)".to_string())?;
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let Some(out) = scan::optimize_png(&data) else { return Ok(None) };
    let tmp = path.with_extension("png.axnox-tmp");
    std::fs::write(&tmp, &out).map_err(|_| "새 파일을 쓰지 못함".to_string())?;
    if let (Some(t), Ok(f)) = (modified, std::fs::OpenOptions::new().write(true).open(&tmp)) {
        let _ = f.set_modified(t);
    }
    if trash::delete(path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err("원본을 휴지통으로 보내지 못함".into());
    }
    if std::fs::rename(&tmp, path).is_err() {
        return Err(format!("바꾼 파일 이름을 되돌리지 못함 — {}", tmp.display()));
    }
    Ok(Some((data.len() - out.len()) as u64))
}
