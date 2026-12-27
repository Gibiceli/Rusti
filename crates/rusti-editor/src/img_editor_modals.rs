//! Modals for `SpriteViewMode::Draw` and `RustiEditorApp` host integration (shortcuts, launch, auto-reload).

use crate::editor_icons::StudioIcon;
use crate::img_editor_io::{create_new_drawing_frame, open_in_external_editor};
use crate::object_io::find_object_dir;
use crate::sprite_rml_io::{sync_object_from_rml_in_memory, write_rml_to_dir};
use crate::sprite_studio::SpriteViewMode;
use crate::sprite_studio_theme::{
    studio_tool_btn, BG_PANEL, CARD_BORDER, TEXT, TEXT_MUTED,
};
use crate::RustiEditorApp;
use eframe::egui::{
    self, Align, Color32, Key, Layout, Margin, Modifiers, RichText, Rounding, Stroke, Vec2,
};
use rusti_core::pixel_doc::MAX_PIXEL_CANVAS_DIM;
use rusti_player::rml::RmlSprite;
use rusti_player::NodeKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct NewDrawModal {
    pub open: bool,
    pub is_svg: bool,
    pub width: u32,
    pub height: u32,
}

impl Default for NewDrawModal {
    fn default() -> Self {
        Self { open: false, is_svg: false, width: 32, height: 32 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewDrawSpec {
    pub is_svg: bool,
    pub width: u32,
    pub height: u32,
}

pub enum NewDrawModalOutcome {
    Closed,
    Pending,
    Create(NewDrawSpec),
}

pub fn show_new_drawing_modal(ctx: &egui::Context, modal: &mut NewDrawModal) -> NewDrawModalOutcome {
    if !modal.open { return NewDrawModalOutcome::Closed; }
    let mut out = NewDrawModalOutcome::Pending;
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        modal.open = false; return NewDrawModalOutcome::Closed;
    }
    let enter = !ctx.wants_keyboard_input() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let mut confirm = enter;
    let mut cancel = false;
    let resp = egui::Modal::new(egui::Id::new("new_draw_modal"))
        .backdrop_color(Color32::from_black_alpha(150))
        .frame(modal_frame())
        .show(ctx, |ui| {
            ui.set_width(326.0);
            ui.label(RichText::new("Nuevo dibujo").strong().size(15.0).color(TEXT));
            ui.add_space(10.0);
            ui.label(RichText::new("Formato").strong().size(11.5).color(TEXT));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if studio_tool_btn(ui, Some(StudioIcon::Grid), "Píxeles (PNG)", 26.0, !modal.is_svg, false, true, 150.0, "Pixel art nítido").clicked() { modal.is_svg = false; }
                if studio_tool_btn(ui, Some(StudioIcon::Brush), "Vectorial (SVG)", 26.0, modal.is_svg, false, true, 150.0, "Formas y capas SVG").clicked() { modal.is_svg = true; }
            });
            ui.add_space(10.0);
            ui.label(RichText::new("Tamaño rápido").strong().size(11.5).color(TEXT));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for sz in [16u32, 32, 64, 128, 256] {
                    let act = modal.width == sz && modal.height == sz;
                    if studio_tool_btn(ui, None, &format!("{}×{}", sz, sz), 22.0, act, false, true, 56.0, "").clicked() { modal.width = sz; modal.height = sz; }
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Ancho").small().color(TEXT_MUTED));
                ui.add(egui::DragValue::new(&mut modal.width).range(1..=MAX_PIXEL_CANVAS_DIM));
                ui.label(RichText::new("×  Alto").small().color(TEXT_MUTED));
                ui.add(egui::DragValue::new(&mut modal.height).range(1..=MAX_PIXEL_CANVAS_DIM));
            });
            ui.add_space(14.0);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 28.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if studio_tool_btn(ui, Some(StudioIcon::Plus), "Crear y dibujar", 26.0, false, true, true, 0.0, "").clicked() {
                        confirm = true;
                    }
                    if studio_tool_btn(ui, None, "Cancelar", 26.0, false, false, true, 0.0, "").clicked() {
                        cancel = true;
                    }
                },
            );
        });
    if confirm {
        out = NewDrawModalOutcome::Create(NewDrawSpec {
            is_svg: modal.is_svg,
            width: modal.width.clamp(1, MAX_PIXEL_CANVAS_DIM),
            height: modal.height.clamp(1, MAX_PIXEL_CANVAS_DIM),
        });
        modal.open = false;
    } else if cancel || resp.should_close() {
        modal.open = false;
        out = NewDrawModalOutcome::Closed;
    }
    out
}

fn modal_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.2_f32, CARD_BORDER))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(16.0))
}

impl RustiEditorApp {
    pub(crate) fn handle_draw_shortcuts_if_active(&mut self, ctx: &egui::Context) -> bool {
        let in_costume = self.current_selected_node().is_some_and(|n| n.kind == NodeKind::Costume);
        if in_costume && self.sprite_studio.mode == SpriteViewMode::Draw {
            return self.sprite_studio.draw_editor.handle_shortcuts(ctx);
        }
        false
    }

    pub(crate) fn active_rml_frame_path(&self, obj_name: &str, rml: &RmlSprite) -> Option<(String, PathBuf)> {
        let cat = rml.categories.get(self.sprite_studio.selected_cat)?;
        let rel = cat.frames.get(self.sprite_studio.selected_frame).or_else(|| cat.frames.first())?;
        let obj_dir = find_object_dir(&self.project_path.join("objects"), obj_name)
            .unwrap_or_else(|| self.project_path.join("objects").join(obj_name));
        Some((rel.clone(), obj_dir.join(rel.replace('\\', "/"))))
    }

    pub(crate) fn open_draw_for_active_frame(&mut self, obj_name: &str, rml: &RmlSprite) {
        let Some((rel, full)) = self.active_rml_frame_path(obj_name, rml) else {
            self.sprite_studio.draw_editor.new_modal.open = true;
            return;
        };
        match self.sprite_studio.draw_editor.open_existing(full, rel) {
            Ok(warn) => {
                self.sprite_studio.preview_playing = false;
                self.sprite_studio.mode = SpriteViewMode::Draw;
                if let Some(w) = warn { self.status = w; }
            }
            Err(e) => self.status = e,
        }
    }

    pub(crate) fn open_external_for_active_frame(&mut self, obj_name: &str, rml: &RmlSprite) {
        let Some((_, full)) = self.active_rml_frame_path(obj_name, rml) else {
            self.status = "Selecciona un frame para abrir en editor externo".into();
            return;
        };
        match open_in_external_editor(&full) {
            Ok(()) => {
                self.sprite_studio.ext_watch.watch(&full);
                self.status = format!("Abierto externamente: {}", full.file_name().unwrap_or_default().to_string_lossy());
            }
            Err(e) => self.status = e,
        }
    }

    pub(crate) fn create_and_open_new_drawing(&mut self, ctx: &egui::Context, si: usize, spec: NewDrawSpec) {
        let before = self.viewport.engine.project.objects[si].rml_sprite.clone();
        let target_cat = before.as_ref().and_then(|r| (!r.categories.is_empty()).then_some(self.sprite_studio.selected_cat));
        let work_dir = self.project_path.clone();
        match create_new_drawing_frame(&work_dir, &mut self.viewport.engine.project.objects[si], target_cat, spec.is_svg, spec.width, spec.height) {
            Ok((ci, fi, rel, full)) => {
                let obj_name = self.viewport.engine.project.objects[si].name.clone();
                self.sprite_studio.selected_cat = ci;
                self.sprite_studio.selected_frame = fi;
                let _ = self.commit_rml_history(si, before);
                self.dirty_state.mark_object_dirty(&obj_name);
                self.sprite_studio.tex_cache.invalidate_path(&full);
                self.viewport.reload_object_textures_now(ctx, si);
                self.sync_blocks_sprite_context(si);
                self.sprite_studio.ext_watch.watch(&full);
                self.sprite_studio.draw_editor.open_new(full, rel.clone(), spec.is_svg, spec.width, spec.height);
                self.sprite_studio.mode = SpriteViewMode::Draw;
                self.status = format!("Nuevo dibujo creado: {} (sin guardar)", rel);
                ctx.request_repaint();
            }
            Err(e) => self.status = e,
        }
    }

    pub(crate) fn flush_active_draw_and_reload(&mut self, ctx: Option<&egui::Context>) {
        let saved = match self.sprite_studio.flush_active_drawing_to_work_dir() {
            Ok(Some(p)) => p,
            Ok(None) => return,
            Err(e) => { self.status = e; return; }
        };
        let si = self.selected_idx;
        if si >= self.viewport.engine.project.objects.len() { return; }
        let obj_name = self.viewport.engine.project.objects[si].name.clone();
        sync_object_from_rml_in_memory(&self.project_path, &mut self.viewport.engine.project.objects[si]);
        let _ = write_rml_to_dir(&self.project_path, &self.viewport.engine.project.objects[si]);
        self.sprite_studio.tex_cache.invalidate_path(&saved);
        self.dirty_state.mark_object_dirty(&obj_name);
        self.sprite_studio.ext_watch.watch(&saved);
        if let Some(c) = ctx {
            self.viewport.reload_object_textures_now(c, si);
            self.sync_blocks_sprite_context(si);
            c.request_repaint();
        }
    }

    pub(crate) fn finish_draw_save(&mut self, ctx: &egui::Context, si: usize, saved_path: &Path) {
        let obj_name = self.viewport.engine.project.objects[si].name.clone();
        sync_object_from_rml_in_memory(&self.project_path, &mut self.viewport.engine.project.objects[si]);
        let _ = write_rml_to_dir(&self.project_path, &self.viewport.engine.project.objects[si]);
        self.sprite_studio.tex_cache.invalidate_path(saved_path);
        self.viewport.reload_object_textures_now(ctx, si);
        self.sync_blocks_sprite_context(si);
        self.dirty_state.mark_object_dirty(&obj_name);
        self.sprite_studio.ext_watch.watch(saved_path);
        ctx.request_repaint();
    }

    pub(crate) fn poll_external_frame_reload(&mut self, ctx: &egui::Context, si: usize, rml: &RmlSprite) {
        let obj_name = self.viewport.engine.project.objects[si].name.clone();
        match self.active_rml_frame_path(&obj_name, rml) {
            Some((_, full)) => self.sprite_studio.ext_watch.watch_if_different(&full),
            None => { self.sprite_studio.ext_watch.clear(); return; }
        }
        if let Some(changed) = self.sprite_studio.ext_watch.poll_changed(Duration::from_millis(500)) {
            sync_object_from_rml_in_memory(&self.project_path, &mut self.viewport.engine.project.objects[si]);
            self.sprite_studio.tex_cache.invalidate_path(&changed);
            self.viewport.reload_object_textures_now(ctx, si);
            self.sync_blocks_sprite_context(si);
            self.dirty_state.mark_object_dirty(&obj_name);
            self.status = format!("Frame recargado desde disco: {} (sin guardar)", changed.file_name().unwrap_or_default().to_string_lossy());
            ctx.request_repaint();
        }
    }
}

