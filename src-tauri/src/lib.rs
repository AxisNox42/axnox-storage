mod commands;
mod ui_custom;

use axnox_storage::scan::Analysis;
use axnox_storage::settings::Settings;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::window::Color;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const BG: Color = Color(18, 19, 21, 255);

pub struct AppState {
    pub settings: Mutex<Settings>,
    pub analysis: Mutex<Option<Analysis>>,
    /// True while a scan, apply or undo runs (one at a time).
    pub busy: AtomicBool,
    pub cancel: Arc<AtomicBool>,
}

/// Shows the main window, creating it if needed (off the main thread).
pub fn show_main(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        let _ = WebviewWindowBuilder::new(&app, "main", WebviewUrl::App("index.html".into()))
            .title("AxNox Storage")
            .inner_size(1120.0, 720.0)
            .min_inner_size(720.0, 520.0)
            .decorations(false)
            .disable_drag_drop_handler()
            .background_color(BG)
            .center()
            .build();
    });
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // A 고속 모드 the app could not end (crash, forced close) is put back now.
            axnox_storage::boost::recover();
            let settings = Settings::load();
            axnox_storage::cpu::limit(settings.cpu_limit);
            app.manage(AppState {
                settings: Mutex::new(settings),
                analysis: Mutex::new(None),
                busy: AtomicBool::new(false),
                cancel: Arc::new(AtomicBool::new(false)),
            });
            show_main(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::save_settings,
            commands::pick_folder,
            commands::start_scan,
            commands::cancel,
            commands::exclude_path,
            commands::apply,
            commands::undo,
            commands::reveal,
        ])
        .run({
            let mut ctx = tauri::generate_context!();
            ui_custom::apply(&mut ctx, "storage");
            ctx
        })
        .expect("error while running AxNox Storage");
}
