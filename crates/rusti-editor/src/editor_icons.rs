use eframe::egui::{Color32, Painter, Pos2, Rect, Rounding, Shape, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioIcon {
    Play,
    Pause,
    Stop,
    StepBack,
    StepForward,
    ZoomIn,
    ZoomOut,
    Fit,
    Trash,
    Back,
    Plus,
    Pencil,
    Copy,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Check,
    Close,
    Image,
    Layers,
    Target,
    Sliders,
    Grid,
    Magnet,
    Brush,
    Eye,
    EyeOff,
    PanelRight,
    Undo,
    Redo,
    Eraser,
    Line,
    Rect,
    Circle,
    Bucket,
    Eyedropper,
    Cursor,
    ExternalLink,
    MirrorX,
    Lock,
    #[allow(dead_code)]
    Save,
}

/// Draws a minimalist anti-aliased vector icon (1.4–1.6 px strokes) inside `rect`.
pub fn draw_studio_icon(painter: &Painter, rect: Rect, icon: StudioIcon, color: Color32) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.36).max(3.5);
    let st = Stroke::new(1.5_f32, color);
    let thin = Stroke::new(1.25_f32, color);
    let p = |dx: f32, dy: f32| Pos2::new(c.x + dx * r, c.y + dy * r);

    match icon {
        StudioIcon::Play => {
            painter.add(Shape::convex_polygon(vec![p(-0.42, -0.68), p(0.70, 0.0), p(-0.42, 0.68)], color, Stroke::NONE));
        }
        StudioIcon::Pause => {
            painter.rect_filled(Rect::from_min_max(p(-0.56, -0.66), p(-0.16, 0.66)), Rounding::same(0.8), color);
            painter.rect_filled(Rect::from_min_max(p(0.16, -0.66), p(0.56, 0.66)), Rounding::same(0.8), color);
        }
        StudioIcon::Stop => {
            painter.rect_filled(Rect::from_center_size(c, Vec2::splat(r * 1.15)), Rounding::same(1.2), color);
        }
        StudioIcon::StepBack => {
            painter.line_segment([p(-0.58, -0.64), p(-0.58, 0.64)], Stroke::new(1.8_f32, color));
            painter.add(Shape::convex_polygon(vec![p(0.56, -0.64), p(-0.34, 0.0), p(0.56, 0.64)], color, Stroke::NONE));
        }
        StudioIcon::StepForward => {
            painter.add(Shape::convex_polygon(vec![p(-0.56, -0.64), p(0.34, 0.0), p(-0.56, 0.64)], color, Stroke::NONE));
            painter.line_segment([p(0.58, -0.64), p(0.58, 0.64)], Stroke::new(1.8_f32, color));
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
        StudioIcon::Fit => {
            for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                painter.add(Shape::line(vec![p(sx * 0.30, sy * 0.72), p(sx * 0.72, sy * 0.72), p(sx * 0.72, sy * 0.30)], st));
            }
            painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(r * 0.44)), Rounding::same(1.0), thin);
        }
        StudioIcon::Trash => {
            painter.line_segment([p(-0.70, -0.44), p(0.70, -0.44)], st);
            painter.line_segment([p(-0.26, -0.70), p(0.26, -0.70)], st);
            painter.add(Shape::line(vec![p(-0.50, -0.44), p(-0.40, 0.72), p(0.40, 0.72), p(0.50, -0.44)], st));
            painter.line_segment([p(0.0, -0.18), p(0.0, 0.46)], thin);
        }
        StudioIcon::Back => {
            painter.line_segment([p(0.72, 0.0), p(-0.62, 0.0)], st);
            painter.add(Shape::line(vec![p(-0.12, -0.52), p(-0.66, 0.0), p(-0.12, 0.52)], st));
        }
        StudioIcon::Plus => {
            painter.line_segment([p(-0.64, 0.0), p(0.64, 0.0)], st);
            painter.line_segment([p(0.0, -0.64), p(0.0, 0.64)], st);
        }
        StudioIcon::Pencil => {
            painter.add(Shape::line(vec![p(-0.62, 0.62), p(-0.50, 0.16), p(0.32, -0.66), p(0.68, -0.30), p(-0.14, 0.52), p(-0.62, 0.62)], thin));
            painter.line_segment([p(0.14, -0.48), p(0.50, -0.12)], thin);
        }
        StudioIcon::Copy => {
            painter.rect_stroke(Rect::from_min_max(p(-0.66, -0.66), p(0.22, 0.24)), Rounding::same(1.5), thin);
            painter.rect_filled(Rect::from_min_max(p(-0.20, -0.22), p(0.68, 0.68)), Rounding::same(1.5), color.gamma_multiply(0.14));
            painter.rect_stroke(Rect::from_min_max(p(-0.20, -0.22), p(0.68, 0.68)), Rounding::same(1.5), thin);
        }
        StudioIcon::ArrowUp => {
            painter.line_segment([p(0.0, 0.64), p(0.0, -0.56)], st);
            painter.add(Shape::line(vec![p(-0.46, -0.10), p(0.0, -0.60), p(0.46, -0.10)], st));
        }
        StudioIcon::ArrowDown => {
            painter.line_segment([p(0.0, -0.64), p(0.0, 0.56)], st);
            painter.add(Shape::line(vec![p(-0.46, 0.10), p(0.0, 0.60), p(0.46, 0.10)], st));
        }
        StudioIcon::ArrowLeft => {
            painter.add(Shape::line(vec![p(0.26, -0.54), p(-0.34, 0.0), p(0.26, 0.54)], st));
        }
        StudioIcon::ArrowRight => {
            painter.add(Shape::line(vec![p(-0.26, -0.54), p(0.34, 0.0), p(-0.26, 0.54)], st));
        }
        StudioIcon::Check => {
            painter.add(Shape::line(vec![p(-0.60, 0.06), p(-0.16, 0.52), p(0.66, -0.48)], st));
        }
        StudioIcon::Close => {
            painter.line_segment([p(-0.52, -0.52), p(0.52, 0.52)], st);
            painter.line_segment([p(0.52, -0.52), p(-0.52, 0.52)], st);
        }
        StudioIcon::Image => {
            let box_r = Rect::from_min_max(p(-0.74, -0.62), p(0.74, 0.62));
            painter.rect_stroke(box_r, Rounding::same(2.0), thin);
            painter.circle_filled(p(-0.34, -0.24), (r * 0.17).max(1.2), color);
            painter.add(Shape::line(vec![p(-0.62, 0.46), p(-0.16, -0.02), p(0.18, 0.28), p(0.44, 0.02), p(0.64, 0.46)], thin));
        }
        StudioIcon::Layers => {
            painter.add(Shape::line(vec![p(0.0, -0.66), p(0.72, -0.24), p(0.0, 0.18), p(-0.72, -0.24), p(0.0, -0.66)], thin));
            painter.add(Shape::line(vec![p(-0.72, 0.16), p(0.0, 0.56), p(0.72, 0.16)], thin));
        }
        StudioIcon::Target => {
            painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(r * 1.18)), Rounding::same(1.5), thin);
            painter.line_segment([p(-0.82, 0.0), p(-0.36, 0.0)], thin);
            painter.line_segment([p(0.36, 0.0), p(0.82, 0.0)], thin);
            painter.line_segment([p(0.0, -0.82), p(0.0, -0.36)], thin);
            painter.line_segment([p(0.0, 0.36), p(0.0, 0.82)], thin);
            painter.circle_filled(c, (r * 0.18).max(1.2), color);
        }
        StudioIcon::Sliders => {
            for (y, kx) in [(-0.46_f32, -0.22_f32), (0.0, 0.32), (0.46, -0.08)] {
                painter.line_segment([p(-0.68, y), p(0.68, y)], thin);
                painter.circle_filled(p(kx, y), (r * 0.21).max(1.5), color);
            }
        }
        StudioIcon::Grid => {
            let b = Rect::from_center_size(c, Vec2::splat(r * 1.32));
            painter.rect_stroke(b, Rounding::same(1.5), thin);
            painter.line_segment([p(-0.22, -0.66), p(-0.22, 0.66)], thin);
            painter.line_segment([p(0.22, -0.66), p(0.22, 0.66)], thin);
            painter.line_segment([p(-0.66, -0.22), p(0.66, -0.22)], thin);
            painter.line_segment([p(-0.66, 0.22), p(0.66, 0.22)], thin);
        }
        StudioIcon::Magnet => {
            painter.add(Shape::line(vec![p(-0.50, -0.62), p(-0.50, 0.18), p(-0.28, 0.56), p(0.28, 0.56), p(0.50, 0.18), p(0.50, -0.62)], st));
            painter.line_segment([p(-0.66, -0.34), p(-0.34, -0.34)], st);
            painter.line_segment([p(0.34, -0.34), p(0.66, -0.34)], st);
        }
        StudioIcon::Brush => {
            painter.line_segment([p(-0.18, 0.18), p(0.62, -0.62)], Stroke::new(1.8_f32, color));
            painter.circle_filled(p(-0.36, 0.36), (r * 0.28).max(1.8), color);
            painter.line_segment([p(-0.66, 0.64), p(-0.36, 0.56)], thin);
        }
        StudioIcon::Eye => {
            painter.add(Shape::line(vec![p(-0.76, 0.0), p(-0.26, -0.44), p(0.26, -0.44), p(0.76, 0.0), p(0.26, 0.44), p(-0.26, 0.44), p(-0.76, 0.0)], thin));
            painter.circle_filled(c, (r * 0.24).max(1.4), color);
        }
        StudioIcon::EyeOff => {
            painter.add(Shape::line(vec![p(-0.74, 0.0), p(-0.24, -0.40), p(0.24, -0.40), p(0.74, 0.0)], thin));
            painter.add(Shape::line(vec![p(-0.62, 0.58), p(0.62, -0.58)], st));
        }
        StudioIcon::PanelRight => {
            painter.rect_stroke(Rect::from_min_max(p(-0.74, -0.62), p(0.74, 0.62)), Rounding::same(2.0), thin);
            painter.line_segment([p(0.24, -0.62), p(0.24, 0.62)], thin);
            painter.rect_filled(Rect::from_min_max(p(0.26, -0.58), p(0.70, 0.58)), Rounding::same(1.0), color.gamma_multiply(0.32));
        }
        StudioIcon::Undo => {
            painter.add(Shape::line(vec![p(-0.56, -0.18), p(0.20, -0.18), p(0.56, 0.08), p(0.56, 0.48), p(0.20, 0.64)], st));
            painter.add(Shape::line(vec![p(-0.20, -0.54), p(-0.60, -0.18), p(-0.20, 0.18)], st));
        }
        StudioIcon::Redo => {
            painter.add(Shape::line(vec![p(0.56, -0.18), p(-0.20, -0.18), p(-0.56, 0.08), p(-0.56, 0.48), p(-0.20, 0.64)], st));
            painter.add(Shape::line(vec![p(0.20, -0.54), p(0.60, -0.18), p(0.20, 0.18)], st));
        }
        StudioIcon::Eraser => {
            painter.add(Shape::line(vec![p(-0.62, 0.24), p(0.12, -0.54), p(0.68, -0.02), p(-0.04, 0.68), p(-0.50, 0.68), p(-0.62, 0.24)], thin));
            painter.line_segment([p(-0.30, -0.08), p(0.28, 0.42)], thin);
            painter.line_segment([p(-0.68, 0.70), p(0.68, 0.70)], thin);
        }
        StudioIcon::Line => {
            painter.line_segment([p(-0.62, 0.58), p(0.62, -0.58)], st);
            painter.circle_filled(p(-0.62, 0.58), (r * 0.18).max(1.4), color);
            painter.circle_filled(p(0.62, -0.58), (r * 0.18).max(1.4), color);
        }
        StudioIcon::Rect => {
            painter.rect_stroke(Rect::from_center_size(c, Vec2::new(r * 1.38, r * 1.08)), Rounding::same(1.5), st);
        }
        StudioIcon::Circle => {
            painter.circle_stroke(c, r * 0.62, st);
        }
        StudioIcon::Bucket => {
            painter.add(Shape::line(vec![p(-0.54, -0.08), p(0.06, -0.66), p(0.58, -0.14), p(-0.02, 0.44), p(-0.54, -0.08)], thin));
            painter.add(Shape::convex_polygon(vec![p(0.56, 0.12), p(0.72, 0.48), p(0.56, 0.68), p(0.40, 0.48)], color, Stroke::NONE));
            painter.line_segment([p(-0.22, -0.38), p(-0.22, -0.68)], thin);
        }
        StudioIcon::Eyedropper => {
            painter.add(Shape::line(vec![p(-0.64, 0.64), p(-0.46, 0.24), p(0.18, -0.40), p(0.44, -0.14), p(-0.20, 0.50), p(-0.64, 0.64)], thin));
            painter.line_segment([p(0.12, -0.54), p(0.58, -0.08)], st);
            painter.line_segment([p(0.32, -0.46), p(0.56, -0.68)], st);
        }
        StudioIcon::Cursor => {
            painter.add(Shape::convex_polygon(vec![p(-0.44, -0.68), p(-0.44, 0.64), p(-0.10, 0.30), p(0.22, 0.72), p(0.42, 0.58), p(0.10, 0.18), p(0.52, 0.16)], color, Stroke::NONE));
        }
        StudioIcon::ExternalLink => {
            painter.add(Shape::line(vec![p(-0.10, -0.56), p(-0.66, -0.56), p(-0.66, 0.64), p(0.56, 0.64), p(0.56, 0.10)], thin));
            painter.line_segment([p(-0.08, 0.08), p(0.68, -0.68)], st);
            painter.add(Shape::line(vec![p(0.22, -0.68), p(0.68, -0.68), p(0.68, -0.22)], st));
        }
        StudioIcon::MirrorX => {
            painter.line_segment([p(0.0, -0.72), p(0.0, 0.72)], thin);
            painter.add(Shape::convex_polygon(vec![p(-0.18, -0.42), p(-0.70, 0.42), p(-0.18, 0.42)], color, Stroke::NONE));
            painter.add(Shape::line(vec![p(0.18, -0.42), p(0.70, 0.42), p(0.18, 0.42), p(0.18, -0.42)], thin));
        }
        StudioIcon::Lock => {
            painter.rect_stroke(Rect::from_min_max(p(-0.52, -0.06), p(0.52, 0.64)), Rounding::same(1.5), thin);
            painter.add(Shape::line(vec![p(-0.30, -0.06), p(-0.30, -0.46), p(0.0, -0.68), p(0.30, -0.46), p(0.30, -0.06)], thin));
        }
        StudioIcon::Save => {
            painter.add(Shape::line(vec![p(-0.62, -0.64), p(0.34, -0.64), p(0.62, -0.36), p(0.62, 0.64), p(-0.62, 0.64), p(-0.62, -0.64)], thin));
            painter.rect_stroke(Rect::from_min_max(p(-0.32, -0.64), p(0.26, -0.20)), Rounding::same(0.8), thin);
            painter.rect_stroke(Rect::from_min_max(p(-0.36, 0.14), p(0.36, 0.64)), Rounding::same(0.8), thin);
        }
    }
}
