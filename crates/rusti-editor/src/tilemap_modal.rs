//! Native `egui::Modal` dialogs for creating and deleting Tilemaps (suspended under `pending_leave`).

use crate::sprite_studio_theme::{
    studio_tool_btn, ACCENT, AMBER, CARD_BG, CARD_BORDER, DANGER, TEXT, TEXT_MUTED,
};
use crate::tilemap_io::{import_tileset_image, sanitize_tilemap_name, suggested_grid_dims, unique_tilemap_name};
use eframe::egui::{
    self, Align, Align2, Color32, DragValue, Key, Layout, Margin, Modifiers, RichText, Rounding,
    Sense, Stroke, Vec2,
};
use rusti_player::tilemap::TilemapData;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct NewTilemapSpec {
    pub name: String,
    pub tile_size: f32,
    pub cols: usize,
    pub rows: usize,
    pub tileset_rel: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewTilemapModal {
    pub open: bool,
    pub name: String,
    pub tile_size: f32,
    pub cols: usize,
    pub rows: usize,
    pub room_w: u32,
    pub room_h: u32,
    pub auto_dims: bool,
    pub tileset_rel: Option<String>,
    pub error: Option<String>,
}

impl Default for NewTilemapModal {
    fn default() -> Self {
        Self {
            open: false,
            name: "mapa_1".to_string(),
            tile_size: 32.0,
            cols: 15,
            rows: 12,
            room_w: 480,
            room_h: 360,
            auto_dims: true,
            tileset_rel: None,
            error: None,
        }
    }
}

impl NewTilemapModal {
    pub fn open_for_room(&mut self, room_w: u32, room_h: u32, existing: &[TilemapData]) {
        self.room_w = room_w.max(160);
        self.room_h = room_h.max(160);
        self.tile_size = 32.0;
        let (c, r) = suggested_grid_dims(self.room_w, self.room_h, self.tile_size);
        self.cols = c;
        self.rows = r;
        self.auto_dims = true;
        self.name = unique_tilemap_name(existing, "mapa_1");
        self.tileset_rel = None;
        self.error = None;
        self.open = true;
    }

    pub fn try_confirm(&mut self, existing: &[TilemapData]) -> Option<NewTilemapSpec> {
        let clean = sanitize_tilemap_name(&self.name);
        if clean.is_empty() {
            self.error = Some("Escribe un nombre válido (letras, números o _)".to_string());
            return None;
        }
        if existing.iter().any(|t| t.name.eq_ignore_ascii_case(&clean)) {
            self.error = Some(format!("Ya existe un tilemap llamado '{}'", clean));
            return None;
        }
        self.open = false;
        self.error = None;
        Some(NewTilemapSpec {
            name: clean,
            tile_size: self.tile_size.clamp(4.0, 512.0),
            cols: self.cols.clamp(1, 512),
            rows: self.rows.clamp(1, 512),
            tileset_rel: self.tileset_rel.clone(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TilemapDeleteOutcome {
    Pending,
    Cancel,
    Confirm,
}

/// Renders the native `Nuevo Tilemap` `egui::Modal`.
/// Returns `Some(spec)` on confirm, and suspends automatically while `pending_leave_active` is `true`.
pub fn show_new_tilemap_modal(
    ctx: &egui::Context,
    modal_state: &mut NewTilemapModal,
    work_dir: &Path,
    existing: &[TilemapData],
    pending_leave_active: bool,
) -> Option<NewTilemapSpec> {
    if !modal_state.open || pending_leave_active {
        return None;
    }
    let mut cancelled = false;
    let mut confirmed = false;
    let wants_kb = ctx.wants_keyboard_input();
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            cancelled = true;
        } else if !wants_kb && i.consume_key(Modifiers::NONE, Key::Enter) {
            confirmed = true;
        }
    });

    let screen = ctx.screen_rect();
    let modal = egui::Modal::new(egui::Id::new("rusti_new_tilemap_modal"))
        .backdrop_color(Color32::from_black_alpha(150))
        .frame(
            egui::Frame::none()
                .fill(CARD_BG)
                .stroke(Stroke::new(1.2_f32, CARD_BORDER))
                .rounding(Rounding::same(8.0))
                .inner_margin(Margin::same(18.0)),
        )
        .show(ctx, |ui| {
            ui.set_width(390.0_f32.min((screen.width() - 40.0).max(260.0)));
            ui.label(RichText::new("Nuevo Tilemap").strong().size(15.0).color(TEXT));
            ui.add_space(10.0);

            ui.label(RichText::new("Nombre").small().color(TEXT_MUTED));
            let name_edit = ui.add(
                egui::TextEdit::singleline(&mut modal_state.name)
                    .hint_text("mapa_nivel1")
                    .desired_width(ui.available_width()),
            );
            if name_edit.changed() {
                modal_state.error = None;
            }
            let preview = sanitize_tilemap_name(&modal_state.name);
            if !preview.is_empty() && preview != modal_state.name {
                ui.label(RichText::new(format!("Archivo: tilemaps/{}.tilemap.json", preview)).small().color(TEXT_MUTED));
            }
            ui.add_space(8.0);

            ui.label(RichText::new("Imagen de Tileset (PNG o SVG)").small().color(TEXT_MUTED));
            ui.horizontal(|ui| {
                if studio_tool_btn(ui, None, "Elegir imagen...", 24.0, false, false, true, 128.0, "Copiar PNG/SVG a work_dir/tilemaps/").clicked() {
                    if let Some(src) = rfd::FileDialog::new().add_filter("Tileset", &["png", "svg"]).pick_file() {
                        match import_tileset_image(work_dir, &src) {
                            Ok(rel) => {
                                modal_state.tileset_rel = Some(rel);
                                modal_state.error = None;
                            }
                            Err(e) => modal_state.error = Some(e),
                        }
                    }
                }
                if modal_state.tileset_rel.is_some()
                    && studio_tool_btn(ui, None, "Quitar", 24.0, false, false, true, 64.0, "").clicked()
                {
                    modal_state.tileset_rel = None;
                }
            });
            match &modal_state.tileset_rel {
                Some(rel) => {
                    ui.label(RichText::new(rel).monospace().small().color(Color32::from_rgb(147, 197, 253)));
                }
                None => {
                    ui.label(
                        RichText::new("Opcional: puedes importar o cambiar el tileset después desde el Inspector.")
                            .italics()
                            .small()
                            .color(AMBER),
                    );
                }
            }
            ui.add_space(8.0);

            ui.label(RichText::new("Tamaño de celda (cuadrada, tileSize)").small().color(TEXT_MUTED));
            ui.horizontal(|ui| {
                for preset in [16.0_f32, 32.0, 64.0] {
                    let active = (modal_state.tile_size - preset).abs() < 0.1;
                    let lbl = format!("{:.0}×{:.0}", preset, preset);
                    if studio_tool_btn(ui, None, &lbl, 24.0, active, false, true, 58.0, "").clicked() {
                        modal_state.tile_size = preset;
                        if modal_state.auto_dims {
                            let (c, r) = suggested_grid_dims(modal_state.room_w, modal_state.room_h, modal_state.tile_size);
                            modal_state.cols = c;
                            modal_state.rows = r;
                        }
                    }
                }
                let dv = ui.add(
                    DragValue::new(&mut modal_state.tile_size)
                        .speed(1.0)
                        .range(4.0..=512.0)
                        .suffix(" px"),
                );
                if dv.changed() && modal_state.auto_dims {
                    let (c, r) = suggested_grid_dims(modal_state.room_w, modal_state.room_h, modal_state.tile_size);
                    modal_state.cols = c;
                    modal_state.rows = r;
                }
            });
            ui.add_space(8.0);

            ui.label(
                RichText::new(format!(
                    "Dimensiones del mapa (escena {}×{} px)",
                    modal_state.room_w, modal_state.room_h
                ))
                .small()
                .color(TEXT_MUTED),
            );
            ui.horizontal(|ui| {
                let dc = ui.add(DragValue::new(&mut modal_state.cols).prefix("Cols ").range(1..=512));
                let dr = ui.add(DragValue::new(&mut modal_state.rows).prefix("Filas ").range(1..=512));
                if dc.changed() || dr.changed() {
                    modal_state.auto_dims = false;
                }
                if ui.small_button("Ajustar a escena").clicked() {
                    let (c, r) = suggested_grid_dims(modal_state.room_w, modal_state.room_h, modal_state.tile_size);
                    modal_state.cols = c;
                    modal_state.rows = r;
                    modal_state.auto_dims = true;
                }
            });

            if let Some(ref err) = modal_state.error {
                ui.add_space(6.0);
                ui.label(RichText::new(err).small().color(DANGER));
            }
            ui.add_space(16.0);

            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 28.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (cr, cresp) = ui.allocate_exact_size(Vec2::new(112.0, 28.0), Sense::click());
                    let cbg = if cresp.hovered() { Color32::from_rgb(77, 145, 250) } else { ACCENT };
                    ui.painter().rect(cr, Rounding::same(5.0), cbg, Stroke::new(1.0_f32, Color32::from_rgb(96, 165, 250)));
                    ui.painter().text(cr.center(), Align2::CENTER_CENTER, "Crear tilemap", egui::FontId::proportional(12.0), Color32::WHITE);
                    if cresp.on_hover_text("Crear y vincular a la capa activa").clicked() {
                        confirmed = true;
                    }
                    if studio_tool_btn(ui, None, "Cancelar", 28.0, false, false, true, 88.0, "Cancelar (Esc)").clicked() {
                        cancelled = true;
                    }
                },
            );
        });

    if cancelled || (!confirmed && modal.should_close()) {
        modal_state.open = false;
        modal_state.error = None;
        return None;
    }
    if confirmed {
        return modal_state.try_confirm(existing);
    }
    None
}

/// Renders the native `Eliminar tilemap` confirmation modal (suspended under `pending_leave`).
pub fn show_delete_tilemap_modal(
    ctx: &egui::Context,
    name: &str,
    pending_leave_active: bool,
) -> TilemapDeleteOutcome {
    if pending_leave_active {
        return TilemapDeleteOutcome::Pending;
    }
    let mut outcome = TilemapDeleteOutcome::Pending;
    let wants_kb = ctx.wants_keyboard_input();
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            outcome = TilemapDeleteOutcome::Cancel;
        } else if !wants_kb && i.consume_key(Modifiers::NONE, Key::Enter) {
            outcome = TilemapDeleteOutcome::Confirm;
        }
    });
    let screen = ctx.screen_rect();
    let modal = egui::Modal::new(egui::Id::new("rusti_delete_tilemap_modal"))
        .backdrop_color(Color32::from_black_alpha(150))
        .frame(
            egui::Frame::none()
                .fill(CARD_BG)
                .stroke(Stroke::new(1.2_f32, CARD_BORDER))
                .rounding(Rounding::same(8.0))
                .inner_margin(Margin::same(18.0)),
        )
        .show(ctx, |ui| {
            ui.set_width(350.0_f32.min((screen.width() - 40.0).max(240.0)));
            ui.label(RichText::new("Eliminar tilemap").strong().size(15.0).color(TEXT));
            ui.add_space(10.0);
            ui.label(RichText::new(format!("¿Eliminar \"{}\" de work_dir/tilemaps/?", name)).size(12.5).color(TEXT));
            ui.add_space(4.0);
            ui.label(RichText::new("Se desvinculará de las capas que lo usen (Ctrl+S confirma en disco).").italics().small().color(TEXT_MUTED));
            ui.add_space(16.0);
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 28.0), Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (dr, dresp) = ui.allocate_exact_size(Vec2::new(96.0, 28.0), Sense::click());
                let dbg = if dresp.hovered() { Color32::from_rgb(235, 96, 96) } else { DANGER };
                ui.painter().rect(dr, Rounding::same(5.0), dbg, Stroke::new(1.0_f32, Color32::from_rgb(248, 128, 128)));
                ui.painter().text(dr.center(), Align2::CENTER_CENTER, "Eliminar", egui::FontId::proportional(12.0), Color32::WHITE);
                if dresp.clicked() { outcome = TilemapDeleteOutcome::Confirm; }
                if studio_tool_btn(ui, None, "Cancelar", 28.0, false, false, true, 88.0, "Cancelar (Esc)").clicked() {
                    outcome = TilemapDeleteOutcome::Cancel;
                }
            });
        });
    if outcome == TilemapDeleteOutcome::Pending && modal.should_close() {
        outcome = TilemapDeleteOutcome::Cancel;
    }
    outcome
}
