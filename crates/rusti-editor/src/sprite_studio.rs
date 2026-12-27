use crate::history::{HistoryScope, HistorySnapshot};
use crate::object_io::find_object_dir;
use crate::sprite_rml_io::{delete_category, ensure_rml_sprite, sync_object_from_rml_in_memory, write_rml_to_dir};
use crate::sprite_studio_canvas::SpriteStudioCanvas;
use crate::sprite_studio_edit::{show_edit_screen, EditScreenOutcome};
use crate::sprite_studio_hitbox::{show_hitbox_screen, HitboxDrag, HitboxScreenOutcome};
use crate::sprite_studio_preview::{show_preview_screen, PreviewScreenOutcome};
use crate::sprite_studio_tex::SpriteStudioTexCache;
use crate::RustiEditorApp;
use eframe::egui::{self, Ui};
use rusti_player::rml::{RmlLoopMode, RmlSprite};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpriteViewMode {
    #[default]
    Main,
    Edit,
    Hitbox,
    Draw,
}

pub struct SpriteStudioState {
    pub mode: SpriteViewMode,
    pub selected_cat: usize,
    pub selected_frame: usize,
    pub preview_playing: bool,
    pub preview_timer: f32,
    pub preview_dir: i8,
    pub last_tick: Instant,
    pub settings_open: bool,
    pub show_preview_overlay: bool,
    pub canvas: SpriteStudioCanvas,
    pub selected_sensor: Option<usize>,
    pub renaming_cat: Option<usize>,
    pub rename_buf: String,
    pub pending_delete_cat: Option<usize>,
    pub pivot_dragging: bool,
    pub hitbox_drag: Option<HitboxDrag>,
    pub tex_cache: SpriteStudioTexCache,
    pub draw_editor: crate::img_editor::DrawEditorState,
    pub ext_watch: crate::img_editor_io::ExternalFileWatch,
    last_obj: String,
    last_cat_key: (String, usize),
    pending_before: Option<(String, RmlSprite)>,
}

impl Default for SpriteStudioState {
    fn default() -> Self {
        Self {
            mode: SpriteViewMode::Main, selected_cat: 0, selected_frame: 0,
            preview_playing: false, preview_timer: 0.0, preview_dir: 1, last_tick: Instant::now(),
            settings_open: false, show_preview_overlay: true, canvas: SpriteStudioCanvas::default(),
            selected_sensor: None, renaming_cat: None, rename_buf: String::new(),
            pending_delete_cat: None, pivot_dragging: false, hitbox_drag: None,
            tex_cache: SpriteStudioTexCache::default(),
            draw_editor: crate::img_editor::DrawEditorState::default(),
            ext_watch: crate::img_editor_io::ExternalFileWatch::default(),
            last_obj: String::new(), last_cat_key: (String::new(), 0), pending_before: None,
        }
    }
}

impl SpriteStudioState {
    pub fn flush_active_drawing_to_work_dir(&mut self) -> Result<Option<std::path::PathBuf>, String> {
        if self.mode != SpriteViewMode::Draw { return Ok(None); }
        self.draw_editor.flush_to_work_dir()
    }

    pub fn reset_for_object_switch(&mut self) {
        self.mode = SpriteViewMode::Main; self.selected_cat = 0; self.selected_frame = 0;
        self.preview_playing = false; self.preview_timer = 0.0; self.preview_dir = 1;
        self.selected_sensor = None; self.renaming_cat = None; self.pending_delete_cat = None;
        self.pivot_dragging = false; self.hitbox_drag = None; self.pending_before = None;
        self.draw_editor.clear(); self.ext_watch.clear(); self.canvas.request_fit();
    }

    pub fn request_delete_category(&mut self, idx: usize) { self.pending_delete_cat = Some(idx); }
    pub fn cancel_delete_category(&mut self) { self.pending_delete_cat = None; }

    /// Removes the exact requested category and adjusts selection safely; returns `(new_selected, before_rml)`.
    pub fn confirm_delete_category(&mut self, rml: &mut RmlSprite) -> Option<(usize, RmlSprite)> {
        let idx = self.pending_delete_cat.take()?;
        if idx >= rml.categories.len() { return None; }
        let before = rml.clone();
        let next_sel = delete_category(rml, idx).unwrap_or(0);
        self.selected_cat = next_sel; self.selected_frame = 0;
        self.renaming_cat = None; self.selected_sensor = None;
        self.pivot_dragging = false; self.hitbox_drag = None; self.preview_playing = false;
        self.canvas.request_fit();
        Some((next_sel, before))
    }

    pub fn sync_after_history(&mut self, obj_name: &str, rml: &RmlSprite) {
        self.pending_before = None; self.pending_delete_cat = None;
        self.renaming_cat = None; self.pivot_dragging = false; self.hitbox_drag = None;
        self.preview_playing = false; self.preview_timer = 0.0; self.preview_dir = 1;
        self.sync_object(obj_name, rml);
        self.canvas.request_fit();
    }

    pub fn clear_pending(&mut self) { self.pending_before = None; }

    pub fn sync_object(&mut self, obj_name: &str, rml: &RmlSprite) {
        if self.last_obj != obj_name {
            self.last_obj = obj_name.to_string();
            self.selected_cat = 0; self.selected_frame = 0;
            self.preview_playing = false; self.preview_timer = 0.0; self.preview_dir = 1;
            self.selected_sensor = None; self.renaming_cat = None; self.pending_delete_cat = None;
            self.pivot_dragging = false; self.hitbox_drag = None; self.pending_before = None;
            self.canvas.request_fit();
        }
        if rml.categories.is_empty() {
            self.selected_cat = 0; self.selected_frame = 0;
            self.preview_playing = false; self.selected_sensor = None; self.pending_delete_cat = None;
        } else {
            self.selected_cat = self.selected_cat.min(rml.categories.len() - 1);
            if self.pending_delete_cat.is_some_and(|i| i >= rml.categories.len()) { self.pending_delete_cat = None; }
            let cat = &rml.categories[self.selected_cat];
            if cat.frames.is_empty() { self.selected_frame = 0; self.preview_playing = false; }
            else { self.selected_frame = self.selected_frame.min(cat.frames.len() - 1); }
            if self.selected_sensor.is_some_and(|i| i >= cat.sensors.len()) { self.selected_sensor = None; }
        }
        let key = (obj_name.to_string(), self.selected_cat);
        if self.last_cat_key != key {
            self.last_cat_key = key; self.selected_frame = 0;
            self.preview_timer = 0.0; self.preview_dir = 1; self.selected_sensor = None;
            self.canvas.request_fit();
        }
    }

    pub fn step_preview(&mut self, rml: &RmlSprite, dt: f32) {
        if !self.preview_playing { return; }
        let Some(cat) = rml.categories.get(self.selected_cat) else { self.preview_playing = false; return; };
        if cat.frames.len() <= 1 {
            self.preview_playing = false;
            self.selected_frame = 0;
            return;
        }
        let fps = if cat.fps.is_finite() { cat.fps.max(0.001) } else { 12.0 };
        self.preview_timer += dt.clamp(0.0, 0.1) * fps;
        let last = cat.frames.len() - 1;
        while self.preview_timer >= 1.0 && self.preview_playing {
            self.preview_timer -= 1.0;
            match cat.loop_mode {
                RmlLoopMode::Loop => {
                    self.selected_frame = if self.selected_frame >= last { 0 } else { self.selected_frame + 1 };
                }
                RmlLoopMode::Once => {
                    if self.selected_frame >= last {
                        self.selected_frame = last;
                        self.preview_timer = 0.0;
                        self.preview_playing = false;
                    } else {
                        self.selected_frame += 1;
                    }
                }
                RmlLoopMode::PingPong => {
                    if self.preview_dir >= 0 {
                        if self.selected_frame >= last {
                            self.preview_dir = -1;
                            self.selected_frame = last - 1;
                        } else {
                            self.selected_frame += 1;
                        }
                    } else if self.selected_frame == 0 {
                        self.preview_dir = 1;
                        self.selected_frame = 1;
                    } else {
                        self.selected_frame -= 1;
                    }
                }
            }
        }
    }

    pub fn capture_pending(&mut self, obj_name: &str, rml: &RmlSprite) {
        if self.pending_before.as_ref().is_none_or(|(n, _)| n != obj_name) {
            self.pending_before = Some((obj_name.to_string(), rml.clone()));
        }
    }

    pub fn take_pending(&mut self, obj_name: &str) -> Option<RmlSprite> {
        self.pending_before.take().filter(|(n, _)| n == obj_name).map(|(_, r)| r)
    }
}

impl RustiEditorApp {
    pub(crate) fn sync_blocks_sprite_context(&mut self, si: usize) {
        let Some(o) = self.viewport.engine.project.objects.get(si) else { return };
        self.blocks_canvas.available_costumes = o.costumes.iter().map(|c| c.name.clone()).collect();
        self.blocks_canvas.available_animations = o.animations.iter().map(|a| a.name.clone()).collect();
        self.blocks_canvas.available_sensors = o
            .rml_sprite
            .as_ref()
            .map(RmlSprite::all_sensor_names)
            .unwrap_or_else(|| o.hitboxes.iter().map(|h| h.name.clone()).collect());
        self.blocks_canvas.uses_rml_sprites = o.rml_sprite.is_some() || o.costumes.is_empty();
    }

    pub(crate) fn commit_rml_history(&mut self, si: usize, explicit_before: Option<RmlSprite>) -> bool {
        let Some(obj) = self.viewport.engine.project.objects.get(si) else { return false };
        let Some(ref after_rml) = obj.rml_sprite else { return false };
        let before = if explicit_before.is_some() {
            self.sprite_studio.clear_pending();
            explicit_before
        } else {
            self.sprite_studio.take_pending(&obj.name)
        };
        match before {
            Some(b) => self.history.record(
                HistoryScope::Costume(obj.name.clone()),
                HistorySnapshot::SpriteRml(b),
                &HistorySnapshot::SpriteRml(after_rml.clone()),
            ),
            None => false,
        }
    }

    fn apply_rml_mutation(&mut self, ctx: &egui::Context, si: usize, changed: bool, reload_tex: bool, commit: bool, before: Option<RmlSprite>, status: Option<String>) {
        let obj_name = self.viewport.engine.project.objects[si].name.clone();
        let recorded = if commit { self.commit_rml_history(si, before) } else { false };
        if !changed && !reload_tex && !recorded { return; }
        self.pending_edits.scope_override = None;
        if changed || reload_tex {
            sync_object_from_rml_in_memory(&self.project_path, &mut self.viewport.engine.project.objects[si]);
        }
        if recorded || reload_tex {
            let _ = write_rml_to_dir(&self.project_path, &self.viewport.engine.project.objects[si]);
        }
        self.dirty_state.mark_object_dirty(&obj_name);
        if reload_tex { self.viewport.reload_object_textures_now(ctx, si); }
        else if changed { self.viewport.sync_object_preview(si); }
        if changed || reload_tex { self.sync_blocks_sprite_context(si); }
        if let Some(msg) = status { self.status = format!("{} (sin guardar)", msg); }
        ctx.request_repaint();
    }

    pub(crate) fn handle_sprite_studio_frame(&mut self, ui: &mut Ui, si: usize, node_name: &str) {
        let ctx = ui.ctx().clone();
        let obj_name = self.viewport.engine.project.objects[si].name.clone();
        if self.viewport.engine.project.objects[si].rml_sprite.is_none() {
            let _ = ensure_rml_sprite(&mut self.viewport.engine.project.objects[si]);
            let _ = write_rml_to_dir(&self.project_path, &self.viewport.engine.project.objects[si]);
            self.dirty_state.mark_object_dirty(&obj_name);
        }
        let rml_snap = self.viewport.engine.project.objects[si].rml_sprite.clone().unwrap();
        self.sprite_studio.sync_object(&obj_name, &rml_snap);

        let now = Instant::now();
        let dt = now.duration_since(self.sprite_studio.last_tick).as_secs_f32();
        self.sprite_studio.last_tick = now;
        if self.sprite_studio.mode != SpriteViewMode::Draw { self.poll_external_frame_reload(&ctx, si, &rml_snap); }
        if self.sprite_studio.mode == SpriteViewMode::Draw {
            let draw_out = self.sprite_studio.draw_editor.show(ui);
            if let Some(saved) = draw_out.saved_path { self.finish_draw_save(&ctx, si, &saved); }
            if let Some(msg) = draw_out.status { self.status = msg; }
            if draw_out.close_to_edit {
                self.sprite_studio.draw_editor.clear(); self.sprite_studio.mode = SpriteViewMode::Edit;
                self.sprite_studio.canvas.request_fit();
            }
            return;
        }
        if self.sprite_studio.mode == SpriteViewMode::Main && self.sprite_studio.preview_playing {
            self.sprite_studio.step_preview(&rml_snap, dt);
            ctx.request_repaint();
        }

        let work_dir = self.project_path.clone();
        let obj_dir = find_object_dir(&work_dir.join("objects"), &obj_name).unwrap_or_else(|| work_dir.join("objects").join(&obj_name));
        let (svg_auto, ci_opt, active_rel, needed_px) = {
            let o = &self.viewport.engine.project.objects[si];
            let auto = rml_snap.settings.svg_scale == rusti_player::rml::RmlSvgScale::Auto;
            let rel = rml_snap.categories.get(self.sprite_studio.selected_cat)
                .and_then(|c| c.frames.get(self.sprite_studio.selected_frame).or_else(|| c.frames.first())).cloned();
            let ci_opt = rel.as_deref().and_then(|r| crate::sprite_rml_io::find_costume_index_for_frame(o, r));
            let needed = ci_opt.and_then(|ci| o.costumes.get(ci)).and_then(|c| c.logical_size).map(|(w, h)| w.max(h)).unwrap_or(64.0)
                * self.sprite_studio.canvas.zoom * ctx.pixels_per_point();
            (auto, ci_opt, rel, needed)
        };
        let active_svg = active_rel.as_deref().filter(|r| svg_auto && r.to_ascii_lowercase().ends_with(".svg")).map(|r| (r, needed_px));
        let default_smooth = self.viewport.engine.smooth_textures_runtime;
        // Take tex_cache out temporarily so closure borrows it independently of `self.sprite_studio`.
        let mut tex_cache = std::mem::take(&mut self.sprite_studio.tex_cache);
        tex_cache.ensure_rml_frames(&ctx, &obj_dir, &rml_snap, default_smooth, active_svg);
        let mut obj_clone = self.viewport.engine.project.objects[si].clone();
        let tex_lookup = |rel: &str| tex_cache.get(rel);

        let (mut open_draw, mut open_new, mut open_ext) = (false, false, false);
        let result = match self.sprite_studio.mode {
            SpriteViewMode::Main => {
                let out: PreviewScreenOutcome = show_preview_screen(ui, &mut self.sprite_studio, &work_dir, &mut obj_clone, node_name, &mut self.show_scene_in_studio, tex_lookup);
                if let Some(next_mode) = out.switch_mode {
                    self.sprite_studio.preview_playing = false; self.sprite_studio.mode = next_mode; self.sprite_studio.canvas.request_fit();
                }
                (out.changed, out.reload_textures, out.commit, out.before_rml, out.status, None)
            }
            SpriteViewMode::Edit => {
                let out: EditScreenOutcome = show_edit_screen(ui, &mut self.sprite_studio, &work_dir, &mut obj_clone, node_name, &mut self.show_scene_in_studio, tex_lookup);
                open_draw = out.open_draw; open_new = out.open_new_draw; open_ext = out.open_external;
                if out.back_to_main {
                    self.sprite_studio.mode = SpriteViewMode::Main; self.sprite_studio.pivot_dragging = false; self.sprite_studio.pending_delete_cat = None; self.sprite_studio.canvas.request_fit();
                }
                (out.changed, out.reload_textures, out.commit, out.before_rml, out.status, out.import_paths)
            }
            SpriteViewMode::Hitbox => {
                let out: HitboxScreenOutcome = show_hitbox_screen(ui, &mut self.sprite_studio, &work_dir, &mut obj_clone, node_name, &mut self.show_scene_in_studio, tex_lookup);
                if out.back_to_main {
                    self.sprite_studio.mode = SpriteViewMode::Main; self.sprite_studio.hitbox_drag = None; self.sprite_studio.canvas.request_fit();
                }
                (out.changed, false, out.commit, out.before_rml, out.status, None)
            }
            SpriteViewMode::Draw => (false, false, false, None, None, None),
        };
        self.sprite_studio.tex_cache = tex_cache;
        let (changed, reload_tex, commit, before_rml, status, import_paths) = result;
        if let Some(paths) = import_paths {
            let before = self.viewport.engine.project.objects[si].rml_sprite.clone();
            let target = if rml_snap.categories.is_empty() { None } else { Some(self.sprite_studio.selected_cat) };
            match crate::sprite_rml_io::import_images_to_work_dir(&work_dir, &mut self.viewport.engine.project.objects[si], target, &paths) {
                Ok((ci, count)) => {
                    self.sprite_studio.selected_cat = ci; self.sprite_studio.selected_frame = 0; self.sprite_studio.canvas.request_fit();
                    self.apply_rml_mutation(&ctx, si, true, true, true, before, Some(format!("{} imagen(es) importada(s)", count)));
                }
                Err(e) => self.status = e,
            }
        } else if changed || reload_tex || commit {
            if changed { self.viewport.engine.project.objects[si].rml_sprite = obj_clone.rml_sprite; }
            self.apply_rml_mutation(&ctx, si, changed, reload_tex, commit, before_rml, status);
        }
        if open_new { self.sprite_studio.draw_editor.new_modal.open = true; }
        else if open_draw { self.open_draw_for_active_frame(&obj_name, &rml_snap); }
        else if open_ext { self.open_external_for_active_frame(&obj_name, &rml_snap); }
        if self.pending_leave.is_none() {
            if let crate::img_editor_modals::NewDrawModalOutcome::Create(spec) =
                crate::img_editor_modals::show_new_drawing_modal(&ctx, &mut self.sprite_studio.draw_editor.new_modal) {
                self.create_and_open_new_drawing(&ctx, si, spec);
            }
        }
        if svg_auto {
            if let Some(ci) = ci_opt {
                if self.viewport.engine.project.objects[si].costumes.get(ci).is_some_and(|c| c.data_format.eq_ignore_ascii_case("svg")) {
                    self.viewport.request_dynamic_svg_upgrade(&ctx, (si, ci), needed_px);
                }
            }
        }
    }
}

