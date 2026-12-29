//! Placement ghost preview and pointer tool interactions for the Room canvas.

use crate::room_canvas::RoomCanvasOutcome;
use crate::room_canvas_draw::{
    draw_invisible_marker, draw_snap_cell_highlight, hit_test_active_layer, is_placement_occupied,
};
use crate::room_editor::{RoomEditorState, RoomTool};
use crate::room_render_ui::{
    invisible_instance_rect, paint_textured_quad, quad_bounding_rect, resolve_asset_visual,
    resolve_instance_visual, screen_to_world, snap_world, world_to_screen,
};
use crate::sprite_studio_theme::draw_canvas_pill;
use eframe::egui::{self, Align2, Color32, Painter, PointerButton, Pos2, Vec2};
use rusti_player::rooms::{RoomAssetStamp, RoomDef, RoomInstanceDef, RoomLayerKind};
use rusti_player::{ObjectTemplate, RustiProject};

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_place_ghost(
    painter: &Painter,
    state: &RoomEditorState,
    room: &RoomDef,
    project: &RustiProject,
    templates: &[ObjectTemplate],
    gx: f32,
    gy: f32,
    center: Pos2,
) -> bool {
    let cand_rect = match room.layers[state.selected_layer].kind {
        RoomLayerKind::Instances { .. } => {
            let g = RoomInstanceDef {
                object: state.brush_object.clone(),
                x: gx, y: gy, scale_x: None, scale_y: None, rotation: None, visible: Some(true),
            };
            resolve_instance_visual(&g, project, &state.tex_cache, center, state.pan, state.zoom)
                .map(|(_, q, _)| quad_bounding_rect(q))
                .or_else(|| Some(invisible_instance_rect(&g, center, state.pan, state.zoom)))
        }
        RoomLayerKind::Assets { .. } => {
            let cat = (!state.brush_category.is_empty()).then(|| state.brush_category.clone());
            let g = RoomAssetStamp {
                object: state.brush_object.clone(), category: cat, frame: Some(state.brush_frame),
                x: gx, y: gy, scale_x: state.brush_scale_x, scale_y: state.brush_scale_y,
                rotation: state.brush_rotation, alpha: state.brush_alpha,
                flip_x: state.brush_flip_x, flip_y: state.brush_flip_y,
            };
            resolve_asset_visual(&g, templates, &state.tex_cache, center, state.pan, state.zoom)
                .map(|(_, q, _)| quad_bounding_rect(q))
        }
        _ => None,
    };
    let hover_occupied = !state.allow_overlap
        && is_placement_occupied(
            room, state.selected_layer, gx, gy, cand_rect, project, templates,
            &state.tex_cache, center, state.pan, state.zoom,
        );
    if state.snap_enabled {
        draw_snap_cell_highlight(painter, gx, gy, state.grid_step, hover_occupied, center, state.pan, state.zoom);
    }
    let ghost_a = if hover_occupied { 0.22 } else { 0.45 };
    match room.layers[state.selected_layer].kind {
        RoomLayerKind::Instances { .. } => {
            let ghost = RoomInstanceDef {
                object: state.brush_object.clone(),
                x: gx, y: gy, scale_x: None, scale_y: None, rotation: None, visible: Some(true),
            };
            if let Some((tid, quad, _)) = resolve_instance_visual(&ghost, project, &state.tex_cache, center, state.pan, state.zoom) {
                paint_textured_quad(painter, tid, quad, ghost_a);
            } else {
                draw_invisible_marker(painter, invisible_instance_rect(&ghost, center, state.pan, state.zoom), &ghost.object, false, true);
            }
        }
        RoomLayerKind::Assets { .. } => {
            let cat = (!state.brush_category.is_empty()).then(|| state.brush_category.clone());
            let ghost = RoomAssetStamp {
                object: state.brush_object.clone(), category: cat, frame: Some(state.brush_frame),
                x: gx, y: gy, scale_x: state.brush_scale_x, scale_y: state.brush_scale_y,
                rotation: state.brush_rotation, alpha: (state.brush_alpha * ghost_a).clamp(0.1, 0.6),
                flip_x: state.brush_flip_x, flip_y: state.brush_flip_y,
            };
            if let Some((tid, quad, alpha)) = resolve_asset_visual(&ghost, templates, &state.tex_cache, center, state.pan, state.zoom) {
                paint_textured_quad(painter, tid, quad, alpha);
            }
        }
        _ => {}
    }
    if hover_occupied {
        draw_canvas_pill(
            painter,
            world_to_screen(gx, gy, center, state.pan, state.zoom) + Vec2::new(0.0, -20.0),
            Align2::CENTER_BOTTOM,
            "Ocupado",
            Color32::from_rgb(252, 165, 165),
            10.0,
        );
    }
    hover_occupied
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_room_tool_input(
    ctx: &egui::Context,
    hovered: bool,
    ptr: Option<Pos2>,
    cursor_w: Option<(f32, f32)>,
    hover_occupied: bool,
    state: &mut RoomEditorState,
    room: &mut RoomDef,
    project: &RustiProject,
    templates: &[ObjectTemplate],
    center: Pos2,
    out: &mut RoomCanvasOutcome,
) {
    let pressed = hovered && ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary));
    let primary_down = ctx.input(|i| i.pointer.button_down(PointerButton::Primary));
    let released = ctx.input(|i| i.pointer.button_released(PointerButton::Primary));
    let shift_held = ctx.input(|i| i.modifiers.shift);
    if state.paint_stroke_active && !primary_down {
        state.paint_stroke_active = false;
        if let Some((_, before)) = state.pending_before.take() {
            if before != *room { out.before_room = Some(before); out.changed = true; out.commit = true; }
        }
    }
    match state.tool {
        RoomTool::Place if pressed || (hovered && shift_held && primary_down) => {
            if let (Some((wx, wy)), Some(layer)) = (cursor_w, room.layers.get(state.selected_layer)) {
                if state.brush_object.is_empty() {
                    if pressed { out.status = Some("Elige un objeto en el panel derecho para colocar".into()); }
                } else if hover_occupied {
                    if pressed { out.status = Some("Ya hay un objeto en esa posición (activa 'Superponer' si quieres apilar)".into()); }
                } else if matches!(layer.kind, RoomLayerKind::Instances { .. } | RoomLayerKind::Assets { .. }) {
                    if !state.paint_stroke_active {
                        state.pending_before = Some((room.name.clone(), room.clone()));
                        state.paint_stroke_active = true;
                    }
                    match &mut room.layers[state.selected_layer].kind {
                        RoomLayerKind::Instances { items } => {
                            items.push(RoomInstanceDef { object: state.brush_object.clone(), x: wx, y: wy, scale_x: None, scale_y: None, rotation: None, visible: None });
                            state.selected_item = Some(items.len() - 1);
                            out.changed = true;
                        }
                        RoomLayerKind::Assets { items } => {
                            let cat = (!state.brush_category.is_empty()).then(|| state.brush_category.clone());
                            items.push(RoomAssetStamp {
                                object: state.brush_object.clone(), category: cat, frame: Some(state.brush_frame),
                                x: wx, y: wy, scale_x: state.brush_scale_x, scale_y: state.brush_scale_y,
                                rotation: state.brush_rotation, alpha: state.brush_alpha,
                                flip_x: state.brush_flip_x, flip_y: state.brush_flip_y,
                            });
                            state.selected_item = Some(items.len() - 1);
                            out.changed = true;
                        }
                        _ => {}
                    }
                }
            }
        }
        RoomTool::Erase if pressed || (hovered && shift_held && primary_down) => {
            if let Some(p) = ptr {
                if let Some(ii) = hit_test_active_layer(p, room, state.selected_layer, project, templates, &state.tex_cache, center, state.pan, state.zoom) {
                    if !state.paint_stroke_active {
                        state.pending_before = Some((room.name.clone(), room.clone()));
                        state.paint_stroke_active = true;
                    }
                    match &mut room.layers[state.selected_layer].kind {
                        RoomLayerKind::Instances { items } => { items.remove(ii); }
                        RoomLayerKind::Assets { items } => { items.remove(ii); }
                        _ => {}
                    }
                    state.selected_item = None; out.changed = true;
                }
            }
        }
        RoomTool::Select if hovered || released => {
            if pressed {
                if let Some(p) = ptr {
                    let hit = hit_test_active_layer(p, room, state.selected_layer, project, templates, &state.tex_cache, center, state.pan, state.zoom);
                    state.selected_item = hit;
                    if let Some(ii) = hit {
                        let (ix, iy) = match &room.layers[state.selected_layer].kind {
                            RoomLayerKind::Instances { items } => (items[ii].x, items[ii].y),
                            RoomLayerKind::Assets { items } => (items[ii].x, items[ii].y),
                            _ => (0.0, 0.0),
                        };
                        let (wx, wy) = screen_to_world(p, center, state.pan, state.zoom);
                        state.dragging_item = Some((ii, wx - ix, wy - iy));
                        state.pending_before = Some((room.name.clone(), room.clone()));
                    }
                }
            }
            if released && state.dragging_item.take().is_some() {
                if let Some((_, before)) = state.pending_before.take() {
                    if before != *room { out.before_room = Some(before); out.changed = true; out.commit = true; }
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn update_item_drag(
    ctx: &egui::Context,
    state: &mut RoomEditorState,
    room: &mut RoomDef,
    center: Pos2,
    out: &mut RoomCanvasOutcome,
) {
    let Some((ii, ox, oy)) = state.dragging_item else { return };
    if ctx.input(|i| i.pointer.button_down(PointerButton::Primary)) {
        if let Some(p) = ctx.pointer_hover_pos() {
            let (wx, wy) = screen_to_world(p, center, state.pan, state.zoom);
            let (nx, ny) = (snap_world(wx - ox, state.grid_step, state.snap_enabled), snap_world(wy - oy, state.grid_step, state.snap_enabled));
            match room.layers.get_mut(state.selected_layer).map(|l| &mut l.kind) {
                Some(RoomLayerKind::Instances { items }) => if let Some(it) = items.get_mut(ii) {
                    if (it.x - nx).abs() > 0.01 || (it.y - ny).abs() > 0.01 { it.x = nx; it.y = ny; out.changed = true; }
                },
                Some(RoomLayerKind::Assets { items }) => if let Some(it) = items.get_mut(ii) {
                    if (it.x - nx).abs() > 0.01 || (it.y - ny).abs() > 0.01 { it.x = nx; it.y = ny; out.changed = true; }
                },
                _ => {}
            }
        }
    } else {
        state.dragging_item = None;
        if let Some((_, before)) = state.pending_before.take() {
            if before != *room { out.before_room = Some(before); out.changed = true; out.commit = true; }
        }
    }
}

