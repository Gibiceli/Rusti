//! Persistent editor preferences (`editor_prefs.json`): recent projects and auto-save settings.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_RECENT_PROJECTS: usize = 20;
pub const MIN_AUTOSAVE_SECS: u64 = 10;
pub const MAX_AUTOSAVE_SECS: u64 = 3600;
pub const MIN_AUTOSAVE_COUNT: usize = 1;
pub const MAX_AUTOSAVE_COUNT: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentProject {
    pub name: String,
    pub path: String,
    pub version: String,
    pub last_opened_unix: u64,
}

#[derive(Debug, Clone)]
pub struct EditorPrefs {
    pub autosave_enabled: bool,
    pub autosave_interval_secs: u64,
    pub autosave_max_count: usize,
    pub autosave_dir: Option<PathBuf>,
    pub recent_projects: Vec<RecentProject>,
}

impl Default for EditorPrefs {
    fn default() -> Self {
        Self {
            autosave_enabled: true,
            autosave_interval_secs: 120,
            autosave_max_count: 10,
            autosave_dir: None,
            recent_projects: Vec::new(),
        }
    }
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn config_base_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(app) = std::env::var("APPDATA") {
            let p = PathBuf::from(app).join("Rusti");
            if !p.as_os_str().is_empty() { return p; }
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("rusti");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join(".config").join("rusti");
        }
    }
    std::env::temp_dir().join("rusti_config")
}

pub fn prefs_file_path() -> PathBuf {
    config_base_dir().join("editor_prefs.json")
}

pub fn default_autosave_root() -> PathBuf {
    config_base_dir().join("autosaves")
}

pub fn slug_project_name(name: &str) -> String {
    let mut s = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            s.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() && !s.ends_with('_') && !s.is_empty() {
            s.push('_');
        }
    }
    let trimmed = s.trim_matches('_');
    if trimmed.is_empty() { "sin_titulo".into() } else { trimmed.to_string() }
}

impl EditorPrefs {
    pub fn clamped(&mut self) {
        self.autosave_interval_secs = self.autosave_interval_secs.clamp(MIN_AUTOSAVE_SECS, MAX_AUTOSAVE_SECS);
        self.autosave_max_count = self.autosave_max_count.clamp(MIN_AUTOSAVE_COUNT, MAX_AUTOSAVE_COUNT);
        self.recent_projects.truncate(MAX_RECENT_PROJECTS);
    }

    pub fn effective_autosave_dir(&self, saved_path: Option<&Path>, project_name: &str) -> PathBuf {
        if let Some(ref custom) = self.autosave_dir {
            if !custom.as_os_str().is_empty() {
                return custom.join(slug_project_name(project_name));
            }
        }
        if let Some(saved) = saved_path {
            return saved.join(".rusti_autosave");
        }
        default_autosave_root().join(slug_project_name(project_name))
    }

    pub fn record_recent(&mut self, path: &Path, name: &str, version: &str) {
        let norm = normalize_path_key(path);
        self.recent_projects.retain(|r| normalize_path_key(Path::new(&r.path)) != norm);
        self.recent_projects.insert(0, RecentProject {
            name: if name.trim().is_empty() { "Proyecto Rusti".into() } else { name.trim().to_string() },
            path: path.to_string_lossy().to_string(),
            version: if version.trim().is_empty() { "legacy".into() } else { version.trim().to_string() },
            last_opened_unix: now_unix_secs(),
        });
        self.recent_projects.truncate(MAX_RECENT_PROJECTS);
    }

    pub fn remove_recent(&mut self, path: &str) {
        let norm = normalize_path_key(Path::new(path));
        self.recent_projects.retain(|r| normalize_path_key(Path::new(&r.path)) != norm);
    }

    pub fn prune_missing(&mut self) -> usize {
        let before = self.recent_projects.len();
        self.recent_projects.retain(|r| Path::new(&r.path).join("project.rusti.json").is_file());
        before - self.recent_projects.len()
    }
}

fn normalize_path_key(p: &Path) -> String {
    let raw = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    raw.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_string()
}

pub fn load_prefs_from(path: &Path) -> EditorPrefs {
    let Ok(raw) = fs::read_to_string(path) else { return EditorPrefs::default() };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else { return EditorPrefs::default() };
    let mut prefs = EditorPrefs::default();
    if let Some(b) = val.get("autosaveEnabled").and_then(Value::as_bool) { prefs.autosave_enabled = b; }
    if let Some(s) = val.get("autosaveIntervalSecs").and_then(Value::as_u64) { prefs.autosave_interval_secs = s; }
    if let Some(c) = val.get("autosaveMaxCount").and_then(Value::as_u64) { prefs.autosave_max_count = c as usize; }
    if let Some(d) = val.get("autosaveDir").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
        prefs.autosave_dir = Some(PathBuf::from(d));
    }
    if let Some(arr) = val.get("recentProjects").and_then(Value::as_array) {
        for item in arr {
            let Some(p) = item.get("path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else { continue };
            let name = item.get("name").and_then(Value::as_str).unwrap_or("Proyecto Rusti").to_string();
            let version = item.get("version").and_then(Value::as_str).unwrap_or("legacy").to_string();
            let last_opened_unix = item.get("lastOpenedUnix").and_then(Value::as_u64).unwrap_or(0);
            prefs.recent_projects.push(RecentProject { name, path: p.to_string(), version, last_opened_unix });
        }
        prefs.recent_projects.sort_by(|a, b| b.last_opened_unix.cmp(&a.last_opened_unix));
    }
    prefs.clamped();
    prefs
}

pub fn save_prefs_to(path: &Path, prefs: &EditorPrefs) -> Result<(), String> {
    let mut copy = prefs.clone();
    copy.clamped();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Error creando '{}': {}", parent.display(), e))?;
    }
    let recents: Vec<Value> = copy.recent_projects.iter().map(|r| json!({
        "name": r.name, "path": r.path, "version": r.version, "lastOpenedUnix": r.last_opened_unix,
    })).collect();
    let payload = json!({
        "autosaveEnabled": copy.autosave_enabled,
        "autosaveIntervalSecs": copy.autosave_interval_secs,
        "autosaveMaxCount": copy.autosave_max_count,
        "autosaveDir": copy.autosave_dir.as_ref().map(|p| p.to_string_lossy().to_string()),
        "recentProjects": recents,
    });
    let text = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| format!("Error guardando preferencias '{}': {}", path.display(), e))
}

pub fn load_prefs() -> EditorPrefs {
    load_prefs_from(&prefs_file_path())
}

pub fn save_prefs(prefs: &EditorPrefs) -> Result<(), String> {
    save_prefs_to(&prefs_file_path(), prefs)
}

pub fn format_relative_age(unix_secs: u64) -> String {
    if unix_secs == 0 { return "—".into(); }
    let now = now_unix_secs();
    let diff = now.saturating_sub(unix_secs);
    if diff < 60 { "hace un momento".into() }
    else if diff < 3600 { format!("hace {} min", diff / 60) }
    else if diff < 86_400 { format!("hace {} h", diff / 3600) }
    else { format!("hace {} d", diff / 86_400) }
}
