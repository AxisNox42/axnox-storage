//! User UI overrides: files in `<config>/AxNox/ui/<app>/` are served before the built-in UI,
//! one file at a time (`app.css` alone is enough). The page keeps its `tauri://localhost`
//! origin, so IPC and capabilities work as before. Restart the app after changing files.
//!
//! Turned off when the folder holds a `.disabled` file or `AXNOX_UI_SAFE` is set.
//! Same file in every AxNox app; see https://github.com/AxisNox42/axnox-ui.
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use tauri::utils::assets::{AssetKey, AssetsIter, CspHash};
use tauri::{Assets, Context, Runtime};

/// `%APPDATA%` on Windows, `~/Library/Application Support` on macOS, `~/.config` elsewhere.
fn config_root() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    return std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    return std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
}

/// The override folder for `app` (`craft`, `mail`, ...), whether or not it exists.
pub fn dir(app: &str) -> Option<PathBuf> {
    config_root().map(|r| r.join("AxNox").join("ui").join(app))
}

/// The file in `dir` for an asset key like `/app.css`, if it is a plain relative path that exists.
pub fn resolve(dir: &Path, key: &str) -> Option<PathBuf> {
    let rel = key.trim_start_matches('/');
    if rel.is_empty() {
        return None;
    }
    let mut p = dir.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':']) {
            return None;
        }
        p.push(part);
    }
    p.is_file().then_some(p)
}

struct Overlay<R: Runtime> {
    dir: PathBuf,
    inner: Box<dyn Assets<R>>,
}

impl<R: Runtime> Assets<R> for Overlay<R> {
    fn setup(&self, app: &tauri::App<R>) {
        self.inner.setup(app)
    }

    fn get(&self, key: &AssetKey) -> Option<Cow<'_, [u8]>> {
        if let Some(bytes) = resolve(&self.dir, key.as_ref()).and_then(|p| std::fs::read(p).ok()) {
            return Some(Cow::Owned(bytes));
        }
        self.inner.get(key)
    }

    fn iter(&self) -> Box<AssetsIter<'_>> {
        self.inner.iter()
    }

    fn csp_hashes(&self, html_path: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        self.inner.csp_hashes(html_path)
    }
}

struct Empty;

impl<R: Runtime> Assets<R> for Empty {
    fn get(&self, _: &AssetKey) -> Option<Cow<'_, [u8]>> {
        None
    }
    fn iter(&self) -> Box<AssetsIter<'_>> {
        Box::new(std::iter::empty())
    }
    fn csp_hashes(&self, _: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        Box::new(std::iter::empty())
    }
}

/// Puts the override folder in front of the built-in UI when it exists and is not turned off.
pub fn apply<R: Runtime>(ctx: &mut Context<R>, app: &str) {
    let Some(dir) = dir(app) else { return };
    if !dir.is_dir() || dir.join(".disabled").exists() || std::env::var_os("AXNOX_UI_SAFE").is_some() {
        return;
    }
    let inner = ctx.set_assets(Box::new(Empty));
    ctx.set_assets(Box::new(Overlay { dir, inner }));
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn resolves_only_plain_paths_that_exist() {
        let d = std::env::temp_dir().join(format!("axnox-ui-test-{}", std::process::id()));
        std::fs::create_dir_all(d.join("img")).unwrap();
        std::fs::write(d.join("app.css"), "body{}").unwrap();
        std::fs::write(d.join("img/a.svg"), "<svg/>").unwrap();
        assert_eq!(resolve(&d, "/app.css"), Some(d.join("app.css")));
        assert_eq!(resolve(&d, "img/a.svg"), Some(d.join("img").join("a.svg")));
        assert_eq!(resolve(&d, "/main.js"), None, "missing file falls back to built-in");
        assert_eq!(resolve(&d, "/"), None);
        assert_eq!(resolve(&d, "/img"), None, "folders are not files");
        assert_eq!(resolve(&d, "/../app.css"), None);
        assert_eq!(resolve(&d, "/img/../app.css"), None);
        assert_eq!(resolve(&d, "/img\\..\\app.css"), None);
        assert_eq!(resolve(&d, "/C:/x"), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
