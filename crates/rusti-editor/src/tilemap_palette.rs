//! Right inspector cards for active `Tilemap` layers: link/create/resize, brush transform & solids, and tileset palette.

use crate::editor_icons::StudioIcon;
use crate::room_render_ui::RoomTexCache;
use crate::sprite_studio_theme::{
    studio_badge, studio_card, studio_icon_btn, studio_toggle_pill, studio_tool_btn,
    ACCENT, ACCENT_TEXT, AMBER, CARD_BORDER, DANGER, PILL_BG, TEXT_DIM,
};
use crate::tilemap_io::import_tileset_image;
use crate::tilemap_modal::NewTilemapModal;
use crate::tilemap_ops::{resize_tilemap, TileBrush, TileTool};
use eframe::egui::{
    self, Align2, Color32, DragValue, FontId, Mesh, Painter, PointerButton, Pos2, Rect, RichText,
    Rounding, ScrollArea, Sense, Stroke, Vec2,
};
use rusti_player::costume::parse_hex_color;
use rusti_player::tilemap::TilemapData;
use rusti_player::tilemap_render::{tile_cell_uv_bounds, tile_cell_uv_corners, tileset_grid_dims};
use std::path::Path;

pub struct TilemapEditorState {
    pub tool: TileTool,
    pub brush: TileBrush,
    pub show_solids: bool,
    pub palette_zoom: u8,
    pub palette_drag_start: Option<(usize, usize)>,
    pub resize_cols: usize,
    pub resize_rows: usize,
    pub resize_for_name: String,
    pub stroke_active: bool,
    pub stroke_button: Option<PointerButton>,
    pub last_cell: Option<(isize, isize)>,
    pub rect_start: Option<(isize, isize)>,
    pub pending_before_tm: Option<(String, TilemapData)>,
    pub new_modal: NewTilemapModal,
    pub pending_delete_tm: Option<String>,
}

impl Default for TilemapEditorState {
    fn default() -> Self {
        Self {
            tool: TileTool::Brush,
            brush: TileBrush::single(1),
            show_solids: true,
            palette_zoom: 2,
            palette_drag_start: None,
            resize_cols: 15,
            resize_rows: 12,
            resize_for_name: String::new(),
            stroke_active: false,
            stroke_button: None,
            last_cell: None,
            rect_start: None,
            pending_before_tm: None,
            new_modal: NewTilemapModal::default(),
            pending_delete_tm: None,
        }
    }
}

impl TilemapEditorState {
    pub fn cancel_gesture(&mut self) {
        self.stroke_active = false;
        self.stroke_button = None;
        self.last_cell = None;
        self.rect_start = None;
        self.pending_before_tm = None;
    }

    pub fn sync_resize_fields(&mut self, tm: &TilemapData) {
        if self.resize_for_name != tm.name {
            self.resize_for_name = tm.name.clone();
            self.resize_cols = tm.cols;
            self.resize_rows = tm.rows;
        }
    }
}

/// Paints a textured rectangle using arbitrary `[TL, TR, BR, BL]` UV corners (supports flip & 90° rotation).
pub fn paint_tile_uv_quad(
    painter: &Painter,
    tex_id: egui::TextureId,
    rect: Rect,
    uvs: [(f32, f32); 4],
    alpha: f32,
) {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    let tint = Color32::from_rgba_premultiplied(a, a, a, a);
    let mut mesh = Mesh::with_texture(tex_id);
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    for i in 0..4 {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: corners[i],
            uv: Pos2::new(uvs[i].0, uvs[i].1),
            color: tint,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

#[derive(Default)]
pub struct TilemapInspectorOutcome {
    pub layer_changed: bool,
    pub layer_commit: bool,
    pub layer_drag_changed: bool,
    pub tilemap_changed: bool,
    pub tilemap_commit: bool,
    pub before_tilemap: Option<(String, TilemapData)>,
    pub request_new_modal: bool,
    pub request_delete_tm: Option<String>,
    pub status: Option<String>,
}

/// Renders the 3 compact GameMaker-style Tilemap cards inside the right Room Inspector panel.
#[allow(clippy::too_many_arguments)]
pub fn show_tilemap_inspector_cards(
    ui: &mut egui::Ui,
    work_dir: &Path,
    tilemap_ref: &mut String,
    offset_x: &mut f32,
    offset_y: &mut f32,
    tilemaps: &mut [TilemapData],
    tm_state: &mut TilemapEditorState,
    tex_cache: &RoomTexCache,
) -> TilemapInspectorOutcome {
    let mut out = TilemapInspectorOutcome::default();

    // 1. Capa Tilemap card
    studio_card(ui, "Capa Tilemap", |ui| {
        let cur_lbl = if tilemap_ref.is_empty() { "Ninguno" } else { tilemap_ref.as_str() }.to_string();
        egui::ComboBox::from_id_salt("room_tm_sel")
            .selected_text(&cur_lbl)
            .width(196.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(tilemap_ref.is_empty(), "Ninguno").clicked() {
                    tilemap_ref.clear();
                    out.layer_changed = true;
                    out.layer_commit = true;
                }
                for tm in tilemaps.iter() {
                    if ui.selectable_label(tilemap_ref.eq_ignore_ascii_case(&tm.name), &tm.name).clicked() {
                        *tilemap_ref = tm.name.clone();
                        out.layer_changed = true;
                        out.layer_commit = true;
                    }
                }
            });
        ui.add_space(4.0);
        let assigned_idx = tilemaps.iter().position(|t| t.name.eq_ignore_ascii_case(tilemap_ref.trim()));
        ui.horizontal(|ui| {
            if studio_tool_btn(ui, Some(StudioIcon::Plus), "Nuevo", 23.0, false, true, true, 76.0, "Crear nuevo Tilemap").clicked() {
                out.request_new_modal = true;
            }
            if let Some(ti) = assigned_idx {
                if studio_icon_btn(ui, StudioIcon::Trash, 23.0, false, true, true, "Eliminar tilemap").clicked() {
                    out.request_delete_tm = Some(tilemaps[ti].name.clone());
                }
                let ts = tilemaps[ti].tile_size;
                studio_badge(ui, &format!("{:.0}×{:.0}", ts, ts), ACCENT_TEXT, PILL_BG);
            }
        });
        let (o1, o2) = ui.horizontal(|ui| (
            ui.add(DragValue::new(offset_x).prefix("Ox ").speed(1.0)),
            ui.add(DragValue::new(offset_y).prefix("Oy ").speed(1.0)),
        )).inner;
        if o1.changed() || o2.changed() { out.layer_changed = true; out.layer_drag_changed = true; }
        if o1.drag_stopped() || o2.drag_stopped() || o1.lost_focus() || o2.lost_focus() {
            out.layer_changed = true; out.layer_commit = true;
        }
        if let Some(ti) = assigned_idx {
            tm_state.sync_resize_fields(&tilemaps[ti]);
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.add(DragValue::new(&mut tm_state.resize_cols).prefix("C ").range(1..=512));
                ui.add(DragValue::new(&mut tm_state.resize_rows).prefix("F ").range(1..=512));
                let diff = tm_state.resize_cols != tilemaps[ti].cols || tm_state.resize_rows != tilemaps[ti].rows;
                if studio_tool_btn(ui, None, "Aplicar", 22.0, false, false, diff, 58.0, "Redimensionar preservando tiles").clicked() {
                    let before = tilemaps[ti].clone();
                    if resize_tilemap(&mut tilemaps[ti], tm_state.resize_cols, tm_state.resize_rows) {
                        out.before_tilemap = Some((before.name.clone(), before));
                        out.tilemap_changed = true;
                        out.tilemap_commit = true;
                        out.status = Some(format!("Grilla: {}×{}", tilemaps[ti].cols, tilemaps[ti].rows));
                    }
                }
            });
            ui.horizontal(|ui| {
                let btn_lbl = if tilemaps[ti].tileset.is_some() { "Cambiar tileset..." } else { "Elegir tileset..." };
                if studio_tool_btn(ui, Some(StudioIcon::Image), btn_lbl, 23.0, false, false, true, 136.0, "Importar PNG o SVG a work_dir/tilemaps/").clicked() {
                    if let Some(src) = rfd::FileDialog::new().add_filter("Tileset", &["png", "svg"]).pick_file() {
                        match import_tileset_image(work_dir, &src) {
                            Ok(rel) => {
                                let before = tilemaps[ti].clone();
                                tilemaps[ti].tileset = Some(rel);
                                out.before_tilemap = Some((before.name.clone(), before));
                                out.tilemap_changed = true;
                                out.tilemap_commit = true;
                                out.status = Some("Tileset importado a work_dir/tilemaps/".into());
                            }
                            Err(e) => out.status = Some(e),
                        }
                    }
                }
                if tilemaps[ti].tileset.is_some()
                    && studio_tool_btn(ui, None, "Quitar", 23.0, false, false, true, 54.0, "").clicked()
                {
                    let before = tilemaps[ti].clone();
                    tilemaps[ti].tileset = None;
                    out.before_tilemap = Some((before.name.clone(), before));
                    out.tilemap_changed = true;
                    out.tilemap_commit = true;
                }
            });
            if studio_toggle_pill(ui, StudioIcon::Lock, "Ver sólidos", tm_state.show_solids, DANGER, "Resaltar tiles sólidos en paleta y escena").clicked() {
                tm_state.show_solids = !tm_state.show_solids;
            }
        }
    });

    let Some(ti) = tilemaps.iter().position(|t| t.name.eq_ignore_ascii_case(tilemap_ref.trim())) else {
        return out;
    };
    let map_name = tilemaps[ti].name.clone();
    let tile_size = tilemaps[ti].tile_size;
    let tileset_rel = tilemaps[ti].tileset.clone();
    let tex_info = tileset_rel
        .as_deref()
        .and_then(|rel| tex_cache.tilemap_texture(rel))
        .map(|(h, sz)| (h.id(), sz));

    // 2. Transformación de brocha card
    studio_card(ui, "Transformación de brocha", |ui| {
        let sel_id = tm_state.brush.tile_id;
        let is_solid = tilemaps[ti].is_tile_id_solid(sel_id);
        ui.horizontal(|ui| {
            let (pr, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
            ui.painter().rect(pr, Rounding::same(4.0), PILL_BG, Stroke::new(1.0_f32, CARD_BORDER));
            if let Some((tid, (lw, lh))) = tex_info {
                if let Some((u0, v0, u1, v1)) = tile_cell_uv_bounds(sel_id, lw, lh, tile_size) {
                    let uvs = tile_cell_uv_corners(u0, v0, u1, v1, tm_state.brush.transform_bits());
                    paint_tile_uv_quad(ui.painter(), tid, pr.shrink(3.0), uvs, 1.0);
                }
            } else if let Some(col) = tilemaps[ti].palette_entry(sel_id).and_then(|p| p.color.as_deref()).and_then(parse_hex_color) {
                ui.painter().rect_filled(pr.shrink(4.0), Rounding::same(2.0), Color32::from_rgba_unmultiplied(col[0], col[1], col[2], col[3]));
            } else {
                ui.painter().text(pr.center(), Align2::CENTER_CENTER, format!("#{}", sel_id), FontId::monospace(10.0), TEXT_DIM);
            }
            if is_solid && tm_state.show_solids {
                ui.painter().rect_stroke(pr.shrink(2.0), Rounding::same(3.0), Stroke::new(1.5_f32, Color32::from_rgb(248, 113, 113)));
            }
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    if studio_tool_btn(ui, None, "Flip X (H)", 22.0, tm_state.brush.flip_x, false, true, 72.0, "Voltear horizontal (H)").clicked() {
                        tm_state.brush.flip_x = !tm_state.brush.flip_x;
                    }
                    if studio_tool_btn(ui, None, "Flip Y (V)", 22.0, tm_state.brush.flip_y, false, true, 72.0, "Voltear vertical (V)").clicked() {
                        tm_state.brush.flip_y = !tm_state.brush.flip_y;
                    }
                });
                ui.horizontal(|ui| {
                    let rot_lbl = format!("Rotar {}° (R)", (tm_state.brush.rot_90 as u32) * 90);
                    if studio_tool_btn(ui, None, &rot_lbl, 22.0, tm_state.brush.rot_90 != 0, false, true, 92.0, "Rotar 90° horario (R)").clicked() {
                        tm_state.brush.rot_90 = (tm_state.brush.rot_90 + 1) & 3;
                    }
                    if studio_tool_btn(ui, None, "Reset", 22.0, false, false, true, 52.0, "Restablecer orientación").clicked() {
                        tm_state.brush.reset_transform();
                    }
                });
            });
        });
        let mut solid_chk = is_solid;
        let chk_lbl = format!("Sólido (Colisión) · Tile #{}", sel_id);
        if ui.add_enabled(sel_id > 0, egui::Checkbox::new(&mut solid_chk, chk_lbl)).changed() {
            let before = tilemaps[ti].clone();
            tilemaps[ti].set_tile_id_solid(sel_id, solid_chk);
            out.before_tilemap = Some((map_name.clone(), before));
            out.tilemap_changed = true;
            out.tilemap_commit = true;
        }
    });

    // 3. Paleta de Tileset card
    studio_card(ui, "Paleta de Tileset", |ui| {
        let sel_id = tm_state.brush.tile_id;
        let is_solid = tilemaps[ti].is_tile_id_solid(sel_id);
        ui.horizontal(|ui| {
            for z in [1u8, 2, 3] {
                if studio_tool_btn(ui, None, &format!("{}x", z), 21.0, tm_state.palette_zoom == z, false, true, 30.0, "").clicked() {
                    tm_state.palette_zoom = z;
                }
            }
            let info_txt = if tm_state.brush.span_cols > 1 || tm_state.brush.span_rows > 1 {
                format!("{}×{} (#{})", tm_state.brush.span_cols, tm_state.brush.span_rows, sel_id)
            } else {
                format!("Tile #{}", sel_id)
            };
            studio_badge(ui, &info_txt, ACCENT_TEXT, PILL_BG);
            if is_solid {
                studio_badge(ui, "Sólido", Color32::from_rgb(252, 165, 165), DANGER.gamma_multiply(0.24));
            }
        });
        ui.add_space(4.0);

        match tex_info {
            Some((tex_id, (lw, lh))) => {
                let (sheet_cols, sheet_rows) = tileset_grid_dims(lw, lh, tile_size);
                if sheet_cols == 0 || sheet_rows == 0 {
                    ui.label(RichText::new("La imagen es más pequeña que tileSize.").small().color(AMBER));
                } else {
                    let cell_px = (tile_size * tm_state.palette_zoom as f32).clamp(12.0, 96.0);
                    let total_sz = Vec2::new(sheet_cols as f32 * cell_px, sheet_rows as f32 * cell_px);
                    ScrollArea::both()
                        .id_salt("tilemap_palette_scroll")
                        .auto_shrink([false, true])
                        .max_height(240.0)
                        .show(ui, |ui| {
                            let (grid_r, resp) = ui.allocate_exact_size(total_sz, Sense::click_and_drag());
                            let p = ui.painter_at(grid_r);
                            p.rect_filled(grid_r, Rounding::ZERO, PILL_BG);
                            let uv_max_x = ((sheet_cols as f32 * tile_size) / lw).min(1.0);
                            let uv_max_y = ((sheet_rows as f32 * tile_size) / lh).min(1.0);
                            p.image(tex_id, grid_r, Rect::from_min_max(Pos2::ZERO, Pos2::new(uv_max_x, uv_max_y)), Color32::WHITE);

                            let grid_st = Stroke::new(1.0_f32, Color32::from_white_alpha(48));
                            for c in 0..=sheet_cols {
                                let x = grid_r.left() + c as f32 * cell_px;
                                p.line_segment([Pos2::new(x, grid_r.top()), Pos2::new(x, grid_r.bottom())], grid_st);
                            }
                            for r in 0..=sheet_rows {
                                let y = grid_r.top() + r as f32 * cell_px;
                                p.line_segment([Pos2::new(grid_r.left(), y), Pos2::new(grid_r.right(), y)], grid_st);
                            }
                            if tm_state.show_solids {
                                for r in 0..sheet_rows {
                                    for c in 0..sheet_cols {
                                        let id = (r * sheet_cols + c + 1) as u32;
                                        if tilemaps[ti].is_tile_id_solid(id) {
                                            let cr = Rect::from_min_size(Pos2::new(grid_r.left() + c as f32 * cell_px, grid_r.top() + r as f32 * cell_px), Vec2::splat(cell_px));
                                            p.rect_filled(cr, Rounding::ZERO, Color32::from_rgba_unmultiplied(235, 68, 68, 76));
                                            p.rect_stroke(cr.shrink(0.75), Rounding::ZERO, Stroke::new(1.2_f32, Color32::from_rgb(248, 113, 113)));
                                        }
                                    }
                                }
                            }
                            // Highlight selected tile / multi-tile stamp.
                            if tm_state.brush.tile_id > 0 {
                                let base = (tm_state.brush.tile_id - 1) as usize;
                                if base < sheet_cols * sheet_rows {
                                    let (sc, sr) = (base % sheet_cols, base / sheet_cols);
                                    let sel_r = Rect::from_min_size(
                                        Pos2::new(grid_r.left() + sc as f32 * cell_px, grid_r.top() + sr as f32 * cell_px),
                                        Vec2::new(tm_state.brush.span_cols as f32 * cell_px, tm_state.brush.span_rows as f32 * cell_px),
                                    );
                                    p.rect_stroke(sel_r.shrink(1.0), Rounding::same(1.0), Stroke::new(2.0_f32, ACCENT));
                                }
                            }
                            if let Some(pos) = resp.interact_pointer_pos().filter(|pt| grid_r.contains(*pt)) {
                                let cc = ((pos.x - grid_r.left()) / cell_px).floor().clamp(0.0, (sheet_cols - 1) as f32) as usize;
                                let rr = ((pos.y - grid_r.top()) / cell_px).floor().clamp(0.0, (sheet_rows - 1) as f32) as usize;
                                if ui.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
                                    tm_state.palette_drag_start = Some((cc, rr));
                                }
                                let (sc, sr) = tm_state.palette_drag_start.unwrap_or((cc, rr));
                                let (fx, fy, rot) = (tm_state.brush.flip_x, tm_state.brush.flip_y, tm_state.brush.rot_90);
                                let mut next = TileBrush::from_palette_rect(sc, sr, cc, rr, sheet_cols, sheet_rows);
                                next.flip_x = fx;
                                next.flip_y = fy;
                                next.rot_90 = rot;
                                tm_state.brush = next;
                            }
                            if ui.input(|i| i.pointer.button_released(PointerButton::Primary)) {
                                tm_state.palette_drag_start = None;
                            }
                        });
                    ui.label(RichText::new("Clic: tile 1×1 · Arrastrar: bloque multi-tile").small().color(TEXT_DIM));
                }
            }
            None => {
                ui.label(
                    RichText::new("Sin imagen de tileset cargada.\nPulsa 'Elegir tileset...' arriba para recortar PNG/SVG.")
                        .italics()
                        .small()
                        .color(AMBER),
                );
                if !tilemaps[ti].palette.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for entry in &tilemaps[ti].palette {
                            if entry.id == 0 { continue; }
                            let col = entry.color.as_deref().and_then(parse_hex_color)
                                .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a))
                                .unwrap_or(Color32::from_rgb(92, 141, 118));
                            let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                            ui.painter().rect_filled(sr, Rounding::same(3.0), col);
                            let bd = if tm_state.brush.tile_id == entry.id { Stroke::new(2.0_f32, ACCENT) } else { Stroke::new(1.0_f32, CARD_BORDER) };
                            ui.painter().rect_stroke(sr, Rounding::same(3.0), bd);
                            if sresp.on_hover_text(format!("#{} {}", entry.id, entry.name)).clicked() {
                                let (fx, fy, rot) = (tm_state.brush.flip_x, tm_state.brush.flip_y, tm_state.brush.rot_90);
                                tm_state.brush = TileBrush::single(entry.id);
                                tm_state.brush.flip_x = fx;
                                tm_state.brush.flip_y = fy;
                                tm_state.brush.rot_90 = rot;
                            }
                        }
                    });
                }
            }
        }
    });
    out
}