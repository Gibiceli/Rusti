use crate::catalog::{BlockCatalog, BlockShape};
use crate::layout::extract_input_block_id;
use egui::epaint::{PathShape, Shape};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Stroke, Vec2};
use rusti_player::project::BlockDef;
use std::collections::{HashMap, HashSet};

/// Indica si la forma de un bloque admite plegado (`Hat`, `CBlock` o `CElse`).
pub fn is_collapsible(shape: BlockShape) -> bool {
    matches!(shape, BlockShape::Hat | BlockShape::CBlock | BlockShape::CElse | BlockShape::CMulti)
}

/// Altura adicional que ocupa la barra resumen de un bloque plegado.
pub fn collapsed_summary_h(zoom: f32) -> f32 {
    20.0 * zoom
}

/// Cuenta cuántos bloques descendientes quedarían ocultos al plegar `root_id`.
/// - Para `Hat`: recorre `next` y recursivamente cualquier `SUBSTACK`/`SUBSTACK2`/`next`.
/// - Para `CBlock`/`CElse`: recorre `SUBSTACK` y `SUBSTACK2` (sin contar su propio `next`).
pub fn count_collapsed_children(
    root_id: &str,
    shape: BlockShape,
    blocks: &HashMap<String, BlockDef>,
) -> usize {
    let Some(root) = blocks.get(root_id) else {
        return 0;
    };
    let mut stack: Vec<String> = Vec::new();
    match shape {
        BlockShape::Hat => {
            if let Some(nid) = &root.next {
                stack.push(nid.clone());
            }
        }
        BlockShape::CBlock | BlockShape::CElse | BlockShape::CMulti => {
            for key in root.inputs.keys().filter(|k| crate::multi_branch::is_substack_key(k)) {
                if let Some(cid) = extract_input_block_id(&root.inputs, key) {
                    stack.push(cid);
                }
            }
        }
        _ => return 0,
    }
    let mut visited = HashSet::from([root_id.to_string()]);
    let mut count = 0usize;
    while let Some(id) = stack.pop() {
        if !visited.insert(id.clone()) {
            continue;
        }
        let Some(blk) = blocks.get(&id) else {
            continue;
        };
        count += 1;
        if let Some(nid) = &blk.next {
            stack.push(nid.clone());
        }
        for key in blk.inputs.keys().filter(|k| crate::multi_branch::is_substack_key(k)) {
            if let Some(cid) = extract_input_block_id(&blk.inputs, key) {
                stack.push(cid);
            }
        }
    }
    count
}

/// Alterna el estado `collapsed` de un bloque `Hat`/`C` sin alterar sus enlaces `parent`/`next`/`inputs`.
pub fn toggle_collapsed(
    id: &str,
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
) -> bool {
    let Some(blk) = blocks.get_mut(id) else {
        return false;
    };
    let shape = catalog
        .get_block(&blk.opcode)
        .map(|s| s.shape)
        .unwrap_or(BlockShape::Stack);
    if !is_collapsible(shape) {
        return false;
    }
    blk.collapsed = !blk.collapsed;
    true
}

/// Calcula el rectángulo del botón pequeño de plegado situado **cerca del texto** del encabezado
/// (nunca pegado al extremo derecho cuando el bloque C se ensancha).
pub fn toggle_button_rect(header_rect: Rect, header_content_w: f32, zoom: f32) -> Rect {
    let size = (15.5 * zoom).clamp(12.0, 22.0);
    let min_cx = header_rect.min.x + size * 0.5 + 8.0 * zoom;
    let max_cx = header_rect.max.x - size * 0.5 - 6.0 * zoom;
    let near_text_cx = header_rect.min.x + header_content_w + size * 0.5 + 2.0 * zoom;
    let cx = if max_cx >= min_cx {
        near_text_cx.clamp(min_cx, max_cx)
    } else {
        header_rect.max.x - size * 0.5 - 4.0 * zoom
    };
    let cy = header_rect.center().y;
    Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(size))
}

/// Dibuja un triángulo vectorial nítido (sin depender de glifos de fuente).
pub fn draw_chevron_triangle(painter: &Painter, center: Pos2, radius: f32, right_pointing: bool, color: Color32) {
    let pts = if right_pointing {
        vec![
            Pos2::new(center.x - radius * 0.55, center.y - radius * 0.85),
            Pos2::new(center.x + radius * 0.85, center.y),
            Pos2::new(center.x - radius * 0.55, center.y + radius * 0.85),
        ]
    } else {
        vec![
            Pos2::new(center.x - radius * 0.85, center.y - radius * 0.45),
            Pos2::new(center.x + radius * 0.85, center.y - radius * 0.45),
            Pos2::new(center.x, center.y + radius * 0.78),
        ]
    };
    painter.add(Shape::Path(PathShape::convex_polygon(pts, color, Stroke::NONE)));
}

/// Dibuja el botón de plegado con triángulo vectorial (derecha si plegado, abajo si expandido).
pub fn draw_toggle_button(painter: &Painter, btn_rect: Rect, collapsed: bool, zoom: f32) {
    let bg = if collapsed {
        Color32::from_rgba_unmultiplied(0, 0, 0, 105)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 52)
    };
    painter.rect_filled(btn_rect, Rounding::same(3.5 * zoom), bg);
    painter.rect_stroke(
        btn_rect,
        Rounding::same(3.5 * zoom),
        Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 115)),
    );
    draw_chevron_triangle(painter, btn_rect.center(), (3.6 * zoom).clamp(2.8, 5.5), collapsed, Color32::WHITE);
}

/// Dibuja la barra compacta resumen (`[triángulo] ... N bloques`) debajo de un `Hat` o `C` plegado.
pub fn draw_collapsed_summary(
    painter: &Painter,
    header_rect: Rect,
    count: usize,
    zoom: f32,
    fill: Color32,
    stroke: Stroke,
) {
    let bar_h = collapsed_summary_h(zoom);
    let bar_rect = Rect::from_min_size(
        Pos2::new(header_rect.min.x + 8.0 * zoom, header_rect.max.y + 1.5 * zoom),
        Vec2::new((header_rect.width() - 16.0 * zoom).max(110.0 * zoom), bar_h - 3.0 * zoom),
    );
    painter.rect_filled(bar_rect, Rounding::same(4.0 * zoom), fill.gamma_multiply(0.82));
    painter.rect_stroke(
        bar_rect,
        Rounding::same(4.0 * zoom),
        Stroke::new(stroke.width, stroke.color.gamma_multiply(0.9)),
    );
    draw_chevron_triangle(
        painter,
        Pos2::new(bar_rect.min.x + 10.0 * zoom, bar_rect.center().y),
        (3.4 * zoom).clamp(2.6, 5.2),
        true,
        Color32::from_rgb(245, 248, 246),
    );
    let label = if count == 1 {
        "... 1 bloque".to_string()
    } else {
        format!("... {} bloques", count)
    };
    let font = FontId::proportional((10.2 * zoom).clamp(8.0, 15.0));
    painter.text(
        Pos2::new(bar_rect.min.x + 18.0 * zoom, bar_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        Color32::from_rgb(245, 248, 246),
    );
}
