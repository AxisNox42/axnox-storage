//! What was applied, and how to take it back. Saved as `history.json`.
use crate::wof;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Undo {
    /// Transparent compression: these files can be decompressed again.
    Wof { files: Vec<String> },
    /// Originals went to the Recycle Bin.
    RecycleBin,
    /// Deleted for good (folders that are rebuilt on demand).
    None,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Op {
    pub id: u64,
    pub time: u64,
    pub method: String,
    pub title: String,
    pub count: u64,
    pub saved: u64,
    pub undo: Undo,
    #[serde(default)]
    pub undone: bool,
}

/// What the history page shows (file lists left out).
#[derive(Clone, Debug, Serialize)]
pub struct OpRow {
    pub id: u64,
    pub time: u64,
    pub method: String,
    pub title: String,
    pub count: u64,
    pub saved: u64,
    pub undo: &'static str,
    pub can_undo: bool,
    pub undone: bool,
}

impl Op {
    pub fn row(&self) -> OpRow {
        let (undo, can) = match &self.undo {
            Undo::Wof { .. } if self.undone => ("압축을 풀어 원래대로 돌렸어요", false),
            Undo::Wof { .. } => ("앱에서 압축을 풀 수 있어요", true),
            Undo::RecycleBin => ("원본은 휴지통에 있어요", false),
            Undo::None => ("다시 빌드·설치하면 다시 생겨요", false),
        };
        OpRow {
            id: self.id,
            time: self.time,
            method: self.method.clone(),
            title: self.title.clone(),
            count: self.count,
            saved: self.saved,
            undo,
            can_undo: can,
            undone: self.undone,
        }
    }
}

pub fn path() -> PathBuf {
    crate::data_dir().join("history.json")
}

pub fn load_from(p: &Path) -> Vec<Op> {
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_to(p: &Path, ops: &[Op]) -> Result<(), String> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let s = serde_json::to_string(ops).map_err(|e| e.to_string())?;
    std::fs::write(p, s).map_err(|e| format!("기록을 저장하지 못했어요: {e}"))
}

pub fn load() -> Vec<Op> {
    load_from(&path())
}

pub fn push(op: Op) -> Result<(), String> {
    let mut ops = load();
    ops.push(op);
    save_to(&path(), &ops)
}

/// Decompresses every file of a transparent-compression op. Returns (done, failed).
pub fn undo_files(files: &[String], on: &dyn Fn(u64, u64)) -> (u64, u64) {
    let (mut done, mut failed) = (0, 0);
    for (i, f) in files.iter().enumerate() {
        match wof::uncompress(Path::new(f)) {
            Ok(()) => done += 1,
            Err(_) if !Path::new(f).exists() => {}
            Err(_) => failed += 1,
        }
        on(i as u64 + 1, files.len() as u64);
    }
    (done, failed)
}

/// Undoes op `id` (transparent compression only) and marks it undone.
pub fn undo(id: u64, on: &dyn Fn(u64, u64)) -> Result<(u64, u64), String> {
    let mut ops = load();
    let op = ops.iter_mut().find(|o| o.id == id).ok_or("기록을 찾지 못했어요.")?;
    let Undo::Wof { files } = &op.undo else { return Err("이 작업은 앱에서 되돌릴 수 없어요.".into()) };
    if op.undone {
        return Err("이미 되돌렸어요.".into());
    }
    let r = undo_files(files, on);
    op.undone = true;
    save_to(&path(), &ops)?;
    Ok(r)
}
