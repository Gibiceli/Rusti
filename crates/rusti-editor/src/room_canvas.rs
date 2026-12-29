//! Central interactive room canvas with 1:1 `rusti-player` coordinate & depth parity.

use crate::room_canvas_draw::{
    draw_camera_viewport_guide, draw_invisible_marker, draw_room_grid, paint_background_layer,
};
use crate::room_canvas_input::{draw_place_ghost, handle_room_tool_input, update_item_drag};
use crate::room_editor::{RoomEditorState, RoomTool};
use crate::room_io::layer_indices_back_to_front;
use crate::room_render_ui::{
    invisible_instance_rect, paint_textured_quad, quad_bounding_rect, resolve_asset_visual,
    resolve_instance_visual, screen_to_world, snap_world, snap_world_cell, world_to_screen,
};
use crate::sprite_studio_canvas::{
    clamp_zoom_bounds, compute_fit_zoom_bounds, MAX_ROOM_ZOOM, MIN_ROOM_ZOOM,
};
use crate::sprite_studio_theme::{
    canvas_frame, draw_canvas_pill, ACCENT, AMBER, BG_CANVAS, TEAL, TEXT_MUTED,
};
use crate::tilemap_canvas::{
    draw_active_tilemap_grid, draw_tilemap_ghost, handle_tilemap_canvas_input, paint_tilemap_layer,
};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Key, PointerButton, Pos2, Rect, Rounding, Sense, Stroke, Ui,
    Vec2,
};
use rusti_player::physics;
use rusti_player::rooms::{RoomDef, RoomLayerKind};
use rusti_player::tilemap::TilemapData;
use rusti_player::{ObjectTemplate, RustiProject};

#[derive(Default)]
pub struct RoomCanvasOutcome {
    pub changed: bool,
    pub commit: bool,
    pub before_room: Option<RoomDef>,
    pub tilemap_changed: bool,
    pub tilemap_commit: bool,
    pub before_tilemap: Option<(String, TilemapData)>,
    pub status: Option<String>,
}

pub fn show_room_canvas(
    ui: &mut Ui,
    state: &mut RoomEditorState,
    room: &mut RoomDef,
    project: &RustiProject,
    tilemaps: &mut [TilemapData],
    templates: &[ObjectTemplate],
) -> RoomCanvasOutcome {
    let mut out = RoomCanvasOutcome::default();
    egui::CentralPanel::default().frame(canvas_frame()).show_inside(ui, |ui| {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size().max(Vec2::splat(64.0)), Sense::click_and_drag());
        if state.fit_requested && rect.width() > 32.0 && rect.height() > 32.0 {
            state.zoom = compute_fit_zoom_bounds(rect.width(), rect.height(), room.width as f32, room.height as f32, MIN_ROOM_ZOOM, MAX_ROOM_ZOOM);
            state.pan = Vec2::ZERO;
            state.fit_requested = false;
        }
        let center = rect.center();
        let typing = ui.ctx().wants_keyboard_input();
        let space = !typing && ui.ctx().input(|i| i.key_down(Key::Space));
        let mid_down = ui.ctx().input(|i| i.pointer.button_down(PointerButton::Middle));
        if resp.hovered() && (ui.ctx().input(|i| i.pointer.button_pressed(PointerButton::Middle)) || (space && ui.ctx().input(|i| i.pointer.button_pressed(PointerButton::Primary)))) {
            state.panning = true;
        }
        if state.panning {
            if mid_down || (space && ui.ctx().input(|i| i.pointer.button_down(PointerButton::Primary))) {
                state.pan += ui.ctx().input(|i| i.pointer.delta());
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else {
                state.panning = false;
            }
        } else if resp.hovered() && space {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.5 {
                let ptr = ui.ctx().pointer_hover_pos().unwrap_or(center);
                let (wx, wy) = screen_to_world(ptr, center, state.pan, state.zoom);
                let factor = if scroll > 0.0 { 1.10 } else { 1.0 / 1.10 };
                state.zoom = clamp_zoom_bounds(state.zoom * factor, MIN_ROOM_ZOOM, MAX_ROOM_ZOOM);
                let after = world_to_screen(wx, wy, center, state.pan, state.zoom);
                state.pan += ptr - after;
            }
        }

        let (hw, hh) = (room.width as f32 * 0.5, room.height as f32 * 0.5);
        let room_rect = Rect::from_min_max(
            world_to_screen(-hw, hh, center, state.pan, state.zoom),
            world_to_screen(hw, -hh, center, state.pan, state.zoom),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, Rounding::ZERO, BG_CANVAS);
        let room_bg = room.background_color.map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a)).unwrap_or(Color32::from_rgb(31, 41, 37));
        painter.rect_filled(room_rect, Rounding::ZERO, room_bg);

        let ptr = ui.ctx().pointer_hover_pos().filter(|p| rect.contains(*p));
        let cursor_raw_w = ptr.map(|p| screen_to_world(p, center, state.pan, state.zoom));
        let cursor_w = cursor_raw_w.map(|(wx, wy)| {
            if state.tool == RoomTool::Place {
                (snap_world_cell(wx, state.grid_step, state.snap_enabled), snap_world_cell(wy, state.grid_step, state.snap_enabled))
            } else {
                (snap_world(wx, state.grid_step, state.snap_enabled), snap_world(wy, state.grid_step, state.snap_enabled))
            }
        });

        let active_tm_meta = room.layers.get(state.selected_layer).and_then(|l| match &l.kind {
            RoomLayerKind::Tilemap { tilemap, offset_x, offset_y } => {
                tilemaps.iter().position(|t| t.name.eq_ignore_ascii_case(tilemap.trim())).map(|ti| (ti, *offset_x, *offset_y))
            }
            _ => None,
        });
        let active_is_tilemap_layer = room.layers.get(state.selected_layer).is_some_and(|l| matches!(l.kind, RoomLayerKind::Tilemap { .. }));
        let cursor_tile = active_tm_meta.and_then(|(ti, ox, oy)| cursor_raw_w.map(|(wx, wy)| physics::world_to_tile(wx - ox, wy - oy, &tilemaps[ti])));

        let draw_order = layer_indices_back_to_front(&room.layers);
        let mut sel_overlay: Option<(Rect, String, Color32)> = None;
        for li in draw_order {
            let layer = &room.layers[li];
            if !layer.visible { continue; }
            match &layer.kind {
                RoomLayerKind::Background { .. } => paint_background_layer(&painter, room_rect, room, &layer.kind, &state.tex_cache, center, state.pan, state.zoom),
                RoomLayerKind::Tilemap { tilemap, offset_x, offset_y } => {
                    if let Some(map) = tilemaps.iter().find(|t| t.name.eq_ignore_ascii_case(tilemap.trim())) {
                        paint_tilemap_layer(&painter, map, *offset_x, *offset_y, &state.tex_cache, state.tilemap.show_solids, center, state.pan, state.zoom);
                    }
                }
                RoomLayerKind::Assets { items } => {
                    for (ii, stamp) in items.iter().enumerate() {
                        if let Some((tid, quad, alpha)) = resolve_asset_visual(stamp, templates, &state.tex_cache, center, state.pan, state.zoom) {
                            paint_textured_quad(&painter, tid, quad, alpha);
                            if li == state.selected_layer && state.selected_item == Some(ii) {
                                sel_overlay = Some((quad_bounding_rect(quad), stamp.object.clone(), TEAL));
                            }
                        }
                    }
                }
                RoomLayerKind::Instances { items } => {
                    for (ii, def) in items.iter().enumerate() {
                        let is_sel = li == state.selected_layer && state.selected_item == Some(ii);
                        match resolve_instance_visual(def, project, &state.tex_cache, center, state.pan, state.zoom) {
                            Some((tid, quad, alpha)) => {
                                paint_textured_quad(&painter, tid, quad, alpha);
                                if is_sel { sel_overlay = Some((quad_bounding_rect(quad), def.object.clone(), ACCENT)); }
                            }
                            None => {
                                let mr = invisible_instance_rect(def, center, state.pan, state.zoom);
                                draw_invisible_marker(&painter, mr, &def.object, is_sel, !def.visible.unwrap_or(true));
                                if is_sel { sel_overlay = Some((mr, def.object.clone(), ACCENT)); }
                            }
                        }
                    }
                }
            }
        }
        if state.show_grid {
            if let Some((ti, ox, oy)) = active_tm_meta {
                draw_active_tilemap_grid(&painter, &tilemaps[ti], ox, oy, center, state.pan, state.zoom);
            } else {
                draw_room_grid(&painter, room_rect, rect, room.width as f32, room.height as f32, center, state.pan, state.zoom, state.grid_step);
            }
        }
        painter.rect_stroke(room_rect, Rounding::ZERO, Stroke::new(1.5_f32, Color32::from_rgb(90, 108, 134)));
        draw_camera_viewport_guide(&painter, project.settings.stage_width, project.settings.stage_height, center, state.pan, state.zoom);

        if let (Some((ti, ox, oy)), Some(cell)) = (active_tm_meta, cursor_tile) {
            if !state.panning && !space {
                draw_tilemap_ghost(&painter, &tilemaps[ti], ox, oy, cell, &state.tilemap, &state.tex_cache, center, state.pan, state.zoom);
            }
        }

        let mut hover_occupied = false;
        let active_is_placeable = room.layers.get(state.selected_layer).is_some_and(|l| matches!(l.kind, RoomLayerKind::Instances { .. } | RoomLayerKind::Assets { .. }));
        if state.tool == RoomTool::Place && active_is_placeable && !state.brush_object.is_empty() && !state.panning && !space {
            if let Some((gx, gy)) = cursor_w {
                hover_occupied = draw_place_ghost(&painter, state, room, project, templates, gx, gy, center);
            }
        }
        if let Some((sr, label, col)) = sel_overlay {
            painter.rect_stroke(sr.expand(1.5), Rounding::same(2.0), Stroke::new(1.8_f32, col));
            draw_canvas_pill(&painter, Pos2::new(sr.left(), sr.top() - 4.0), Align2::LEFT_BOTTOM, &label, if col == TEAL { Color32::from_rgb(104, 240, 224) } else { Color32::from_rgb(160, 200, 255) }, 10.0);
        }

        if let Some((ti, _, _)) = active_tm_meta {
            if !state.panning && !space {
                let tout = handle_tilemap_canvas_input(ui.ctx(), resp.hovered(), cursor_tile, &mut tilemaps[ti], &mut state.tilemap);
                if tout.changed { out.tilemap_changed = true; }
                if tout.commit { out.tilemap_commit = true; }
                if tout.before_tilemap.is_some() { out.before_tilemap = tout.before_tilemap; }
            }
        } else if !active_is_tilemap_layer && !state.panning && !space {
            handle_room_tool_input(ui.ctx(), resp.hovered(), ptr, cursor_w, hover_occupied, state, room, project, templates, center, &mut out);
        }
        update_item_drag(ui.ctx(), state, room, center, &mut out);
        if state.tool == RoomTool::Place && !active_is_placeable && !active_is_tilemap_layer {
            draw_canvas_pill(&painter, Pos2::new(rect.center().x, rect.top() + 18.0), Align2::CENTER_TOP, "Selecciona una capa Instances o Assets para colocar objetos", AMBER, 11.5);
        } else if active_is_tilemap_layer && active_tm_meta.is_none() {
            draw_canvas_pill(&painter, Pos2::new(rect.center().x, rect.top() + 18.0), Align2::CENTER_TOP, "Asigna o crea un Tilemap (+ Nuevo) en el panel derecho", AMBER, 11.5);
        }
        let layer_name = room.layers.get(state.selected_layer).map(|l| l.name.as_str()).unwrap_or("-");
        let coord_txt = if let (Some((ti, _, _)), Some((cc, rr))) = (active_tm_meta, cursor_tile) {
            format!("({}, {}) · Tile #{} · {} · B/E/F/U/I · H/V/R · G Rejilla", cc, rr, state.tilemap.brush.tile_id, tilemaps[ti].name)
        } else {
            match cursor_w {
                Some((x, y)) => format!("({:.0}, {:.0}) · Capa: {} · V/B/E · Shift+arrastrar: pintar · G Rejilla · S Imán · F Encajar", x, y, layer_name),
                None => format!("Capa: {} · V/B/E · Shift+arrastrar: pintar · G Rejilla · S Imán · F Encajar", layer_name),
            }
        };
        draw_canvas_pill(&painter, Pos2::new(rect.center().x, rect.bottom() - 10.0), Align2::CENTER_BOTTOM, &coord_txt, TEXT_MUTED, 10.5);
    });
    out
}
