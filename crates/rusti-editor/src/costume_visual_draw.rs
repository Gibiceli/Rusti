use crate::editor_icons::{STUDIO_ACCENT, STUDIO_BG, STUDIO_GUIDE_AMBER, STUDIO_GUIDE_CYAN};
use eframe::egui::{self, Color32, Mesh, Painter, Pos2, Rect, Rounding, Shape, Stroke, TextureHandle, Vec2};
use rusti_player::animation::{compute_atlas_frame_quad_params, AtlasFrame};
use rusti_player::nineslice::NineSlice;

pub fn draw_dark_checkerboard(painter: &Painter, rect: Rect) {
    let (light, step) = (Color32::from_rgb(31, 34, 41), 16.0_f32);
    painter.rect_filled(rect, Rounding::ZERO, STUDIO_BG);
    let cols = (rect.width() / step).ceil() as usize;
    let rows = (rect.height() / step).ceil() as usize;
    for r in 0..rows {
        for c in 0..cols {
            if (r + c) % 2 == 0 {
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(rect.min.x + c as f32 * step, rect.min.y + r as f32 * step), Vec2::splat(step)),
                    Rounding::ZERO,
                    light,
                );
            }
        }
    }
}

pub fn draw_atlas_frame(painter: &Painter, tex: &TextureHandle, af: AtlasFrame, center: Pos2, z: f32, tint: Color32) {
    let tsz = tex.size_vec2();
    let p = compute_atlas_frame_quad_params(tsz.x, tsz.y, af);
    let (hw, hh) = (p.draw_size.0 * 0.5 * z, p.draw_size.1 * 0.5 * z);
    let cx = center.x + p.trim_offset_local.0 * z;
    let cy = center.y - p.trim_offset_local.1 * z;
    let corners = [
        Pos2::new(cx - hw, cy - hh),
        Pos2::new(cx + hw, cy - hh),
        Pos2::new(cx + hw, cy + hh),
        Pos2::new(cx - hw, cy + hh),
    ];
    let mut mesh = Mesh::with_texture(tex.id());
    for i in 0..4 {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: corners[i],
            uv: Pos2::new(p.uv_corners[i][0], p.uv_corners[i][1]),
            color: tint,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub fn draw_grid(painter: &Painter, sr: Rect, w: f32, h: f32, step: f32, z: f32) {
    let st = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 24));
    let mut x = step;
    while x < w {
        let sx = sr.left() + x * z;
        painter.line_segment([Pos2::new(sx, sr.top()), Pos2::new(sx, sr.bottom())], st);
        x += step;
    }
    let mut y = step;
    while y < h {
        let sy = sr.top() + y * z;
        painter.line_segment([Pos2::new(sr.left(), sy), Pos2::new(sr.right(), sy)], st);
        y += step;
    }
}

pub fn draw_hitbox_overlay(painter: &Painter, piv: Pos2, hb: &rusti_player::HitboxConfig, z: f32) {
    if hb.shape == "none" { return; }
    let hc = Pos2::new(piv.x + hb.offset_x * z, piv.y - hb.offset_y * z);
    let fill = Color32::from_rgba_unmultiplied(239, 68, 68, 56);
    let st = Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(248, 113, 113, 225));
    match hb.shape.as_str() {
        "circle" => { painter.circle(hc, hb.radius * z, fill, st); }
        "capsule" => {
            let hr = Rect::from_center_size(hc, Vec2::new(hb.width * z, hb.height * z));
            painter.rect(hr, Rounding::same(hr.width().min(hr.height()) * 0.5), fill, st);
        }
        _ => { painter.rect(Rect::from_center_size(hc, Vec2::new(hb.width * z, hb.height * z)), Rounding::ZERO, fill, st); }
    }
}

pub fn draw_nineslice_guides(painter: &Painter, sr: Rect, ns: NineSlice, z: f32, editable: bool) {
    let col = if editable { STUDIO_GUIDE_CYAN } else { STUDIO_GUIDE_CYAN.gamma_multiply(0.65) };
    let st = Stroke::new(if editable { 1.5_f32 } else { 1.0_f32 }, col);
    let (xl, xr, yt, yb) = (sr.left() + ns.l * z, sr.right() - ns.r * z, sr.top() + ns.t * z, sr.bottom() - ns.b * z);
    painter.line_segment([Pos2::new(xl, sr.top() - 8.0), Pos2::new(xl, sr.bottom() + 8.0)], st);
    painter.line_segment([Pos2::new(xr, sr.top() - 8.0), Pos2::new(xr, sr.bottom() + 8.0)], st);
    painter.line_segment([Pos2::new(sr.left() - 8.0, yt), Pos2::new(sr.right() + 8.0, yt)], st);
    painter.line_segment([Pos2::new(sr.left() - 8.0, yb), Pos2::new(sr.right() + 8.0, yb)], st);
    if editable {
        for hp in [
            Pos2::new(xl, sr.center().y),
            Pos2::new(xr, sr.center().y),
            Pos2::new(sr.center().x, yt),
            Pos2::new(sr.center().x, yb),
        ] {
            painter.rect(Rect::from_center_size(hp, Vec2::splat(8.0)), Rounding::same(1.5), STUDIO_BG, Stroke::new(1.5_f32, col));
        }
    }
}

pub fn draw_pivot_crosshair(painter: &Painter, piv: Pos2, active: bool) {
    let col = if active { STUDIO_GUIDE_AMBER } else { Color32::from_rgb(229, 231, 235) };
    painter.circle(piv, if active { 6.5 } else { 5.0 }, STUDIO_ACCENT.gamma_multiply(0.18), Stroke::new(1.5_f32, col));
    painter.line_segment([Pos2::new(piv.x - 11.0, piv.y), Pos2::new(piv.x + 11.0, piv.y)], Stroke::new(1.3_f32, col));
    painter.line_segment([Pos2::new(piv.x, piv.y - 11.0), Pos2::new(piv.x, piv.y + 11.0)], Stroke::new(1.3_f32, col));
    painter.circle_filled(piv, 2.0, col);
}

