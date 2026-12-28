use crate::sprite_studio_canvas::{clamp_studio_zoom, compute_fit_zoom, draw_dark_checkerboard};
use crate::theme::ACCENT_SAGE;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Painter, PointerButton, Pos2, Rect, RichText,
    Rounding, Sense, Stroke, TextureHandle, Ui, Vec2,
};
use rusti_player::project::SpriteDef;

const MIN_BOX_SIZE: f32 = 4.0;
const MAX_BOX_SIZE: f32 = 500.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct HitboxEditResult {
    pub changed: bool,
    pub committed: bool,
}

#[derive(Debug, Clone, Copy)]
enum HitboxDrag {
    Move { start_ox: f32, start_oy: f32, start_ptr: Pos2 },
    BoxHandle { dx: i8, dy: i8, left: f32, right: f32, bottom: f32, top: f32 },
    CircleRadius,
}

pub struct HitboxEditorState {
    pub zoom: f32, pub pan: Vec2, fit_requested: bool,
    active_drag: Option<HitboxDrag>, snap_axes: (bool, bool), last_object: String,
}

impl Default for HitboxEditorState {
    fn default() -> Self {
        Self { zoom: 1.0, pan: Vec2::ZERO, fit_requested: true, active_drag: None, snap_axes: (false, false), last_object: String::new() }
    }
}

fn round_half(v: f32) -> f32 { (v * 2.0).round() * 0.5 }

pub fn resize_box_edges(mut left: f32, mut right: f32, mut bottom: f32, mut top: f32, dx: i8, dy: i8, world_pos: Pos2) -> (f32, f32, f32, f32) {
    let (lx, ly) = (round_half(world_pos.x), round_half(world_pos.y));
    if dx < 0 { left = lx.clamp(right - MAX_BOX_SIZE, right - MIN_BOX_SIZE); }
    if dx > 0 { right = lx.clamp(left + MIN_BOX_SIZE, left + MAX_BOX_SIZE); }
    if dy > 0 { top = ly.clamp(bottom + MIN_BOX_SIZE, bottom + MAX_BOX_SIZE); }
    if dy < 0 { bottom = ly.clamp(top - MAX_BOX_SIZE, top - MIN_BOX_SIZE); }
    (right - left, top - bottom, (left + right) * 0.5, (bottom + top) * 0.5)
}

pub fn apply_magnetic_snap(raw_x: f32, raw_y: f32, zoom: f32, alt_held: bool) -> (f32, f32, bool, bool) {
    let thresh = 6.0 / zoom.max(0.1);
    let (mut ox, mut oy) = (round_half(raw_x), round_half(raw_y));
    let (mut sx, mut sy) = (false, false);
    if !alt_held {
        if raw_x.abs() <= thresh { ox = 0.0; sx = true; }
        if raw_y.abs() <= thresh { oy = 0.0; sy = true; }
    }
    (ox, oy, sx, sy)
}

pub fn compute_sprite_world_metrics(obj: &SpriteDef, tex: Option<&TextureHandle>) -> (f32, f32, f32, f32) {
    let Some(cref) = obj.costumes.get(obj.current_costume) else {
        let sz = tex.map(|t| t.size_vec2()).unwrap_or(Vec2::splat(64.0));
        return (sz.x.max(16.0), sz.y.max(16.0), sz.x * 0.5, sz.y * 0.5);
    };
    let tsz = tex.map(|t| { let v = t.size_vec2(); (v.x, v.y) });
    rusti_player::costume_metrics::costume_world_metrics(cref, tsz)
}

fn auto_fit_hitbox(obj: &mut SpriteDef, world_w: f32, world_h: f32) {
    if obj.hitbox.shape == "none" { obj.hitbox.shape = "box".to_string(); }
    obj.hitbox.width = world_w.round().clamp(MIN_BOX_SIZE, MAX_BOX_SIZE);
    obj.hitbox.height = world_h.round().clamp(MIN_BOX_SIZE, MAX_BOX_SIZE);
    obj.hitbox.radius = (world_w.min(world_h) * 0.5).round().clamp(1.0, MAX_BOX_SIZE);
    obj.hitbox.offset_x = 0.0; obj.hitbox.offset_y = 0.0;
}

impl HitboxEditorState {
    pub fn is_dragging(&self) -> bool { self.active_drag.is_some() }
    pub fn show(&mut self, ui: &mut Ui, obj: &mut SpriteDef, node_name: &str, tex: Option<&TextureHandle>) -> HitboxEditResult {
        let mut res = HitboxEditResult::default();
        if self.last_object != obj.name {
            self.last_object = obj.name.clone();
            self.pan = Vec2::ZERO; self.fit_requested = true;
            self.active_drag = None; self.snap_axes = (false, false);
        }
        let (ww, wh, px, py) = compute_sprite_world_metrics(obj, tex);

        if let Some((dx, dy)) = crate::hitbox_presets::read_nudge_delta(ui.ctx()) {
            if obj.hitbox.shape != "none" {
                obj.hitbox.offset_x = round_half(obj.hitbox.offset_x + dx);
                obj.hitbox.offset_y = round_half(obj.hitbox.offset_y + dy);
                res.changed = true;
                res.committed = true;
            }
        }
        ui.horizontal(|ui| {
            ui.strong(format!("Hitbox · {} / {}", obj.name, node_name));
            ui.separator();
            ui.label(RichText::new(format!("Forma: {}", obj.hitbox.shape)).small().color(ACCENT_SAGE));
            if ui.button("Ajustar").on_hover_text("Auto-fit al tamaño real del disfraz").clicked() {
                auto_fit_hitbox(obj, ww, wh);
                res.changed = true; res.committed = true;
            }
            if ui.small_button("Pies").on_hover_text("Franja inferior para suelo").clicked() {
                let (w, h, ox, oy) = crate::hitbox_presets::preset_rect(crate::hitbox_presets::HitboxPreset::Feet, ww, wh, px, py);
                if obj.hitbox.shape == "none" { obj.hitbox.shape = "box".into(); }
                obj.hitbox.width = w; obj.hitbox.height = h; obj.hitbox.offset_x = ox; obj.hitbox.offset_y = oy;
                res.changed = true; res.committed = true;
            }
            if ui.small_button("Cuerpo").on_hover_text("80% ancho × 92% alto").clicked() {
                let (w, h, ox, oy) = crate::hitbox_presets::preset_rect(crate::hitbox_presets::HitboxPreset::Body80, ww, wh, px, py);
                if obj.hitbox.shape == "none" { obj.hitbox.shape = "box".into(); }
                obj.hitbox.width = w; obj.hitbox.height = h; obj.hitbox.offset_x = ox; obj.hitbox.offset_y = oy;
                res.changed = true; res.committed = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Encajar").clicked() { self.fit_requested = true; }
                if ui.small_button("+").clicked() { self.zoom = clamp_studio_zoom(self.zoom * 1.25); }
                ui.monospace(format!("{:.0}%", self.zoom * 100.0));
                if ui.small_button("-").clicked() { self.zoom = clamp_studio_zoom(self.zoom / 1.25); }
            });
        });
        ui.separator();

        let avail = ui.available_size() - Vec2::new(0.0, 22.0);
        let (rect, resp) = ui.allocate_exact_size(avail.max(Vec2::new(220.0, 180.0)), Sense::click_and_drag());
        if self.fit_requested {
            self.zoom = compute_fit_zoom(rect.width(), rect.height(), ww, wh);
            self.pan = Vec2::ZERO; self.fit_requested = false;
        }
        let painter = ui.painter_at(rect);
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.5 {
                self.zoom = clamp_studio_zoom(self.zoom * if scroll > 0.0 { 1.15 } else { 1.0 / 1.15 });
            }
        }
        if resp.dragged_by(PointerButton::Middle) || resp.dragged_by(PointerButton::Secondary) {
            self.pan += resp.drag_delta();
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }

        draw_dark_checkerboard(&painter, rect);
        let origin = rect.center() + self.pan;
        let sprite_rect = Rect::from_min_size(Pos2::new(origin.x - px * self.zoom, origin.y - py * self.zoom), Vec2::new(ww * self.zoom, wh * self.zoom));
        if let Some(tex) = tex {
            painter.image(tex.id(), sprite_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            painter.rect_stroke(sprite_rect, 2.0, Stroke::new(1.0_f32, Color32::from_gray(95)));
            painter.text(sprite_rect.center(), Align2::CENTER_CENTER, "Sin disfraz", FontId::proportional(12.0), Color32::from_gray(145));
        }

        if obj.hitbox.shape == "none" {
            self.snap_axes = (false, false);
            draw_pivot_axes(&painter, rect, origin, (false, false));
            let msg_rect = Rect::from_center_size(rect.center(), Vec2::new(290.0, 62.0));
            painter.rect(msg_rect, Rounding::same(8.0), Color32::from_rgba_unmultiplied(18, 24, 22, 220), Stroke::new(1.2_f32, Color32::from_rgb(220, 95, 95)));
            painter.text(msg_rect.center() - Vec2::new(0.0, 9.0), Align2::CENTER_CENTER, "Hitbox desactivada (none)", FontId::proportional(13.5), Color32::from_rgb(245, 150, 150));
            painter.text(msg_rect.center() + Vec2::new(0.0, 11.0), Align2::CENTER_CENTER, "Pulsa 'Ajustar al sprite' o elige forma en el Inspector", FontId::proportional(11.0), Color32::from_gray(190));
        } else {
            self.interact_and_paint_hitbox(ui, &painter, rect, &resp, origin, obj, &mut res);
        }
        painter.rect_stroke(rect, Rounding::same(6.0), Stroke::new(1.2_f32, ui.visuals().widgets.noninteractive.bg_stroke.color));
        ui.label(RichText::new("Rueda: zoom (10%–3200%) · Clic central/derecho: pan · Arrastra interior (imán, Alt libre) o asas · Flechas: mover").small().weak());
        res
    }

    #[allow(clippy::too_many_arguments)]
    fn interact_and_paint_hitbox(&mut self, ui: &Ui, painter: &Painter, rect: Rect, resp: &egui::Response, origin: Pos2, obj: &mut SpriteDef, res: &mut HitboxEditResult) {
        let z = self.zoom;
        let hb_center = Pos2::new(origin.x + obj.hitbox.offset_x * z, origin.y - obj.hitbox.offset_y * z);
        let is_circle = obj.hitbox.shape == "circle";
        let hb_rect = Rect::from_center_size(hb_center, Vec2::new(obj.hitbox.width * z, obj.hitbox.height * z));
        let handles = compute_handles(hb_center, hb_rect, obj.hitbox.radius * z, is_circle);
        let ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());

        if resp.drag_started_by(PointerButton::Primary) {
            if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(ptr) {
                if let Some((kind, _)) = handles.iter().find(|(_, pos)| pos.distance(p) <= 9.5) {
                    self.active_drag = Some(match *kind {
                        HandleKind::Circle => HitboxDrag::CircleRadius,
                        HandleKind::Box(dx, dy) => HitboxDrag::BoxHandle {
                            dx, dy,
                            left: obj.hitbox.offset_x - obj.hitbox.width * 0.5,
                            right: obj.hitbox.offset_x + obj.hitbox.width * 0.5,
                            bottom: obj.hitbox.offset_y - obj.hitbox.height * 0.5,
                            top: obj.hitbox.offset_y + obj.hitbox.height * 0.5,
                        },
                    });
                } else if (is_circle && p.distance(hb_center) <= obj.hitbox.radius * z) || (!is_circle && hb_rect.contains(p)) {
                    self.active_drag = Some(HitboxDrag::Move { start_ox: obj.hitbox.offset_x, start_oy: obj.hitbox.offset_y, start_ptr: p });
                }
            }
        }

        self.snap_axes = (false, false);
        if let Some(drag) = self.active_drag {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if ui.input(|i| i.pointer.primary_down()) {
                match drag {
                    HitboxDrag::Move { start_ox, start_oy, start_ptr } => {
                        if let Some(p) = ptr {
                            let (ox, oy, sx, sy) = apply_magnetic_snap(start_ox + (p.x - start_ptr.x) / z, start_oy - (p.y - start_ptr.y) / z, z, ui.input(|i| i.modifiers.alt));
                            self.snap_axes = (sx, sy);
                            if (ox - obj.hitbox.offset_x).abs() > 1e-4 || (oy - obj.hitbox.offset_y).abs() > 1e-4 {
                                obj.hitbox.offset_x = ox; obj.hitbox.offset_y = oy; res.changed = true;
                            }
                        }
                    }
                    HitboxDrag::CircleRadius => {
                        if let Some(p) = ptr {
                            let r = round_half((p.distance(hb_center) / z).clamp(1.0, MAX_BOX_SIZE));
                            if (r - obj.hitbox.radius).abs() > 1e-4 { obj.hitbox.radius = r; res.changed = true; }
                        }
                    }
                    HitboxDrag::BoxHandle { dx, dy, left, right, bottom, top } => {
                        if let Some(p) = ptr {
                            let world = Pos2::new((p.x - origin.x) / z, (origin.y - p.y) / z);
                            let (nw, nh, nox, noy) = resize_box_edges(left, right, bottom, top, dx, dy, world);
                            if (nw - obj.hitbox.width).abs() > 1e-4 || (nh - obj.hitbox.height).abs() > 1e-4
                                || (nox - obj.hitbox.offset_x).abs() > 1e-4 || (noy - obj.hitbox.offset_y).abs() > 1e-4
                            {
                                obj.hitbox.width = nw; obj.hitbox.height = nh;
                                obj.hitbox.offset_x = nox; obj.hitbox.offset_y = noy;
                                res.changed = true;
                            }
                        }
                    }
                }
            } else {
                self.active_drag = None;
                res.committed = true;
            }
        } else if let Some(p) = ptr {
            if let Some((kind, _)) = handles.iter().find(|(_, pos)| pos.distance(p) <= 9.5) {
                ui.ctx().set_cursor_icon(handle_cursor(*kind));
            } else if (is_circle && p.distance(hb_center) <= obj.hitbox.radius * z) || (!is_circle && hb_rect.contains(p)) {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
        }

        draw_pivot_axes(painter, rect, origin, self.snap_axes);
        let hb_center = Pos2::new(origin.x + obj.hitbox.offset_x * z, origin.y - obj.hitbox.offset_y * z);
        let hb_rect = Rect::from_center_size(hb_center, Vec2::new(obj.hitbox.width * z, obj.hitbox.height * z));
        let handles = compute_handles(hb_center, hb_rect, obj.hitbox.radius * z, is_circle);
        let fill = Color32::from_rgba_unmultiplied(235, 70, 70, 76);
        let stroke = Stroke::new(1.8_f32, Color32::from_rgba_unmultiplied(248, 92, 92, 238));
        match obj.hitbox.shape.as_str() {
            "circle" => { painter.circle(hb_center, obj.hitbox.radius * z, fill, stroke); }
            "capsule" => { painter.rect(hb_rect, Rounding::same(hb_rect.width().min(hb_rect.height()) * 0.5), fill, stroke); }
            _ => {
                painter.rect(hb_rect, Rounding::ZERO, fill, stroke);
                if obj.hitbox.shape == "pixel_perfect" {
                    painter.text(hb_rect.min + Vec2::new(4.0, -10.0), Align2::LEFT_CENTER, "Pixel-Perfect", FontId::proportional(10.5), Color32::from_rgb(245, 195, 108));
                }
            }
        }
        painter.circle_filled(hb_center, 3.0, Color32::from_rgb(255, 140, 140));
        for (_, hpos) in &handles {
            let r = if ptr.is_some_and(|p| p.distance(*hpos) <= 9.5) { 5.0 } else { 4.0 };
            painter.rect(Rect::from_center_size(*hpos, Vec2::splat(r * 2.0)), Rounding::same(2.0), Color32::WHITE, Stroke::new(1.5_f32, Color32::from_rgb(220, 58, 58)));
        }

        if self.active_drag.is_some() {
            let label = if is_circle {
                format!("R: {:.1} px · Offset ({:.1}, {:.1})", obj.hitbox.radius, obj.hitbox.offset_x, obj.hitbox.offset_y)
            } else {
                format!("{:.1} × {:.1} px · Offset ({:.1}, {:.1})", obj.hitbox.width, obj.hitbox.height, obj.hitbox.offset_x, obj.hitbox.offset_y)
            };
            let g = painter.layout_no_wrap(label.clone(), FontId::monospace(11.5), Color32::WHITE);
            let top_y = if is_circle { hb_center.y - obj.hitbox.radius * z } else { hb_rect.min.y };
            let br = Rect::from_center_size(Pos2::new(hb_center.x, top_y - 22.0), g.size() + Vec2::new(14.0, 8.0));
            painter.rect(br, Rounding::same(5.0), Color32::from_rgba_unmultiplied(18, 24, 22, 232), Stroke::new(1.2_f32, Color32::from_rgb(245, 108, 108)));
            painter.text(br.center(), Align2::CENTER_CENTER, label, FontId::monospace(11.5), Color32::WHITE);
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum HandleKind { Box(i8, i8), Circle }

fn compute_handles(center: Pos2, rect: Rect, radius_px: f32, is_circle: bool) -> Vec<(HandleKind, Pos2)> {
    if is_circle {
        vec![
            (HandleKind::Circle, Pos2::new(center.x + radius_px, center.y)),
            (HandleKind::Circle, Pos2::new(center.x - radius_px, center.y)),
            (HandleKind::Circle, Pos2::new(center.x, center.y - radius_px)),
            (HandleKind::Circle, Pos2::new(center.x, center.y + radius_px)),
        ]
    } else {
        vec![
            (HandleKind::Box(-1, 1), rect.left_top()), (HandleKind::Box(0, 1), Pos2::new(rect.center().x, rect.top())),
            (HandleKind::Box(1, 1), rect.right_top()), (HandleKind::Box(1, 0), Pos2::new(rect.right(), rect.center().y)),
            (HandleKind::Box(1, -1), rect.right_bottom()), (HandleKind::Box(0, -1), Pos2::new(rect.center().x, rect.bottom())),
            (HandleKind::Box(-1, -1), rect.left_bottom()), (HandleKind::Box(-1, 0), Pos2::new(rect.left(), rect.center().y)),
        ]
    }
}

fn handle_cursor(kind: HandleKind) -> CursorIcon {
    match kind {
        HandleKind::Circle | HandleKind::Box(_, 0) => CursorIcon::ResizeHorizontal,
        HandleKind::Box(0, _) => CursorIcon::ResizeVertical,
        HandleKind::Box(dx, dy) if dx * dy > 0 => CursorIcon::ResizeNeSw,
        HandleKind::Box(_, _) => CursorIcon::ResizeNwSe,
    }
}

fn draw_pivot_axes(painter: &Painter, rect: Rect, origin: Pos2, (snap_x, snap_y): (bool, bool)) {
    let y_stroke = if snap_y { Stroke::new(2.2_f32, Color32::from_rgb(255, 198, 92)) } else { Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(230, 96, 96, 95)) };
    let x_stroke = if snap_x { Stroke::new(2.2_f32, Color32::from_rgb(122, 240, 178)) } else { Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(112, 198, 148, 95)) };
    painter.line_segment([Pos2::new(rect.left(), origin.y), Pos2::new(rect.right(), origin.y)], y_stroke);
    painter.line_segment([Pos2::new(origin.x, rect.top()), Pos2::new(origin.x, rect.bottom())], x_stroke);
    if snap_x && snap_y {
        painter.circle(origin, 7.0, Color32::from_rgba_unmultiplied(255, 224, 112, 85), Stroke::new(2.0_f32, Color32::from_rgb(255, 228, 128)));
        painter.circle_filled(origin, 3.2, Color32::WHITE);
    } else {
        painter.circle_stroke(origin, 4.5, Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(245, 245, 245, 190)));
    }
    painter.text(origin + Vec2::new(7.0, 9.0), Align2::LEFT_TOP, "(0, 0)", FontId::monospace(10.0), Color32::from_rgba_unmultiplied(210, 224, 216, 160));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_keeps_opposite_edge_exact_for_all_four_sides() {
        let (l, r, b, t) = (-20.0_f32, 30.0_f32, -15.0_f32, 25.0_f32);
        let (w, h, ox, oy) = resize_box_edges(l, r, b, t, 1, 0, Pos2::new(45.5, 0.0));
        assert_eq!((ox - w * 0.5, ox + w * 0.5, oy - h * 0.5, oy + h * 0.5), (l, 45.5, b, t));
        let (w, h, ox, oy) = resize_box_edges(l, r, b, t, -1, 0, Pos2::new(-35.5, 0.0));
        assert_eq!((ox - w * 0.5, ox + w * 0.5, oy - h * 0.5, oy + h * 0.5), (-35.5, r, b, t));
        let (w, h, ox, oy) = resize_box_edges(l, r, b, t, 0, 1, Pos2::new(0.0, 40.5));
        assert_eq!((ox - w * 0.5, ox + w * 0.5, oy - h * 0.5, oy + h * 0.5), (l, r, b, 40.5));
        let (w, h, ox, oy) = resize_box_edges(l, r, b, t, 0, -1, Pos2::new(0.0, -30.5));
        assert_eq!((ox - w * 0.5, ox + w * 0.5, oy - h * 0.5, oy + h * 0.5), (l, r, -30.5, t));
    }

    #[test]
    fn magnetic_snap_and_auto_fit_work() {
        assert_eq!(apply_magnetic_snap(2.5, -2.0, 2.0, false), (0.0, 0.0, true, true));
        assert_eq!(apply_magnetic_snap(2.5, -2.0, 2.0, true), (2.5, -2.0, false, false));
        let mut obj = SpriteDef {
            name: "Heroe".into(), is_stage: false, folder: String::new(),
            spawn_on_start: true, tags: vec![],
            x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true,
            layer_order: 1, current_costume: 0, rotation_style: "all around".into(),
            hitbox: Default::default(), hitboxes: vec![], costumes: vec![], animations: vec![],
            rml_sprite: None, category_defs: vec![], blocks: Default::default(), variables: Default::default(), nodes: vec![],
        };
        obj.hitbox.shape = "none".into();
        auto_fit_hitbox(&mut obj, 64.0, 48.0);
        assert_eq!((obj.hitbox.shape.as_str(), obj.hitbox.width, obj.hitbox.height, obj.hitbox.offset_x, obj.hitbox.offset_y), ("box", 64.0, 48.0, 0.0, 0.0));
        assert_eq!((crate::sprite_studio_canvas::MIN_STUDIO_ZOOM, crate::sprite_studio_canvas::MAX_STUDIO_ZOOM), (0.10, 32.0));
        assert_eq!(clamp_studio_zoom(0.01), 0.10);
        assert_eq!(clamp_studio_zoom(50.0), 32.0);
    }
}
