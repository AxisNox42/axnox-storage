//! Thin layer: every command calls the core and hands the result to the page.
//! Long work (scan, apply, undo) runs on a thread and reports through events:
//! `progress`, then `scan-done` / `apply-done` / `undo-done`, or `work-error`.
use crate::AppState;
use axnox_storage::history::{self, OpRow};
use axnox_storage::report::{self, Report};
use axnox_storage::scan::{self, Progress};
use axnox_storage::settings::Settings;
use axnox_storage::wof::{self, Volume};
use axnox_storage::{apply as core_apply, boost, cpu, data_dir};
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize)]
pub struct StateOut {
    settings: Settings,
    volumes: Vec<Volume>,
    report: Option<Report>,
    history: Vec<OpRow>,
    busy: bool,
    data_dir: String,
}

fn rows() -> Vec<OpRow> {
    let mut v: Vec<OpRow> = history::load().iter().map(|o| o.row()).collect();
    v.reverse();
    v
}

#[tauri::command]
pub fn get_state(state: State<AppState>) -> StateOut {
    StateOut {
        settings: state.settings.lock().unwrap().clone(),
        volumes: wof::volumes(),
        report: state.analysis.lock().unwrap().as_ref().map(report::build),
        history: rows(),
        busy: state.busy.load(Ordering::Relaxed),
        data_dir: data_dir().to_string_lossy().into_owned(),
    }
}

#[tauri::command]
pub fn save_settings(settings: Settings, state: State<AppState>) -> Result<Settings, String> {
    let s = settings.normalized();
    s.save()?;
    cpu::limit(s.cpu_limit);
    *state.settings.lock().unwrap() = s.clone();
    Ok(s)
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Option<String> {
    app.dialog().file().blocking_pick_folder().and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned())
}

/// Claims the single work slot, or says what is running.
fn claim(state: &AppState) -> Result<(), String> {
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err("다른 작업이 진행 중이에요. 끝나거나 취소한 뒤 다시 해 주세요.".into());
    }
    state.cancel.store(false, Ordering::SeqCst);
    Ok(())
}

fn emitter(app: &AppHandle) -> impl Fn(&Progress) + '_ {
    move |p: &Progress| {
        let _ = app.emit("progress", p);
    }
}

#[tauri::command]
pub fn start_scan(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    claim(&state)?;
    let settings = state.settings.lock().unwrap().clone();
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let r = scan::analyze(&settings, &emitter(&app), &st.cancel);
        match r {
            Ok(a) => {
                let rep = report::build(&a);
                *st.analysis.lock().unwrap() = Some(a);
                st.busy.store(false, Ordering::SeqCst);
                let _ = app.emit("scan-done", rep);
            }
            Err(e) => {
                st.busy.store(false, Ordering::SeqCst);
                let _ = app.emit("work-error", e);
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub fn cancel(state: State<AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

/// Adds `path` to the excluded folders and drops it from the current result.
#[tauri::command]
pub fn exclude_path(path: String, state: State<AppState>) -> Result<(Settings, Option<Report>), String> {
    if state.busy.load(Ordering::Relaxed) {
        return Err("작업이 끝난 뒤에 제외해 주세요.".into());
    }
    let mut s = state.settings.lock().unwrap().clone();
    s.excludes.push(path.clone());
    let s = s.normalized();
    s.save()?;
    *state.settings.lock().unwrap() = s.clone();
    let mut a = state.analysis.lock().unwrap();
    if let Some(a) = a.as_mut() {
        a.exclude_dir(&path);
    }
    Ok((s, a.as_ref().map(report::build)))
}

#[derive(Serialize, Clone)]
struct ApplyDone {
    result: core_apply::ApplyResult,
    report: Option<Report>,
    history: Vec<OpRow>,
    volumes: Vec<Volume>,
}

#[tauri::command]
pub fn apply(method: String, app: AppHandle, state: State<AppState>) -> Result<(), String> {
    if state.analysis.lock().unwrap().is_none() {
        return Err("먼저 분석해 주세요.".into());
    }
    claim(&state)?;
    let (fast, pct) = {
        let s = state.settings.lock().unwrap();
        (s.boost, s.cpu_limit)
    };
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let mut guard = st.analysis.lock().unwrap();
        let Some(a) = guard.as_mut() else {
            st.busy.store(false, Ordering::SeqCst);
            return;
        };
        // 고속 모드: other programs slow down only while this runs; dropping `b` puts them back.
        let b = fast.then(boost::start);
        let mut note = if pct < 100 { format!(" · CPU {pct}%까지") } else { String::new() };
        if let Some(b) = &b {
            note.push_str(&format!(" · 고속 모드 (다른 프로그램 {}개 효율 모드)", b.count()));
        }
        let on = |p: &Progress| {
            let mut p = p.clone();
            p.phase.push_str(&note);
            let _ = app.emit("progress", &p);
        };
        let r = core_apply::apply(&method, a, &on, &st.cancel, cpu::workers(pct));
        drop(b);
        let rep = report::build(a);
        drop(guard);
        st.busy.store(false, Ordering::SeqCst);
        match r {
            Ok(result) => {
                let _ = app.emit("apply-done", ApplyDone { result, report: Some(rep), history: rows(), volumes: wof::volumes() });
            }
            Err(e) => {
                let _ = app.emit("work-error", e);
            }
        }
    });
    Ok(())
}

#[derive(Serialize, Clone)]
struct UndoDone {
    done: u64,
    failed: u64,
    history: Vec<OpRow>,
    volumes: Vec<Volume>,
}

#[tauri::command]
pub fn undo(id: u64, app: AppHandle, state: State<AppState>) -> Result<(), String> {
    claim(&state)?;
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let on = |done: u64, total: u64| {
            let _ = app.emit("progress", Progress { phase: "압축 푸는 중".into(), done, total, ..Default::default() });
        };
        let r = history::undo(id, &on);
        st.busy.store(false, Ordering::SeqCst);
        match r {
            Ok((done, failed)) => {
                let _ = app.emit("undo-done", UndoDone { done, failed, history: rows(), volumes: wof::volumes() });
            }
            Err(e) => {
                let _ = app.emit("work-error", e);
            }
        }
    });
    Ok(())
}

/// Shows `path` in File Explorer.
#[tauri::command]
pub fn reveal(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    let r = if p.is_dir() {
        std::process::Command::new("explorer").arg(p).spawn()
    } else {
        std::process::Command::new("explorer").arg(format!("/select,{}", p.display())).spawn()
    };
    r.map(|_| ()).map_err(|e| format!("탐색기를 열지 못했어요: {e}"))
}
