use crate::anim_editor::loop_mode_label;
use crate::costume_persist::save_object_animations;
use crate::editor_icons::{STUDIO_BG, STUDIO_BORDER, STUDIO_GUIDE_AMBER, STUDIO_GUIDE_CYAN, STUDIO_MUTED, STUDIO_TEXT};
use crate::object_io::find_object_dir;
use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Pos2, Rect, RichText, Rounding, Stroke,
    TextureHandle, TextureOptions, Ui, Vec2,
};
use rusti_player::animation::{AnimLoopMode, AnimationDef};
use rusti_player::atlas_xml::{
    build_strip_frames, group_subtextures_to_animations, import_sparrow_xml_to_object,
    import_sprite_strip_to_object, parse_sparrow_xml,
};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridCutLine { pub x: u32, pub y: u32, pub w: u32, pub h: u32, pub index: usize }

/// Computes exact preview cut rectangles reusing `atlas_xml::build_strip_frames`.
#[allow(clippy::too_many_arguments)]
pub fn compute_strip_preview_rects(
    tex_w: u32, tex_h: u32, frame_w: u32, frame_h: u32,
    cols: u32, rows: u32, margin: u32, spacing: u32, frame_count: Option<usize>,
) -> Vec<GridCutLine> {
    build_strip_frames(tex_w, tex_h, frame_w, frame_h, cols, rows, margin, spacing, frame_count)
        .into_iter()
        .enumerate()
        .map(|(index, f)| GridCutLine { x: f.x, y: f.y, w: f.w, h: f.h, index })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportTab { SparrowXml, SpriteStrip }

pub struct StripImporterModal {
    pub open: bool,
    pub tab: ImportTab,
    // Tab 1: Sparrow XML
    pub xml_path: Option<PathBuf>,
    pub xml_img_override: Option<PathBuf>,
    xml_preview_anims: Vec<AnimationDef>,
    xml_error: Option<String>,
    pub xml_fps: f32,
    pub xml_loop_mode: AnimLoopMode,
    // Tab 2: SpriteStrip
    pub strip_path: Option<PathBuf>,
    strip_tex: Option<TextureHandle>,
    strip_tex_size: (u32, u32),
    strip_loaded_path: Option<PathBuf>,
    strip_error: Option<String>,
    pub strip_name: String,
    pub frame_w: u32,
    pub frame_h: u32,
    pub cols: u32,
    pub rows: u32,
    pub margin: u32,
    pub spacing: u32,
    pub frame_count: u32,
    pub strip_fps: f32,
    pub strip_loop_mode: AnimLoopMode,
}

impl Default for StripImporterModal {
    fn default() -> Self {
        Self {
            open: false, tab: ImportTab::SparrowXml,
            xml_path: None, xml_img_override: None, xml_preview_anims: Vec::new(), xml_error: None,
            xml_fps: 12.0, xml_loop_mode: AnimLoopMode::Loop,
            strip_path: None, strip_tex: None, strip_tex_size: (0, 0), strip_loaded_path: None, strip_error: None,
            strip_name: "walk".to_string(), frame_w: 64, frame_h: 64, cols: 0, rows: 0,
            margin: 0, spacing: 0, frame_count: 0, strip_fps: 12.0, strip_loop_mode: AnimLoopMode::Loop,
        }
    }
}

impl StripImporterModal {
    pub fn open_modal(&mut self, tab: ImportTab) {
        self.open = true;
        self.tab = tab;
        self.xml_error = None;
        self.strip_error = None;
    }

    fn refresh_xml_preview(&mut self) {
        self.xml_preview_anims.clear();
        self.xml_error = None;
        let Some(ref xp) = self.xml_path else { return };
        let xml = match fs::read_to_string(xp) {
            Ok(s) => s,
            Err(e) => { self.xml_error = Some(format!("No se pudo leer XML: {}", e)); return; }
        };
        match parse_sparrow_xml(&xml) {
            Ok(atlas) => {
                self.xml_preview_anims = group_subtextures_to_animations(&atlas.subtextures, 0, self.xml_fps);
                if self.xml_preview_anims.is_empty() { self.xml_error = Some("El XML no contiene <SubTexture>.".into()); }
            }
            Err(e) => self.xml_error = Some(e),
        }
    }

    fn ensure_strip_preview_texture(&mut self, ctx: &egui::Context) {
        if self.strip_loaded_path == self.strip_path { return; }
        self.strip_tex = None; self.strip_tex_size = (0, 0); self.strip_error = None;
        self.strip_loaded_path = self.strip_path.clone();
        let Some(ref path) = self.strip_path else { return };
        if !path.is_file() {
            self.strip_error = Some(format!("No se encontró '{}'", path.display()));
            return;
        }
        let img = rusti_player::costume::load_costume_image(path, "png");
        let (w, h) = (img.width as u32, img.height as u32);
        self.strip_tex_size = (w, h);
        if self.frame_w > w { self.frame_w = w.max(1); }
        if self.frame_h > h { self.frame_h = h.max(1); }
        let ci = ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
        self.strip_tex = Some(ctx.load_texture("studio_strip_preview", ci, TextureOptions::NEAREST));
    }

    /// Shows the modal window; returns `Some(Ok(msg))` or `Some(Err(err))` when an import is executed.
    pub fn show(&mut self, ctx: &egui::Context, project_root: &Path, object_name: &str) -> Option<Result<String, String>> {
        if !self.open { return None; }
        let mut result: Option<Result<String, String>> = None;
        let mut keep_open = self.open;
        egui::Window::new("Importar XML / SpriteStrip")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(true)
            .default_width(580.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, ImportTab::SparrowXml, "XML Sparrow / Starling");
                    ui.selectable_value(&mut self.tab, ImportTab::SpriteStrip, "SpriteStrip / Grilla");
                });
                ui.separator();
                match self.tab {
                    ImportTab::SparrowXml => result = self.show_xml_tab(ui, project_root, object_name),
                    ImportTab::SpriteStrip => result = self.show_strip_tab(ctx, ui, project_root, object_name),
                }
            });
        self.open = keep_open && !matches!(result, Some(Ok(_)));
        if !self.open { self.strip_tex = None; self.strip_loaded_path = None; }
        result
    }

    fn show_xml_tab(&mut self, ui: &mut Ui, project_root: &Path, object_name: &str) -> Option<Result<String, String>> {
        let mut out = None;
        ui.horizontal(|ui| {
            if ui.button("Elegir archivo .xml...").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("TextureAtlas XML", &["xml"]).pick_file() {
                    self.xml_path = Some(p); self.xml_img_override = None; self.refresh_xml_preview();
                }
            }
            let lbl = self.xml_path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "(ninguno)".into());
            ui.monospace(lbl);
        });
        ui.horizontal(|ui| {
            if ui.small_button("PNG manual (opcional)...").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("PNG", &["png"]).pick_file() { self.xml_img_override = Some(p); }
            }
            if let Some(ref ov) = self.xml_img_override {
                ui.monospace(ov.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                if ui.small_button("Quitar").clicked() { self.xml_img_override = None; }
            }
        });
        ui.horizontal(|ui| {
            ui.label("FPS por defecto:");
            if ui.add(egui::DragValue::new(&mut self.xml_fps).range(1.0..=120.0).speed(0.5)).changed() {
                for a in &mut self.xml_preview_anims { a.fps = self.xml_fps; }
            }
            ui.separator();
            ui.label("Modo:");
            egui::ComboBox::from_id_salt("xml_imp_mode").width(90.0).selected_text(loop_mode_label(self.xml_loop_mode)).show_ui(ui, |ui| {
                for m in [AnimLoopMode::Loop, AnimLoopMode::Once, AnimLoopMode::PingPong] {
                    ui.selectable_value(&mut self.xml_loop_mode, m, loop_mode_label(m));
                }
            });
        });
        if let Some(ref err) = self.xml_error { ui.colored_label(Color32::from_rgb(248, 113, 113), err); }
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("xml_imp_tbl").max_height(210.0).show(ui, |ui| {
            egui::Grid::new("xml_detected_grid").striped(true).num_columns(3).spacing([18.0, 4.0]).show(ui, |ui| {
                ui.strong("Animación"); ui.strong("Frames"); ui.strong("Tamaño lógico"); ui.end_row();
                for a in &self.xml_preview_anims {
                    let sz = a.frames.first().map(|f| match f {
                        rusti_player::animation::AnimFrameRef::Atlas(af) => format!("{}×{}", af.frame_w.unwrap_or(af.w), af.frame_h.unwrap_or(af.h)),
                        _ => "-".into(),
                    }).unwrap_or_else(|| "-".into());
                    ui.monospace(&a.name);
                    ui.monospace(format!("{}", a.frames.len()));
                    ui.monospace(sz);
                    ui.end_row();
                }
            });
        });
        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ready = self.xml_path.is_some() && !self.xml_preview_anims.is_empty();
            if ui.add_enabled(ready, egui::Button::new("Importar Atlas XML")).clicked() {
                if let Some(ref xp) = self.xml_path {
                    out = Some(match find_object_dir(&project_root.join("objects"), object_name) {
                        Some(dir) => import_sparrow_xml_to_object(&dir, xp, self.xml_img_override.as_deref(), self.xml_fps).and_then(|imported| {
                            let mode = self.xml_loop_mode;
                            let mut proj_anims: Vec<AnimationDef> = fs::read_to_string(dir.join("object.json")).ok()
                                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                                .and_then(|v| v.get("animations").cloned())
                                .and_then(|v| serde_json::from_value(v).ok())
                                .unwrap_or_default();
                            for a in &mut proj_anims {
                                if imported.iter().any(|imp| imp.name.eq_ignore_ascii_case(&a.name)) { a.loop_mode = mode; }
                            }
                            save_object_animations(project_root, object_name, &proj_anims)?;
                            Ok(format!("Atlas importado: {} animación(es)", imported.len()))
                        }),
                        None => Err(format!("No se encontró carpeta para '{}'", object_name)),
                    });
                }
            }
        });
        out
    }

    fn show_strip_tab(&mut self, ctx: &egui::Context, ui: &mut Ui, project_root: &Path, object_name: &str) -> Option<Result<String, String>> {
        let mut out = None;
        self.ensure_strip_preview_texture(ctx);
        ui.horizontal(|ui| {
            if ui.button("Elegir imagen .png...").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("PNG", &["png"]).pick_file() { self.strip_path = Some(p); self.strip_loaded_path = None; self.ensure_strip_preview_texture(ctx); }
            }
            let lbl = self.strip_path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "(ninguna)".into());
            ui.monospace(lbl);
            if self.strip_tex_size.0 > 0 { ui.label(RichText::new(format!("{}×{} px", self.strip_tex_size.0, self.strip_tex_size.1)).small().color(STUDIO_MUTED)); }
        });
        egui::Grid::new("strip_params_grid").num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.label("Nombre:"); ui.add(egui::TextEdit::singleline(&mut self.strip_name).desired_width(110.0));
            ui.label("FPS:"); ui.add(egui::DragValue::new(&mut self.strip_fps).range(1.0..=120.0).speed(0.5)); ui.end_row();
            ui.label("frame_w:"); ui.add(egui::DragValue::new(&mut self.frame_w).range(1..=2048));
            ui.label("frame_h:"); ui.add(egui::DragValue::new(&mut self.frame_h).range(1..=2048)); ui.end_row();
            ui.label("cols (0=auto):"); ui.add(egui::DragValue::new(&mut self.cols).range(0..=256));
            ui.label("rows (0=auto):"); ui.add(egui::DragValue::new(&mut self.rows).range(0..=256)); ui.end_row();
            ui.label("margin:"); ui.add(egui::DragValue::new(&mut self.margin).range(0..=256));
            ui.label("spacing:"); ui.add(egui::DragValue::new(&mut self.spacing).range(0..=256)); ui.end_row();
            ui.label("count (0=todo):"); ui.add(egui::DragValue::new(&mut self.frame_count).range(0..=1024));
            ui.label("Modo:");
            egui::ComboBox::from_id_salt("strip_imp_mode").width(86.0).selected_text(loop_mode_label(self.strip_loop_mode)).show_ui(ui, |ui| {
                for m in [AnimLoopMode::Loop, AnimLoopMode::Once, AnimLoopMode::PingPong] { ui.selectable_value(&mut self.strip_loop_mode, m, loop_mode_label(m)); }
            });
            ui.end_row();
        });
        if let Some(ref err) = self.strip_error { ui.colored_label(Color32::from_rgb(248, 113, 113), err); }

        let count_opt = if self.frame_count == 0 { None } else { Some(self.frame_count as usize) };
        let cuts = if self.strip_tex_size.0 > 0 {
            compute_strip_preview_rects(self.strip_tex_size.0, self.strip_tex_size.1, self.frame_w, self.frame_h, self.cols, self.rows, self.margin, self.spacing, count_opt)
        } else { Vec::new() };

        // Live preview canvas with cut lines overlaid
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(260.0), 210.0), egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, Rounding::same(4.0), STUDIO_BG);
        if let Some(ref tex) = self.strip_tex {
            let (tw, th) = (self.strip_tex_size.0.max(1) as f32, self.strip_tex_size.1.max(1) as f32);
            let s = ((rect.width() - 16.0) / tw).min((rect.height() - 16.0) / th).max(0.05);
            let dst = Rect::from_center_size(rect.center(), Vec2::new(tw * s, th * s));
            p.image(tex.id(), dst, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            for c in &cuts {
                let cr = Rect::from_min_size(Pos2::new(dst.min.x + c.x as f32 * s, dst.min.y + c.y as f32 * s), Vec2::new(c.w as f32 * s, c.h as f32 * s));
                let col = if c.index % 2 == 0 { STUDIO_GUIDE_CYAN } else { STUDIO_GUIDE_AMBER };
                p.rect_stroke(cr, Rounding::ZERO, Stroke::new(1.2_f32, col));
                if cr.width() >= 18.0 && cr.height() >= 14.0 {
                    p.text(cr.min + Vec2::new(3.0, 2.0), Align2::LEFT_TOP, format!("{}", c.index), FontId::monospace(9.5), col);
                }
            }
        } else {
            p.text(rect.center(), Align2::CENTER_CENTER, "Elige un PNG para previsualizar líneas de corte", FontId::proportional(12.0), STUDIO_MUTED);
        }
        p.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, STUDIO_BORDER));

        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} frame(s) detectado(s)", cuts.len())).small().color(STUDIO_TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(self.strip_path.is_some() && !cuts.is_empty(), egui::Button::new("Importar SpriteStrip")).clicked() {
                    if let Some(ref sp) = self.strip_path {
                        out = Some(match find_object_dir(&project_root.join("objects"), object_name) {
                            Some(dir) => import_sprite_strip_to_object(&dir, sp, &self.strip_name, self.frame_w, self.frame_h, self.cols, self.rows, self.margin, self.spacing, count_opt, self.strip_fps, self.strip_loop_mode)
                                .map(|a| format!("SpriteStrip importado: '{}' ({} frames)", a.name, a.frames.len())),
                            None => Err(format!("No se encontró carpeta para '{}'", object_name)),
                        });
                    }
                }
            });
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_preview_matches_build_strip_frames_with_margin_and_spacing() {
        // 3x2 grid of 32x32 frames with margin=4 and spacing=4 => 112x76 px.
        let cuts = compute_strip_preview_rects(112, 76, 32, 32, 0, 0, 4, 4, Some(5));
        assert_eq!(cuts.len(), 5);
        assert_eq!((cuts[0].x, cuts[0].y, cuts[0].w, cuts[0].h, cuts[0].index), (4, 4, 32, 32, 0));
        assert_eq!((cuts[1].x, cuts[1].y), (40, 4));
        assert_eq!((cuts[2].x, cuts[2].y), (76, 4));
        assert_eq!((cuts[3].x, cuts[3].y), (4, 40));
        assert_eq!((cuts[4].x, cuts[4].y), (40, 40));
    }
}

