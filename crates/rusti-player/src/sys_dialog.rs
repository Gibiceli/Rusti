//! Multiplatform native file explorer dialogs & safe UTF-8 file I/O (`sys_files` extension).
//!
//! - Windows: `IFileOpenDialog` / `IFileSaveDialog` via `rfd` on a background thread.
//! - Linux: `xdg-desktop-portal` / `GTK3` via `rfd` on a background thread.
//! - macOS: `NSOpenPanel` / `NSSavePanel` via `rfd` (note: AppKit recommends main-thread dispatch
//!   for sandboxed builds; see `EXTENSIONS_DESIGN.md`).
//! - Android: Scoped Storage (`content://` URIs via SAF) documented in `EXTENSIONS_DESIGN.md`.
//! - Headless (`--no-default-features`): compiles cleanly as a non-blocking no-op returning empty results.

use std::fs;
use std::path::Path;
use std::sync::mpsc::Receiver;

pub const MAX_TEXT_FILE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct SysDialogState {
    pub ready: bool,
    pub paths: Vec<String>,
    pending: Option<Receiver<Vec<String>>>,
}

impl Clone for SysDialogState {
    fn clone(&self) -> Self {
        Self {
            ready: self.ready,
            paths: self.paths.clone(),
            pending: None,
        }
    }
}

impl SysDialogState {
    pub fn reset(&mut self) {
        self.ready = false;
        self.paths.clear();
        self.pending = None;
    }

    pub fn poll(&mut self) {
        let Some(ref rx) = self.pending else { return };
        match rx.try_recv() {
            Ok(paths) => {
                self.paths = paths;
                self.ready = true;
                self.pending = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.paths.clear();
                self.ready = true;
                self.pending = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    #[cfg(all(feature = "gui", not(target_os = "android")))]
    pub fn open_files(&mut self, title: &str, extensions_csv: &str, multiple: bool) {
        let (tx, rx) = std::sync::mpsc::channel();
        let title_owned = title.trim().to_string();
        let exts = parse_extension_filters(extensions_csv);
        self.ready = false;
        self.paths.clear();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let mut dlg = rfd::FileDialog::new();
            if !title_owned.is_empty() { dlg = dlg.set_title(&title_owned); }
            if !exts.is_empty() {
                let refs: Vec<&str> = exts.iter().map(String::as_str).collect();
                dlg = dlg.add_filter("Archivos", &refs);
            }
            let out: Vec<String> = if multiple {
                dlg.pick_files().unwrap_or_default().into_iter().map(|p| p.to_string_lossy().to_string()).collect()
            } else {
                dlg.pick_file().map(|p| vec![p.to_string_lossy().to_string()]).unwrap_or_default()
            };
            let _ = tx.send(out);
        });
    }

    #[cfg(not(all(feature = "gui", not(target_os = "android"))))]
    pub fn open_files(&mut self, _title: &str, _extensions_csv: &str, _multiple: bool) {
        self.paths.clear();
        self.ready = true;
        self.pending = None;
    }

    #[cfg(all(feature = "gui", not(target_os = "android")))]
    pub fn open_folder(&mut self, title: &str) {
        let (tx, rx) = std::sync::mpsc::channel();
        let title_owned = title.trim().to_string();
        self.ready = false;
        self.paths.clear();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let mut dlg = rfd::FileDialog::new();
            if !title_owned.is_empty() { dlg = dlg.set_title(&title_owned); }
            let out = dlg.pick_folder().map(|p| vec![p.to_string_lossy().to_string()]).unwrap_or_default();
            let _ = tx.send(out);
        });
    }

    #[cfg(not(all(feature = "gui", not(target_os = "android"))))]
    pub fn open_folder(&mut self, _title: &str) {
        self.paths.clear();
        self.ready = true;
        self.pending = None;
    }

    #[cfg(all(feature = "gui", not(target_os = "android")))]
    pub fn save_file(&mut self, title: &str, default_name: &str, extensions_csv: &str) {
        let (tx, rx) = std::sync::mpsc::channel();
        let title_owned = title.trim().to_string();
        let def_name = default_name.trim().to_string();
        let exts = parse_extension_filters(extensions_csv);
        self.ready = false;
        self.paths.clear();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let mut dlg = rfd::FileDialog::new();
            if !title_owned.is_empty() { dlg = dlg.set_title(&title_owned); }
            if !def_name.is_empty() { dlg = dlg.set_file_name(&def_name); }
            if !exts.is_empty() {
                let refs: Vec<&str> = exts.iter().map(String::as_str).collect();
                dlg = dlg.add_filter("Archivo", &refs);
            }
            let out = dlg.save_file().map(|p| vec![p.to_string_lossy().to_string()]).unwrap_or_default();
            let _ = tx.send(out);
        });
    }

    #[cfg(not(all(feature = "gui", not(target_os = "android"))))]
    pub fn save_file(&mut self, _title: &str, _default_name: &str, _extensions_csv: &str) {
        self.paths.clear();
        self.ready = true;
        self.pending = None;
    }
}

/// Parses `"png, .jpg; webp"` into `["png", "jpg", "webp"]`.
pub fn parse_extension_filters(raw: &str) -> Vec<String> {
    raw.split([',', ';', ' ', '|'])
        .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "*" && s.chars().all(|c| c.is_ascii_alphanumeric()))
        .collect()
}

/// Reads a UTF-8 text/JSON file capped safely at `MAX_TEXT_FILE_BYTES`.
pub fn read_text_file_safe(path: &str) -> String {
    let p = Path::new(path.trim());
    if !p.is_file() {
        return String::new();
    }
    let Ok(bytes) = fs::read(p) else { return String::new() };
    if bytes.len() > MAX_TEXT_FILE_BYTES {
        return String::from_utf8_lossy(&bytes[..MAX_TEXT_FILE_BYTES]).to_string();
    }
    String::from_utf8_lossy(&bytes).to_string()
}

/// Writes a UTF-8 text/JSON file atomically (temp sibling + rename).
pub fn write_text_file_atomic(path: &str, content: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let dst = Path::new(trimmed);
    if let Some(parent) = dst.parent().filter(|p| !p.as_os_str().is_empty()) {
        if fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    let tmp = dst.with_extension("rusti_tmp");
    if fs::write(&tmp, content.as_bytes()).is_err() {
        return false;
    }
    #[cfg(windows)]
    if dst.exists() {
        let _ = fs::remove_file(dst);
    }
    if fs::rename(&tmp, dst).is_ok() {
        true
    } else {
        let _ = fs::remove_file(&tmp);
        false
    }
}

pub fn current_os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "android") {
        "android"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_filters_and_atomic_text_io_round_trip() {
        assert_eq!(parse_extension_filters("png, .JPG; webp | *"), vec!["png", "jpg", "webp"]);
        assert!(parse_extension_filters("").is_empty());
        let p = std::env::temp_dir().join(format!("rusti_sys_io_{}.json", std::process::id()));
        let ps = p.to_string_lossy().to_string();
        assert!(write_text_file_atomic(&ps, "{\"ok\":true}"));
        assert_eq!(read_text_file_safe(&ps), "{\"ok\":true}");
        assert!(write_text_file_atomic(&ps, "{\"ok\":2}"));
        assert_eq!(read_text_file_safe(&ps), "{\"ok\":2}");
        let _ = fs::remove_file(&p);
    }
}

