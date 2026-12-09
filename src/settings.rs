//! What to look at and which methods to try. Saved as `settings.json`.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Scope {
    pub path: String,
    #[serde(default = "yes")]
    pub on: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Methods {
    pub cleanup: bool,
    pub dupes: bool,
    pub wof: bool,
    pub png: bool,
}

impl Default for Methods {
    fn default() -> Self {
        Methods { cleanup: true, dupes: true, wof: true, png: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    #[serde(default)]
    pub scopes: Vec<Scope>,
    #[serde(default)]
    pub excludes: Vec<String>,
    /// Only touch files unchanged for at least this many days.
    #[serde(default = "default_age")]
    pub min_age_days: u32,
    #[serde(default)]
    pub methods: Methods,
    /// 고속 모드: while applying, other programs run in efficiency mode and every core is used.
    #[serde(default)]
    pub boost: bool,
    /// CPU 사용 한도, percent of the whole CPU (100 = no limit). See `cpu`.
    #[serde(default = "default_cpu")]
    pub cpu_limit: u32,
    /// Leave Unity·Unreal·Godot project folders and work files (.blend, .psd, .hip …) alone.
    #[serde(default = "yes")]
    pub protect_projects: bool,
}

fn yes() -> bool {
    true
}
fn default_cpu() -> u32 {
    crate::cpu::DEFAULT
}
fn default_age() -> u32 {
    14
}

impl Default for Settings {
    fn default() -> Self {
        Settings { scopes: Vec::new(), excludes: Vec::new(), min_age_days: default_age(), methods: Methods::default(), boost: false, cpu_limit: default_cpu(), protect_projects: true }
    }
}

pub fn path() -> PathBuf {
    crate::data_dir().join("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let p = path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("설정 폴더를 만들지 못했어요: {e}"))?;
        }
        let s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&p, s).map_err(|e| format!("설정을 저장하지 못했어요: {e}"))
    }

    /// Cleans up user input: trims paths, drops empty and repeated entries, clamps numbers.
    pub fn normalized(mut self) -> Settings {
        let mut seen = Vec::new();
        self.scopes.retain_mut(|s| {
            s.path = s.path.trim().to_string();
            let k = crate::safety::norm(&s.path);
            if s.path.is_empty() || seen.contains(&k) {
                return false;
            }
            seen.push(k);
            true
        });
        let mut seen = Vec::new();
        self.excludes.retain_mut(|e| {
            *e = e.trim().to_string();
            let k = crate::safety::norm(e);
            if e.is_empty() || seen.contains(&k) {
                return false;
            }
            seen.push(k);
            true
        });
        self.min_age_days = self.min_age_days.min(3650);
        self.cpu_limit = crate::cpu::clamp(self.cpu_limit);
        self
    }
}
