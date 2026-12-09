//! What must never be touched, and what kind of data a file holds.
use serde::Serialize;
use std::path::Path;

/// Why a file or folder was left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    UserExcluded,
    System,
    Link,
    Cloud,
    Encrypted,
    AlreadyCompressed,
    Special,
    Recent,
    Busy,
    Volatile,
    Media,
    Tiny,
    NotNtfs,
    AppFolder,
    WorkProject,
    LowGain,
}

impl Reason {
    pub fn label(self) -> &'static str {
        match self {
            Reason::UserExcluded => "직접 제외한 폴더",
            Reason::System => if cfg!(target_os = "macos") { "macOS·시스템 파일" } else { "Windows·시스템 파일" },
            Reason::Link => "바로가기·정션 (다른 곳을 가리킴)",
            Reason::Cloud => "클라우드 온라인 전용 파일 (읽으면 받아짐)",
            Reason::Encrypted => "암호화된 파일",
            Reason::AlreadyCompressed => "이미 압축되어 있음",
            Reason::Special => "특수 파일 (sparse)",
            Reason::Recent => "최근에 바뀐 파일",
            Reason::Busy => "빌드·작업 중일 수 있는 폴더 (24시간 안에 바뀜)",
            Reason::Volatile => "자주 바뀌는 파일 (DB·로그·가상 디스크·드라이버)",
            Reason::Media => "이미 압축된 형식 (사진·영상·음악·zip)",
            Reason::Tiny => "너무 작은 파일 (8KB 미만)",
            Reason::NotNtfs => if cfg!(target_os = "macos") { "APFS가 아닌 디스크" } else { "NTFS가 아닌 드라이브" },
            Reason::AppFolder => "프로그램 폴더 안",
            Reason::WorkProject => "작업 프로젝트·작업 도구·작업 파일 (Unity·Unreal·Blender 등)",
            Reason::LowGain => "시도해 보니 거의 안 줄어듦",
        }
    }

    /// True when leaving it alone protects something (not just "no gain").
    pub fn protective(self) -> bool {
        !matches!(self, Reason::Media | Reason::Tiny | Reason::LowGain)
    }
}

/// What a file holds, by extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Kind {
    Exec,
    Text,
    Data,
    Media,
    Volatile,
}

const MEDIA: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "avif", "heic", "heif", "jxl", "mp4", "m4v", "mkv", "mov", "avi", "webm",
    "wmv", "flv", "mp3", "m4a", "aac", "ogg", "opus", "flac", "wma", "zip", "7z", "rar", "gz", "tgz", "xz", "zst",
    "bz2", "lz4", "cab", "msi", "msix", "msixbundle", "appx", "apk", "aab", "jar", "whl", "nupkg", "docx", "xlsx",
    "pptx", "odt", "ods", "odp", "epub", "pdf", "woff", "woff2", "crx", "xpi", "esd", "wim", "swm",
];
const VOLATILE: &[&str] = &[
    "db", "sqlite", "sqlite3", "db3", "db-wal", "db-shm", "wal", "mdb", "accdb", "ldf", "mdf", "ndf", "pst", "ost",
    "edb", "log", "etl", "evtx", "vhd", "vhdx", "avhdx", "vmdk", "vdi", "qcow2", "sys", "swp", "crdownload", "part",
    "partial", "tmp", "lck", "ldb",
];
const EXEC: &[&str] = &["exe", "dll", "ocx", "node", "pyd", "so", "dylib", "winmd", "mui", "com", "scr", "cpl"];
const TEXT: &[&str] = &[
    "txt", "md", "json", "js", "mjs", "cjs", "css", "scss", "less", "html", "htm", "xml", "svg", "csv", "tsv", "yaml",
    "yml", "toml", "ini", "cfg", "conf", "rs", "py", "c", "h", "cpp", "hpp", "cc", "cs", "java", "kt", "go", "rb",
    "php", "lua", "sh", "ps1", "psm1", "bat", "cmd", "sql", "ts", "tsx", "jsx", "vue", "map", "properties", "gradle",
    "po", "pot", "srt", "vtt", "ass", "lock", "rc", "resx", "xaml", "plist", "glsl", "hlsl", "shader", "usf", "ush",
];

pub fn kind_of(ext: &str) -> Kind {
    if MEDIA.contains(&ext) {
        Kind::Media
    } else if VOLATILE.contains(&ext) {
        Kind::Volatile
    } else if EXEC.contains(&ext) {
        Kind::Exec
    } else if TEXT.contains(&ext) {
        Kind::Text
    } else {
        Kind::Data
    }
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().to_lowercase().replace('/', "\\")
}

fn env_dir(var: &str, fallback: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| fallback.into()).to_lowercase().trim_end_matches('\\').to_string()
}

fn under(path: &str, dir: &str) -> bool {
    path == dir || path.starts_with(&format!("{dir}\\"))
}

/// Folders that belong to the system itself. Never scanned.
pub fn is_system_path(p: &Path) -> bool {
    let s = lower(p);
    if cfg!(target_os = "macos") {
        return is_mac_system_path(&s);
    }
    let windir = env_dir("SystemRoot", r"C:\Windows");
    let progdata = env_dir("ProgramData", r"C:\ProgramData");
    if under(&s, &windir) || under(&s, &format!("{progdata}\\microsoft")) || under(&s, &format!("{progdata}\\packages")) {
        return true;
    }
    let parts: Vec<&str> = s.split('\\').filter(|c| !c.is_empty()).collect();
    if parts.iter().any(|c| {
        matches!(
            *c,
            "$recycle.bin" | "system volume information" | "windowsapps" | "$windows.~bt" | "$windows.~ws"
                | "$winreagent" | "config.msi" | "$sysreset" | "$getcurrent"
        )
    }) {
        return true;
    }
    // Drive-root folders like C:\Recovery and C:\Boot.
    parts.len() >= 2 && parts[0].ends_with(':') && matches!(parts[1], "recovery" | "boot" | "efi")
}

/// macOS: the sealed system volume, Unix folders, system data, app bundles (signed code: a
/// changed file inside would not break the signature, but Storage keeps out of them anyway),
/// and per-app containers. `s` is lower case with backslash separators.
fn is_mac_system_path(s: &str) -> bool {
    let parts: Vec<&str> = s.split('\\').filter(|c| !c.is_empty()).collect();
    let Some(first) = parts.first() else { return false };
    if matches!(*first, "system" | "usr" | "bin" | "sbin" | "private" | "cores" | "dev" | "opt" | "etc" | "var" | "tmp")
        || (*first == "library" && parts.get(1).is_some_and(|c| matches!(*c, "apple" | "updates" | "caches" | "systemextensions")))
    {
        return true;
    }
    parts.iter().any(|c| {
        c.ends_with(".app") || c.ends_with(".framework") || c.ends_with(".bundle") || c.ends_with(".kext")
            || matches!(*c, ".trash" | ".spotlight-v100" | ".fseventsd" | ".documentrevisions-v100" | "mobilesync" | "containers" | "group containers")
    })
}

/// Files Windows keeps open for itself.
pub fn is_system_file(name_lower: &str) -> bool {
    matches!(name_lower, "pagefile.sys" | "hiberfil.sys" | "swapfile.sys" | "dumpstack.log.tmp" | "dumpstack.log" | "bootmgr")
}

/// Path components that mean "this belongs to an installed program or a tool".
/// Duplicates and PNG optimizing stay out of these; transparent compression may go in.
pub fn is_app_component(c_lower: &str) -> bool {
    matches!(
        c_lower,
        "program files" | "program files (x86)" | "programdata" | "appdata" | "steamapps" | "steamlibrary" | "library" | "applications"
            | "node_modules" | "site-packages" | "epic games" | "riot games" | "xboxgames"
    ) || (c_lower.starts_with('.') && c_lower.len() > 1)
}

/// The Windows temp folder, lower case without trailing backslash.
pub fn temp_dir() -> String {
    lower(&std::env::temp_dir()).trim_end_matches('\\').to_string()
}

pub fn path_under(path: &Path, dir: &str) -> bool {
    under(&lower(path), dir)
}

pub fn norm(p: &str) -> String {
    p.to_lowercase().replace('/', "\\").trim_end_matches('\\').to_string()
}

/// Files an artist or developer works on (scenes, sculpts, layered images). They are opened and
/// saved all the time, so Storage leaves them exactly as they are.
const WORK_EXT: &[&str] = &[
    "blend", "blend1", "hip", "hipnc", "hiplc", "psd", "psb", "kra", "spp", "sbs", "ma", "mb", "max", "c4d", "aep", "prproj", "ztl", "zpr",
    "clip", "aseprite", "ase", "fla", "uproject", "unity", "unitypackage", "uasset", "umap", "fbx", "abc", "vdb", "bgeo", "sc",
];

pub fn is_work_file(ext: &str) -> bool {
    WORK_EXT.contains(&ext)
}

/// A game engine or tool project folder: Unity (Assets + ProjectSettings), Unreal
/// (Config/DefaultEngine.ini + Content), Godot (project.godot). Everything inside is the user's
/// work in progress, so Storage does not touch any of it.
pub fn is_work_project(dir: &Path) -> Option<&'static str> {
    if dir.join("ProjectSettings").is_dir() && dir.join("Assets").is_dir() {
        return Some("Unity");
    }
    if dir.join("Config").join("DefaultEngine.ini").is_file() && dir.join("Content").is_dir() {
        return Some("Unreal");
    }
    if dir.join("project.godot").is_file() {
        return Some("Godot");
    }
    None
}

/// Install folder of a tool the user works in: a Unity editor version (Unity Hub puts them in
/// `Hub\Editor\<version>` with `Editor\Unity.exe` inside), Unity Hub, Unreal Engine, Blender,
/// Houdini. Only folders with a telling name are looked into, so other folders cost nothing.
pub fn is_work_tool(dir: &Path) -> Option<&'static str> {
    let name = dir.file_name()?.to_string_lossy().to_lowercase();
    let has = |rel: &str| dir.join(rel).is_file();
    let version_like = name.starts_with(|c: char| c.is_ascii_digit()) && name.contains('.');
    if version_like && (has("Editor/Unity.exe") || dir.join("Unity.app").is_dir()) {
        return Some("Unity");
    }
    // macOS app bundles of the same tools
    match name.as_str() {
        "unity.app" | "unity hub.app" => return Some("Unity"),
        n if n.starts_with("blender") && n.ends_with(".app") => return Some("Blender"),
        n if n.starts_with("houdini") && (n.ends_with(".app") || dir.join("Frameworks/Houdini.framework").is_dir()) => return Some("Houdini"),
        n if n.starts_with("ue_") && dir.join("Engine/Binaries/Mac").is_dir() => return Some("Unreal Engine"),
        "epic games" if dir.join("UE_5.0").is_dir() => return Some("Unreal Engine"),
        _ => {}
    }
    match name.as_str() {
        "editor" if has("Unity.exe") => Some("Unity"),
        "unity hub" if has("Unity Hub.exe") => Some("Unity Hub"),
        "engine" if has("Binaries/Win64/UnrealEditor.exe") || has("Binaries/Win64/UE4Editor.exe") => Some("Unreal Engine"),
        n if n.starts_with("ue_") && has("Engine/Binaries/Win64/UnrealEditor.exe") => Some("Unreal Engine"),
        n if n.contains("blender") && has("blender.exe") => Some("Blender"),
        n if n.starts_with("houdini") && has("bin/houdini.exe") => Some("Houdini"),
        _ => None,
    }
}
