//! AxNox Storage core: scan a chosen scope, try every way to save space on samples,
//! and apply only what is safe and actually helps.
pub mod apply;
pub mod boost;
pub mod cpu;
pub mod history;
pub mod report;
pub mod safety;
pub mod scan;
pub mod settings;
pub mod wof;

use std::path::PathBuf;

/// `%APPDATA%\AxNox Storage` (or `AXNOX_STORAGE_DATA` when set, for tests).
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("AXNOX_STORAGE_DATA") {
        return PathBuf::from(d);
    }
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("AxNox Storage")
}

/// 1536 → "1.5 KB".
pub fn fmt_bytes(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else if v >= 100.0 {
        format!("{v:.0} {}", U[i])
    } else {
        format!("{v:.1} {}", U[i])
    }
}
