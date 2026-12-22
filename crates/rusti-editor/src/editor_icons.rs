use eframe::egui::{self, Color32, Painter, Pos2, Rect, Response, Rounding, Sense, Shape, Stroke, Ui, Vec2};

// Sober dark studio palette (neutral charcoal + crisp accent only for active tool / guides).
pub const STUDIO_BG: Color32 = Color32::from_rgb(24, 26, 31);          // #181A1F
pub const STUDIO_PANEL: Color32 = Color32::from_rgb(32, 35, 42);       // #20232A
pub const STUDIO_ELEVATED: Color32 = Color32::from_rgb(38, 42, 51);    // #262A33
pub const STUDIO_BORDER: Color32 = Color32::from_rgb(46, 51, 61);      // #2E333D
pub const STUDIO_ACCENT: Color32 = Color32::from_rgb(59, 130, 246);    // #3B82F6
pub const STUDIO_GUIDE_CYAN: Color32 = Color32::from_rgb(0, 191, 165); // #00BFA5
pub const STUDIO_GUIDE_AMBER: Color32 = Color32::from_rgb(245, 158, 11);
pub const STUDIO_TEXT: Color32 = Color32::from_rgb(229, 231, 235);
pub const STUDIO_MUTED: Color32 = Color32::from_rgb(156, 163, 175);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioIcon {
    SelectPan,
    Pivot,
    NineSlice,
    Hitbox,
    Grid,
    MagnetSnap,
    OnionSkin,
    EyeOpen,
    EyeClosed,
    Play,
    Pause,
    Stop,
    StepBack,
    StepForward,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    Import,
    XmlAtlas,
    Duplicate,
    Trash,
    Plus,
}

/// Draws a minimalist anti-aliased vector icon (1.4–1.6 px strokes) inside `rect`.
pub fn draw_studio_icon(painter: &Painter, rect: Rect, icon: StudioIcon, color: Color32) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.36).max(3.5);
    let st = Stroke::new(1.5_f32, color);
    let p = |dx: f32, dy: f32| Pos2::new(c.x + dx * r, c.y + dy * r);

    match icon {
        StudioIcon::SelectPan => {
            let pts = vec![p(-0.45, -0.82), p(-0.45, 0.58), p(-0.10, 0.25), p(0.22, 0.82), p(0.45, 0.70), p(0.14, 0.14), p(0.60, 0.12)];
            painter.add(Shape::closed_line(pts, st));
        }
        StudioIcon::Pivot => {
            painter.circle_stroke(c, r * 0.48, st);
            painter.line_segment([p(-0.92, 0.0), p(-0.32, 0.0)], st);
            painter.line_segment([p(0.32, 0.0), p(0.92, 0.0)], st);
            painter.line_segment([p(0.0, -0.92), p(0.0, -0.32)], st);
            painter.line_segment([p(0.0, 0.32), p(0.0, 0.92)], st);
            painter.circle_filled(c, 1.3, color);
        }
        StudioIcon::NineSlice => {
            painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(r * 1.65)), Rounding::same(1.0), st);
            let thin = Stroke::new(1.1_f32, color);
            for d in [-0.30, 0.30] {
                painter.line_segment([p(d, -0.82), p(d, 0.82)], thin);
                painter.line_segment([p(-0.82, d), p(0.82, d)], thin);
            }
        }
        StudioIcon::Hitbox => {
            let s = 0.72;
            let corner = 0.34;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                painter.line_segment([p(sx * s, sy * s), p(sx * (s - corner), sy * s)], st);
                painter.line_segment([p(sx * s, sy * s), p(sx * s, sy * (s - corner))], st);
            }
            painter.circle_stroke(c, r * 0.24, Stroke::new(1.2_f32, color));
        }
        StudioIcon::Grid => {
            painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(r * 1.6)), Rounding::ZERO, Stroke::new(1.2_f32, color));
            let thin = Stroke::new(1.1_f32, color);
            painter.line_segment([p(-0.26, -0.80), p(-0.26, 0.80)], thin);
            painter.line_segment([p(0.26, -0.80), p(0.26, 0.80)], thin);
            painter.line_segment([p(-0.80, -0.26), p(0.80, -0.26)], thin);
            painter.line_segment([p(-0.80, 0.26), p(0.80, 0.26)], thin);
        }
        StudioIcon::MagnetSnap => {
            let segs = 12usize;
            let rad = r * 0.56;
            let center_arc = Pos2::new(c.x, c.y + r * 0.08);
            let pts: Vec<Pos2> = (0..=segs).map(|i| {
                let a = std::f32::consts::PI * (i as f32 / segs as f32);
                Pos2::new(center_arc.x + a.cos() * rad, center_arc.y + a.sin() * rad)
            }).collect();
            painter.add(Shape::line(pts, st));
            painter.line_segment([Pos2::new(c.x - rad, c.y + r * 0.08), Pos2::new(c.x - rad, c.y - r * 0.72)], st);
            painter.line_segment([Pos2::new(c.x + rad, c.y + r * 0.08), Pos2::new(c.x + rad, c.y - r * 0.72)], st);
            painter.line_segment([Pos2::new(c.x - rad - 1.2, c.y - r * 0.42), Pos2::new(c.x - rad + 1.2, c.y - r * 0.42)], st);
            painter.line_segment([Pos2::new(c.x + rad - 1.2, c.y - r * 0.42), Pos2::new(c.x + rad + 1.2, c.y - r * 0.42)], st);
        }
        StudioIcon::OnionSkin => {
            painter.circle_stroke(p(-0.24, 0.0), r * 0.56, Stroke::new(1.25_f32, color.gamma_multiply(0.55)));
            painter.circle_stroke(p(0.24, 0.0), r * 0.56, st);
        }
        StudioIcon::EyeOpen => {
            let top = vec![p(-0.88, 0.0), p(-0.42, -0.50), p(0.0, -0.60), p(0.42, -0.50), p(0.88, 0.0)];
            let bot = vec![p(-0.88, 0.0), p(-0.42, 0.50), p(0.0, 0.60), p(0.42, 0.50), p(0.88, 0.0)];
            painter.add(Shape::line(top, st));
            painter.add(Shape::line(bot, st));
            painter.circle_filled(c, r * 0.24, color);
        }
        StudioIcon::EyeClosed => {
            let arc = vec![p(-0.82, -0.05), p(-0.38, 0.34), p(0.0, 0.42), p(0.38, 0.34), p(0.82, -0.05)];
            painter.add(Shape::line(arc, st));
            painter.line_segment([p(-0.72, 0.66), p(0.72, -0.66)], st);
        }
        StudioIcon::Play => {
            let pts = vec![p(-0.45, -0.68), p(0.68, 0.0), p(-0.45, 0.68)];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        StudioIcon::Pause => {
            painter.rect_filled(Rect::from_min_max(p(-0.56, -0.66), p(-0.16, 0.66)), Rounding::same(0.8), color);
            painter.rect_filled(Rect::from_min_max(p(0.16, -0.66), p(0.56, 0.66)), Rounding::same(0.8), color);
        }
        StudioIcon::Stop => {
            painter.rect_filled(Rect::from_center_size(c, Vec2::splat(r * 1.15)), Rounding::same(1.0), color);
        }
        StudioIcon::StepBack => {
            painter.line_segment([p(-0.60, -0.64), p(-0.60, 0.64)], Stroke::new(1.8_f32, color));
            let pts = vec![p(0.56, -0.64), p(-0.34, 0.0), p(0.56, 0.64)];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        StudioIcon::StepForward => {
            let pts = vec![p(-0.56, -0.64), p(0.34, 0.0), p(-0.56, 0.64)];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            painter.line_segment([p(0.60, -0.64), p(0.60, 0.64)], Stroke::new(1.8_f32, color));
        }
        StudioIcon::ZoomIn | StudioIcon::ZoomOut => {
            let lens = p(-0.14, -0.14);
            painter.circle_stroke(lens, r * 0.56, st);
            painter.line_segment([p(0.26, 0.26), p(0.78, 0.78)], Stroke::new(1.7_f32, color));
            painter.line_segment([Pos2::new(lens.x - r * 0.28, lens.y), Pos2::new(lens.x + r * 0.28, lens.y)], st);
            if icon == StudioIcon::ZoomIn {
                painter.line_segment([Pos2::new(lens.x, lens.y - r * 0.28), Pos2::new(lens.x, lens.y + r * 0.28)], st);
            }
        }
        StudioIcon::ZoomFit => {
            let s = 0.76;
            let l = 0.34;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                painter.line_segment([p(sx * s, sy * s), p(sx * (s - l), sy * s)], st);
                painter.line_segment([p(sx * s, sy * s), p(sx * s, sy * (s - l))], st);
            }
            painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(r * 0.62)), Rounding::ZERO, Stroke::new(1.1_f32, color));
        }
        StudioIcon::Import => {
            painter.line_segment([p(0.0, -0.78), p(0.0, 0.24)], st);
            painter.line_segment([p(-0.36, -0.08), p(0.0, 0.28)], st);
            painter.line_segment([p(0.36, -0.08), p(0.0, 0.28)], st);
            painter.add(Shape::line(vec![p(-0.76, 0.22), p(-0.76, 0.72), p(0.76, 0.72), p(0.76, 0.22)], st));
        }
        StudioIcon::XmlAtlas => {
            painter.rect_stroke(Rect::from_min_max(p(-0.76, -0.72), p(-0.08, -0.08)), Rounding::ZERO, Stroke::new(1.3_f32, color));
            painter.rect_stroke(Rect::from_min_max(p(0.12, -0.72), p(0.76, -0.08)), Rounding::ZERO, Stroke::new(1.3_f32, color));
            painter.rect_stroke(Rect::from_min_max(p(-0.76, 0.12), p(0.14, 0.72)), Rounding::ZERO, Stroke::new(1.3_f32, color));
            painter.rect_stroke(Rect::from_min_max(p(0.32, 0.12), p(0.76, 0.72)), Rounding::ZERO, Stroke::new(1.3_f32, color));
        }
        StudioIcon::Duplicate => {
            painter.rect_stroke(Rect::from_min_max(p(-0.72, -0.72), p(0.24, 0.24)), Rounding::same(1.0), Stroke::new(1.3_f32, color));
            painter.rect_stroke(Rect::from_min_max(p(-0.24, -0.24), p(0.72, 0.72)), Rounding::same(1.0), st);
        }
        StudioIcon::Trash => {
            painter.line_segment([p(-0.70, -0.44), p(0.70, -0.44)], st);
            painter.line_segment([p(-0.26, -0.70), p(0.26, -0.70)], st);
            painter.add(Shape::line(vec![p(-0.50, -0.44), p(-0.40, 0.72), p(0.40, 0.72), p(0.50, -0.44)], st));
            painter.line_segment([p(0.0, -0.18), p(0.0, 0.46)], Stroke::new(1.2_f32, color));
        }
        StudioIcon::Plus => {
            painter.line_segment([p(-0.68, 0.0), p(0.68, 0.0)], st);
            painter.line_segment([p(0.0, -0.68), p(0.0, 0.68)], st);
        }
    }
}

/// Compact reusable icon button (28×28) with crisp active highlight and shortcut tooltip.
pub fn tool_icon_button(ui: &mut Ui, icon: StudioIcon, active: bool, tooltip: &str) -> Response {
    small_icon_button(ui, icon, active, 28.0, tooltip)
}

/// Square vector-icon button of configurable `size` with sober studio styling.
pub fn small_icon_button(ui: &mut Ui, icon: StudioIcon, active: bool, size: f32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let bg = if active {
        STUDIO_ACCENT.gamma_multiply(0.22)
    } else if resp.hovered() {
        Color32::from_rgb(48, 53, 64)
    } else {
        Color32::TRANSPARENT
    };
    let border = if active {
        Stroke::new(1.2_f32, STUDIO_ACCENT)
    } else if resp.hovered() {
        Stroke::new(1.0_f32, STUDIO_BORDER)
    } else {
        Stroke::NONE
    };
    let fg = if active {
        Color32::from_rgb(147, 197, 253)
    } else if resp.hovered() {
        STUDIO_TEXT
    } else {
        STUDIO_MUTED
    };
    ui.painter().rect(rect, Rounding::same(4.0), bg, border);
    draw_studio_icon(ui.painter(), rect, icon, fg);
    if !tooltip.is_empty() {
        resp.on_hover_text(tooltip)
    } else {
        resp
    }
}

/// Compact vector-icon + short label button used in toolbars.
pub fn icon_text_button(ui: &mut Ui, icon: StudioIcon, label: &str, active: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(12.0), STUDIO_TEXT);
    let desired = Vec2::new(24.0 + galley.size().x + 8.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let bg = if active {
        STUDIO_ACCENT.gamma_multiply(0.22)
    } else if resp.hovered() {
        Color32::from_rgb(52, 57, 68)
    } else {
        STUDIO_ELEVATED
    };
    let border_col = if active { STUDIO_ACCENT } else { STUDIO_BORDER };
    let fg = if active { Color32::from_rgb(147, 197, 253) } else { STUDIO_TEXT };
    ui.painter().rect(rect, Rounding::same(4.0), bg, Stroke::new(1.0_f32, border_col));
    let icon_rect = Rect::from_min_size(Pos2::new(rect.min.x + 4.0, rect.min.y + 2.0), Vec2::splat(20.0));
    draw_studio_icon(ui.painter(), icon_rect, icon, fg);
    ui.painter().galley(Pos2::new(rect.min.x + 25.0, rect.center().y - galley.size().y * 0.5), galley, fg);
    resp
}

