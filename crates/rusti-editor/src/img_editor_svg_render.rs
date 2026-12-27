//! Painter rendering, selection bounding box handles, and coordinate helpers for `img_editor_svg.rs`.

use crate::sprite_studio_theme::ACCENT;
use eframe::egui::{Color32, Painter, Pos2, Rect, Rounding, Shape, Stroke, Vec2};
use rusti_core::svg_doc::{PathCmd, Rgba8, SvgDocument, SvgShape, SvgShapeKind};
use rusti_core::svg_ops::shape_bounds;
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvgHandle {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

#[inline]
pub fn rgba_to_c32(c: Rgba8, opacity: f32) -> Color32 {
    let a = ((c.a as f32) * opacity.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, a)
}

#[inline]
pub fn doc_to_screen(sr: Rect, zoom: f32, x: f32, y: f32) -> Pos2 {
    Pos2::new(sr.left() + x * zoom, sr.top() + y * zoom)
}

#[inline]
pub fn screen_to_doc(sr: Rect, zoom: f32, p: Pos2) -> (f32, f32) {
    let z = zoom.max(0.01);
    ((p.x - sr.left()) / z, (p.y - sr.top()) / z)
}

pub fn render_svg_document(painter: &Painter, doc: &SvgDocument, sr: Rect, zoom: f32) {
    for layer in &doc.layers {
        if !layer.visible {
            continue;
        }
        for shape in &layer.shapes {
            if shape.visible {
                render_svg_shape(painter, shape, sr, zoom);
            }
        }
    }
}

pub fn render_svg_shape(painter: &Painter, shape: &SvgShape, sr: Rect, zoom: f32) {
    let tf = &shape.transform;
    let map_pt = |x: f32, y: f32| {
        let (tx, ty) = tf.apply_point(x, y);
        doc_to_screen(sr, zoom, tx, ty)
    };
    let fill = shape.style.fill.map(|c| rgba_to_c32(c, shape.style.opacity));
    let stroke = shape.style.stroke.map(|c| {
        let w = (shape.style.stroke_width * zoom * tf.sx.abs().max(tf.sy.abs()).max(0.25)).max(1.0);
        Stroke::new(w, rgba_to_c32(c, shape.style.opacity))
    });

    match &shape.kind {
        SvgShapeKind::Rect { x, y, w, h, rx } => {
            let (x0, y0, x1, y1) = (*x, *y, *x + *w, *y + *h);
            let pts = if *rx > 0.05 {
                sample_rounded_rect(x0, y0, x1, y1, *rx)
            } else {
                vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            };
            let spts: Vec<Pos2> = pts.into_iter().map(|(px, py)| map_pt(px, py)).collect();
            draw_poly(painter, spts, true, fill, stroke);
        }
        SvgShapeKind::Ellipse { cx, cy, rx, ry } => {
            let segs = 40usize;
            let spts: Vec<Pos2> = (0..segs)
                .map(|i| {
                    let a = (i as f32 / segs as f32) * TAU;
                    map_pt(cx + a.cos() * rx, cy + a.sin() * ry)
                })
                .collect();
            draw_poly(painter, spts, true, fill, stroke);
        }
        SvgShapeKind::Line { x1, y1, x2, y2 } => {
            let st = stroke.unwrap_or_else(|| {
                let col = shape.style.fill.map(|c| rgba_to_c32(c, shape.style.opacity)).unwrap_or(Color32::WHITE);
                Stroke::new((shape.style.stroke_width * zoom).max(1.0), col)
            });
            painter.line_segment([map_pt(*x1, *y1), map_pt(*x2, *y2)], st);
        }
        SvgShapeKind::Path { commands } => {
            for (sub, closed) in flatten_path_subpaths(commands) {
                if sub.is_empty() { continue; }
                let spts: Vec<Pos2> = sub.into_iter().map(|(px, py)| map_pt(px, py)).collect();
                draw_poly(painter, spts, closed, fill, stroke);
            }
        }
    }
}

fn draw_poly(painter: &Painter, pts: Vec<Pos2>, closed: bool, fill: Option<Color32>, stroke: Option<Stroke>) {
    if pts.len() < 2 {
        return;
    }
    if let Some(f) = fill {
        if pts.len() >= 3 {
            painter.add(Shape::convex_polygon(pts.clone(), f, Stroke::NONE));
        }
    }
    if let Some(st) = stroke {
        if closed {
            painter.add(Shape::closed_line(pts, st));
        } else {
            painter.add(Shape::line(pts, st));
        }
    }
}

fn sample_rounded_rect(x0: f32, y0: f32, x1: f32, y1: f32, rx: f32) -> Vec<(f32, f32)> {
    let (lx, hx) = (x0.min(x1), x0.max(x1));
    let (ly, hy) = (y0.min(y1), y0.max(y1));
    let r = rx.clamp(0.0, ((hx - lx) * 0.5).min((hy - ly) * 0.5));
    let mut pts = Vec::with_capacity(20);
    let corners = [
        (hx - r, ly + r, -std::f32::consts::FRAC_PI_2, 0.0),
        (hx - r, hy - r, 0.0, std::f32::consts::FRAC_PI_2),
        (lx + r, hy - r, std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (lx + r, ly + r, std::f32::consts::PI, std::f32::consts::PI * 1.5),
    ];
    for (cx, cy, a0, a1) in corners {
        for i in 0..=4 {
            let a = a0 + (a1 - a0) * (i as f32 / 4.0);
            pts.push((cx + a.cos() * r, cy + a.sin() * r));
        }
    }
    pts
}

fn flatten_path_subpaths(cmds: &[PathCmd]) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut out = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    for &cmd in cmds {
        match cmd {
            PathCmd::MoveTo(x, y) => {
                if !cur.is_empty() { out.push((std::mem::take(&mut cur), false)); }
                cur.push((x, y)); cx = x; cy = y;
            }
            PathCmd::LineTo(x, y) => { cur.push((x, y)); cx = x; cy = y; }
            PathCmd::QuadTo(qx, qy, x, y) => {
                for i in 1..=10 {
                    let t = i as f32 / 10.0;
                    let mt = 1.0 - t;
                    cur.push((mt * mt * cx + 2.0 * mt * t * qx + t * t * x, mt * mt * cy + 2.0 * mt * t * qy + t * t * y));
                }
                cx = x; cy = y;
            }
            PathCmd::CubicTo(ax, ay, bx, by, x, y) => {
                for i in 1..=14 {
                    let t = i as f32 / 14.0;
                    let mt = 1.0 - t;
                    cur.push((
                        mt * mt * mt * cx + 3.0 * mt * mt * t * ax + 3.0 * mt * t * t * bx + t * t * t * x,
                        mt * mt * mt * cy + 3.0 * mt * mt * t * ay + 3.0 * mt * t * t * by + t * t * t * y,
                    ));
                }
                cx = x; cy = y;
            }
            PathCmd::Close => {
                if !cur.is_empty() { out.push((std::mem::take(&mut cur), true)); }
            }
        }
    }
    if !cur.is_empty() { out.push((cur, false)); }
    out
}

pub fn selection_screen_rect(shape: &SvgShape, sr: Rect, zoom: f32) -> Option<Rect> {
    let (x0, y0, x1, y1) = shape_bounds(shape)?;
    Some(Rect::from_min_max(doc_to_screen(sr, zoom, x0, y0), doc_to_screen(sr, zoom, x1, y1)))
}

pub fn handle_positions(r: Rect) -> [(SvgHandle, Pos2); 4] {
    [
        (SvgHandle::TopLeft, r.left_top()),
        (SvgHandle::TopRight, r.right_top()),
        (SvgHandle::BottomRight, r.right_bottom()),
        (SvgHandle::BottomLeft, r.left_bottom()),
    ]
}

pub fn pick_handle(r: Rect, pos: Pos2) -> Option<SvgHandle> {
    handle_positions(r)
        .into_iter()
        .find(|(_, hp)| (*hp - pos).length() <= 8.5)
        .map(|(h, _)| h)
}

pub fn draw_selection_overlay(painter: &Painter, r: Rect) {
    painter.rect_stroke(r, Rounding::ZERO, Stroke::new(1.5_f32, ACCENT));
    for (_, hp) in handle_positions(r) {
        painter.rect(
            Rect::from_center_size(hp, Vec2::splat(8.0)),
            Rounding::same(2.0),
            Color32::WHITE,
            Stroke::new(1.4_f32, ACCENT),
        );
    }
}

