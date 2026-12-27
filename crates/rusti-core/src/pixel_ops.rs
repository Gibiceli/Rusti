//! Pure-Rust straight-RGBA8 compositing and exact brush/line/rect geometry helpers.

use crate::pixel_doc::{BrushShape, MAX_PIXEL_CANVAS_DIM};

pub const MAX_BRUSH_SIZE: u32 = 16;

/// Exact Porter-Duff Source-Over compositing in straight (unmultiplied) RGBA8.
#[inline]
pub fn blend_pixel_over(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    if src[3] == 255 {
        return src;
    }
    if src[3] == 0 {
        return dst;
    }
    let sa = src[3] as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    let inv = 1.0 - sa;
    let out_a = sa + da * inv;
    if out_a <= 0.0 {
        return [0, 0, 0, 0];
    }
    let ch = |sc: u8, dc: u8| -> u8 {
        ((sc as f32 * sa + dc as f32 * da * inv) / out_a)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        ch(src[0], dst[0]),
        ch(src[1], dst[1]),
        ch(src[2], dst[2]),
        (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Returns inclusive `(x0, y0, x1, y1)` footprint for an exact brush diameter `size` in `1..=16`.
#[inline]
pub fn brush_footprint_bounds(cx: i32, cy: i32, size: u32) -> (i64, i64, i64, i64) {
    let s = size.clamp(1, MAX_BRUSH_SIZE) as i64;
    let half = (s - 1) / 2;
    let (x0, y0) = (cx as i64 - half, cy as i64 - half);
    (x0, y0, x0 + s - 1, y0 + s - 1)
}

/// Tests whether doubled offset `(dx2, dy2)` belongs to exact diameter `size` brush.
#[inline]
pub fn brush_covers_offset(dx2: i64, dy2: i64, size: u32, shape: BrushShape) -> bool {
    let s = size.clamp(1, MAX_BRUSH_SIZE) as i64;
    if shape == BrushShape::Square || s <= 2 {
        return true;
    }
    dx2 * dx2 + dy2 * dy2 <= s * (s - 1)
}

/// Calls `f(x, y)` for every pixel covered by a brush of exact diameter `size` (`1..=16`).
pub fn for_each_brush_pixel(cx: i32, cy: i32, size: u32, shape: BrushShape, mut f: impl FnMut(i64, i64)) {
    let s = size.clamp(1, MAX_BRUSH_SIZE);
    if s == 1 {
        f(cx as i64, cy as i64);
        return;
    }
    let (x0, y0, x1, y1) = brush_footprint_bounds(cx, cy, s);
    let (sum_x, sum_y) = (x0 + x1, y0 + y1);
    for py in y0..=y1 {
        let dy2 = 2 * py - sum_y;
        for px in x0..=x1 {
            if brush_covers_offset(2 * px - sum_x, dy2, s, shape) {
                f(px, py);
            }
        }
    }
}

/// Calls `f(x, y)` along a Bresenham integer segment `(x0, y0) -> (x1, y1)`.
pub fn for_each_bresenham_point(x0: i64, y0: i64, x1: i64, y1: i64, mut f: impl FnMut(i64, i64)) {
    let (mut x, mut y) = (x0, y0);
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        f(x, y);
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Calls `f(x, y)` for every pixel on the inward border of `[min_x..=max_x, min_y..=max_y]`.
#[allow(clippy::too_many_arguments)]
pub fn for_each_rect_outline_pixel(
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    thickness: u32,
    min_bound: (i64, i64),
    max_bound: (i64, i64),
    mut f: impl FnMut(i64, i64),
) {
    let (min_x, max_x) = ((x0.min(x1)) as i64, (x0.max(x1)) as i64);
    let (min_y, max_y) = ((y0.min(y1)) as i64, (y0.max(y1)) as i64);
    let t = thickness.max(1) as i64;
    let cx0 = min_x.max(min_bound.0);
    let cx1 = max_x.min(max_bound.0);
    let cy0 = min_y.max(min_bound.1);
    let cy1 = max_y.min(max_bound.1);
    if cx0 > cx1 || cy0 > cy1 {
        return;
    }
    for y in cy0..=cy1 {
        let on_y = y < min_y + t || y > max_y - t;
        for x in cx0..=cx1 {
            if on_y || x < min_x + t || x > max_x - t {
                f(x, y);
            }
        }
    }
}

/// Liang-Barsky clip ensuring `draw_line` stays bounded and overflow-free for extreme coordinates.
pub(crate) fn clip_segment(
    x0: f64, y0: f64, x1: f64, y1: f64,
    min_x: f64, min_y: f64, max_x: f64, max_y: f64,
) -> Option<(f64, f64, f64, f64)> {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [(-dx, x0 - min_x), (dx, max_x - x0), (-dy, y0 - min_y), (dy, max_y - y0)] {
        if p == 0.0 {
            if q < 0.0 { return None; }
        } else {
            let t = q / p;
            if p < 0.0 { if t > t1 { return None; } if t > t0 { t0 = t; } }
            else { if t < t0 { return None; } if t < t1 { t1 = t; } }
        }
    }
    Some((x0 + t0 * dx, y0 + t0 * dy, x0 + t1 * dx, y0 + t1 * dy))
}

pub(crate) fn clamp_dim(v: u32) -> u32 {
    v.clamp(1, MAX_PIXEL_CANVAS_DIM)
}

