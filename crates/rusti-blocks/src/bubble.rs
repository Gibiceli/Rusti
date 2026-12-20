use crate::catalog::BlockShape;
use crate::layout::BlockLayout;
use crate::reporters;
use egui::epaint::Shape;
use egui::{Align2, Color32, Context, FontId, Id, LayerId, Order, Pos2, Rect, Rounding, Stroke, Vec2};
use std::time::Duration;

/// Busca el `BlockShape` y `Rect` de cabecera para un bloque en las pilas ya calculadas.
pub fn find_expr_rect(stacks: &[Vec<BlockLayout>], id: &str) -> Option<Rect> {
    fn walk(list: &[BlockLayout], id: &str) -> Option<Rect> {
        for l in list {
            if l.id == id && reporters::is_expr_shape(l.shape) {
                return Some(Rect::from_min_size(l.pos, Vec2::new(l.width, l.header_h)));
            }
            if let Some(r) = walk(&l.sub1, id).or_else(|| walk(&l.sub2, id)) { return Some(r); }
        }
        None
    }
    stacks.iter().find_map(|s| walk(s, id))
}

pub fn shape_matches_expr(shape: BlockShape) -> bool {
    reporters::is_expr_shape(shape)
}

pub const BUBBLE_LIFETIME_SECS: f64 = 3.0;

#[derive(Debug, Clone)]
pub enum BubbleRequest {
    Block { block_id: String, rect: Rect },
    Palette { opcode: String, rect: Rect },
}

#[derive(Debug, Clone)]
pub struct InspectBubble {
    pub text: String,
    pub anchor: Rect,
    pub shown_at: f64,
}

impl InspectBubble {
    pub fn new(text: String, anchor: Rect, now: f64) -> Self {
        Self { text, anchor, shown_at: now }
    }

    pub fn remaining(&self, now: f64) -> f64 {
        BUBBLE_LIFETIME_SECS - (now - self.shown_at)
    }
}

/// Dibuja un globito flotante estilo Scratch encima de `bubble.anchor` con flechita hacia abajo.
/// Se cierra automáticamente pasados ~3 segundos.
pub fn paint_inspect_bubble(ctx: &Context, bubble: &mut Option<InspectBubble>) {
    let Some(b) = bubble.as_ref() else { return };
    let now = ctx.input(|i| i.time);
    let rem = b.remaining(now);
    if rem <= 0.0 {
        *bubble = None;
        return;
    }
    ctx.request_repaint_after(Duration::from_secs_f64(rem.min(0.25)));

    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("rusti_inspect_bubble")));
    let font = FontId::proportional(11.5);
    let display = if b.text.is_empty() { " " } else { b.text.as_str() };
    let galley = painter.layout_no_wrap(display.to_string(), font.clone(), Color32::BLACK);
    let pad = Vec2::new(10.0, 5.0);
    let bw = (galley.size().x + pad.x * 2.0).max(34.0);
    let bh = (galley.size().y + pad.y * 2.0).max(22.0);
    let arrow_h = 6.0;
    let arrow_hw = 5.5;

    let screen = ctx.screen_rect();
    let cx = b.anchor.center().x;
    let bx = (cx - bw * 0.5).clamp(screen.min.x + 6.0, (screen.max.x - bw - 6.0).max(screen.min.x + 6.0));
    let by = (b.anchor.min.y - bh - arrow_h - 4.0).max(screen.min.y + 6.0);
    let rect = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, bh));

    // Sombra suave
    let shadow_rect = rect.translate(Vec2::new(0.0, 2.0));
    painter.rect_filled(shadow_rect, Rounding::same(6.0), Color32::from_rgba_unmultiplied(0, 0, 0, 48));

    // Cuerpo del globo estilo Scratch
    let bg = Color32::from_rgb(252, 253, 252);
    let border = Color32::from_rgb(185, 198, 191);
    painter.rect(rect, Rounding::same(6.0), bg, Stroke::new(1.2_f32, border));

    // Flechita apuntando hacia abajo (hacia el bloque clicado)
    let tip_x = cx.clamp(rect.min.x + arrow_hw + 4.0, rect.max.x - arrow_hw - 4.0);
    let base_y = rect.max.y - 0.5;
    let tri = vec![
        Pos2::new(tip_x - arrow_hw, base_y),
        Pos2::new(tip_x + arrow_hw, base_y),
        Pos2::new(tip_x, base_y + arrow_h),
    ];
    painter.add(Shape::convex_polygon(tri, bg, Stroke::NONE));
    painter.line_segment([Pos2::new(tip_x - arrow_hw, base_y + 0.5), Pos2::new(tip_x, base_y + arrow_h)], Stroke::new(1.2_f32, border));
    painter.line_segment([Pos2::new(tip_x, base_y + arrow_h), Pos2::new(tip_x + arrow_hw, base_y + 0.5)], Stroke::new(1.2_f32, border));

    painter.text(rect.center(), Align2::CENTER_CENTER, display, font, Color32::from_rgb(32, 42, 37));
}
