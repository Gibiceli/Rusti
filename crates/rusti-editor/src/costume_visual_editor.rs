use crate::costume_visual_draw::{
    draw_atlas_frame, draw_dark_checkerboard, draw_grid, draw_hitbox_overlay,
    draw_nineslice_guides, draw_pivot_crosshair,
};
use crate::editor_icons::{STUDIO_BORDER, STUDIO_GUIDE_AMBER, STUDIO_GUIDE_CYAN};
use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, PointerButton, Pos2, Rect, Rounding, Sense, Stroke, TextureHandle, Ui, Vec2};
use rusti_player::animation::{compute_atlas_frame_quad_params, effective_hitbox_for_frame, AtlasFrame};
use rusti_player::costume_metrics::costume_world_metrics;
use rusti_player::nineslice::NineSlice;
use rusti_player::project::SpriteDef;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioTool { ViewPan, Pivot, NineSlice }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PivotPreset { Center, BottomCenter, TopLeft }

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SnapResult { pub value: f32, pub snapped: bool, pub guide_value: Option<f32>, pub is_grid: bool }

/// Snaps `raw` (in `0..=dim`) against edges, center, thirds (priority), and grid `step`.
pub fn snap_value_and_guides(raw: f32, dim: f32, step: f32, zoom: f32, enabled: bool) -> SnapResult {
    let clamped = raw.clamp(0.0, dim.max(1.0));
    if !enabled {
        return SnapResult { value: (clamped * 2.0).round() * 0.5, snapped: false, guide_value: None, is_grid: false };
    }
    let thresh = (7.0 / zoom.max(0.1)).max(0.5);
    let structural = [0.0, dim * 0.5, dim, dim / 3.0, dim * (2.0 / 3.0)];
    let mut best: Option<(f32, f32, bool)> = None;
    for t in structural {
        let d = (clamped - t).abs();
        if d <= thresh && best.is_none_or(|b| d < b.1) { best = Some((t, d, false)); }
    }
    if step > 0.0 {
        let g = ((clamped / step).round() * step).clamp(0.0, dim);
        let d = (clamped - g).abs();
        if d <= thresh && best.is_none_or(|b| d + 1e-4 < b.1) { best = Some((g, d, true)); }
    }
    match best {
        Some((v, _, is_grid)) => SnapResult { value: (v * 2.0).round() * 0.5, snapped: true, guide_value: Some(v), is_grid },
        None => SnapResult { value: (clamped * 2.0).round() * 0.5, snapped: false, guide_value: None, is_grid: false },
    }
}

pub fn apply_pivot_preset(preset: PivotPreset, w: f32, h: f32) -> (f32, f32) {
    match preset {
        PivotPreset::Center => ((w * 0.5 * 2.0).round() * 0.5, (h * 0.5 * 2.0).round() * 0.5),
        PivotPreset::BottomCenter => ((w * 0.5 * 2.0).round() * 0.5, h.round()),
        PivotPreset::TopLeft => (0.0, 0.0),
    }
}

pub fn clamp_nineslice(ns: NineSlice, w: f32, h: f32) -> NineSlice {
    let s = ns.sanitized();
    let (max_w, max_h) = ((w.max(1.0) - 1.0).max(0.0), (h.max(1.0) - 1.0).max(0.0));
    let (mut l, mut r, mut t, mut b) = (s.l.min(max_w), s.r.min(max_w), s.t.min(max_h), s.b.min(max_h));
    if l + r > max_w && l + r > 0.0 { let k = max_w / (l + r); l *= k; r *= k; }
    if t + b > max_h && t + b > 0.0 { let k = max_h / (t + b); t *= k; b *= k; }
    NineSlice::new((l * 2.0).round() * 0.5, (r * 2.0).round() * 0.5, (t * 2.0).round() * 0.5, (b * 2.0).round() * 0.5)
}

#[derive(Debug, Clone, Copy)]
pub struct StudioLayers {
    pub sprite: bool, pub onion_skin: bool, pub hitbox: bool,
    pub nineslice: bool, pub pivot: bool, pub grid: bool,
}

impl Default for StudioLayers {
    fn default() -> Self {
        Self { sprite: true, onion_skin: false, hitbox: false, nineslice: true, pivot: true, grid: true }
    }
}

#[derive(Debug, Clone, Copy)]
enum CanvasDrag { Pan, Pivot, SliceL, SliceR, SliceT, SliceB }

#[derive(Debug, Clone, Copy, Default)]
pub struct CanvasEditOutput {
    pub pivot_changed: Option<(f32, f32)>, pub pivot_committed: bool,
    pub slice_changed: Option<NineSlice>, pub slice_committed: bool,
}

pub struct StudioCanvasState {
    pub zoom: f32, pub pan: Vec2, pub fit_requested: bool,
    pub tool: StudioTool, pub snap_enabled: bool, pub grid_step: f32,
    pub layers: StudioLayers, pub cursor_sprite_pos: Option<(f32, f32)>,
    active_drag: Option<CanvasDrag>,
    guides_x: Vec<(f32, bool)>, guides_y: Vec<(f32, bool)>,
}

impl Default for StudioCanvasState {
    fn default() -> Self {
        Self {
            zoom: 2.0, pan: Vec2::ZERO, fit_requested: true,
            tool: StudioTool::ViewPan, snap_enabled: true, grid_step: 16.0,
            layers: StudioLayers::default(), cursor_sprite_pos: None,
            active_drag: None, guides_x: Vec::new(), guides_y: Vec::new(),
        }
    }
}

pub struct CanvasFrameContext<'a> {
    pub obj: &'a SpriteDef, pub display_costume_idx: usize, pub tex: Option<&'a TextureHandle>,
    pub active_atlas: Option<AtlasFrame>,
    pub onion_tex: Option<&'a TextureHandle>, pub onion_atlas: Option<AtlasFrame>,
}

fn pick_slice_drag(sr: Rect, ns: NineSlice, z: f32, ptr: Option<Pos2>) -> Option<CanvasDrag> {
    let p = ptr?;
    let hits = [
        (CanvasDrag::SliceL, (p.x - (sr.left() + ns.l * z)).abs()),
        (CanvasDrag::SliceR, (p.x - (sr.right() - ns.r * z)).abs()),
        (CanvasDrag::SliceT, (p.y - (sr.top() + ns.t * z)).abs()),
        (CanvasDrag::SliceB, (p.y - (sr.bottom() - ns.b * z)).abs()),
    ];
    hits.into_iter().filter(|(_, d)| *d <= 9.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
}

impl StudioCanvasState {
    pub fn show(&mut self, ui: &mut Ui, frame: CanvasFrameContext<'_>) -> CanvasEditOutput {
        let mut out = CanvasEditOutput::default();
        let cref = frame.obj.costumes.get(frame.display_costume_idx);
        let tsz = frame.tex.map(|t| { let v = t.size_vec2(); (v.x, v.y) });
        let (bw, bh, bpx, bpy) = cref.map(|c| costume_world_metrics(c, tsz)).unwrap_or((64.0, 64.0, 32.0, 32.0));
        let (w, h, px, py) = if let Some(af) = frame.active_atlas {
            let p = compute_atlas_frame_quad_params(tsz.map(|s| s.0).unwrap_or(bw), tsz.map(|s| s.1).unwrap_or(bh), af);
            let (lw, lh) = p.logical_size;
            let (fpx, fpy) = crate::costume_pivot::base_pivot_to_frame_pivot(bpx, bpy, bw, bh, lw, lh);
            (lw, lh, fpx, fpy)
        } else { (bw, bh, bpx, bpy) };

        let (rect, resp) = ui.allocate_exact_size(ui.available_size().max(Vec2::new(200.0, 180.0)), Sense::click_and_drag());
        if self.fit_requested {
            self.zoom = ((rect.width() * 0.76 / w.max(1.0)).min(rect.height() * 0.76 / h.max(1.0))).clamp(0.25, 16.0);
            self.pan = Vec2::ZERO; self.fit_requested = false;
        }
        let ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
        let space_pan = !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_down(egui::Key::Space));
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.5 {
                let new_z = (self.zoom * if scroll > 0.0 { 1.15 } else { 1.0 / 1.15 }).clamp(0.25, 16.0);
                if let Some(mp) = ptr {
                    let c = rect.center();
                    self.pan = mp - c - ((mp - c - self.pan) / self.zoom.max(0.01)) * new_z;
                }
                self.zoom = new_z;
            }
        }
        let z = self.zoom;
        let center = rect.center() + self.pan;
        let sprite_tl = Pos2::new(center.x - w * 0.5 * z, center.y - h * 0.5 * z);
        let sprite_rect = Rect::from_min_size(sprite_tl, Vec2::new(w * z, h * z));
        self.cursor_sprite_pos = ptr.filter(|p| rect.contains(*p)).map(|p| ((p.x - sprite_tl.x) / z, (p.y - sprite_tl.y) / z));

        let painter = ui.painter_at(rect);
        draw_dark_checkerboard(&painter, rect);
        let cur_slice = cref.and_then(|c| c.nine_slice);
        let in_sprite = ptr.is_some_and(|p| sprite_rect.contains(p));
        let primary_pressed = ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        if resp.drag_started_by(PointerButton::Middle) || (space_pan && resp.drag_started_by(PointerButton::Primary)) {
            self.active_drag = Some(CanvasDrag::Pan);
        } else if !space_pan && self.tool == StudioTool::Pivot && ((resp.hovered() && in_sprite && primary_pressed) || resp.drag_started_by(PointerButton::Primary)) {
            self.active_drag = Some(CanvasDrag::Pivot);
            if let Some(p) = ptr {
                let sx = snap_value_and_guides((p.x - sprite_tl.x) / z, w, self.grid_step, z, self.snap_enabled);
                let sy = snap_value_and_guides((p.y - sprite_tl.y) / z, h, self.grid_step, z, self.snap_enabled);
                if sx.snapped { self.guides_x.push((sx.guide_value.unwrap(), sx.is_grid)); }
                if sy.snapped { self.guides_y.push((sy.guide_value.unwrap(), sy.is_grid)); }
                out.pivot_changed = Some((sx.value, sy.value));
            }
        } else if resp.drag_started_by(PointerButton::Primary) {
            self.active_drag = match self.tool {
                StudioTool::ViewPan => Some(CanvasDrag::Pan),
                StudioTool::Pivot => Some(CanvasDrag::Pivot),
                StudioTool::NineSlice => cur_slice.and_then(|ns| pick_slice_drag(sprite_rect, ns, z, ptr)),
            };
        } else if !space_pan && self.tool == StudioTool::Pivot && resp.clicked_by(PointerButton::Primary) && in_sprite {
            if let Some(p) = ptr {
                let sx = snap_value_and_guides((p.x - sprite_tl.x) / z, w, self.grid_step, z, self.snap_enabled);
                let sy = snap_value_and_guides((p.y - sprite_tl.y) / z, h, self.grid_step, z, self.snap_enabled);
                out.pivot_changed = Some((sx.value, sy.value));
                out.pivot_committed = true;
            }
        }
        self.guides_x.clear(); self.guides_y.clear();
        if let Some(drag) = self.active_drag {
            if ui.input(|i| i.pointer.primary_down() || i.pointer.middle_down()) {
                match drag {
                    CanvasDrag::Pan => { self.pan += resp.drag_delta(); ui.ctx().set_cursor_icon(CursorIcon::Grabbing); }
                    CanvasDrag::Pivot => if let Some(p) = ptr {
                        let sx = snap_value_and_guides((p.x - sprite_tl.x) / z, w, self.grid_step, z, self.snap_enabled);
                        let sy = snap_value_and_guides((p.y - sprite_tl.y) / z, h, self.grid_step, z, self.snap_enabled);
                        if sx.snapped { self.guides_x.push((sx.guide_value.unwrap(), sx.is_grid)); }
                        if sy.snapped { self.guides_y.push((sy.guide_value.unwrap(), sy.is_grid)); }
                        out.pivot_changed = Some((sx.value, sy.value)); ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                    },
                    CanvasDrag::SliceL | CanvasDrag::SliceR | CanvasDrag::SliceT | CanvasDrag::SliceB => {
                        if let (Some(p), Some(ns)) = (ptr, cur_slice) {
                            let mut next = ns;
                            match drag {
                                CanvasDrag::SliceL | CanvasDrag::SliceR => {
                                    let s = snap_value_and_guides((p.x - sprite_tl.x) / z, w, self.grid_step, z, self.snap_enabled);
                                    if s.snapped { self.guides_x.push((s.guide_value.unwrap(), s.is_grid)); }
                                    if matches!(drag, CanvasDrag::SliceL) { next.l = s.value; } else { next.r = (w - s.value).max(0.0); }
                                    ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                                }
                                _ => {
                                    let s = snap_value_and_guides((p.y - sprite_tl.y) / z, h, self.grid_step, z, self.snap_enabled);
                                    if s.snapped { self.guides_y.push((s.guide_value.unwrap(), s.is_grid)); }
                                    if matches!(drag, CanvasDrag::SliceT) { next.t = s.value; } else { next.b = (h - s.value).max(0.0); }
                                    ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
                                }
                            }
                            out.slice_changed = Some(clamp_nineslice(next, w, h));
                        }
                    }
                }
            } else {
                match drag {
                    CanvasDrag::Pivot => out.pivot_committed = true,
                    CanvasDrag::Pan => {}
                    _ => out.slice_committed = true,
                }
                self.active_drag = None;
            }
        } else if space_pan || (self.tool == StudioTool::ViewPan && resp.hovered()) {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        } else if self.tool == StudioTool::Pivot && resp.hovered() && in_sprite {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }

        if self.layers.onion_skin {
            if let (Some(otex), Some(oaf)) = (frame.onion_tex, frame.onion_atlas) {
                draw_atlas_frame(&painter, otex, oaf, center, z, Color32::from_rgba_unmultiplied(96, 165, 250, 72));
            }
        }
        if self.layers.sprite {
            if let Some(tex) = frame.tex {
                if let Some(af) = frame.active_atlas { draw_atlas_frame(&painter, tex, af, center, z, Color32::WHITE); }
                else { painter.image(tex.id(), sprite_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE); }
            } else {
                painter.text(center, Align2::CENTER_CENTER, "Sin textura", FontId::proportional(12.0), Color32::from_gray(145));
            }
        }
        painter.rect_stroke(sprite_rect, Rounding::ZERO, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 42)));
        if self.layers.grid && self.grid_step * z >= 6.0 { draw_grid(&painter, sprite_rect, w, h, self.grid_step, z); }
        if self.layers.hitbox {
            let eff_hb = effective_hitbox_for_frame(&frame.obj.hitbox, frame.active_atlas);
            draw_hitbox_overlay(&painter, Pos2::new(sprite_tl.x + px * z, sprite_tl.y + py * z), &eff_hb, z);
        }
        if self.layers.nineslice {
            if let Some(ns) = cur_slice { draw_nineslice_guides(&painter, sprite_rect, ns, z, self.tool == StudioTool::NineSlice); }
        }
        for &(gx, g) in &self.guides_x {
            let x = sprite_tl.x + gx * z;
            painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.2_f32, if g { STUDIO_GUIDE_AMBER } else { STUDIO_GUIDE_CYAN }));
        }
        for &(gy, g) in &self.guides_y {
            let y = sprite_tl.y + gy * z;
            painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.2_f32, if g { STUDIO_GUIDE_AMBER } else { STUDIO_GUIDE_CYAN }));
        }
        if self.layers.pivot { draw_pivot_crosshair(&painter, Pos2::new(sprite_tl.x + px * z, sprite_tl.y + py * z), self.tool == StudioTool::Pivot); }
        painter.rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, STUDIO_BORDER));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_prefers_edges_center_thirds_then_grid() {
        let s_center = snap_value_and_guides(31.2, 64.0, 16.0, 2.0, true);
        assert!(s_center.snapped && !s_center.is_grid && s_center.value == 32.0);
        let s_edge = snap_value_and_guides(1.8, 64.0, 16.0, 2.0, true);
        assert!(s_edge.snapped && !s_edge.is_grid && s_edge.value == 0.0);
        let s_third = snap_value_and_guides(20.5, 60.0, 16.0, 2.0, true);
        assert!(s_third.snapped && !s_third.is_grid && (s_third.value - 20.0).abs() < 0.01);
        let s_grid = snap_value_and_guides(15.2, 64.0, 16.0, 2.0, true);
        assert!(s_grid.snapped && s_grid.is_grid && s_grid.value == 16.0);
        let s_off = snap_value_and_guides(31.2, 64.0, 16.0, 2.0, false);
        assert!(!s_off.snapped && s_off.value == 31.0);
    }

    #[test]
    fn pivot_presets_and_nineslice_clamp() {
        assert_eq!(apply_pivot_preset(PivotPreset::Center, 64.0, 48.0), (32.0, 24.0));
        assert_eq!(apply_pivot_preset(PivotPreset::BottomCenter, 64.0, 48.0), (32.0, 48.0));
        assert_eq!(apply_pivot_preset(PivotPreset::TopLeft, 64.0, 48.0), (0.0, 0.0));
        let ns = clamp_nineslice(NineSlice::new(40.0, 40.0, 30.0, 50.0), 64.0, 48.0);
        assert!(ns.l + ns.r <= 63.1 && ns.t + ns.b <= 47.1);
    }
}
