//! Modal nativo `egui::Modal` para importar tipografías `.ttf`/`.otf` con vista previa en vivo.

use crate::font_io::{
    bake_ttf_to_atlas, render_font_preview_image, sanitize_font_name, BakedFontAtlas, FontBakeOptions,
    FontListEntry,
};
use crate::sprite_studio_theme::{CARD_BG, CARD_BORDER, PILL_BG, TEXT, TEXT_DIM, TEXT_MUTED};
use eframe::egui::{
    self, Align, Color32, ColorImage, Context, Id, Key, Layout, Modal, RichText, Rounding, Sense,
    Stroke, TextEdit, TextureHandle, TextureOptions, Vec2,
};
use std::fs;
use std::path::PathBuf;

const PREVIEW_SAMPLE: &str = "¡Hola Rusti! 0123456789 áéíóúñ";
const SIZE_PRESETS: [f32; 4] = [16.0, 24.0, 32.0, 48.0];

pub struct FontImportConfirm {
    pub name: String,
    pub atlas: BakedFontAtlas,
}

pub struct FontImportModalState {
    pub open: bool,
    pub source_path: Option<PathBuf>,
    pub font_bytes: Option<Vec<u8>>,
    pub font_name: String,
    pub size_px: f32,
    pub smooth: bool,
    pub preview_tex: Option<TextureHandle>,
    pub preview_dirty: bool,
    pub error: Option<String>,
}

impl Default for FontImportModalState {
    fn default() -> Self {
        Self {
            open: false,
            source_path: None,
            font_bytes: None,
            font_name: String::new(),
            size_px: 24.0,
            smooth: true,
            preview_tex: None,
            preview_dirty: false,
            error: None,
        }
    }
}

impl FontImportModalState {
    pub fn open(&mut self) {
        self.open = true;
        self.error = None;
        self.preview_dirty = self.font_bytes.is_some();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.error = None;
    }

    fn pick_font_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Elegir tipografía (.ttf / .otf)")
            .add_filter("Tipografías", &["ttf", "otf"])
            .pick_file()
        {
            match fs::read(&path) {
                Ok(bytes) => {
                    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("mi_fuente");
                    self.font_name = sanitize_font_name(stem);
                    self.source_path = Some(path);
                    self.font_bytes = Some(bytes);
                    self.preview_dirty = true;
                    self.error = None;
                }
                Err(e) => self.error = Some(format!("Error leyendo archivo: {}", e)),
            }
        }
    }

    fn refresh_preview(&mut self, ctx: &Context) {
        if !self.preview_dirty { return; }
        self.preview_dirty = false;
        let Some(ref bytes) = self.font_bytes else {
            self.preview_tex = None;
            return;
        };
        match render_font_preview_image(bytes, self.size_px, self.smooth, PREVIEW_SAMPLE) {
            Ok((w, h, rgba)) => {
                let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                let opts = if self.smooth { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
                match &mut self.preview_tex {
                    Some(tex) => tex.set(img, opts),
                    None => self.preview_tex = Some(ctx.load_texture("rusti_font_modal_preview", img, opts)),
                }
                self.error = None;
            }
            Err(e) => {
                self.preview_tex = None;
                self.error = Some(e);
            }
        }
    }

    pub fn show(&mut self, ctx: &Context, existing: &[FontListEntry]) -> Option<FontImportConfirm> {
        if !self.open { return None; }
        self.refresh_preview(ctx);
        let mut confirm: Option<FontImportConfirm> = None;
        let mut close_now = ctx.input(|i| i.key_pressed(Key::Escape));

        let resp = Modal::new(Id::new("rusti_font_import_modal")).show(ctx, |ui| {
            ui.set_min_width(450.0);
            ui.set_max_width(500.0);
            ui.label(RichText::new("Importar tipografía (.ttf / .otf)").strong().size(15.0).color(TEXT));
            ui.label(RichText::new("Se hornea a atlas PNG + JSON en work_dir/fonts/ (sin añadir peso al reproductor).").small().color(TEXT_DIM));
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if ui.button("Elegir archivo .ttf / .otf...").clicked() { self.pick_font_file(); }
                let file_lbl = self.source_path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("Ningún archivo elegido");
                ui.label(RichText::new(file_lbl).small().color(TEXT_MUTED));
            });
            ui.add_space(6.0);

            egui::Grid::new("font_modal_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label("Nombre:");
                let clean = sanitize_font_name(&self.font_name);
                ui.horizontal(|ui| {
                    ui.add(TextEdit::singleline(&mut self.font_name).desired_width(190.0).hint_text("mi_fuente"));
                    if !self.font_name.trim().is_empty() && clean != self.font_name {
                        ui.label(RichText::new(format!("→ {}", clean)).small().weak());
                    }
                });
                ui.end_row();

                ui.label("Tamaño base:");
                ui.horizontal(|ui| {
                    for preset in SIZE_PRESETS {
                        let sel = (self.size_px - preset).abs() < 0.5;
                        if ui.selectable_label(sel, format!("{:.0}", preset)).clicked() {
                            self.size_px = preset;
                            self.preview_dirty = true;
                        }
                    }
                    let dv = ui.add(egui::DragValue::new(&mut self.size_px).range(10.0..=96.0).speed(1.0).suffix(" px"));
                    if dv.changed() { self.preview_dirty = true; }
                });
                ui.end_row();

                ui.label("Filtro:");
                ui.horizontal(|ui| {
                    if ui.selectable_label(!self.smooth, "Nítida (Pixel)").clicked() && self.smooth {
                        self.smooth = false;
                        self.preview_dirty = true;
                    }
                    if ui.selectable_label(self.smooth, "Suavizada").clicked() && !self.smooth {
                        self.smooth = true;
                        self.preview_dirty = true;
                    }
                });
                ui.end_row();
            });

            if !self.font_name.trim().is_empty() {
                let clean = sanitize_font_name(&self.font_name);
                if existing.iter().any(|f| f.name.eq_ignore_ascii_case(&clean)) {
                    ui.add_space(3.0);
                    ui.label(RichText::new(format!("Aviso: ya existe '{}', se reemplazará al importar.", clean)).small().color(Color32::from_rgb(245, 190, 90)));
                }
            }

            ui.add_space(8.0);
            ui.label(RichText::new("Vista previa en vivo:").small().color(TEXT_MUTED));
            egui::Frame::none().fill(PILL_BG).stroke(Stroke::new(1.0_f32, CARD_BORDER)).rounding(Rounding::same(6.0)).inner_margin(8.0).show(ui, |ui| {
                let (box_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(260.0), 84.0), Sense::hover());
                if let Some(tex) = &self.preview_tex {
                    let sz = tex.size_vec2();
                    let scale = (box_r.width() / sz.x.max(1.0)).min(box_r.height() / sz.y.max(1.0)).min(1.5);
                    let draw_sz = sz * scale;
                    let draw_r = egui::Rect::from_center_size(box_r.center(), draw_sz);
                    ui.painter().image(tex.id(), draw_r, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)), Color32::WHITE);
                } else {
                    ui.painter().text(box_r.center(), egui::Align2::CENTER_CENTER, "Elige un archivo .ttf o .otf para previsualizar", egui::FontId::proportional(11.5), TEXT_DIM);
                }
            });

            if let Some(ref err) = self.error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).small().color(Color32::from_rgb(235, 100, 100)));
            }

            ui.add_space(10.0);
            let can_import = self.font_bytes.is_some();
            let enter = can_import && ctx.input(|i| i.key_pressed(Key::Enter));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let imp_btn = egui::Button::new("Importar").fill(CARD_BG);
                if (ui.add_enabled(can_import, imp_btn).clicked() || enter) && can_import {
                    if let Some(ref bytes) = self.font_bytes {
                        let clean = sanitize_font_name(&self.font_name);
                        match bake_ttf_to_atlas(bytes, &FontBakeOptions { name: clean.clone(), size_px: self.size_px, smooth: self.smooth }) {
                            Ok(atlas) => {
                                confirm = Some(FontImportConfirm { name: clean, atlas });
                                close_now = true;
                            }
                            Err(e) => self.error = Some(e),
                        }
                    }
                }
                if ui.button("Cancelar").clicked() { close_now = true; }
            });
        });
        if resp.should_close() { close_now = true; }
        if close_now { self.close(); }
        confirm
    }
}

