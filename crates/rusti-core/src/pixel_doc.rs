//! Pure-Rust RGBA8 pixel canvas for pixel-art editing mode.

use crate::svg_doc::Rgba8;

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
        let w = width.clamp(1, MAX_PIXEL_CANVAS_DIM);
        let h = height.clamp(1, MAX_PIXEL_CANVAS_DIM);
        let len = (w as usize) * (h as usize) * 4;
        Self { width: w, height: h, pixels: vec![0; len] }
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
        let Some(i) = self.idx(x, y) else {
            return false;
        };
        self.pixels[i] = color.r;
        self.pixels[i + 1] = color.g;
        self.pixels[i + 2] = color.b;
        self.pixels[i + 3] = color.a;
        true
    }

    pub fn clear(&mut self, color: Rgba8) {
        for px in self.pixels.chunks_exact_mut(4) {
            px[0] = color.r;
            px[1] = color.g;
            px[2] = color.b;
            px[3] = color.a;
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: u32, h: u32, color: Rgba8) {
        if w == 0 || h == 0 {
            return;
        }
        let x0 = x.max(0) as u32;
        let y0 = y.max(0) as u32;
        let x1 = x.saturating_add(w as i32).max(0) as u32;
        let y1 = y.saturating_add(h as i32).max(0) as u32;
        let x_end = x1.min(self.width);
        let y_end = y1.min(self.height);
        for py in y0..y_end {
            for px in x0..x_end {
                let _ = self.set_pixel(px, py, color);
            }
        }
    }

    pub fn paint_brush(&mut self, cx: i32, cy: i32, radius: u32, color: Rgba8, shape: BrushShape) {
        let r = radius as i32;
        if r == 0 {
            if cx >= 0 && cy >= 0 {
                let _ = self.set_pixel(cx as u32, cy as u32, color);
            }
            return;
        }
        let r_sq = r * r;
        for dy in -r..=r {
            for dx in -r..=r {
                if shape == BrushShape::Circle && dx * dx + dy * dy > r_sq {
                    continue;
                }
                let px = cx + dx;
                let py = cy + dy;
                if px >= 0 && py >= 0 {
                    let _ = self.set_pixel(px as u32, py as u32, color);
                }
            }
        }
    }

    pub fn erase_brush(&mut self, cx: i32, cy: i32, radius: u32, shape: BrushShape) {
        self.paint_brush(cx, cy, radius, Rgba8::TRANSPARENT, shape);
    }

    /// Bresenham line drawing stamped with the given brush radius and shape.
    pub fn draw_line(
        &mut self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        radius: u32,
        color: Rgba8,
        shape: BrushShape,
    ) {
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let mut x = x0;
        let mut y = y0;
        loop {
            self.paint_brush(x, y, radius, color, shape);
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

    /// Iterative 4-neighbor flood fill (never recursive, exits early if target == fill).
    pub fn flood_fill(&mut self, start_x: u32, start_y: u32, fill_color: Rgba8) -> usize {
        let Some(target) = self.get_pixel(start_x, start_y) else {
            return 0;
        };
        if target == fill_color {
            return 0;
        }
        let mut stack = vec![(start_x, start_y)];
        let mut changed = 0usize;
        while let Some((x, y)) = stack.pop() {
            if self.get_pixel(x, y) != Some(target) {
                continue;
            }
            let _ = self.set_pixel(x, y, fill_color);
            changed += 1;
            if x > 0 {
                stack.push((x - 1, y));
            }
            if x + 1 < self.width {
                stack.push((x + 1, y));
            }
            if y > 0 {
                stack.push((x, y - 1));
            }
            if y + 1 < self.height {
                stack.push((x, y + 1));
            }
        }
        changed
    }

    /// Resizes the canvas (clamped `1..=1024`) preserving top-left overlapping pixels.
    pub fn resize_canvas(&mut self, new_w: u32, new_h: u32) {
        let nw = new_w.clamp(1, MAX_PIXEL_CANVAS_DIM);
        let nh = new_h.clamp(1, MAX_PIXEL_CANVAS_DIM);
        if nw == self.width && nh == self.height {
            return;
        }
        let mut next = vec![0u8; (nw as usize) * (nh as usize) * 4];
        let copy_w = self.width.min(nw) as usize;
        let copy_h = self.height.min(nh) as usize;
        let src_stride = (self.width as usize) * 4;
        let dst_stride = (nw as usize) * 4;
        let row_bytes = copy_w * 4;
        for row in 0..copy_h {
            let s0 = row * src_stride;
            let d0 = row * dst_stride;
            next[d0..d0 + row_bytes].copy_from_slice(&self.pixels[s0..s0 + row_bytes]);
        }
        self.width = nw;
        self.height = nh;
        self.pixels = next;
    }
}

