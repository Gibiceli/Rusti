//! Scrollable tileset grid palette card (supports zoom 1x/2x/3x, solid overlay, and multi-tile drag select).

use crate::sprite_studio_theme::{
    studio_badge, studio_card, studio_tool_btn, ACCENT, ACCENT_TEXT, AMBER, CARD_BORDER, DANGER,
    PILL_BG, TEXT_DIM,
};
use crate::tilemap_ops::TileBrush;
use crate::tilemap_palette::TilemapEditorState;
use eframe::egui::{self, Color32, PointerButton, Pos2, Rect, RichText, Rounding, ScrollArea, Sense, Stroke, Vec2};
use rusti_player::costume::parse_hex_color;
use rusti_player::tilemap::TilemapData;
use rusti_player::tilemap_render::tileset_grid_dims;

pub fn show_tileset_palette_card(
    ui: &mut egui::Ui,
    map: &TilemapData,
    tex_info: Option<(egui::TextureId, (f32, f32))>,
    tm_state: &mut TilemapEditorState,
) {
    studio_card(ui, "Paleta de Tileset", |ui| {
        let sel_id = tm_state.brush.tile_id;
        let is_solid = map.is_tile_id_solid(sel_id);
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
                let (sheet_cols, sheet_rows) = tileset_grid_dims(lw, lh, map.tile_size);
                if sheet_cols == 0 || sheet_rows == 0 {
                    ui.label(RichText::new("La imagen es más pequeña que tileSize.").small().color(AMBER));
                    return;
                }
                let cell_px = (map.tile_size * tm_state.palette_zoom as f32).clamp(12.0, 96.0);
                let total_sz = Vec2::new(sheet_cols as f32 * cell_px, sheet_rows as f32 * cell_px);
                ScrollArea::both().id_salt("tilemap_palette_scroll").auto_shrink([false, true]).max_height(240.0).show(ui, |ui| {
                    let (grid_r, resp) = ui.allocate_exact_size(total_sz, Sense::click_and_drag());
                    let p = ui.painter_at(grid_r);
                    p.rect_filled(grid_r, Rounding::ZERO, PILL_BG);
                    let uv_max_x = ((sheet_cols as f32 * map.tile_size) / lw).min(1.0);
                    let uv_max_y = ((sheet_rows as f32 * map.tile_size) / lh).min(1.0);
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
                                if map.is_tile_id_solid(id) {
                                    let cr = Rect::from_min_size(Pos2::new(grid_r.left() + c as f32 * cell_px, grid_r.top() + r as f32 * cell_px), Vec2::splat(cell_px));
                                    p.rect_filled(cr, Rounding::ZERO, Color32::from_rgba_unmultiplied(235, 68, 68, 76));
                                    p.rect_stroke(cr.shrink(0.75), Rounding::ZERO, Stroke::new(1.2_f32, Color32::from_rgb(248, 113, 113)));
                                }
                            }
                        }
                    }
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
            None => {
                ui.label(RichText::new("Sin imagen de tileset cargada.\nPulsa 'Elegir tileset...' arriba para recortar PNG/SVG.").italics().small().color(AMBER));
                if !map.palette.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for entry in &map.palette {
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
}

