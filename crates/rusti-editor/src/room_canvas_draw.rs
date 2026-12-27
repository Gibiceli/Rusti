//! Drawing and hit-testing helpers for the Room Editor canvas (`room_canvas.rs`).

use crate::room_render_ui::{
    invisible_instance_rect, point_in_quad, quad_bounding_rect, resolve_asset_visual,
    resolve_instance_visual, world_to_screen, RoomTexCache,
};
use crate::sprite_studio_theme::ACCENT;
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Stroke, Vec2};
use rusti_player::rooms::{RoomDef, RoomLayerKind};
use rusti_player::{ObjectTemplate, RustiProject};

pub fn draw_room_grid(
    painter: &Painter,
    room_rect: Rect,
    rw: f32,
    rh: f32,
    center: Pos2,
    pan: Vec2,
    zoom: f32,
    step: f32,
) {
    let s = step.max(4.0);
    let col = Color32::from_white_alpha(26);
    let axis_col = Color32::from_rgba_unmultiplied(120, 170, 240, 62);
    let (hw, hh) = (rw * 0.5, rh * 0.5);
    let (mut x, mut y) = (-(hw / s).floor() * s, -(hh / s).floor() * s);
    let clip = painter.with_clip_rect(room_rect);
    let mut guard = 0;
    while x <= hw && guard < 512 {
        let sx = world_to_screen(x, 0.0, center, pan, zoom).x;
        let st = if x.abs() < 0.01 { Stroke::new(1.0_f32, axis_col) } else { Stroke::new(1.0_f32, col) };
        clip.line_segment([Pos2::new(sx, room_rect.top()), Pos2::new(sx, room_rect.bottom())], st);
        x += s;
        guard += 1;
    }
    guard = 0;
    while y <= hh && guard < 512 {
        let sy = world_to_screen(0.0, y, center, pan, zoom).y;
        let st = if y.abs() < 0.01 { Stroke::new(1.0_f32, axis_col) } else { Stroke::new(1.0_f32, col) };
        clip.line_segment([Pos2::new(room_rect.left(), sy), Pos2::new(room_rect.right(), sy)], st);
        y += s;
        guard += 1;
    }
}

pub fn draw_invisible_marker(painter: &Painter, r: Rect, label: &str, selected: bool, dimmed: bool) {
    let alpha = if dimmed { 70 } else { 150 };
    let border = if selected { ACCENT } else { Color32::from_rgba_unmultiplied(245, 190, 90, alpha) };
    painter.rect_filled(r, Rounding::same(3.0), Color32::from_rgba_unmultiplied(245, 170, 50, if dimmed { 24 } else { 52 }));
    painter.rect_stroke(r, Rounding::same(3.0), Stroke::new(if selected { 1.8_f32 } else { 1.1_f32 }, border));
    painter.with_clip_rect(r.expand(24.0)).text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace(9.5),
        Color32::from_rgba_unmultiplied(255, 244, 214, if dimmed { 140 } else { 240 }),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn hit_test_active_layer(
    pos: Pos2,
    room: &RoomDef,
    layer_idx: usize,
    project: &RustiProject,
    templates: &[ObjectTemplate],
    tex_cache: &RoomTexCache,
    center: Pos2,
    pan: Vec2,
    zoom: f32,
) -> Option<usize> {
    let layer = room.layers.get(layer_idx)?;
    if !layer.visible {
        return None;
    }
    match &layer.kind {
        RoomLayerKind::Instances { items } => {
            for (ii, def) in items.iter().enumerate().rev() {
                let hit = match resolve_instance_visual(def, project, tex_cache, center, pan, zoom) {
                    Some((_, quad, _)) => point_in_quad(pos, quad) || quad_bounding_rect(quad).expand(3.0).contains(pos),
                    None => invisible_instance_rect(def, center, pan, zoom).expand(2.0).contains(pos),
                };
                if hit { return Some(ii); }
            }
            None
        }
        RoomLayerKind::Assets { items } => {
            for (ii, stamp) in items.iter().enumerate().rev() {
                if let Some((_, quad, _)) = resolve_asset_visual(stamp, templates, tex_cache, center, pan, zoom) {
                    if point_in_quad(pos, quad) { return Some(ii); }
                }
            }
            None
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_background_layer(
    painter: &Painter,
    room_rect: Rect,
    room: &RoomDef,
    layer: &RoomLayerKind,
    tex_cache: &RoomTexCache,
    center: Pos2,
    pan: Vec2,
    zoom: f32,
) {
    let RoomLayerKind::Background { color, image, tile_x, tile_y, offset_x, offset_y, .. } = layer else { return };
    if let Some([r, g, b, a]) = *color {
        painter.rect_filled(room_rect, Rounding::ZERO, Color32::from_rgba_unmultiplied(r, g, b, a));
    }
    if let Some(rel) = image.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Some((tex, (tw, th))) = tex_cache.bg_texture(rel) {
            let (hw, hh) = (room.width as f32 * 0.5, room.height as f32 * 0.5);
            let ox = if offset_x.is_finite() { *offset_x } else { 0.0 };
            let oy = if offset_y.is_finite() { *offset_y } else { 0.0 };
            let (mut xs, mut ys) = (vec![ox], vec![oy]);
            if *tile_x && tw >= 1.0 {
                xs.clear();
                let anchor = -hw + (ox + hw).rem_euclid(tw);
                let k_max = (((hw - anchor) / tw).ceil() as i32 + 1).clamp(-1, 128);
                for k in -1..=k_max { xs.push(anchor + k as f32 * tw); }
            }
            if *tile_y && th >= 1.0 {
                ys.clear();
                let anchor = -hh + (oy + hh).rem_euclid(th);
                let k_max = (((hh - anchor) / th).ceil() as i32 + 1).clamp(-1, 128);
                for k in -1..=k_max { ys.push(anchor + k as f32 * th); }
            }
            let clipped = painter.with_clip_rect(room_rect);
            let mut budget = 2048usize;
            for &cy in &ys {
                for &cx in &xs {
                    if budget == 0 { break; }
                    budget -= 1;
                    let p = world_to_screen(cx, cy, center, pan, zoom);
                    let r = Rect::from_center_size(p, Vec2::new(tw * zoom, th * zoom));
                    clipped.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
            }
        }
    }
}

fn draw_dashed_segment(painter: &Painter, a: Pos2, b: Pos2, dash: f32, gap: f32, stroke: Stroke) {
    let delta = b - a;
    let len = delta.length();
    if len <= 1.0 { return; }
    let dir = delta / len;
    let mut t = 0.0;
    while t < len {
        let t_end = (t + dash).min(len);
        painter.line_segment([a + dir * t, a + dir * t_end], stroke);
        t += dash + gap;
    }
}

/// Draws a subtle dashed viewport frame showing the fixed camera size (`stageWidth × stageHeight`)
/// centered at `(0, 0)` inside the room canvas (like GameMaker's room camera preview).
pub fn draw_camera_viewport_guide(
    painter: &Painter,
    vp_w: u32,
    vp_h: u32,
    center: Pos2,
    pan: Vec2,
    zoom: f32,
) {
    let (hw, hh) = (vp_w as f32 * 0.5, vp_h as f32 * 0.5);
    let r = Rect::from_min_max(
        world_to_screen(-hw, hh, center, pan, zoom),
        world_to_screen(hw, -hh, center, pan, zoom),
    );
    let stroke = Stroke::new(1.25_f32, Color32::from_rgba_unmultiplied(147, 197, 253, 145));
    draw_dashed_segment(painter, r.left_top(), r.right_top(), 8.0, 5.0, stroke);
    draw_dashed_segment(painter, r.right_top(), r.right_bottom(), 8.0, 5.0, stroke);
    draw_dashed_segment(painter, r.right_bottom(), r.left_bottom(), 8.0, 5.0, stroke);
    draw_dashed_segment(painter, r.left_bottom(), r.left_top(), 8.0, 5.0, stroke);
    painter.text(
        Pos2::new(r.left() + 6.0, r.top() + 5.0),
        Align2::LEFT_TOP,
        format!("Cámara {}×{}", vp_w, vp_h),
        FontId::monospace(10.0),
        Color32::from_rgba_unmultiplied(186, 218, 255, 190),
    );
}

