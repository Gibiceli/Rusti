//! Per-file MCP live-sync engine that updates open projects safely even with unsaved edits.
//!
//! - When no files are dirty, reloads the whole project immediately.
//! - When other files are dirty, auto-syncs non-conflicting MCP files straight into `work_dir`
//!   and refreshes memory WITHOUT touching the user's unsaved changes.
//! - When the exact same file has both unsaved local edits and external MCP changes, shows a
//!   non-blocking top banner with `[Aplicar versión MCP]` and `[Mantener míos]`.

use crate::project_dirty::ProjectDirtyState;
use crate::project_io::compute_folder_signature;
use crate::RustiEditorApp;
use eframe::egui::{self, Color32, RichText, Rounding, Stroke};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, UNIX_EPOCH};

pub type FileSnapshot = HashMap<String, (u64, u128)>;

#[derive(Default)]
pub struct McpSyncState {
    pub saved_snapshot: FileSnapshot,
    pub pending_conflicts: Vec<String>,
    pub last_reported_title: String,
    pub initialized: bool,
}

impl McpSyncState {
    pub fn reset_from_saved(&mut self, saved_dir: Option<&Path>) {
        self.saved_snapshot = saved_dir.map(snapshot_folder_files).unwrap_or_default();
        self.pending_conflicts.clear();
        self.initialized = true;
    }
}

fn file_sig(path: &Path) -> Option<(u64, u128)> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
    Some((meta.len(), mtime))
}

fn collect_dir_files(base: &Path, dir: &Path, out: &mut FileSnapshot) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.starts_with('.') {
                collect_dir_files(base, &p, out);
            }
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(base) {
                let key = rel.to_string_lossy().replace('\\', "/");
                if let Some(sig) = file_sig(&p) {
                    out.insert(key, sig);
                }
            }
        }
    }
}

/// Snapshots all project-relevant files inside `folder` keyed by normalized relative path.
pub fn snapshot_folder_files(folder: &Path) -> FileSnapshot {
    let mut out = FileSnapshot::new();
    let manifest = folder.join("project.rusti.json");
    if let Some(sig) = file_sig(&manifest) {
        out.insert("project.rusti.json".to_string(), sig);
    }
    for sub in ["rooms", "tilemaps", "fonts", "sounds", "backgrounds", "objects"] {
        let d = folder.join(sub);
        if d.is_dir() {
            collect_dir_files(folder, &d, &mut out);
        }
    }
    out
}

/// Returns sorted normalized relative paths that were added, modified, or removed between `prev` and `next`.
pub fn diff_snapshots(prev: &FileSnapshot, next: &FileSnapshot) -> Vec<String> {
    let mut changed = HashSet::new();
    for (k, v) in next {
        if prev.get(k) != Some(v) {
            changed.insert(k.clone());
        }
    }
    for k in prev.keys() {
        if !next.contains_key(k) {
            changed.insert(k.clone());
        }
    }
    let mut out: Vec<String> = changed.into_iter().collect();
    out.sort();
    out
}

/// Returns `true` if `rel` corresponds to a file with unsaved in-memory edits in the editor.
pub fn is_rel_dirty(rel: &str, dirty: &ProjectDirtyState) -> bool {
    let lower = rel.replace('\\', "/").to_ascii_lowercase();
    if lower == "project.rusti.json" {
        return dirty.dirty_settings.is_some();
    }
    if let Some(rest) = lower.strip_prefix("rooms/") {
        let stem = rest.strip_suffix(".room.json").unwrap_or(rest);
        return dirty.dirty_rooms.iter().any(|r| r.eq_ignore_ascii_case(stem));
    }
    if let Some(rest) = lower.strip_prefix("objects/") {
        if let Some((obj_part, file_part)) = rest.split_once('/') {
            if dirty.dirty_objects.iter().any(|o| o.eq_ignore_ascii_case(obj_part)) {
                if matches!(file_part, "object.json" | "sprite.rml") {
                    return true;
                }
            }
            if dirty.dirty_scripts.keys().any(|(o, f)| {
                o.eq_ignore_ascii_case(obj_part) && f.replace('\\', "/").eq_ignore_ascii_case(file_part)
            }) {
                return true;
            }
        }
    }
    false
}

fn copy_or_remove_rel(saved_dir: &Path, work_dir: &Path, rel: &str) -> Result<(), String> {
    let src = saved_dir.join(rel);
    let dst = work_dir.join(rel);
    if src.is_file() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Error creando '{}': {}", parent.display(), e))?;
        }
        fs::copy(&src, &dst).map_err(|e| format!("Error sincronizando '{}': {}", rel, e))?;
    } else if dst.is_file() {
        let _ = fs::remove_file(&dst);
    }
    Ok(())
}

impl RustiEditorApp {
    pub(crate) fn sync_window_title_if_changed(&mut self, ctx: &egui::Context) {
        let title = self.window_title_text();
        if self.mcp_sync.last_reported_title != title {
            self.mcp_sync.last_reported_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }

    pub(crate) fn poll_mcp_live_reload(&mut self) {
        if self.viewport.playing || self.last_poll.elapsed() < Duration::from_millis(1000) {
            return;
        }
        self.last_poll = Instant::now();
        let Some(saved_dir) = self.work_session.saved_path.clone() else { return };
        if !self.mcp_sync.initialized {
            self.mcp_sync.reset_from_saved(Some(&saved_dir));
            return;
        }
        let sig = compute_folder_signature(&saved_dir);
        if sig == self.last_sig {
            return;
        }
        let cur_snap = snapshot_folder_files(&saved_dir);
        let changed = diff_snapshots(&self.mcp_sync.saved_snapshot, &cur_snap);
        self.last_sig = sig;
        self.mcp_sync.saved_snapshot = cur_snap;
        if changed.is_empty() {
            return;
        }

        if !self.dirty_state.dirty {
            match self.work_session.reload_from_saved() {
                Ok(()) => {
                    let p = self.project_path.clone();
                    self.load_folder(p, "Sincronizado en vivo (MCP)");
                }
                Err(e) => self.status = format!("MCP sync aviso: {}", e),
            }
            return;
        }

        let (mut safe, mut conflicts) = (Vec::new(), Vec::new());
        for rel in changed {
            if is_rel_dirty(&rel, &self.dirty_state) {
                conflicts.push(rel);
            } else {
                safe.push(rel);
            }
        }
        if !safe.is_empty() {
            let mut errs = Vec::new();
            for rel in &safe {
                if let Err(e) = copy_or_remove_rel(&saved_dir, &self.work_session.work_dir, rel) {
                    errs.push(e);
                }
            }
            if errs.is_empty() {
                self.reload_preserving_dirty(&safe);
                self.status = format!("MCP sincronizado ({} archivo/s) sin perder tus cambios", safe.len());
            } else {
                self.status = format!("MCP sync aviso: {}", errs[0]);
            }
        }
        for c in conflicts {
            if !self.mcp_sync.pending_conflicts.contains(&c) {
                self.mcp_sync.pending_conflicts.push(c);
            }
        }
    }

    fn reload_preserving_dirty(&mut self, safe_rels: &[String]) {
        let work_dir = self.work_session.work_dir.clone();
        let Ok(mut proj) = rusti_player::RustiProject::load_from_folder(&work_dir) else { return };
        // Re-apply in-memory dirty rooms/objects/settings/scripts over the reloaded project.
        for rname in &self.dirty_state.dirty_rooms {
            if let Some(mem_r) = self.viewport.engine.project.rooms.iter().find(|r| r.name.eq_ignore_ascii_case(rname)) {
                if let Some(dst_r) = proj.rooms.iter_mut().find(|r| r.name.eq_ignore_ascii_case(rname)) {
                    *dst_r = mem_r.clone();
                }
            }
        }
        for oname in &self.dirty_state.dirty_objects {
            if let Some(mem_o) = self.viewport.engine.project.objects.iter().find(|o| &o.name == oname) {
                if let Some(dst_o) = proj.objects.iter_mut().find(|o| &o.name == oname) {
                    *dst_o = mem_o.clone();
                }
            }
        }
        if let Some(ref settings) = self.dirty_state.dirty_settings {
            proj.settings = settings.clone();
        }
        if let Some(ref exts) = self.dirty_state.dirty_extensions {
            proj.extensions = exts.clone();
        }
        self.blocks_canvas.active_extensions = proj.extensions.clone();
        let prev_name = self.viewport.engine.project.objects.get(self.selected_idx).map(|o| o.name.clone());
        self.selected_idx = prev_name.and_then(|n| proj.objects.iter().position(|o| o.name == n)).unwrap_or(0);
        self.viewport.reload_project(proj);
        self.refresh_fonts_cache();
        // Refresh active script if its file was updated externally (and isn't dirty).
        let cur_obj = self.viewport.engine.project.objects.get(self.selected_idx).map(|o| o.name.clone());
        let active_rel = self.active_script_file.clone();
        if let (Some(obj), Some(rel)) = (cur_obj, active_rel) {
            let full_rel = format!("objects/{}/{}", obj, rel).replace('\\', "/");
            if safe_rels.iter().any(|s| s.eq_ignore_ascii_case(&full_rel)) {
                self.sync_active_script(false);
            }
        }
    }

    pub(crate) fn show_mcp_conflict_banner(&mut self, ctx: &egui::Context) {
        if self.mcp_sync.pending_conflicts.is_empty() {
            return;
        }
        let list_preview = if self.mcp_sync.pending_conflicts.len() <= 2 {
            self.mcp_sync.pending_conflicts.join(", ")
        } else {
            format!("{} (+{} más)", self.mcp_sync.pending_conflicts[0], self.mcp_sync.pending_conflicts.len() - 1)
        };
        let mut apply_mcp = false;
        let mut keep_mine = false;
        egui::TopBottomPanel::top("rusti_mcp_conflict_bar")
            .exact_height(32.0)
            .frame(egui::Frame::none().fill(Color32::from_rgb(66, 52, 22)).stroke(Stroke::new(1.0_f32, Color32::from_rgb(245, 190, 75))).inner_margin(egui::Margin::symmetric(10.0, 4.0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new(format!("[MCP] Cambios externos en conflicto: {}", list_preview)).small().color(Color32::from_rgb(255, 232, 168)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Mantener míos").small()).rounding(Rounding::same(4.0))).clicked() {
                            keep_mine = true;
                        }
                        if ui.add(egui::Button::new(RichText::new("Aplicar versión MCP").small().color(Color32::WHITE)).fill(Color32::from_rgb(59, 130, 246)).rounding(Rounding::same(4.0))).clicked() {
                            apply_mcp = true;
                        }
                    });
                });
            });
        if keep_mine {
            self.mcp_sync.pending_conflicts.clear();
            self.status = "Cambios locales conservados".into();
        } else if apply_mcp {
            let Some(saved_dir) = self.work_session.saved_path.clone() else { return };
            let conflicts = std::mem::take(&mut self.mcp_sync.pending_conflicts);
            let mut applied = Vec::new();
            for rel in conflicts {
                if copy_or_remove_rel(&saved_dir, &self.work_session.work_dir, &rel).is_ok() {
                    // Drop dirty flag for the accepted file so reload picks it up cleanly.
                    let lower = rel.replace('\\', "/").to_ascii_lowercase();
                    if lower == "project.rusti.json" { self.dirty_state.dirty_settings = None; }
                    else if let Some(rest) = lower.strip_prefix("rooms/") {
                        let stem = rest.strip_suffix(".room.json").unwrap_or(rest);
                        self.dirty_state.dirty_rooms.retain(|r| !r.eq_ignore_ascii_case(stem));
                    } else if let Some((obj, file)) = lower.strip_prefix("objects/").and_then(|s| s.split_once('/')) {
                        self.dirty_state.dirty_objects.retain(|o| !o.eq_ignore_ascii_case(obj));
                        self.dirty_state.dirty_scripts.retain(|(o, f), _| !(o.eq_ignore_ascii_case(obj) && f.replace('\\', "/").eq_ignore_ascii_case(file)));
                    }
                    applied.push(rel);
                }
            }
            self.reload_preserving_dirty(&applied);
            self.dirty_state.dirty = !self.dirty_state.dirty_objects.is_empty()
                || !self.dirty_state.dirty_scripts.is_empty()
                || !self.dirty_state.dirty_rooms.is_empty()
                || self.dirty_state.dirty_settings.is_some();
            self.status = format!("Versión MCP aplicada ({} archivo/s)", applied.len());
        }
    }

    pub(crate) fn reload_mcp_baseline_after_save(&mut self) {
        let saved = self.work_session.saved_path.clone();
        self.mcp_sync.reset_from_saved(saved.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_and_dirty_check_isolate_conflicting_files() {
        let mut prev = FileSnapshot::new();
        prev.insert("objects/player/blocks.json".into(), (100, 1));
        prev.insert("rooms/room_1.room.json".into(), (200, 1));
        let mut next = prev.clone();
        next.insert("objects/player/blocks.json".into(), (150, 2));
        next.insert("objects/enemy/object.json".into(), (90, 3));
        let diff = diff_snapshots(&prev, &next);
        assert_eq!(diff, vec!["objects/enemy/object.json", "objects/player/blocks.json"]);

        let mut dirty = ProjectDirtyState::default();
        dirty.mark_room_dirty("room_1");
        assert!(is_rel_dirty("rooms/room_1.room.json", &dirty));
        assert!(!is_rel_dirty("objects/player/blocks.json", &dirty));
        assert!(!is_rel_dirty("objects/enemy/object.json", &dirty));
    }
}

