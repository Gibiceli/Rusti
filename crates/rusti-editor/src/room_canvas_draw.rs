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
    view_rect: Rect,
    rw: f32,
    rh: f32,
    center: Pos2,
    pan: Vec2,
    zoom: f32,
    step: f32,
) {
    let s = step.max(4.0);
    // Avoid ultra-dense moiré when zoomed far out on huge levels by doubling visual step.
    let mut draw_s = s;
    while draw_s * zoom < 8.0 && draw_s < 4096.0 {
        draw_s *= 2.0;
    }
    let col = Color32::from_white_alpha(26);
    let axis_col = Color32::from_rgba_unmultiplied(120, 170, 240, 68);
    let (hw, hh) = (rw * 0.5, rh * 0.5);
    let vis = room_rect.intersect(view_rect);
    if !vis.is_positive() { return; }
    let inv = 1.0 / zoom.max(0.01);
    let wx_min = ((vis.left() - center.x - pan.x) * inv).max(-hw);
    let wx_max = ((vis.right() - center.x - pan.x) * inv).min(hw);
    let wy_min = (-(vis.bottom() - center.y - pan.y) * inv).max(-hh);
    let wy_max = (-(vis.top() - center.y - pan.y) * inv).min(hh);
    let mut x = (wx_min / draw_s).floor() * draw_s;
    let mut y = (wy_min / draw_s).floor() * draw_s;
    let clip = painter.with_clip_rect(vis);
    let mut guard = 0;
    while x <= wx_max + draw_s && guard < 1024 {
        let sx = world_to_screen(x, 0.0, center, pan, zoom).x;
        let st = if x.abs() < 0.01 { Stroke::new(1.2_f32, axis_col) } else { Stroke::new(1.0_f32, col) };
        clip.line_segment([Pos2::new(sx, vis.top()), Pos2::new(sx, vis.bottom())], st);
        x += draw_s;
        guard += 1;
    }
    guard = 0;
    while y <= wy_max + draw_s && guard < 1024 {
        let sy = world_to_screen(0.0, y, center, pan, zoom).y;
        let st = if y.abs() < 0.01 { Stroke::new(1.2_f32, axis_col) } else { Stroke::new(1.0_f32, col) };
        clip.line_segment([Pos2::new(vis.left(), sy), Pos2::new(vis.right(), sy)], st);
        y += draw_s;
        guard += 1;
    }
    if wx_min <= 0.0 && wx_max >= 0.0 {
        let sx = world_to_screen(0.0, 0.0, center, pan, zoom).x;
        clip.line_segment([Pos2::new(sx, vis.top()), Pos2::new(sx, vis.bottom())], Stroke::new(1.2_f32, axis_col));
    }
    if wy_min <= 0.0 && wy_max >= 0.0 {
        let sy = world_to_screen(0.0, 0.0, center, pan, zoom).y;
        clip.line_segment([Pos2::new(vis.left(), sy), Pos2::new(vis.right(), sy)], Stroke::new(1.2_f32, axis_col));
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

/// Checks whether placing an object at `(wx, wy)` on the active layer overlaps an existing item.
/// Touching edges are allowed (0.5 px tolerance), while stacking on top of another object is rejected.
#[allow(clippy::too_many_arguments)]
pub fn is_placement_occupied(
    room: &RoomDef,
    layer_idx: usize,
    wx: f32,
    wy: f32,
    candidate_rect: Option<Rect>,
    project: &RustiProject,
    templates: &[ObjectTemplate],
    tex_cache: &RoomTexCache,
    center: Pos2,
    pan: Vec2,
    zoom: f32,
) -> bool {
    let Some(layer) = room.layers.get(layer_idx) else { return false };
    let overlaps = |existing_x: f32, existing_y: f32, existing_rect: Option<Rect>| -> bool {
        if (existing_x - wx).abs() < 0.5 && (existing_y - wy).abs() < 0.5 {
            return true;
        }
        if let (Some(a), Some(b)) = (candidate_rect, existing_rect) {
            let sa = a.shrink(1.0);
            let sb = b.shrink(1.0);
            if sa.is_positive() && sb.is_positive() && sa.intersects(sb) {
                return true;
            }
        }
        false
    };
    match &layer.kind {
        RoomLayerKind::Instances { items } => items.iter().any(|it| {
            let er = resolve_instance_visual(it, project, tex_cache, center, pan, zoom)
                .map(|(_, q, _)| quad_bounding_rect(q))
                .or_else(|| Some(invisible_instance_rect(it, center, pan, zoom)));
            overlaps(it.x, it.y, er)
        }),
        RoomLayerKind::Assets { items } => items.iter().any(|it| {
            let er = resolve_asset_visual(it, templates, tex_cache, center, pan, zoom)
                .map(|(_, q, _)| quad_bounding_rect(q));
            overlaps(it.x, it.y, er)
        }),
        _ => false,
    }
}

pub fn draw_snap_cell_highlight(
    painter: &Painter,
    gx: f32,
    gy: f32,
    step: f32,
    occupied: bool,
    center: Pos2,
    pan: Vec2,
    zoom: f32,
) {
    let s = step.max(4.0);
    let r = Rect::from_min_max(
        world_to_screen(gx, gy + s, center, pan, zoom),
        world_to_screen(gx + s, gy, center, pan, zoom),
    );
    let (fill, border) = if occupied {
        (Color32::from_rgba_unmultiplied(239, 68, 68, 38), Color32::from_rgba_unmultiplied(248, 113, 113, 210))
    } else {
        (Color32::from_rgba_unmultiplied(0, 191, 165, 28), Color32::from_rgba_unmultiplied(104, 240, 224, 190))
    };
    painter.rect(r, Rounding::ZERO, fill, Stroke::new(1.3_f32, border));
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

