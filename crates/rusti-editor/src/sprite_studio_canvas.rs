use crate::sprite_studio_theme::{
    draw_canvas_pill, AMBER, BG_CANVAS, BORDER, CHECKER_A, CHECKER_B, TEAL, TEXT, TEXT_MUTED,
};
use eframe::egui::{
    Align2, Color32, CursorIcon, Key, Painter, PointerButton, Pos2, Rect, Response, Rounding,
    Stroke, Ui, Vec2,
};
use rusti_player::rml::{RmlHitbox, RmlSensor, RmlSensorShape};

pub const MIN_STUDIO_ZOOM: f32 = 0.10;
pub const MAX_STUDIO_ZOOM: f32 = 32.0;
pub const MAX_DRAW_ZOOM: f32 = 32.0;
pub const MIN_ROOM_ZOOM: f32 = 0.02;
pub const MAX_ROOM_ZOOM: f32 = 16.0;

#[inline]
pub fn clamp_zoom_bounds(z: f32, min_z: f32, max_z: f32) -> f32 {
    if z.is_finite() { z.clamp(min_z, max_z) } else { 1.0 }
}

#[inline]
pub fn clamp_zoom_range(z: f32, max_z: f32) -> f32 {
    clamp_zoom_bounds(z, MIN_STUDIO_ZOOM, max_z)
}

#[inline]
pub fn clamp_studio_zoom(z: f32) -> f32 { clamp_zoom_range(z, MAX_STUDIO_ZOOM) }

#[cfg(test)]
#[inline]
pub fn zoom_in_step_max(z: f32, max_z: f32) -> f32 { clamp_zoom_range(z * 1.25, max_z) }

#[cfg(test)]
#[inline]
pub fn zoom_out_step_max(z: f32, max_z: f32) -> f32 { clamp_zoom_range(z / 1.25, max_z) }

#[cfg(test)]
#[inline]
pub fn zoom_in_step(z: f32) -> f32 { zoom_in_step_max(z, MAX_STUDIO_ZOOM) }

#[cfg(test)]
#[inline]
pub fn zoom_out_step(z: f32) -> f32 { zoom_out_step_max(z, MAX_STUDIO_ZOOM) }

/// Computes auto-fit zoom leaving comfortable padding inside `(viewport_w, viewport_h)`,
/// clamped to `10%..max_z`. Works for `32×32` and `1000×1000` sprites alike.
pub fn compute_fit_zoom_bounds(viewport_w: f32, viewport_h: f32, frame_w: f32, frame_h: f32, min_z: f32, max_z: f32) -> f32 {
    let vw = (viewport_w * 0.88).max(24.0);
    let vh = (viewport_h * 0.88).max(24.0);
    let fw = frame_w.max(1.0);
    let fh = frame_h.max(1.0);
    clamp_zoom_bounds((vw / fw).min(vh / fh), min_z, max_z)
}

pub fn compute_fit_zoom_max(viewport_w: f32, viewport_h: f32, frame_w: f32, frame_h: f32, max_z: f32) -> f32 {
    compute_fit_zoom_bounds(viewport_w, viewport_h, frame_w, frame_h, MIN_STUDIO_ZOOM, max_z)
}

pub fn compute_fit_zoom(viewport_w: f32, viewport_h: f32, frame_w: f32, frame_h: f32) -> f32 {
    compute_fit_zoom_max(viewport_w, viewport_h, frame_w, frame_h, MAX_STUDIO_ZOOM)
}

/// Computes an aspect-ratio-preserving rect centered inside `box_rect`.
pub fn fit_rect_in_box(box_rect: Rect, img_w: f32, img_h: f32) -> Rect {
    let bw = box_rect.width().max(1.0);
    let bh = box_rect.height().max(1.0);
    let iw = img_w.max(1.0);
    let ih = img_h.max(1.0);
    let s = (bw / iw).min(bh / ih);
    Rect::from_center_size(box_rect.center(), Vec2::new(iw * s, ih * s))
}

/// Snaps `raw` inside `0..=dim` to edges, center, thirds, or grid `step` when `enabled`.
pub fn snap_coord(raw: f32, dim: f32, step: f32, zoom: f32, enabled: bool) -> (f32, Option<f32>) {
    let clamped = raw.clamp(0.0, dim.max(1.0));
    if !enabled { return ((clamped * 2.0).round() * 0.5, None); }
    let thresh = (7.0 / zoom.max(MIN_STUDIO_ZOOM)).max(0.5);
    let mut best: Option<(f32, f32)> = None;
    for t in [0.0, dim * 0.5, dim, dim / 3.0, dim * (2.0 / 3.0)] {
        let d = (clamped - t).abs();
        if d <= thresh && best.is_none_or(|b| d < b.1) { best = Some((t, d)); }
    }
    if step > 0.0 {
        let g = ((clamped / step).round() * step).clamp(0.0, dim);
        let d = (clamped - g).abs();
        if d <= thresh && best.is_none_or(|b| d + 1e-4 < b.1) { best = Some((g, d)); }
    }
    match best {
        Some((v, _)) => ((v * 2.0).round() * 0.5, Some(v)),
        None => ((clamped * 2.0).round() * 0.5, None),
    }
}

pub fn snap_offset(raw: f32, zoom: f32, enabled: bool) -> (f32, bool) {
    let thresh = 6.0 / zoom.max(MIN_STUDIO_ZOOM);
    if enabled && raw.abs() <= thresh { (0.0, true) } else { ((raw * 2.0).round() * 0.5, false) }
}

pub struct SpriteStudioCanvas {
    pub zoom: f32,
    pub pan: Vec2,
    pub fit_requested: bool,
    pub show_grid: bool,
    pub snap_enabled: bool,
    pub grid_step: f32,
    pub guides_x: Vec<f32>,
    pub guides_y: Vec<f32>,
    panning: bool,
}

impl Default for SpriteStudioCanvas {
    fn default() -> Self {
        Self {
            zoom: 1.0, pan: Vec2::ZERO, fit_requested: true, show_grid: false,
            snap_enabled: true, grid_step: 16.0,
            guides_x: Vec::new(), guides_y: Vec::new(), panning: false,
        }
    }
}

impl SpriteStudioCanvas {
    pub fn request_fit(&mut self) { self.fit_requested = true; }

    pub fn apply_fit_if_needed_max(&mut self, rect: Rect, frame_w: f32, frame_h: f32, max_z: f32) {
        if self.fit_requested {
            self.zoom = compute_fit_zoom_max(rect.width(), rect.height(), frame_w, frame_h, max_z);
            self.pan = Vec2::ZERO;
            self.fit_requested = false;
        }
    }

    pub fn apply_fit_if_needed(&mut self, rect: Rect, frame_w: f32, frame_h: f32) {
        self.apply_fit_if_needed_max(rect, frame_w, frame_h, MAX_STUDIO_ZOOM);
    }

    /// Handles mouse-wheel zoom anchored at cursor plus middle-button or `Space + drag` panning.
    /// Returns `true` when panning consumed the primary pointer interaction.
    pub fn handle_zoom_pan(&mut self, ui: &Ui, rect: Rect, resp: &Response) -> bool {
        self.handle_zoom_pan_max(ui, rect, resp, MAX_STUDIO_ZOOM)
    }

    pub fn handle_zoom_pan_max(&mut self, ui: &Ui, rect: Rect, resp: &Response, max_zoom: f32) -> bool {
        let ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
        let space_held = !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_down(Key::Space));
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.5 {
                let factor = if scroll > 0.0 { 1.15 } else { 1.0 / 1.15 };
                let new_z = clamp_zoom_range(self.zoom * factor, max_zoom);
                if let Some(mp) = ptr {
                    let c = rect.center();
                    self.pan = mp - c - ((mp - c - self.pan) / self.zoom.max(MIN_STUDIO_ZOOM)) * new_z;
                }
                self.zoom = new_z;
            }
        }
        let middle_start = resp.hovered() && ui.input(|i| i.pointer.button_pressed(PointerButton::Middle));
        let space_start = resp.hovered() && space_held && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        if middle_start || space_start { self.panning = true; }
        if self.panning {
            if ui.input(|i| i.pointer.middle_down() || (space_held && i.pointer.primary_down())) {
                self.pan += ui.input(|i| i.pointer.delta());
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                return true;
            }
            self.panning = false;
        } else if resp.hovered() && space_held {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
            return true;
        }
        false
    }

    pub fn sprite_rect(&self, canvas_rect: Rect, frame_w: f32, frame_h: f32) -> Rect {
        let center = canvas_rect.center() + self.pan;
        Rect::from_center_size(center, Vec2::new(frame_w * self.zoom, frame_h * self.zoom))
    }

    pub fn pivot_screen_pos(&self, sprite_rect: Rect, pivot_x: f32, pivot_y: f32) -> Pos2 {
        Pos2::new(sprite_rect.left() + pivot_x * self.zoom, sprite_rect.top() + pivot_y * self.zoom)
    }

    pub fn draw_guides(&self, painter: &Painter, canvas_rect: Rect, sprite_rect: Rect) {
        let st = Stroke::new(1.2_f32, TEAL);
        for &gx in &self.guides_x {
            let x = sprite_rect.left() + gx * self.zoom;
            painter.line_segment([Pos2::new(x, canvas_rect.top()), Pos2::new(x, canvas_rect.bottom())], st);
        }
        for &gy in &self.guides_y {
            let y = sprite_rect.top() + gy * self.zoom;
            painter.line_segment([Pos2::new(canvas_rect.left(), y), Pos2::new(canvas_rect.right(), y)], st);
        }
    }

    pub fn draw_border(painter: &Painter, rect: Rect) {
        painter.rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, BORDER));
    }
}

pub fn draw_dark_checkerboard(painter: &Painter, rect: Rect) {
    let step = 16.0_f32;
    painter.rect_filled(rect, Rounding::ZERO, BG_CANVAS);
    let cols = (rect.width() / step).ceil() as usize;
    let rows = (rect.height() / step).ceil() as usize;
    for r in 0..rows {
        for c in 0..cols {
            let col = if (r + c) % 2 == 0 { CHECKER_A } else { CHECKER_B };
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(rect.min.x + c as f32 * step, rect.min.y + r as f32 * step), Vec2::splat(step)),
                Rounding::ZERO,
                col,
            );
        }
    }
}

pub fn draw_grid(painter: &Painter, sr: Rect, w: f32, h: f32, step: f32, z: f32) {
    if step * z < 6.0 { return; }
    let st = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 30));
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

pub fn draw_pivot_cross(painter: &Painter, piv: Pos2, active: bool, coords: Option<(f32, f32)>) {
    let col = if active { AMBER } else { Color32::from_rgb(235, 238, 242) };
    painter.circle(piv, if active { 6.5 } else { 5.0 }, Color32::from_black_alpha(120), Stroke::new(1.6_f32, col));
    painter.line_segment([Pos2::new(piv.x - 12.0, piv.y), Pos2::new(piv.x + 12.0, piv.y)], Stroke::new(1.4_f32, col));
    painter.line_segment([Pos2::new(piv.x, piv.y - 12.0), Pos2::new(piv.x, piv.y + 12.0)], Stroke::new(1.4_f32, col));
    painter.circle_filled(piv, 2.0, col);
    if active {
        let txt = match coords {
            Some((x, y)) => format!("({}, {})", format_coord(x), format_coord(y)),
            None => "(0, 0)".into(),
        };
        draw_canvas_pill(painter, piv + Vec2::new(10.0, 10.0), Align2::LEFT_TOP, &txt, AMBER, 9.5);
    }
}

fn format_coord(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 { format!("{:.0}", v) } else { format!("{:.1}", v) }
}

pub fn draw_rml_hitbox(painter: &Painter, piv: Pos2, hb: &RmlHitbox, z: f32, draw_handles: bool) {
    let fill = Color32::from_rgba_unmultiplied(239, 68, 68, 62);
    let border = Color32::from_rgba_unmultiplied(248, 102, 102, 238);
    let st = Stroke::new(1.6_f32, border);
    match *hb {
        RmlHitbox::None => {}
        RmlHitbox::Circle { r, ox, oy, .. } => {
            let hc = Pos2::new(piv.x + ox * z, piv.y - oy * z);
            let rp = r.max(1.0) * z;
            painter.circle(hc, rp, fill, st);
            painter.circle_filled(hc, 2.5, border);
            if draw_handles {
                for hp in [Pos2::new(hc.x + rp, hc.y), Pos2::new(hc.x - rp, hc.y), Pos2::new(hc.x, hc.y - rp), Pos2::new(hc.x, hc.y + rp)] {
                    painter.rect(Rect::from_center_size(hp, Vec2::splat(8.0)), Rounding::same(2.0), Color32::WHITE, Stroke::new(1.3_f32, border));
                }
                draw_canvas_pill(painter, Pos2::new(hc.x, hc.y - rp - 6.0), Align2::CENTER_BOTTOM, &format!("R {:.0}", r), Color32::from_rgb(252, 165, 165), 9.5);
            }
        }
        RmlHitbox::Rect { w, h, ox, oy, .. } => {
            let hc = Pos2::new(piv.x + ox * z, piv.y - oy * z);
            let hr = Rect::from_center_size(hc, Vec2::new(w.max(1.0) * z, h.max(1.0) * z));
            painter.rect(hr, Rounding::ZERO, fill, st);
            painter.circle_filled(hc, 2.5, border);
            if draw_handles {
                for hp in box_handle_positions(hr) {
                    painter.rect(Rect::from_center_size(hp, Vec2::splat(8.0)), Rounding::same(2.0), Color32::WHITE, Stroke::new(1.3_f32, border));
                }
                draw_canvas_pill(painter, Pos2::new(hr.center().x, hr.top() - 6.0), Align2::CENTER_BOTTOM, &format!("{:.0}×{:.0}", w, h), Color32::from_rgb(252, 165, 165), 9.5);
            }
        }
    }
}

pub fn draw_rml_sensor(painter: &Painter, piv: Pos2, sensor: &RmlSensor, z: f32, selected: bool) {
    let alpha = if selected { 86 } else { 42 };
    let fill = Color32::from_rgba_unmultiplied(0, 191, 165, alpha);
    let border = if selected { Color32::from_rgb(104, 240, 224) } else { Color32::from_rgba_unmultiplied(56, 189, 248, 210) };
    let st = Stroke::new(if selected { 1.8_f32 } else { 1.2_f32 }, border);
    let center = match sensor.shape {
        RmlSensorShape::Circle { r, ox, oy } => {
            let c = Pos2::new(piv.x + ox * z, piv.y - oy * z);
            let rp = r.max(1.0) * z;
            painter.circle(c, rp, fill, st);
            if selected {
                for hp in [Pos2::new(c.x + rp, c.y), Pos2::new(c.x - rp, c.y), Pos2::new(c.x, c.y - rp), Pos2::new(c.x, c.y + rp)] {
                    painter.rect(Rect::from_center_size(hp, Vec2::splat(7.5)), Rounding::same(2.0), Color32::WHITE, Stroke::new(1.2_f32, border));
                }
            }
            c
        }
        RmlSensorShape::Rect { w, h, ox, oy } => {
            let c = Pos2::new(piv.x + ox * z, piv.y - oy * z);
            let r = Rect::from_center_size(c, Vec2::new(w.max(1.0) * z, h.max(1.0) * z));
            painter.rect(r, Rounding::ZERO, fill, st);
            if selected {
                for hp in box_handle_positions(r) {
                    painter.rect(Rect::from_center_size(hp, Vec2::splat(7.5)), Rounding::same(2.0), Color32::WHITE, Stroke::new(1.2_f32, border));
                }
            }
            c
        }
    };
    draw_canvas_pill(painter, center, Align2::CENTER_CENTER, &sensor.name, if sensor.enabled { border } else { TEXT_MUTED }, 9.5);
}

pub fn draw_info_pill(painter: &Painter, rect: Rect, text: &str) {
    draw_canvas_pill(painter, rect.left_top() + Vec2::new(10.0, 10.0), Align2::LEFT_TOP, text, TEXT, 10.5);
}

pub fn draw_canvas_hint(painter: &Painter, rect: Rect, text: &str) {
    if rect.width() > 260.0 && rect.height() > 140.0 {
        draw_canvas_pill(painter, Pos2::new(rect.center().x, rect.bottom() - 10.0), Align2::CENTER_BOTTOM, text, TEXT_MUTED, 10.0);
    }
}

pub fn box_handle_positions(r: Rect) -> [Pos2; 8] {
    [
        r.left_top(), Pos2::new(r.center().x, r.top()), r.right_top(),
        Pos2::new(r.right(), r.center().y), r.right_bottom(), Pos2::new(r.center().x, r.bottom()),
        r.left_bottom(), Pos2::new(r.left(), r.center().y),
    ]
}
