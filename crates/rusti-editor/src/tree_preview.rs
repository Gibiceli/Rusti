use eframe::egui::{self, Color32, Painter, Pos2, Rect, RichText, Rounding, Stroke, TextureHandle, Ui, Vec2};
use rusti_player::project::SpriteDef;

pub fn paint_chevron(painter: &Painter, rect: Rect, expanded: bool, color: Color32) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.28).max(2.5);
    let pts = if expanded {
        vec![
            Pos2::new(c.x - r, c.y - r * 0.55),
            Pos2::new(c.x + r, c.y - r * 0.55),
            Pos2::new(c.x, c.y + r * 0.7),
        ]
    } else {
        vec![
            Pos2::new(c.x - r * 0.55, c.y - r),
            Pos2::new(c.x + r * 0.7, c.y),
            Pos2::new(c.x - r * 0.55, c.y + r),
        ]
    };
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

pub fn paint_folder_icon(painter: &Painter, rect: Rect, open: bool, color: Color32) {
    let r = rect.shrink2(Vec2::new(1.0, 2.0));
    let tab = Rect::from_min_size(r.min, Vec2::new(r.width() * 0.46, r.height() * 0.30));
    painter.rect_filled(tab, Rounding::same(2.0), color);
    let body_top = r.min.y + r.height() * 0.18;
    let body = Rect::from_min_max(Pos2::new(r.min.x, body_top), r.max);
    let fill = if open {
        color.linear_multiply(1.12)
    } else {
        color
    };
    painter.rect_filled(body, Rounding::same(2.0), fill);
    if open {
        let flap = Rect::from_min_max(
            Pos2::new(r.min.x + 1.0, body_top + r.height() * 0.26),
            Pos2::new(r.max.x - 1.0, r.max.y - 1.0),
        );
        painter.rect_filled(flap, Rounding::same(1.5), Color32::from_white_alpha(28));
    }
}

pub fn paint_object_icon(painter: &Painter, rect: Rect, is_stage: bool, color: Color32) {
    let r = rect.shrink(2.0);
    if is_stage {
        painter.rect_filled(r, Rounding::same(2.0), Color32::from_rgb(56, 78, 70));
        painter.rect_stroke(r, Rounding::same(2.0), Stroke::new(1.3_f32, color));
        let hill = vec![
            Pos2::new(r.left() + 2.0, r.bottom() - 2.0),
            Pos2::new(r.center().x - 1.5, r.center().y),
            Pos2::new(r.center().x + 2.0, r.bottom() - 3.5),
            Pos2::new(r.right() - 2.0, r.bottom() - 2.0),
        ];
        painter.add(egui::Shape::convex_polygon(
            hill,
            Color32::from_rgb(112, 178, 146),
            Stroke::NONE,
        ));
    } else {
        let c = r.center();
        let rad = (r.width().min(r.height()) * 0.44).max(3.0);
        painter.circle_filled(c, rad, color);
        painter.circle_stroke(c, rad, Stroke::new(1.0_f32, Color32::from_white_alpha(60)));
    }
}

pub fn show_thumbnail(
    ui: &mut Ui,
    size: f32,
    tex: Option<&TextureHandle>,
    is_stage: bool,
) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let painter = ui.painter();
    if let Some(t) = tex {
        let bg = Rect::from_center_size(rect.center(), Vec2::splat(size));
        if is_stage {
            painter.rect_filled(bg, Rounding::same(2.0), Color32::from_rgb(38, 48, 44));
        }
        let tsz = t.size_vec2();
        let scale = (size / tsz.x.max(1.0)).min(size / tsz.y.max(1.0));
        let draw_sz = tsz * scale;
        let dst = Rect::from_center_size(rect.center(), draw_sz);
        painter.image(
            t.id(),
            dst,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        let color = if is_stage {
            Color32::from_rgb(142, 198, 170)
        } else {
            Color32::from_rgb(104, 178, 144)
        };
        paint_object_icon(painter, rect, is_stage, color);
    }
    rect
}

pub fn show_object_hover_card(ui: &mut Ui, obj: &SpriteDef, tex: Option<&TextureHandle>) {
    ui.set_min_width(210.0);
    ui.horizontal(|ui| {
        let (frame_rect, _) = ui.allocate_exact_size(Vec2::splat(72.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(frame_rect, Rounding::same(6.0), Color32::from_rgb(30, 38, 35));
        ui.painter().rect_stroke(
            frame_rect,
            Rounding::same(6.0),
            Stroke::new(1.0_f32, Color32::from_rgb(66, 86, 76)),
        );
        if let Some(t) = tex {
            let tsz = t.size_vec2();
            let scale = (62.0 / tsz.x.max(1.0)).min(62.0 / tsz.y.max(1.0));
            let dst = Rect::from_center_size(frame_rect.center(), tsz * scale);
            ui.painter().image(
                t.id(),
                dst,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            paint_object_icon(
                ui.painter(),
                frame_rect.shrink(14.0),
                obj.is_stage,
                Color32::from_rgb(104, 178, 144),
            );
        }

        ui.vertical(|ui| {
            ui.label(RichText::new(&obj.name).strong().size(14.0));
            let folder_txt = if obj.is_stage {
                "Stage".to_string()
            } else if obj.folder.trim().is_empty() {
                "(Raíz)".to_string()
            } else {
                obj.folder.clone()
            };
            ui.label(RichText::new(format!("Carpeta: {}", folder_txt)).small().weak());
            ui.label(
                RichText::new(format!("Pos: ({:.0}, {:.0})", obj.x, obj.y))
                    .small()
                    .monospace(),
            );
            ui.label(
                RichText::new(format!("Escala: {:.0}% · Dir: {:.0}°", obj.size, obj.direction))
                    .small()
                    .monospace(),
            );
            ui.label(
                RichText::new(format!(
                    "Hitbox: {} · {} disfraces · {} bloques",
                    obj.hitbox.shape,
                    obj.costumes.len(),
                    obj.blocks.len()
                ))
                .small(),
            );
        });
    });
}

