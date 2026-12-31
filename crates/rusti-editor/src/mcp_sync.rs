//! Live project folder watcher that hot-reloads external edits (e.g. MCP/AI) with animated blocks
//! and displays a top banner with `[Guardar cambios]` / `[Descartar cambios]` + rollback backup.

use crate::project_dirty::ProjectDirtyState;
use crate::work_session::{allocate_work_dir, sync_dir_exact};
use crate::RustiEditorApp;
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

pub type FileSnapshot = HashMap<String, (u64, u128)>;

#[derive(Default)]
pub struct McpSyncState {
    pub saved_snapshot: FileSnapshot,
    pub external_changed_files: Vec<String>,
    pub pending_conflicts: Vec<String>,
    pub pre_external_backup: Option<PathBuf>,
    pub last_reported_title: String,
    pub initialized: bool,
}

impl McpSyncState {
    pub fn reset_from_saved(&mut self, saved_dir: Option<&Path>) {
        self.clear_backup();
        self.saved_snapshot = saved_dir.map(snapshot_folder_files).unwrap_or_default();
        self.external_changed_files.clear();
        self.pending_conflicts.clear();
        self.initialized = true;
    }

    pub fn clear_backup(&mut self) {
        if let Some(dir) = self.pre_external_backup.take() {
            let _ = fs::remove_dir_all(dir);
        }
    }

    pub fn has_external_banner(&self) -> bool {
        !self.external_changed_files.is_empty() || !self.pending_conflicts.is_empty()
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
            if !name.starts_with('.') { collect_dir_files(base, &p, out); }
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(base) {
                if let Some(sig) = file_sig(&p) { out.insert(rel.to_string_lossy().replace('\\', "/"), sig); }
            }
        }
    }
}

pub fn snapshot_folder_files(folder: &Path) -> FileSnapshot {
    let mut out = FileSnapshot::new();
    let manifest = folder.join("project.rusti.json");
    if let Some(sig) = file_sig(&manifest) { out.insert("project.rusti.json".to_string(), sig); }
    for sub in ["rooms", "tilemaps", "fonts", "sounds", "backgrounds", "objects"] {
        let d = folder.join(sub);
        if d.is_dir() { collect_dir_files(folder, &d, &mut out); }
    }
    out
}

pub fn diff_snapshots(prev: &FileSnapshot, next: &FileSnapshot) -> Vec<String> {
    let mut changed = HashSet::new();
    for (k, v) in next { if prev.get(k) != Some(v) { changed.insert(k.clone()); } }
    for k in prev.keys() { if !next.contains_key(k) { changed.insert(k.clone()); } }
    let mut out: Vec<String> = changed.into_iter().collect();
    out.sort();
    out
}

pub fn is_rel_dirty(rel: &str, dirty: &ProjectDirtyState) -> bool {
    let lower = rel.replace('\\', "/").to_ascii_lowercase();
    if lower == "project.rusti.json" { return dirty.dirty_settings.is_some() || dirty.dirty_extensions.is_some(); }
    if let Some(rest) = lower.strip_prefix("rooms/") {
        let stem = rest.strip_suffix(".room.json").unwrap_or(rest);
        return dirty.dirty_rooms.iter().any(|r| r.eq_ignore_ascii_case(stem));
    }
    if let Some((obj_part, file_part)) = lower.strip_prefix("objects/").and_then(|r| r.split_once('/')) {
        if dirty.dirty_objects.iter().any(|o| o.eq_ignore_ascii_case(obj_part)) && matches!(file_part, "object.json" | "sprite.rml") { return true; }
        if dirty.dirty_scripts.keys().any(|(o, f)| o.eq_ignore_ascii_case(obj_part) && f.replace('\\', "/").eq_ignore_ascii_case(file_part)) { return true; }
    }
    false
}

fn copy_or_remove_rel(src_root: &Path, dst_root: &Path, rel: &str) -> Result<(), String> {
    let (src, dst) = (src_root.join(rel), dst_root.join(rel));
    if src.is_file() {
        if let Some(parent) = dst.parent() { fs::create_dir_all(parent).map_err(|e| format!("Error creando '{}': {}", parent.display(), e))?; }
        fs::copy(&src, &dst).map_err(|e| format!("Error sincronizando '{}': {}", rel, e))?;
    } else if dst.is_file() {
        let _ = fs::remove_file(&dst);
    }
    Ok(())
}

fn record_unique(list: &mut Vec<String>, items: &[String]) {
    for it in items {
        if !list.iter().any(|x| x.eq_ignore_ascii_case(it)) { list.push(it.clone()); }
    }
}

impl RustiEditorApp {
    pub(crate) fn sync_window_title_if_changed(&mut self, ctx: &egui::Context) {
        let title = self.window_title_text();
        if self.mcp_sync.last_reported_title != title {
            self.mcp_sync.last_reported_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }

    pub(crate) fn poll_mcp_live_reload(&mut self, ctx: &egui::Context) {
        if self.viewport.playing || self.project_loader.active || self.last_poll.elapsed() < Duration::from_millis(300) { return; }
        self.last_poll = Instant::now();
        let Some(saved_dir) = self.work_session.saved_path.clone() else { return };
        if !self.mcp_sync.initialized { self.mcp_sync.reset_from_saved(Some(&saved_dir)); return; }
        let cur_snap = snapshot_folder_files(&saved_dir);
        let changed = diff_snapshots(&self.mcp_sync.saved_snapshot, &cur_snap);
        if changed.is_empty() { return; }

        // Capture a one-time pre-external-change rollback snapshot of current `work_dir`.
        if self.mcp_sync.pre_external_backup.is_none() {
            let _ = self.flush_memory_to_work_dir();
            let bdir = allocate_work_dir();
            if sync_dir_exact(&self.work_session.work_dir, &bdir).is_ok() {
                self.mcp_sync.pre_external_backup = Some(bdir);
            }
        }

        let (mut safe, mut conflicts) = (Vec::new(), Vec::new());
        for rel in &changed {
            if self.dirty_state.dirty && is_rel_dirty(rel, &self.dirty_state) { conflicts.push(rel.clone()); }
            else { safe.push(rel.clone()); }
        }

        if !safe.is_empty() {
            let mut failed = false;
            for rel in &safe {
                if copy_or_remove_rel(&saved_dir, &self.work_session.work_dir, rel).is_err() { failed = true; }
            }
            if failed || rusti_player::RustiProject::load_from_folder(&self.work_session.work_dir).is_err() {
                // Likely mid-write by external tool; retry on the next 300ms poll.
                return;
            }
            self.reload_preserving_dirty(&safe, ctx.input(|i| i.time));
            ctx.request_repaint();
            record_unique(&mut self.mcp_sync.external_changed_files, &safe);
            self.status = format!("Cambios en vivo detectados ({} archivo/s)", safe.len());
        }
        record_unique(&mut self.mcp_sync.pending_conflicts, &conflicts);
        self.mcp_sync.saved_snapshot = cur_snap;
    }

    fn reload_preserving_dirty(&mut self, safe_rels: &[String], anim_now: f64) {
        let work_dir = self.work_session.work_dir.clone();
        let Ok(mut proj) = rusti_player::RustiProject::load_from_folder(&work_dir) else { return };
        for rname in &self.dirty_state.dirty_rooms {
            if let Some(mem_r) = self.viewport.engine.project.rooms.iter().find(|r| r.name.eq_ignore_ascii_case(rname)) {
                if let Some(dst_r) = proj.rooms.iter_mut().find(|r| r.name.eq_ignore_ascii_case(rname)) { *dst_r = mem_r.clone(); }
            }
        }
        for oname in &self.dirty_state.dirty_objects {
            if let Some(mem_o) = self.viewport.engine.project.objects.iter().find(|o| &o.name == oname) {
                if let Some(dst_o) = proj.objects.iter_mut().find(|o| &o.name == oname) { *dst_o = mem_o.clone(); }
            }
        }
        if let Some(ref settings) = self.dirty_state.dirty_settings { proj.settings = settings.clone(); }
        if let Some(ref exts) = self.dirty_state.dirty_extensions { proj.extensions = exts.clone(); }
        self.blocks_canvas.active_extensions = proj.extensions.clone();
        let prev_name = self.viewport.engine.project.objects.get(self.selected_idx).map(|o| o.name.clone());
        self.selected_idx = prev_name.and_then(|n| proj.objects.iter().position(|o| o.name == n)).unwrap_or(0);
        self.viewport.reload_project(proj);
        self.sound_editor.reset_project(&work_dir, &self.viewport.engine.project.sounds);
        self.refresh_fonts_cache();
        self.object_tree.folders_order = crate::folder_io::load_folders_order(&work_dir);

        // Refresh active script live while preserving pan/zoom and animating moved/new blocks!
        let cur_obj = self.viewport.engine.project.objects.get(self.selected_idx).map(|o| o.name.clone());
        let active_rel = self.active_script_file.clone();
        if let (Some(obj), Some(rel)) = (cur_obj, active_rel) {
            let full_rel = format!("objects/{}/{}", obj, rel).replace('\\', "/");
            if safe_rels.iter().any(|s| s.eq_ignore_ascii_case(&full_rel) || s.eq_ignore_ascii_case("*")) {
                self.reload_active_script_animated(&obj, &rel, anim_now);
            }
        }
    }

    fn reload_active_script_animated(&mut self, obj_name: &str, rel: &str, anim_now: f64) {
        let old_blocks = self.active_script_blocks.clone();
        let old_pos = self.blocks_canvas.live_anim.last_world_positions.clone();
        let (blks, pos, cmts) = crate::nodes_io::load_script_full(&self.project_path, obj_name, rel).unwrap_or_default();
        self.active_script_blocks = blks;
        self.blocks_canvas.dropped_positions = pos;
        self.blocks_canvas.comments = cmts;
        self.blocks_canvas.layout_cache.invalidate();
        self.blocks_canvas.layout_cache.ensure(
            &self.active_script_blocks, &self.blocks_canvas.dropped_positions, &self.blocks_canvas.z_order,
            None, self.blocks_canvas.zoom, &self.catalog,
        );
        let (stacks, _) = self.blocks_canvas.layout_cache.screen_stacks(Vec2::ZERO);
        self.blocks_canvas.live_anim.record_world_positions(&stacks, Vec2::ZERO, self.blocks_canvas.zoom);
        let new_pos = self.blocks_canvas.live_anim.last_world_positions.clone();
        self.blocks_canvas.live_anim.record_transition(&old_pos, &old_blocks, &new_pos, &self.active_script_blocks, anim_now);
    }

    pub(crate) fn show_mcp_conflict_banner(&mut self, ctx: &egui::Context) {
        if !self.mcp_sync.has_external_banner() { return; }
        let total = self.mcp_sync.external_changed_files.len() + self.mcp_sync.pending_conflicts.len();
        let preview_src = if !self.mcp_sync.pending_conflicts.is_empty() { &self.mcp_sync.pending_conflicts } else { &self.mcp_sync.external_changed_files };
        let preview = if preview_src.len() <= 2 { preview_src.join(", ") } else { format!("{} (+{} más)", preview_src[0], preview_src.len() - 1) };
        let has_conflicts = !self.mcp_sync.pending_conflicts.is_empty();
        let (mut do_save, mut do_discard, mut do_apply_conflicts) = (false, false, false);

        egui::TopBottomPanel::top("rusti_mcp_conflict_bar")
            .exact_height(36.0)
            .frame(egui::Frame::none().fill(Color32::from_rgb(38, 52, 74)).stroke(Stroke::new(1.0_f32, Color32::from_rgb(96, 165, 250))).inner_margin(egui::Margin::symmetric(12.0, 5.0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let msg = format!("Se detectaron cambios dentro de la carpeta del proyecto ({} archivo/s): {}", total, preview);
                    ui.label(RichText::new(msg).small().strong().color(Color32::from_rgb(219, 234, 254)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Descartar los cambios").small().color(Color32::from_rgb(254, 202, 202))).fill(Color32::from_rgb(127, 45, 45)).rounding(Rounding::same(4.0))).clicked() {
                            do_discard = true;
                        }
                        if ui.add(egui::Button::new(RichText::new("Guardar los cambios").small().strong().color(Color32::WHITE)).fill(Color32::from_rgb(34, 139, 94)).rounding(Rounding::same(4.0))).clicked() {
                            do_save = true;
                        }
                        if has_conflicts && ui.add(egui::Button::new(RichText::new("Aplicar conflictos").small().color(Color32::WHITE)).fill(Color32::from_rgb(59, 130, 246)).rounding(Rounding::same(4.0))).clicked() {
                            do_apply_conflicts = true;
                        }
                    });
                });
            });

        if do_save {
            if self.dirty_state.dirty {
                if !self.save_project_interactive(ctx) { return; }
            }
            if let Some(ref s) = self.work_session.saved_path {
                let _ = crate::project_compat::stamp_rusti_version_in_manifest(s, crate::RUSTI_EDITOR_VERSION);
                self.last_sig = crate::project_io::compute_folder_signature(s);
            }
            self.reload_mcp_baseline_after_save();
            self.status = "Cambios externos guardados y aceptados".into();
        } else if do_discard {
            let Some(saved_dir) = self.work_session.saved_path.clone() else { return };
            if let Some(backup_dir) = self.mcp_sync.pre_external_backup.take() {
                if sync_dir_exact(&backup_dir, &self.work_session.work_dir).is_ok() {
                    let _ = sync_dir_exact(&backup_dir, &saved_dir);
                    self.dirty_state.clear_and_cleanup();
                    self.reload_preserving_dirty(&["*".to_string()], ctx.input(|i| i.time));
                    self.last_sig = crate::project_io::compute_folder_signature(&saved_dir);
                    ctx.request_repaint();
                    self.status = "Cambios externos descartados; proyecto restaurado".into();
                } else {
                    self.status = "No se pudo restaurar el respaldo temporal".into();
                }
                let _ = fs::remove_dir_all(backup_dir);
            }
            self.mcp_sync.reset_from_saved(Some(&saved_dir));
        } else if do_apply_conflicts {
            let Some(saved_dir) = self.work_session.saved_path.clone() else { return };
            let conflicts = std::mem::take(&mut self.mcp_sync.pending_conflicts);
            let mut applied = Vec::new();
            for rel in conflicts {
                if copy_or_remove_rel(&saved_dir, &self.work_session.work_dir, &rel).is_ok() {
                    let lower = rel.replace('\\', "/").to_ascii_lowercase();
                    if lower == "project.rusti.json" { self.dirty_state.dirty_settings = None; self.dirty_state.dirty_extensions = None; }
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
            self.reload_preserving_dirty(&applied, ctx.input(|i| i.time));
            record_unique(&mut self.mcp_sync.external_changed_files, &applied);
            self.dirty_state.dirty = !self.dirty_state.dirty_objects.is_empty() || !self.dirty_state.dirty_scripts.is_empty() || !self.dirty_state.dirty_rooms.is_empty() || self.dirty_state.dirty_settings.is_some() || self.dirty_state.dirty_extensions.is_some();
            ctx.request_repaint();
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
