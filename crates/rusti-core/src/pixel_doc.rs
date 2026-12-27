//! Pure-Rust RGBA8 pixel canvas for pixel-art editing mode.

use crate::svg_doc::Rgba8;

#[path = "pixel_ops.rs"]
mod ops;
pub use ops::{
    blend_pixel_over, brush_covers_offset, brush_footprint_bounds, for_each_bresenham_point,
    for_each_brush_pixel, for_each_rect_outline_pixel, MAX_BRUSH_SIZE,
};
use ops::{clamp_dim, clip_segment};

pub const MAX_PIXEL_CANVAS_DIM: u32 = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushShape {
    Circle,
    Square,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PixelCanvas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl PixelCanvas {
    pub fn new(width: u32, height: u32) -> Self {
        let (w, h) = (clamp_dim(width), clamp_dim(height));
        Self { width: w, height: h, pixels: vec![0; (w as usize) * (h as usize) * 4] }
    }

    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, String> {
        if width == 0 || height == 0 || width > MAX_PIXEL_CANVAS_DIM || height > MAX_PIXEL_CANVAS_DIM {
            return Err(format!("Dimensiones invalidas: {width}x{height} (rango 1..={MAX_PIXEL_CANVAS_DIM})"));
        }
        let expected = (width as usize) * (height as usize) * 4;
        if pixels.len() != expected {
            return Err(format!("Tamano RGBA inesperado: {} (esperado {expected})", pixels.len()));
        }
        Ok(Self { width, height, pixels })
    }

    #[inline]
    fn idx(&self, x: u32, y: u32) -> Option<usize> {
        if x < self.width && y < self.height {
            Some(((y as usize) * (self.width as usize) + (x as usize)) * 4)
        } else {
            None
        }
    }

    pub fn get_pixel(&self, x: u32, y: u32) -> Option<Rgba8> {
        let i = self.idx(x, y)?;
        Some(Rgba8::new(self.pixels[i], self.pixels[i + 1], self.pixels[i + 2], self.pixels[i + 3]))
    }

    pub fn set_pixel(&mut self, x: u32, y: u32, color: Rgba8) -> bool {
        let Some(i) = self.idx(x, y) else { return false };
        self.pixels[i..i + 4].copy_from_slice(&[color.r, color.g, color.b, color.a]);
        true
    }

    /// `a == 0` clears to `[0,0,0,0]`, `0 < a < 255` with `blend` composites Source-Over, `a == 255` overwrites.
    pub fn apply_pixel(&mut self, x: u32, y: u32, color: Rgba8, blend: bool) -> bool {
        let Some(i) = self.idx(x, y) else { return false };
        let out = if color.a == 0 {
            [0, 0, 0, 0]
        } else if blend && color.a < 255 {
            let dst = [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2], self.pixels[i + 3]];
            blend_pixel_over(dst, [color.r, color.g, color.b, color.a])
        } else {
            [color.r, color.g, color.b, color.a]
        };
        self.pixels[i..i + 4].copy_from_slice(&out);
        true
    }

    pub fn clear(&mut self, color: Rgba8) {
        for px in self.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[color.r, color.g, color.b, color.a]);
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: u32, h: u32, color: Rgba8) {
        self.fill_rect_mode(x, y, w, h, color, true);
    }

    pub fn fill_rect_mode(&mut self, x: i32, y: i32, w: u32, h: u32, color: Rgba8, blend: bool) {
        if w == 0 || h == 0 { return; }
        let x0 = (x as i64).clamp(0, self.width as i64) as u32;
        let y0 = (y as i64).clamp(0, self.height as i64) as u32;
        let x_end = (x as i64 + w as i64).clamp(0, self.width as i64) as u32;
        let y_end = (y as i64 + h as i64).clamp(0, self.height as i64) as u32;
        for py in y0..y_end {
            for px in x0..x_end { let _ = self.apply_pixel(px, py, color, blend); }
        }
    }

    /// Inward-aligned rectangular outline with exact thickness `>= 1` and exact outer bounds.
    pub fn draw_rect_outline(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, thickness: u32, color: Rgba8) {
        self.draw_rect_outline_mode(x0, y0, x1, y1, thickness, color, true);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_rect_outline_mode(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, thickness: u32, color: Rgba8, blend: bool) {
        let (w, h) = (self.width as i64, self.height as i64);
        let mut hits = Vec::new();
        for_each_rect_outline_pixel(x0, y0, x1, y1, thickness, (0, 0), (w - 1, h - 1), |px, py| {
            hits.push((px as u32, py as u32));
        });
        for (px, py) in hits { let _ = self.apply_pixel(px, py, color, blend); }
    }

    /// Stamps a brush of exact diameter `size` (`1..=16`) centered at `(cx, cy)`.
    pub fn paint_brush(&mut self, cx: i32, cy: i32, size: u32, color: Rgba8, shape: BrushShape) {
        self.paint_brush_mode(cx, cy, size, color, shape, true);
    }

    pub fn paint_brush_mode(&mut self, cx: i32, cy: i32, size: u32, color: Rgba8, shape: BrushShape, blend: bool) {
        let (w, h) = (self.width as i64, self.height as i64);
        let mut hits = Vec::new();
        for_each_brush_pixel(cx, cy, size, shape, |px, py| {
            if px >= 0 && py >= 0 && px < w && py < h { hits.push((px as u32, py as u32)); }
        });
        for (px, py) in hits { let _ = self.apply_pixel(px, py, color, blend); }
    }

    pub fn erase_brush(&mut self, cx: i32, cy: i32, size: u32, shape: BrushShape) {
        self.paint_brush_mode(cx, cy, size, Rgba8::TRANSPARENT, shape, false);
    }

    /// Bresenham line stamped with exact brush diameter `size` (`1..=16`); translucent strokes blend once per pixel.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, size: u32, color: Rgba8, shape: BrushShape) {
        self.draw_line_mode(x0, y0, x1, y1, size, color, shape, true);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_line_mode(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, size: u32, color: Rgba8, shape: BrushShape, blend: bool) {
        let s = size.clamp(1, MAX_BRUSH_SIZE);
        let pad = s as f64;
        let (w, h) = (self.width as i64, self.height as i64);
        let Some((sx0, sy0, sx1, sy1)) = clip_segment(
            x0 as f64, y0 as f64, x1 as f64, y1 as f64,
            -pad, -pad, (w - 1) as f64 + pad, (h - 1) as f64 + pad,
        ) else { return };
        let use_mask = blend && color.a > 0 && color.a < 255;
        let mut mask = if use_mask { vec![false; (self.width as usize) * (self.height as usize)] } else { Vec::new() };
        let (mut hits, width_usize) = (Vec::new(), self.width as usize);
        for_each_bresenham_point(sx0.round() as i64, sy0.round() as i64, sx1.round() as i64, sy1.round() as i64, |x, y| {
            for_each_brush_pixel(x as i32, y as i32, s, shape, |px, py| {
                if px >= 0 && py >= 0 && px < w && py < h {
                    if use_mask {
                        let idx = (py as usize) * width_usize + (px as usize);
                        if !mask[idx] { mask[idx] = true; hits.push((px as u32, py as u32)); }
                    } else { hits.push((px as u32, py as u32)); }
                }
            });
        });
        for (px, py) in hits { let _ = self.apply_pixel(px, py, color, blend); }
    }

    /// Iterative 4-neighbor flood fill: treats all `a == 0` pixels as equal, clears when `a == 0`,
    /// blends Source-Over when `0 < a < 255`, and visits every pixel at most once.
    pub fn flood_fill(&mut self, start_x: u32, start_y: u32, fill_color: Rgba8) -> usize {
        let Some(target) = self.get_pixel(start_x, start_y) else { return 0 };
        if fill_color.a == 255 && target == fill_color { return 0; }
        let w = self.width as usize;
        let mut visited = vec![false; w * (self.height as usize)];
        visited[(start_y as usize) * w + (start_x as usize)] = true;
        let (mut stack, mut changed) = (vec![(start_x, start_y)], 0usize);
        while let Some((x, y)) = stack.pop() {
            if let Some(cur) = self.get_pixel(x, y) {
                let next = if fill_color.a == 0 {
                    Rgba8::TRANSPARENT
                } else if fill_color.a < 255 {
                    let b = blend_pixel_over([cur.r, cur.g, cur.b, cur.a], [fill_color.r, fill_color.g, fill_color.b, fill_color.a]);
                    Rgba8::new(b[0], b[1], b[2], b[3])
                } else { fill_color };
                if next != cur { let _ = self.set_pixel(x, y, next); changed += 1; }
            }
            for (nx, ny) in [
                (x > 0).then(|| (x - 1, y)), (x + 1 < self.width).then_some((x + 1, y)),
                (y > 0).then(|| (x, y - 1)), (y + 1 < self.height).then_some((x, y + 1)),
            ].into_iter().flatten() {
                let idx = (ny as usize) * w + (nx as usize);
                if visited[idx] { continue; }
                if let Some(np) = self.get_pixel(nx, ny) {
                    if if target.a == 0 { np.a == 0 } else { np == target } {
                        visited[idx] = true; stack.push((nx, ny));
                    }
                }
            }
        }
        changed
    }

    /// Resizes the canvas (clamped `1..=1024`) preserving top-left overlapping pixels.
    pub fn resize_canvas(&mut self, new_w: u32, new_h: u32) {
        let (nw, nh) = (clamp_dim(new_w), clamp_dim(new_h));
        if nw == self.width && nh == self.height { return; }
        let mut next = vec![0u8; (nw as usize) * (nh as usize) * 4];
        let (copy_w, copy_h) = (self.width.min(nw) as usize, self.height.min(nh) as usize);
        let (src_stride, dst_stride, row_bytes) = ((self.width as usize) * 4, (nw as usize) * 4, copy_w * 4);
        for row in 0..copy_h {
            let (s0, d0) = (row * src_stride, row * dst_stride);
            next[d0..d0 + row_bytes].copy_from_slice(&self.pixels[s0..s0 + row_bytes]);
        }
        self.width = nw; self.height = nh; self.pixels = next;
    }
}
