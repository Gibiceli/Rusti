//! Dedicated auto-save snapshot manager with configurable time interval and max snapshot count.

use crate::editor_prefs::now_unix_secs;
use crate::work_session::should_skip_entry;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

static AUTOSAVE_SEQ: AtomicU64 = AtomicU64::new(1);

pub struct AutoSaveState {
    pub last_autosave: Instant,
    pub inflight: Option<Receiver<Result<(PathBuf, usize, String), String>>>,
    pub last_count: usize,
    pub last_path: Option<PathBuf>,
    pub last_time_label: String,
    pub last_dir_checked: Option<PathBuf>,
}

impl Default for AutoSaveState {
    fn default() -> Self {
        Self {
            last_autosave: Instant::now(),
            inflight: None,
            last_count: 0,
            last_path: None,
            last_time_label: "—".into(),
            last_dir_checked: None,
        }
    }
}

/// Converts Unix timestamp seconds to a readable UTC stamp `YYYY-MM-DD_HH-MM-SS`.
pub fn format_utc_stamp(secs: u64) -> String {
    let s = secs % 60;
    let m = (secs / 60) % 60;
    let h = (secs / 3600) % 24;
    let z = (secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    if mo <= 2 { y += 1; }
    format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", y, mo, d, h, m, s)
}

fn copy_dir_no_recurse(src: &Path, dst: &Path, skip_root: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Error creando '{}': {}", dst.display(), e))?;
    let canon_skip = fs::canonicalize(skip_root).ok();
    for entry in fs::read_dir(src).map_err(|e| format!("Error leyendo '{}': {}", src.display(), e))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let is_dir = p.is_dir();
        if should_skip_entry(&name_str, is_dir) {
            continue;
        }
        if is_dir {
            if let (Some(ref cs), Ok(cp)) = (&canon_skip, fs::canonicalize(&p)) {
                if cp == *cs {
                    continue;
                }
            }
            copy_dir_no_recurse(&p, &dst.join(&name), skip_root)?;
        } else if p.is_file() {
            fs::copy(&p, dst.join(&name)).map_err(|e| format!("Error copiando '{}': {}", p.display(), e))?;
        }
    }
    Ok(())
}

pub fn list_autosaves(target_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(target_dir) else { return Vec::new() };
    let mut dirs: Vec<PathBuf> = entries.flatten().filter_map(|e| {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        (p.is_dir() && name.starts_with("autosave_")).then_some(p)
    }).collect();
    dirs.sort();
    dirs
}

pub fn rotate_autosaves(target_dir: &Path, max_count: usize) -> usize {
    let keep = max_count.max(1);
    let mut dirs = list_autosaves(target_dir);
    while dirs.len() > keep {
        let oldest = dirs.remove(0);
        let _ = fs::remove_dir_all(oldest);
    }
    dirs.len()
}

pub fn create_autosave_snapshot(src_dir: &Path, target_dir: &Path, max_count: usize) -> Result<(PathBuf, usize, String), String> {
    fs::create_dir_all(target_dir).map_err(|e| format!("Error creando carpeta de auto-guardado '{}': {}", target_dir.display(), e))?;
    let stamp = format_utc_stamp(now_unix_secs());
    let seq = AUTOSAVE_SEQ.fetch_add(1, Ordering::Relaxed);
    let snap_name = format!("autosave_{}_{:02}", stamp, seq % 100);
    let snap_dir = target_dir.join(&snap_name);
    copy_dir_no_recurse(src_dir, &snap_dir, target_dir)?;
    let remaining = rotate_autosaves(target_dir, max_count);
    Ok((snap_dir, remaining, stamp))
}

impl AutoSaveState {
    pub fn refresh_count(&mut self, target_dir: &Path) {
        if self.last_dir_checked.as_deref() != Some(target_dir) {
            let list = list_autosaves(target_dir);
            self.last_count = list.len();
            self.last_path = list.last().cloned();
            self.last_dir_checked = Some(target_dir.to_path_buf());
        }
    }

    pub fn is_due(&self, enabled: bool, interval_secs: u64, dirty: bool) -> bool {
        enabled && dirty && self.inflight.is_none() && self.last_autosave.elapsed() >= Duration::from_secs(interval_secs.max(10))
    }

    pub fn spawn_snapshot(&mut self, src_work_dir: PathBuf, target_dir: PathBuf, max_count: usize) {
        if self.inflight.is_some() { return; }
        self.last_autosave = Instant::now();
        let (tx, rx) = mpsc::channel();
        self.inflight = Some(rx);
        thread::spawn(move || {
            let res = create_autosave_snapshot(&src_work_dir, &target_dir, max_count);
            let _ = tx.send(res);
        });
    }

    pub fn poll(&mut self) -> Option<String> {
        let rx = self.inflight.as_ref()?;
        match rx.try_recv() {
            Ok(Ok((path, count, stamp))) => {
                self.inflight = None;
                self.last_count = count;
                self.last_path = Some(path);
                self.last_time_label = stamp;
                Some(format!("Auto-guardado ({} copia/s)", count))
            }
            Ok(Err(e)) => {
                self.inflight = None;
                Some(format!("Auto-guardado aviso: {}", e))
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.inflight = None;
                None
            }
        }
    }
}

pub fn open_folder_in_os(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("No se pudo abrir/crear '{}': {}", dir.display(), e))?;
    #[cfg(target_os = "linux")]
    let mut cmd = { let mut c = std::process::Command::new("xdg-open"); c.arg(dir); c };
    #[cfg(target_os = "windows")]
    let mut cmd = { let mut c = std::process::Command::new("explorer"); c.arg(dir); c };
    #[cfg(target_os = "macos")]
    let mut cmd = { let mut c = std::process::Command::new("open"); c.arg(dir); c };
    cmd.spawn().map(|_| ()).map_err(|e| format!("No se pudo abrir explorador: {}", e))
}
