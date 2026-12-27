//! Canvas rendering, toolbar tools, shortcuts, ghost preview, and atomic painting for `Tilemap` layers.

use crate::editor_icons::StudioIcon;
use crate::room_render_ui::{world_to_screen, RoomTexCache};
use crate::sprite_studio_theme::{studio_toggle_pill, studio_tool_btn, ACCENT, DANGER};
use crate::tilemap_ops::{ensure_editable_layer_index, erase_line, eyedrop_cell, fill_rect, flood_fill, paint_line_brush, TileBrush, TileTool};
use crate::tilemap_palette::{paint_tile_uv_quad, TilemapEditorState};
use eframe::egui::{self, Color32, Key, Modifiers, PointerButton, Pos2, Rect, Rounding, Stroke, Ui, Vec2};
use rusti_player::costume::parse_hex_color;
use rusti_player::physics;
use rusti_player::tilemap::TilemapData;
use rusti_player::tilemap_render::{tile_cell_uv_bounds, tile_cell_uv_corners};

pub fn show_tilemap_toolbar_tools(ui: &mut Ui, tm: &mut TilemapEditorState) {
    for (ic, lbl, tool, min_w, tip) in [
        (StudioIcon::Brush, "Brocha (B)", TileTool::Brush, 84.0, "Pintar tiles (B). Clic derecho borra."),
        (StudioIcon::Eraser, "Goma (E)", TileTool::Eraser, 76.0, "Borrar tiles a 0 (E)"),
        (StudioIcon::Bucket, "Relleno (F)", TileTool::Fill, 88.0, "Rellenar región conectada (F)"),
        (StudioIcon::Rect, "Rect (U)", TileTool::Rect, 72.0, "Rellenar rectángulo arrastrando (U)"),
        (StudioIcon::Eyedropper, "Gotero (I)", TileTool::Eyedropper, 80.0, "Copiar tile y orientación (I)"),
    ] {
        if studio_tool_btn(ui, Some(ic), lbl, 24.0, tm.tool == tool, false, true, min_w, tip).clicked() { tm.tool = tool; }
    }
    if studio_toggle_pill(ui, StudioIcon::Lock, "Sólidos", tm.show_solids, DANGER, "Mostrar overlay de colisión sólida").clicked() {
        tm.show_solids = !tm.show_solids;
    }
}

pub fn handle_tilemap_shortcuts(ctx: &egui::Context, tm: &mut TilemapEditorState, show_grid: &mut bool) {
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::B) { tm.tool = TileTool::Brush; }
        else if i.consume_key(Modifiers::NONE, Key::E) { tm.tool = TileTool::Eraser; }
        else if i.consume_key(Modifiers::NONE, Key::F) { tm.tool = TileTool::Fill; }
        else if i.consume_key(Modifiers::NONE, Key::U) { tm.tool = TileTool::Rect; }
        else if i.consume_key(Modifiers::NONE, Key::I) { tm.tool = TileTool::Eyedropper; }
        else if i.consume_key(Modifiers::NONE, Key::H) { tm.brush.flip_x = !tm.brush.flip_x; }
        else if i.consume_key(Modifiers::NONE, Key::V) { tm.brush.flip_y = !tm.brush.flip_y; }
        else if i.consume_key(Modifiers::NONE, Key::R) { tm.brush.rot_90 = (tm.brush.rot_90 + 1) & 3; }
        else if i.consume_key(Modifiers::NONE, Key::G) { *show_grid = !*show_grid; }
    });
}

fn tile_fallback_color(map: &TilemapData, tid: u32, alpha_override: Option<u8>) -> Color32 {
    let [r, g, b, a] = map.palette_entry(tid).and_then(|p| p.color.as_deref()).and_then(parse_hex_color).unwrap_or([92, 141, 118, 255]);
    Color32::from_rgba_unmultiplied(r, g, b, alpha_override.unwrap_or(a))
}

/// Renders a tilemap layer matching `rusti_player::tilemap_render` UV + flip/rot + offset parity 1:1.
#[allow(clippy::too_many_arguments)]
pub fn paint_tilemap_layer(
    painter: &egui::Painter, map: &TilemapData, offset_x: f32, offset_y: f32,
    tex_cache: &RoomTexCache, show_solids: bool, center: Pos2, pan: Vec2, zoom: f32,
) {
    let tex_info = map.tileset.as_deref().and_then(|rel| tex_cache.tilemap_texture(rel)).map(|(h, sz)| (h.id(), sz));
    let (ts_tex, ts_solid) = (map.tile_size * zoom, map.tile_size * zoom + 0.4);
    let solid_fill = Color32::from_rgba_unmultiplied(235, 68, 68, 72);
    let solid_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(248, 113, 113, 190));

    for tl in &map.layers {
        if !tl.visible { continue; }
        for r in 0..map.rows {
            for c in 0..map.cols {
                let idx = r * map.cols + c;
                let tid = tl.data.get(idx).copied().unwrap_or(0);
                if tid == 0 { continue; }
                let tx = tl.transforms.get(idx).copied().unwrap_or(0);
                let (wx, wy) = physics::tile_to_world(c as isize, r as isize, map);
                let sc = world_to_screen(wx + offset_x, wy + offset_y, center, pan, zoom);
                let cell_r = match tex_info.and_then(|(id, (lw, lh))| tile_cell_uv_bounds(tid, lw, lh, map.tile_size).map(|uv| (id, uv))) {
                    Some((tex_id, (u0, v0, u1, v1))) => {
                        let cr = Rect::from_center_size(sc, Vec2::splat(ts_tex));
                        paint_tile_uv_quad(painter, tex_id, cr, tile_cell_uv_corners(u0, v0, u1, v1, tx), 1.0);
                        cr
                    }
                    None => {
                        let cr = Rect::from_center_size(sc, Vec2::splat(ts_solid));
                        painter.rect_filled(cr, Rounding::ZERO, tile_fallback_color(map, tid, None));
                        cr
                    }
                };
                if show_solids && (tl.solid || map.is_tile_id_solid(tid)) {
                    painter.rect_filled(cell_r, Rounding::ZERO, solid_fill);
                    painter.rect_stroke(cell_r.shrink(0.5), Rounding::ZERO, solid_stroke);
                }
            }
        }
    }
}

/// Draws the grid aligned 1:1 to the active tilemap's `tile_size` and `(offset_x, offset_y)`.
pub fn draw_active_tilemap_grid(
    painter: &egui::Painter, map: &TilemapData, offset_x: f32, offset_y: f32, center: Pos2, pan: Vec2, zoom: f32,
) {
    let ts = map.tile_size.max(4.0);
    let (total_w, total_h) = (map.cols as f32 * ts, map.rows as f32 * ts);
    let (x0, y0) = (-total_w * 0.5 + offset_x, total_h * 0.5 + offset_y);
    let map_rect = Rect::from_min_max(world_to_screen(x0, y0, center, pan, zoom), world_to_screen(x0 + total_w, y0 - total_h, center, pan, zoom));
    let grid_st = Stroke::new(1.0_f32, Color32::from_white_alpha(38));
    if map.cols <= 512 {
        for c in 0..=map.cols {
            let sx = world_to_screen(x0 + c as f32 * ts, 0.0, center, pan, zoom).x;
            painter.line_segment([Pos2::new(sx, map_rect.top()), Pos2::new(sx, map_rect.bottom())], grid_st);
        }
    }
    if map.rows <= 512 {
        for r in 0..=map.rows {
            let sy = world_to_screen(0.0, y0 - r as f32 * ts, center, pan, zoom).y;
            painter.line_segment([Pos2::new(map_rect.left(), sy), Pos2::new(map_rect.right(), sy)], grid_st);
        }
    }
    painter.rect_stroke(map_rect, Rounding::ZERO, Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(120, 180, 255, 160)));
}

#[allow(clippy::too_many_arguments)]
fn draw_single_ghost_cell(
    painter: &egui::Painter, map: &TilemapData, offset_x: f32, offset_y: f32, col: isize, row: isize,
    tile_id: u32, tx: u8, tex_info: Option<(egui::TextureId, (f32, f32))>, center: Pos2, pan: Vec2, zoom: f32,
) {
    if !map.in_bounds(col, row) { return; }
    let (wx, wy) = physics::tile_to_world(col, row, map);
    let cr = Rect::from_center_size(world_to_screen(wx + offset_x, wy + offset_y, center, pan, zoom), Vec2::splat(map.tile_size * zoom));
    if let Some((tex_id, (u0, v0, u1, v1))) = tex_info.and_then(|(id, (lw, lh))| tile_cell_uv_bounds(tile_id, lw, lh, map.tile_size).map(|uv| (id, uv))) {
        paint_tile_uv_quad(painter, tex_id, cr, tile_cell_uv_corners(u0, v0, u1, v1, tx), 0.55);
    } else {
        painter.rect_filled(cr, Rounding::ZERO, tile_fallback_color(map, tile_id, Some(130)));
    }
    painter.rect_stroke(cr, Rounding::ZERO, Stroke::new(1.2_f32, ACCENT));
}

#[allow(clippy::too_many_arguments)]
pub fn draw_tilemap_ghost(
    painter: &egui::Painter, map: &TilemapData, offset_x: f32, offset_y: f32, cell: (isize, isize),
    tm: &TilemapEditorState, tex_cache: &RoomTexCache, center: Pos2, pan: Vec2, zoom: f32,
) {
    if !map.in_bounds(cell.0, cell.1) { return; }
    let tex_info = map.tileset.as_deref().and_then(|rel| tex_cache.tilemap_texture(rel)).map(|(h, sz)| (h.id(), sz));
    let tx = tm.brush.transform_bits();
    match tm.tool {
        TileTool::Eraser => {
            let (wx, wy) = physics::tile_to_world(cell.0, cell.1, map);
            let cr = Rect::from_center_size(world_to_screen(wx + offset_x, wy + offset_y, center, pan, zoom), Vec2::splat(map.tile_size * zoom));
            painter.rect_filled(cr, Rounding::ZERO, Color32::from_rgba_unmultiplied(235, 68, 68, 70));
            painter.rect_stroke(cr, Rounding::ZERO, Stroke::new(1.5_f32, Color32::from_rgb(248, 113, 113)));
        }
        TileTool::Rect => {
            if let Some((sc, sr)) = tm.rect_start {
                let (min_c, max_c) = (sc.min(cell.0).max(0), sc.max(cell.0).min(map.cols as isize - 1));
                let (min_r, max_r) = (sr.min(cell.1).max(0), sr.max(cell.1).min(map.rows as isize - 1));
                let mut budget = 1024usize;
                for r in min_r..=max_r {
                    for c in min_c..=max_c {
                        if budget == 0 { return; }
                        budget -= 1;
                        let tid = tm.brush.tile_at_transformed((c - min_c) as usize, (r - min_r) as usize);
                        draw_single_ghost_cell(painter, map, offset_x, offset_y, c, r, tid, tx, tex_info, center, pan, zoom);
                    }
                }
            } else {
                for (dc, dr, tid) in tm.brush.transformed_cells() {
                    draw_single_ghost_cell(painter, map, offset_x, offset_y, cell.0 + dc as isize, cell.1 + dr as isize, tid, tx, tex_info, center, pan, zoom);
                }
            }
        }
        TileTool::Eyedropper => {
            let (wx, wy) = physics::tile_to_world(cell.0, cell.1, map);
            let cr = Rect::from_center_size(world_to_screen(wx + offset_x, wy + offset_y, center, pan, zoom), Vec2::splat(map.tile_size * zoom));
            painter.rect_stroke(cr, Rounding::ZERO, Stroke::new(1.8_f32, Color32::from_rgb(250, 204, 21)));
        }
        TileTool::Brush | TileTool::Fill => {
            for (dc, dr, tid) in tm.brush.transformed_cells() {
                draw_single_ghost_cell(painter, map, offset_x, offset_y, cell.0 + dc as isize, cell.1 + dr as isize, tid, tx, tex_info, center, pan, zoom);
            }
        }
    }
}

#[derive(Default)]
pub struct TilemapCanvasOutcome {
    pub changed: bool,
    pub commit: bool,
    pub before_tilemap: Option<(String, TilemapData)>,
}

pub fn handle_tilemap_canvas_input(
    ctx: &egui::Context, hovered: bool, cursor_cell: Option<(isize, isize)>, map: &mut TilemapData, tm: &mut TilemapEditorState,
) -> TilemapCanvasOutcome {
    let mut out = TilemapCanvasOutcome::default();
    let (p_press, p_down, p_rel, s_press, s_down, s_rel) = ctx.input(|i| (
        i.pointer.button_pressed(PointerButton::Primary), i.pointer.button_down(PointerButton::Primary),
        i.pointer.button_released(PointerButton::Primary), i.pointer.button_pressed(PointerButton::Secondary),
        i.pointer.button_down(PointerButton::Secondary), i.pointer.button_released(PointerButton::Secondary),
    ));
    let layer_idx = ensure_editable_layer_index(map);

    if hovered && !tm.stroke_active {
        if s_press && tm.tool == TileTool::Brush {
            if let Some(cell) = cursor_cell.filter(|&(c, r)| map.in_bounds(c, r)) {
                tm.pending_before_tm = Some((map.name.clone(), map.clone()));
                tm.stroke_active = true; tm.stroke_button = Some(PointerButton::Secondary); tm.last_cell = Some(cell);
                if erase_line(map, layer_idx, cell, cell) { out.changed = true; }
            }
        } else if p_press {
            if let Some(cell) = cursor_cell.filter(|&(c, r)| map.in_bounds(c, r)) {
                match tm.tool {
                    TileTool::Brush => {
                        tm.pending_before_tm = Some((map.name.clone(), map.clone()));
                        tm.stroke_active = true; tm.stroke_button = Some(PointerButton::Primary); tm.last_cell = Some(cell);
                        if paint_line_brush(map, layer_idx, cell, cell, &tm.brush) { out.changed = true; }
                    }
                    TileTool::Eraser => {
                        tm.pending_before_tm = Some((map.name.clone(), map.clone()));
                        tm.stroke_active = true; tm.stroke_button = Some(PointerButton::Primary); tm.last_cell = Some(cell);
                        if erase_line(map, layer_idx, cell, cell) { out.changed = true; }
                    }
                    TileTool::Fill => {
                        let before = map.clone();
                        if flood_fill(map, layer_idx, cell.0, cell.1, tm.brush.tile_id, tm.brush.transform_bits()) {
                            out.before_tilemap = Some((before.name.clone(), before)); out.changed = true; out.commit = true;
                        }
                    }
                    TileTool::Rect => {
                        tm.pending_before_tm = Some((map.name.clone(), map.clone()));
                        tm.stroke_active = true; tm.stroke_button = Some(PointerButton::Primary); tm.rect_start = Some(cell);
                    }
                    TileTool::Eyedropper => {
                        if let Some((tid, fx, fy, rot)) = eyedrop_cell(map, layer_idx, cell.0, cell.1) {
                            tm.brush = TileBrush::single(tid);
                            tm.brush.flip_x = fx; tm.brush.flip_y = fy; tm.brush.rot_90 = rot;
                            tm.tool = TileTool::Brush;
                        }
                    }
                }
            }
        }
    }

    if tm.stroke_active {
        let is_sec = tm.stroke_button == Some(PointerButton::Secondary);
        let (still_down, released) = if is_sec { (s_down, s_rel) } else { (p_down, p_rel) };
        if still_down && !released {
            if let Some(cell) = cursor_cell {
                let prev = tm.last_cell.unwrap_or(cell);
                if prev != cell {
                    if !is_sec && tm.tool == TileTool::Brush { if paint_line_brush(map, layer_idx, prev, cell, &tm.brush) { out.changed = true; } }
                    else if is_sec || tm.tool == TileTool::Eraser { if erase_line(map, layer_idx, prev, cell) { out.changed = true; } }
                }
                tm.last_cell = Some(cell);
            }
        } else {
            if tm.tool == TileTool::Rect && !is_sec {
                if let (Some(start), Some(end)) = (tm.rect_start.take(), cursor_cell) {
                    if fill_rect(map, layer_idx, start.0, start.1, end.0, end.1, &tm.brush) { out.changed = true; }
                }
            }
            tm.stroke_active = false; tm.stroke_button = None; tm.last_cell = None; tm.rect_start = None;
            if let Some((nm, before)) = tm.pending_before_tm.take() {
                if before != *map { out.before_tilemap = Some((nm, before)); out.changed = true; out.commit = true; }
            }
        }
    }
    out
}
