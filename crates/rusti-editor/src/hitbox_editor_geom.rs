use eframe::egui::{Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Stroke, Vec2};
use rusti_player::project::SpriteDef;

pub(crate) const MIN_BOX_SIZE: f32 = 4.0;
pub(crate) const MAX_BOX_SIZE: f32 = 500.0;

pub(crate) fn round_half(v: f32) -> f32 {
    (v * 2.0).round() * 0.5
}

pub fn resize_box_edges(
    mut left: f32,
    mut right: f32,
    mut bottom: f32,
    mut top: f32,
    dx: i8,
    dy: i8,
    world_pos: Pos2,
) -> (f32, f32, f32, f32) {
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

pub(crate) fn auto_fit_hitbox(obj: &mut SpriteDef, world_w: f32, world_h: f32) {
    if obj.hitbox.shape == "none" { obj.hitbox.shape = "box".to_string(); }
    obj.hitbox.width = world_w.round().clamp(MIN_BOX_SIZE, MAX_BOX_SIZE);
    obj.hitbox.height = world_h.round().clamp(MIN_BOX_SIZE, MAX_BOX_SIZE);
    obj.hitbox.radius = (world_w.min(world_h) * 0.5).round().clamp(1.0, MAX_BOX_SIZE);
    obj.hitbox.offset_x = 0.0;
    obj.hitbox.offset_y = 0.0;
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum HandleKind {
    Box(i8, i8),
    Circle,
}

pub(crate) fn compute_handles(center: Pos2, rect: Rect, radius_px: f32, is_circle: bool) -> Vec<(HandleKind, Pos2)> {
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

pub(crate) fn handle_cursor(kind: HandleKind) -> CursorIcon {
    match kind {
        HandleKind::Circle | HandleKind::Box(_, 0) => CursorIcon::ResizeHorizontal,
        HandleKind::Box(0, _) => CursorIcon::ResizeVertical,
        HandleKind::Box(dx, dy) if dx * dy > 0 => CursorIcon::ResizeNeSw,
        HandleKind::Box(_, _) => CursorIcon::ResizeNwSe,
    }
}

pub(crate) fn draw_pivot_axes(painter: &Painter, rect: Rect, origin: Pos2, (snap_x, snap_y): (bool, bool)) {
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

