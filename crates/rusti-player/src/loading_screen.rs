//! Real background/stepwise asset loader & optional overlay (`loading_screen` extension).
//!
//! Instead of only showing a hardcoded progress bar, this module runs real background jobs
//! (`std::thread` + `mpsc`) for text/JSON files, room costume/SVG raster decoding, and
//! user-defined custom steps. Games can build 100% custom loading screens in `Draw GUI`
//! using the live reporters (`loading_progress`, `loading_current_item`,
//! `loading_loaded_count`, `loading_total_count`, `loading_is_active`, `loading_is_done`).

use crate::costume::{load_costume_image_scaled, RasterImage};
use crate::rooms::{RoomDef, RoomLayerKind};
use crate::sys_dialog::read_text_file_safe;
use crate::vm_math::parse_rgb_hex;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

#[derive(Debug, Clone)]
pub enum LoadingJob {
    File { label: String, path: String },
    Costume {
        label: String,
        tpl_idx: usize,
        costume_idx: usize,
        full_path: PathBuf,
        data_format: String,
        svg_scale: Option<u8>,
    },
    Custom { label: String },
}

enum LoaderMsg {
    Started { label: String },
    FileDone { label: String, path: String, content: String },
    CostumeDone { label: String, key: (usize, usize), image: RasterImage },
}

#[derive(Debug)]
pub struct LoadingScreenState {
    /// True while queued background/custom jobs are still running.
    pub active: bool,
    /// Optional built-in overlay (ONLY shown when `loading_show` is explicitly called).
    pub overlay_active: bool,
    pub title: String,
    pub subtitle: String,
    pub status_label: String,
    pub progress: f32,
    pub bg_color: [u8; 3],
    pub bar_color: [u8; 3],
    pub current_item: String,
    pub loaded_count: usize,
    pub total_count: usize,
    queue: Vec<LoadingJob>,
    queued_keys: HashSet<String>,
    pending_custom: HashSet<String>,
    pub loaded_files: HashMap<String, String>,
    preloaded_costumes: Vec<((usize, usize), RasterImage)>,
    rx: Option<Receiver<LoaderMsg>>,
}

impl Default for LoadingScreenState {
    fn default() -> Self {
        Self {
            active: false,
            overlay_active: false,
            title: "Cargando...".to_string(),
            subtitle: String::new(),
            status_label: String::new(),
            progress: 0.0,
            bg_color: [16, 20, 24],
            bar_color: [76, 151, 255],
            current_item: String::new(),
            loaded_count: 0,
            total_count: 0,
            queue: Vec::new(),
            queued_keys: HashSet::new(),
            pending_custom: HashSet::new(),
            loaded_files: HashMap::new(),
            preloaded_costumes: Vec::new(),
            rx: None,
        }
    }
}

impl Clone for LoadingScreenState {
    fn clone(&self) -> Self {
        Self {
            active: self.active,
            overlay_active: self.overlay_active,
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            status_label: self.status_label.clone(),
            progress: self.progress,
            bg_color: self.bg_color,
            bar_color: self.bar_color,
            current_item: self.current_item.clone(),
            loaded_count: self.loaded_count,
            total_count: self.total_count,
            queue: self.queue.clone(),
            queued_keys: self.queued_keys.clone(),
            pending_custom: self.pending_custom.clone(),
            loaded_files: self.loaded_files.clone(),
            preloaded_costumes: Vec::new(),
            rx: None,
        }
    }
}

impl PartialEq for LoadingScreenState {
    fn eq(&self, other: &Self) -> bool {
        self.active == other.active
            && self.overlay_active == other.overlay_active
            && self.title == other.title
            && self.subtitle == other.subtitle
            && self.status_label == other.status_label
            && self.progress == other.progress
            && self.bg_color == other.bg_color
            && self.bar_color == other.bar_color
            && self.current_item == other.current_item
            && self.loaded_count == other.loaded_count
            && self.total_count == other.total_count
    }
}

impl LoadingScreenState {
    pub fn show(&mut self, title: &str, subtitle: &str) {
        self.overlay_active = true;
        self.active = true;
        if !title.trim().is_empty() {
            self.title = title.trim().to_string();
        }
        self.subtitle = subtitle.trim().to_string();
    }

    pub fn set_progress(&mut self, percent: f32, label: &str) {
        self.progress = if percent.is_finite() { percent.clamp(0.0, 100.0) } else { 0.0 };
        if !label.trim().is_empty() {
            self.status_label = label.trim().to_string();
            self.current_item = self.status_label.clone();
        }
    }

    pub fn set_style(&mut self, bg_hex: &str, bar_hex: &str) {
        if !bg_hex.trim().is_empty() {
            let (r, g, b) = parse_rgb_hex(bg_hex);
            self.bg_color = [r, g, b];
        }
        if !bar_hex.trim().is_empty() {
            let (r, g, b) = parse_rgb_hex(bar_hex);
            self.bar_color = [r, g, b];
        }
    }

    pub fn hide(&mut self) {
        self.overlay_active = false;
        if self.rx.is_none() && self.pending_custom.is_empty() {
            self.active = false;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn is_done(&self) -> bool {
        self.total_count > 0 && self.loaded_count >= self.total_count
    }

    pub fn recompute_progress(&mut self) {
        if self.total_count > 0 {
            self.progress = ((self.loaded_count as f32 / self.total_count as f32) * 100.0).clamp(0.0, 100.0);
        }
        if self.is_done() && self.rx.is_none() && self.pending_custom.is_empty() {
            self.active = false;
            self.current_item = "Listo".to_string();
            self.status_label = "Listo".to_string();
        }
    }

    pub fn add_file(&mut self, raw_path: &str) {
        let path = raw_path.trim();
        if path.is_empty() { return; }
        let key = format!("file:{}", path.to_ascii_lowercase());
        if !self.queued_keys.insert(key) { return; }
        let label = std::path::Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(path)
            .to_string();
        self.queue.push(LoadingJob::File { label, path: path.to_string() });
        self.total_count += 1;
    }

    pub fn add_custom(&mut self, raw_label: &str) {
        let label = raw_label.trim();
        if label.is_empty() { return; }
        let key = format!("custom:{}", label.to_ascii_lowercase());
        if !self.queued_keys.insert(key.clone()) { return; }
        self.pending_custom.insert(label.to_ascii_lowercase());
        self.queue.push(LoadingJob::Custom { label: label.to_string() });
        self.total_count += 1;
    }

    pub fn complete_custom(&mut self, raw_label: &str) {
        let key = raw_label.trim().to_ascii_lowercase();
        if self.pending_custom.remove(&key) {
            self.loaded_count = (self.loaded_count + 1).min(self.total_count);
            self.current_item = raw_label.trim().to_string();
            self.status_label = self.current_item.clone();
            self.recompute_progress();
        }
    }

    /// Enqueues all real costume files referenced by objects present in `room` (deduplicated).
    pub fn add_room_costumes(
        &mut self,
        room: &RoomDef,
        objects: &[crate::project_types::SpriteDef],
        template_idx_map: &HashMap<String, usize>,
    ) {
        let mut needed_tpls: Vec<usize> = Vec::new();
        for layer in &room.layers {
            match &layer.kind {
                RoomLayerKind::Instances { items } => {
                    for it in items {
                        if let Some(&ti) = template_idx_map.get(&it.object.trim().to_ascii_lowercase()) {
                            if !needed_tpls.contains(&ti) { needed_tpls.push(ti); }
                        }
                    }
                }
                RoomLayerKind::Assets { items } => {
                    for it in items {
                        if let Some(&ti) = template_idx_map.get(&it.object.trim().to_ascii_lowercase()) {
                            if !needed_tpls.contains(&ti) { needed_tpls.push(ti); }
                        }
                    }
                }
                _ => {}
            }
        }
        for ti in needed_tpls {
            let Some(obj) = objects.get(ti) else { continue };
            for (ci, c) in obj.costumes.iter().enumerate() {
                if c.full_path.as_os_str().is_empty() { continue; }
                let key = format!("costume:{}:{}", ti, ci);
                if !self.queued_keys.insert(key) { continue; }
                let label = format!("{}/{}", obj.name, c.name);
                self.queue.push(LoadingJob::Costume {
                    label,
                    tpl_idx: ti,
                    costume_idx: ci,
                    full_path: c.full_path.clone(),
                    data_format: c.data_format.clone(),
                    svg_scale: c.svg_scale,
                });
                self.total_count += 1;
            }
        }
    }

    /// Starts draining queued background jobs on a worker thread (non-blocking).
    pub fn start(&mut self) {
        let jobs: Vec<LoadingJob> = self
            .queue
            .drain(..)
            .filter(|j| !matches!(j, LoadingJob::Custom { .. }))
            .collect();
        if self.total_count == 0 {
            self.active = false;
            self.progress = 100.0;
            return;
        }
        self.active = true;
        if let Some(first) = jobs.first() {
            let lbl = match first {
                LoadingJob::File { label, .. } | LoadingJob::Costume { label, .. } | LoadingJob::Custom { label } => label,
            };
            self.current_item = lbl.clone();
            self.status_label = lbl.clone();
        }
        if jobs.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            for job in jobs {
                match job {
                    LoadingJob::File { label, path } => {
                        let _ = tx.send(LoaderMsg::Started { label: label.clone() });
                        let content = read_text_file_safe(&path);
                        let _ = tx.send(LoaderMsg::FileDone { label, path, content });
                    }
                    LoadingJob::Costume { label, tpl_idx, costume_idx, full_path, data_format, svg_scale } => {
                        let _ = tx.send(LoaderMsg::Started { label: label.clone() });
                        let image = load_costume_image_scaled(&full_path, &data_format, svg_scale);
                        let _ = tx.send(LoaderMsg::CostumeDone { label, key: (tpl_idx, costume_idx), image });
                    }
                    LoadingJob::Custom { .. } => {}
                }
            }
        });
    }

    /// Drains finished background jobs without blocking the frame.
    pub fn poll(&mut self) {
        let Some(rx) = self.rx.take() else { return };
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(LoaderMsg::Started { label }) => {
                    self.current_item = label.clone();
                    self.status_label = label;
                }
                Ok(LoaderMsg::FileDone { label, path, content }) => {
                    self.loaded_files.insert(path.trim().to_string(), content);
                    self.loaded_count = (self.loaded_count + 1).min(self.total_count);
                    self.current_item = label.clone();
                    self.status_label = label;
                    self.recompute_progress();
                }
                Ok(LoaderMsg::CostumeDone { label, key, image }) => {
                    self.preloaded_costumes.push((key, image));
                    self.loaded_count = (self.loaded_count + 1).min(self.total_count);
                    self.current_item = label.clone();
                    self.status_label = label;
                    self.recompute_progress();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if !disconnected {
            self.rx = Some(rx);
        } else {
            self.recompute_progress();
        }
    }

    pub fn file_content(&self, path: &str) -> String {
        self.loaded_files.get(path.trim()).cloned().unwrap_or_default()
    }

    /// Pops one decoded costume image per frame for spike-free GPU upload.
    pub fn take_one_preloaded_costume(&mut self) -> Option<((usize, usize), RasterImage)> {
        if self.preloaded_costumes.is_empty() {
            None
        } else {
            Some(self.preloaded_costumes.remove(0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn real_loader_reads_files_and_tracks_custom_steps() {
        let p = std::env::temp_dir().join(format!("rusti_loader_test_{}.json", std::process::id()));
        let ps = p.to_string_lossy().to_string();
        std::fs::write(&p, "{\"hello\":42}").unwrap();

        let mut ls = LoadingScreenState::default();
        ls.add_file(&ps);
        ls.add_custom("generar_mapa");
        assert_eq!(ls.total_count, 2);
        assert_eq!(ls.loaded_count, 0);
        ls.start();
        assert!(ls.active);

        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && ls.loaded_count < 1 {
            ls.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(ls.loaded_count, 1);
        assert!((ls.progress - 50.0).abs() < 1e-3);
        assert_eq!(ls.file_content(&ps), "{\"hello\":42}");
        assert!(!ls.is_done());

        ls.complete_custom("generar_mapa");
        assert_eq!(ls.loaded_count, 2);
        assert!((ls.progress - 100.0).abs() < 1e-3);
        assert!(ls.is_done());
        assert!(!ls.active);
        let _ = std::fs::remove_file(&p);
    }
}
