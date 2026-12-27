//! Integrated pixel-art editor mode backed by `rusti_core::pixel_doc::PixelCanvas`.

use crate::img_editor_pixel_ui::{
    draw_pixel_ghost, draw_pixel_overlays, show_pixel_props_panel, show_pixel_tools_panel,
};
use crate::sprite_studio_canvas::{
    draw_canvas_hint, draw_dark_checkerboard, draw_info_pill, SpriteStudioCanvas, MAX_DRAW_ZOOM,
};
use crate::sprite_studio_theme::{canvas_frame, PILL_BG};
use eframe::egui::{
    self, Color32, ColorImage, CursorIcon, Key, PointerButton, Pos2, Rect, Rounding, Sense, Stroke,
    TextureHandle, TextureOptions, Ui,
};
use rusti_core::pixel_doc::{
    blend_pixel_over, for_each_bresenham_point, for_each_brush_pixel, BrushShape, PixelCanvas,
};
use rusti_core::svg_doc::Rgba8;
use rusti_core::svg_ops::CanvasHistory;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PixelTool {
    #[default]
    Pencil,
    Eraser,
    Line,
    Rect,
    Bucket,
    Eyedropper,
}

pub const QUICK_PALETTE: [Rgba8; 16] = [
    Rgba8::new(18, 18, 22, 255),    Rgba8::new(72, 78, 92, 255),
    Rgba8::new(148, 156, 170, 255), Rgba8::new(248, 250, 252, 255),
    Rgba8::new(127, 29, 29, 255),   Rgba8::new(239, 68, 68, 255),
    Rgba8::new(249, 115, 22, 255),  Rgba8::new(250, 204, 21, 255),
    Rgba8::new(132, 204, 22, 255),  Rgba8::new(22, 163, 74, 255),
    Rgba8::new(6, 182, 212, 255),   Rgba8::new(59, 130, 246, 255),
    Rgba8::new(99, 102, 241, 255),  Rgba8::new(168, 85, 247, 255),
    Rgba8::new(236, 72, 153, 255),  Rgba8::new(146, 94, 58, 255),
];

pub struct PixelDrawState {
    pub canvas: PixelCanvas,
    pub history: CanvasHistory<PixelCanvas>,
    pub tool: PixelTool,
    pub color: Rgba8,
    pub brush_size: u32,
    pub mirror_x: bool,
    pub show_pixel_grid: bool,
    pub rect_filled: bool,
    pub resize_w: u32,
    pub resize_h: u32,
    stroke_before: Option<PixelCanvas>,
    stroke_mask: Vec<bool>,
    drag_start: Option<(i32, i32)>,
    drag_last: Option<(i32, i32)>,
    texture: Option<TextureHandle>,
    tex_dirty: bool,
}

#[inline]
pub fn mirror_x_coord(x: i32, width: u32) -> i32 {
    (width as i32 - 1) - x
}

#[inline]
fn mirror_brush_x(x: i32, width: u32, brush_size: u32) -> i32 {
    let mx = mirror_x_coord(x, width);
    if brush_size.clamp(1, 16) % 2 == 0 { mx - 1 } else { mx }
}

impl PixelDrawState {
    pub fn new(canvas: PixelCanvas) -> Self {
        let (w, h) = (canvas.width, canvas.height);
        Self {
            canvas, history: CanvasHistory::new(), tool: PixelTool::Pencil,
            color: Rgba8::new(59, 130, 246, 255), brush_size: 1, mirror_x: false,
            show_pixel_grid: true, rect_filled: false, resize_w: w, resize_h: h,
            stroke_before: None, stroke_mask: Vec::new(), drag_start: None, drag_last: None,
            texture: None, tex_dirty: true,
        }
    }

    pub fn color_rgba(&self) -> [u8; 4] {
        [self.color.r, self.color.g, self.color.b, self.color.a]
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.history.undo(&self.canvas) {
            self.canvas = prev; self.resize_w = self.canvas.width; self.resize_h = self.canvas.height;
            self.stroke_before = None; self.stroke_mask.clear(); self.drag_start = None; self.drag_last = None;
            self.tex_dirty = true; true
        } else { false }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.history.redo(&self.canvas) {
            self.canvas = next; self.resize_w = self.canvas.width; self.resize_h = self.canvas.height;
            self.stroke_before = None; self.stroke_mask.clear(); self.drag_start = None; self.drag_last = None;
            self.tex_dirty = true; true
        } else { false }
    }

    pub fn clear_canvas(&mut self) -> bool {
        let before = self.canvas.clone();
        self.canvas.clear(Rgba8::TRANSPARENT);
        if before != self.canvas { self.history.push_if_changed(before); self.tex_dirty = true; true } else { false }
    }

    pub fn apply_resize(&mut self) -> bool {
        let before = self.canvas.clone();
        self.canvas.resize_canvas(self.resize_w, self.resize_h);
        if before != self.canvas { self.history.push_if_changed(before); self.tex_dirty = true; true } else { false }
    }

    pub fn begin_stroke(&mut self) {
        if self.stroke_before.is_none() {
            self.stroke_before = Some(self.canvas.clone());
            self.stroke_mask = vec![false; (self.canvas.width as usize) * (self.canvas.height as usize)];
        }
    }

    pub fn apply_brush_segment(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, erase: bool) {
        let col = if erase { Rgba8::TRANSPARENT } else { self.color };
        let sz = self.brush_size.clamp(1, 16);
        self.stamp_segment(x0, y0, x1, y1, sz, col);
        if self.mirror_x {
            let mx0 = mirror_brush_x(x0, self.canvas.width, sz);
            let mx1 = mirror_brush_x(x1, self.canvas.width, sz);
            self.stamp_segment(mx0, y0, mx1, y1, sz, col);
        }
        self.tex_dirty = true;
    }

    fn stamp_segment(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, size: u32, col: Rgba8) {
        if col.a > 0 && col.a < 255 {
            if let Some(base) = self.stroke_before.as_ref() {
                let (w, h) = (self.canvas.width as i64, self.canvas.height as i64);
                let w_usize = self.canvas.width as usize;
                let expected = w_usize * (self.canvas.height as usize);
                if self.stroke_mask.len() != expected {
                    self.stroke_mask.resize(expected, false);
                }
                let src = [col.r, col.g, col.b, col.a];
                let mut touched = Vec::new();
                for_each_bresenham_point(x0 as i64, y0 as i64, x1 as i64, y1 as i64, |bx, by| {
                    for_each_brush_pixel(bx as i32, by as i32, size, BrushShape::Circle, |px, py| {
                        if px >= 0 && py >= 0 && px < w && py < h {
                            let idx = (py as usize) * w_usize + (px as usize);
                            if !self.stroke_mask[idx] {
                                self.stroke_mask[idx] = true;
                                touched.push((px as u32, py as u32));
                            }
                        }
                    });
                });
                for (px, py) in touched {
                    if let Some(dst) = base.get_pixel(px, py) {
                        let out = blend_pixel_over([dst.r, dst.g, dst.b, dst.a], src);
                        let _ = self.canvas.set_pixel(px, py, Rgba8::new(out[0], out[1], out[2], out[3]));
                    }
                }
                return;
            }
        }
        self.canvas.draw_line_mode(x0, y0, x1, y1, size, col, BrushShape::Circle, col.a > 0);
    }

    pub fn apply_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        self.stamp_rect_single(x0, y0, x1, y1);
        if self.mirror_x {
            self.stamp_rect_single(mirror_x_coord(x0, self.canvas.width), y0, mirror_x_coord(x1, self.canvas.width), y1);
        }
        self.tex_dirty = true;
    }

    fn stamp_rect_single(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let (lx, rx) = (x0.min(x1), x0.max(x1));
        let (ty, by) = (y0.min(y1), y0.max(y1));
        if self.rect_filled {
            self.canvas.fill_rect_mode(lx, ty, (rx - lx + 1).max(1) as u32, (by - ty + 1).max(1) as u32, self.color, true);
        } else {
            let t = self.brush_size.clamp(1, 16);
            self.canvas.draw_rect_outline_mode(lx, ty, rx, by, t, self.color, true);
        }
    }

    pub fn finish_stroke(&mut self) -> bool {
        self.drag_start = None; self.drag_last = None; self.stroke_mask.clear();
        if let Some(before) = self.stroke_before.take() {
            if before != self.canvas { self.history.push_if_changed(before); return true; }
        }
        false
    }

    /// Commits any in-progress stroke/shape before leaving `Draw` or flushing to `work_dir`.
    pub fn flush_pending_stroke(&mut self) -> bool {
        if self.stroke_before.is_none() { return false; }
        if let (Some((x0, y0)), Some((x1, y1))) = (self.drag_start, self.drag_last) {
            match self.tool {
                PixelTool::Line => self.apply_brush_segment(x0, y0, x1, y1, false),
                PixelTool::Rect => self.apply_rect(x0, y0, x1, y1),
                _ => {}
            }
        }
        self.finish_stroke()
    }

    fn ensure_texture(&mut self, ctx: &egui::Context) -> &TextureHandle {
        if self.tex_dirty || self.texture.is_none() {
            let img = ColorImage::from_rgba_unmultiplied([self.canvas.width as usize, self.canvas.height as usize], &self.canvas.pixels);
            if let Some(tex) = &mut self.texture { tex.set(img, TextureOptions::NEAREST); }
            else { self.texture = Some(ctx.load_texture("draw_pixel_canvas", img, TextureOptions::NEAREST)); }
            self.tex_dirty = false;
        }
        self.texture.as_ref().unwrap()
    }

    pub fn show(&mut self, ui: &mut Ui, view: &mut SpriteStudioCanvas, modal_open: bool) -> bool {
        if !modal_open && !ui.ctx().wants_keyboard_input() {
            ui.input(|i| if !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.alt {
                if i.key_pressed(Key::B) { self.tool = PixelTool::Pencil; }
                else if i.key_pressed(Key::E) { self.tool = PixelTool::Eraser; }
                else if i.key_pressed(Key::L) { self.tool = PixelTool::Line; }
                else if i.key_pressed(Key::R) { self.tool = PixelTool::Rect; }
                else if i.key_pressed(Key::G) { self.tool = PixelTool::Bucket; }
                else if i.key_pressed(Key::I) { self.tool = PixelTool::Eyedropper; }
            });
        }
        show_pixel_tools_panel(self, ui);
        let (mut modified, fit_req) = show_pixel_props_panel(self, ui);
        if fit_req { view.request_fit(); }

        egui::CentralPanel::default().frame(canvas_frame()).show_inside(ui, |ui| {
            let rect = ui.available_rect_before_wrap();
            let resp = ui.allocate_rect(rect, Sense::click_and_drag());
            let (fw, fh) = (self.canvas.width as f32, self.canvas.height as f32);
            view.apply_fit_if_needed_max(rect, fw, fh, MAX_DRAW_ZOOM);
            let pan_used = if modal_open { true } else { view.handle_zoom_pan_max(ui, rect, &resp, MAX_DRAW_ZOOM) };
            let sr = view.sprite_rect(rect, fw, fh);
            let ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
            let hovered_px = ptr.and_then(|p| {
                if !sr.contains(p) { return None; }
                let (x, y) = (((p.x - sr.left()) / view.zoom).floor() as i32, ((p.y - sr.top()) / view.zoom).floor() as i32);
                (x >= 0 && y >= 0 && x < self.canvas.width as i32 && y < self.canvas.height as i32).then_some((x, y))
            });
            if !modal_open && !pan_used {
                modified |= self.handle_pointer(ui, &resp, sr, view.zoom, ptr, hovered_px);
            }
            let tex_id = self.ensure_texture(ui.ctx()).id();
            let painter = ui.painter_at(rect);
            draw_dark_checkerboard(&painter, rect);
            painter.rect_filled(sr, Rounding::ZERO, PILL_BG.gamma_multiply(0.35));
            painter.image(tex_id, sr, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            draw_pixel_overlays(&painter, sr, self.canvas.width, self.canvas.height, view.zoom, self.show_pixel_grid, self.mirror_x);
            if let (Some((x0, y0)), Some((x1, y1))) = (self.drag_start, self.drag_last) {
                draw_pixel_ghost(&painter, sr, view.zoom, self.canvas.width, self.canvas.height, self.tool, self.color, self.brush_size, self.rect_filled, self.mirror_x, x0, y0, x1, y1);
            }
            painter.rect_stroke(sr, Rounding::ZERO, Stroke::new(1.0_f32, Color32::from_white_alpha(64)));
            let info = match hovered_px {
                Some((x, y)) => format!("{}×{} px · cursor ({}, {})", self.canvas.width, self.canvas.height, x, y),
                None => format!("{}×{} px · NEAREST", self.canvas.width, self.canvas.height),
            };
            draw_info_pill(&painter, rect, &info);
            draw_canvas_hint(&painter, rect, "B/E/L/R/G/I: herramientas · Rueda: zoom · Espacio+arrastrar: mover · Ctrl+Z/Y: deshacer/rehacer");
            SpriteStudioCanvas::draw_border(&painter, rect);
        });
        modified
    }

    fn handle_pointer(&mut self, ui: &Ui, resp: &egui::Response, sr: Rect, zoom: f32, ptr: Option<Pos2>, hovered: Option<(i32, i32)>) -> bool {
        let mut modified = false;
        let pressed = resp.hovered() && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        let down = ui.input(|i| i.pointer.primary_down());
        if pressed {
            if let Some((px, py)) = hovered {
                match self.tool {
                    PixelTool::Pencil | PixelTool::Eraser => {
                        self.begin_stroke();
                        self.apply_brush_segment(px, py, px, py, self.tool == PixelTool::Eraser);
                        self.drag_last = Some((px, py));
                    }
                    PixelTool::Line | PixelTool::Rect => {
                        self.begin_stroke(); self.drag_start = Some((px, py)); self.drag_last = Some((px, py));
                    }
                    PixelTool::Bucket => {
                        let before = self.canvas.clone();
                        if self.canvas.flood_fill(px as u32, py as u32, self.color) > 0 {
                            self.history.push_if_changed(before); self.tex_dirty = true; modified = true;
                        }
                    }
                    PixelTool::Eyedropper => {
                        if let Some(c) = self.canvas.get_pixel(px as u32, py as u32).filter(|c| c.a > 0) {
                            self.color = c; self.tool = PixelTool::Pencil;
                        }
                    }
                }
            }
        } else if down && self.stroke_before.is_some() {
            if let Some(p) = ptr {
                let px = (((p.x - sr.left()) / zoom).floor() as i32).clamp(0, self.canvas.width as i32 - 1);
                let py = (((p.y - sr.top()) / zoom).floor() as i32).clamp(0, self.canvas.height as i32 - 1);
                match self.tool {
                    PixelTool::Pencil | PixelTool::Eraser => {
                        let (lx, ly) = self.drag_last.unwrap_or((px, py));
                        self.apply_brush_segment(lx, ly, px, py, self.tool == PixelTool::Eraser);
                        self.drag_last = Some((px, py));
                    }
                    PixelTool::Line | PixelTool::Rect => self.drag_last = Some((px, py)),
                    _ => {}
                }
            }
        } else if !down && self.stroke_before.is_some() {
            if let (Some((x0, y0)), Some((x1, y1))) = (self.drag_start, self.drag_last) {
                match self.tool {
                    PixelTool::Line => self.apply_brush_segment(x0, y0, x1, y1, false),
                    PixelTool::Rect => self.apply_rect(x0, y0, x1, y1),
                    _ => {}
                }
            }
            if self.finish_stroke() { modified = true; }
        }
        if hovered.is_some() { ui.ctx().set_cursor_icon(CursorIcon::Crosshair); }
        modified
    }
}
