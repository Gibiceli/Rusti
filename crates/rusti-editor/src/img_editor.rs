//! Coordinator for `SpriteViewMode::Draw` with session auto-save into `work_dir`.

use crate::editor_icons::StudioIcon;
use crate::img_editor_io::{
    is_svg_path, load_png_to_canvas, load_svg_to_doc, save_canvas_to_png, save_doc_to_svg,
};
use crate::img_editor_modals::NewDrawModal;
use crate::img_editor_pixel::PixelDrawState;
use crate::img_editor_svg::SvgDrawState;
use crate::sprite_studio_canvas::{SpriteStudioCanvas, MAX_DRAW_ZOOM};
use crate::sprite_studio_theme::{
    draw_v_sep, studio_badge, studio_icon_btn, studio_tool_btn, top_bar_frame,
    zoom_control_pill_max, ACCENT_TEXT, AMBER, PILL_BG, TEAL, TEXT_MUTED, TOP_BAR_H,
};
use eframe::egui::{self, Align, Key, Layout, Modifiers, RichText, Ui};
use rusti_core::pixel_doc::PixelCanvas;
use rusti_core::svg_doc::SvgDocument;
use std::fs;
use std::path::PathBuf;

pub enum DrawDocument {
    Pixel(PixelDrawState),
    Svg(SvgDrawState),
}

#[derive(Default)]
pub struct DrawScreenOutcome {
    pub saved_path: Option<PathBuf>,
    pub close_to_edit: bool,
    pub status: Option<String>,
}

pub struct DrawEditorState {
    pub doc: Option<DrawDocument>,
    pub file_path: PathBuf,
    pub rel_path: String,
    pub dirty: bool,
    pub has_session_changes: bool,
    pub warning: Option<String>,
    pub canvas: SpriteStudioCanvas,
    pub new_modal: NewDrawModal,
    initial_bytes: Option<Vec<u8>>,
}

impl Default for DrawEditorState {
    fn default() -> Self {
        Self {
            doc: None, file_path: PathBuf::new(), rel_path: String::new(),
            dirty: false, has_session_changes: false, warning: None,
            canvas: SpriteStudioCanvas::default(),
            new_modal: NewDrawModal::default(), initial_bytes: None,
        }
    }
}

impl DrawEditorState {
    pub fn clear(&mut self) {
        self.doc = None; self.file_path.clear(); self.rel_path.clear();
        self.dirty = false; self.has_session_changes = false; self.warning = None;
        self.new_modal.open = false; self.initial_bytes = None;
    }

    pub fn open_existing(&mut self, full_path: PathBuf, rel_path: String) -> Result<Option<String>, String> {
        let initial_bytes = fs::read(&full_path).ok();
        let (doc, warning) = if is_svg_path(&full_path) {
            let (svg, warn) = load_svg_to_doc(&full_path)?;
            (DrawDocument::Svg(SvgDrawState::new(svg)), warn)
        } else {
            let px = load_png_to_canvas(&full_path)?;
            (DrawDocument::Pixel(PixelDrawState::new(px)), None)
        };
        self.doc = Some(doc);
        self.file_path = full_path;
        self.rel_path = rel_path;
        self.dirty = false;
        self.has_session_changes = false;
        self.warning = warning.clone();
        self.initial_bytes = initial_bytes;
        self.canvas = SpriteStudioCanvas::default();
        self.canvas.request_fit();
        Ok(warning)
    }

    pub fn open_new(&mut self, full_path: PathBuf, rel_path: String, is_svg: bool, w: u32, h: u32) {
        let initial_bytes = fs::read(&full_path).ok();
        let doc = if is_svg {
            DrawDocument::Svg(SvgDrawState::new(SvgDocument::new(w as f32, h as f32)))
        } else {
            DrawDocument::Pixel(PixelDrawState::new(PixelCanvas::new(w, h)))
        };
        self.doc = Some(doc);
        self.file_path = full_path;
        self.rel_path = rel_path;
        self.dirty = false;
        self.has_session_changes = false;
        self.warning = None;
        self.initial_bytes = initial_bytes;
        self.canvas = SpriteStudioCanvas::default();
        self.canvas.request_fit();
    }

    pub fn can_undo(&self) -> bool {
        match &self.doc {
            Some(DrawDocument::Pixel(p)) => p.history.can_undo(),
            Some(DrawDocument::Svg(s)) => s.history.can_undo(),
            None => false,
        }
    }

    pub fn can_redo(&self) -> bool {
        match &self.doc {
            Some(DrawDocument::Pixel(p)) => p.history.can_redo(),
            Some(DrawDocument::Svg(s)) => s.history.can_redo(),
            None => false,
        }
    }

    pub fn undo(&mut self) -> bool {
        let ok = match &mut self.doc {
            Some(DrawDocument::Pixel(p)) => p.undo(),
            Some(DrawDocument::Svg(s)) => s.undo(),
            None => false,
        };
        if ok { self.dirty = true; self.has_session_changes = true; }
        ok
    }

    pub fn redo(&mut self) -> bool {
        let ok = match &mut self.doc {
            Some(DrawDocument::Pixel(p)) => p.redo(),
            Some(DrawDocument::Svg(s)) => s.redo(),
            None => false,
        };
        if ok { self.dirty = true; self.has_session_changes = true; }
        ok
    }

    pub fn save_to_disk(&mut self) -> Result<PathBuf, String> {
        match &self.doc {
            Some(DrawDocument::Pixel(p)) => save_canvas_to_png(&p.canvas, &self.file_path)?,
            Some(DrawDocument::Svg(s)) => save_doc_to_svg(&s.doc, &self.file_path)?,
            None => return Err("Sin documento activo".into()),
        }
        self.dirty = false;
        Ok(self.file_path.clone())
    }

    /// Commits any pending drag/stroke and writes the active drawing into `work_dir` if dirty.
    /// Never writes to `saved_path`.
    pub fn flush_to_work_dir(&mut self) -> Result<Option<PathBuf>, String> {
        if self.doc.is_none() || self.file_path.as_os_str().is_empty() {
            return Ok(None);
        }
        let committed_pending = match &mut self.doc {
            Some(DrawDocument::Pixel(p)) => p.flush_pending_stroke(),
            Some(DrawDocument::Svg(s)) => s.flush_pending_drag(),
            None => false,
        };
        if committed_pending {
            self.dirty = true;
            self.has_session_changes = true;
        }
        if self.dirty {
            Ok(Some(self.save_to_disk()?))
        } else {
            Ok(None)
        }
    }

    /// Explicitly reverts the file in `work_dir` back to the bytes captured when `Draw` opened.
    pub fn revert_session(&mut self) -> Result<PathBuf, String> {
        let bytes = self.initial_bytes.clone()
            .ok_or_else(|| "No hay copia previa para revertir".to_string())?;
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta: {e}"))?;
        }
        fs::write(&self.file_path, &bytes)
            .map_err(|e| format!("Error revirtiendo '{}': {e}", self.file_path.display()))?;
        let path = self.file_path.clone();
        let rel = self.rel_path.clone();
        let _ = self.open_existing(path.clone(), rel)?;
        Ok(path)
    }

    /// Consumes local Undo/Redo (`Ctrl+Z`/`Ctrl+Y`/`Ctrl+Shift+Z`) and `Delete` (SVG shape).
    pub fn handle_shortcuts(&mut self, ctx: &egui::Context) -> bool {
        if self.doc.is_none() { return false; }
        if ctx.wants_keyboard_input() { return true; }
        let mut changed = false;
        ctx.input_mut(|i| {
            let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
            let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
            if i.consume_key(cmd_shift, Key::Z) || i.consume_key(ctrl_shift, Key::Z)
                || i.consume_key(Modifiers::COMMAND, Key::Y) || i.consume_key(Modifiers::CTRL, Key::Y)
            {
                changed = self.redo();
            } else if i.consume_key(Modifiers::COMMAND, Key::Z) || i.consume_key(Modifiers::CTRL, Key::Z) {
                changed = self.undo();
            } else if let Some(DrawDocument::Svg(s)) = &mut self.doc {
                if i.consume_key(Modifiers::NONE, Key::Delete) && s.delete_selected_shape() {
                    self.dirty = true; self.has_session_changes = true; changed = true;
                }
            }
        });
        if changed { ctx.request_repaint(); }
        true
    }

    fn mode_badge(&self) -> String {
        match &self.doc {
            Some(DrawDocument::Pixel(p)) => format!("Píxeles · {}×{} PNG", p.canvas.width, p.canvas.height),
            Some(DrawDocument::Svg(s)) => format!("Vectorial · {:.0}×{:.0} SVG", s.doc.width, s.doc.height),
            None => String::new(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> DrawScreenOutcome {
        let mut out = DrawScreenOutcome::default();
        if self.doc.is_none() { out.close_to_edit = true; return out; }
        let (badge, can_undo, can_redo, warn_msg) = (self.mode_badge(), self.can_undo(), self.can_redo(), self.warning.clone());
        let can_revert = self.initial_bytes.is_some() && self.has_session_changes;
        let mut do_revert = false;

        egui::TopBottomPanel::top("rml_draw_top").exact_height(TOP_BAR_H).frame(top_bar_frame()).show_inside(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if studio_tool_btn(ui, Some(StudioIcon::Back), "Volver", 24.0, false, false, true, 0.0, "Vuelca cambios en sesión y regresa a Editar").clicked() {
                    match self.flush_to_work_dir() {
                        Ok(saved) => { out.saved_path = saved; out.close_to_edit = true; }
                        Err(e) => out.status = Some(e),
                    }
                }
                draw_v_sep(ui);
                studio_badge(ui, &badge, ACCENT_TEXT, PILL_BG);
                let sync_label = if self.dirty { "Aplicando..." } else { "Auto-guardado en sesión" };
                ui.label(RichText::new(sync_label).small().color(if self.dirty { AMBER } else { TEAL }))
                    .on_hover_text("Se guarda automáticamente en work_dir. Tu proyecto en disco solo cambia al pulsar Guardar (Ctrl+S).");
                if let Some(ref w) = warn_msg {
                    ui.label(RichText::new("Aviso").small().color(AMBER)).on_hover_text(w);
                }
                draw_v_sep(ui);
                if studio_icon_btn(ui, StudioIcon::Undo, 24.0, false, false, can_undo, "Deshacer (Ctrl+Z)").clicked() && self.undo() {
                    ui.ctx().request_repaint();
                }
                if studio_icon_btn(ui, StudioIcon::Redo, 24.0, false, false, can_redo, "Rehacer (Ctrl+Y)").clicked() && self.redo() {
                    ui.ctx().request_repaint();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if studio_tool_btn(ui, Some(StudioIcon::Undo), "Revertir", 24.0, false, false, can_revert, 0.0, "Descartar los cambios de esta sesión de dibujo y restaurar el archivo inicial").clicked() {
                        do_revert = true;
                    }
                    ui.label(RichText::new("Ctrl+S guarda proyecto").small().color(TEXT_MUTED));
                    zoom_control_pill_max(ui, &mut self.canvas.zoom, &mut self.canvas.fit_requested, MAX_DRAW_ZOOM);
                });
            });
        });

        if do_revert {
            match self.revert_session() {
                Ok(p) => { out.saved_path = Some(p); out.status = Some("Dibujo revertido al estado inicial".into()); }
                Err(e) => out.status = Some(e),
            }
            return out;
        }

        let modified = match self.doc.as_mut() {
            Some(DrawDocument::Pixel(p)) => p.show(ui, &mut self.canvas, false),
            Some(DrawDocument::Svg(s)) => s.show(ui, &mut self.canvas, false),
            None => false,
        };
        if modified { self.dirty = true; self.has_session_changes = true; }
        // Automatically persist finished gestures / Undo / Redo into work_dir (never saved_path).
        if self.dirty && !out.close_to_edit {
            match self.save_to_disk() {
                Ok(p) => {
                    out.saved_path = Some(p);
                    if out.status.is_none() { out.status = Some("Auto-guardado en sesión".into()); }
                }
                Err(e) => out.status = Some(e),
            }
        }
        out
    }
}
