use crate::catalog::{BlockCatalog, BlockShape, BlockSpec};
use crate::shapes;
use egui::{Align2, Color32, Context, FontId, Id, LayerId, Order, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, Vec2};
use rusti_player::project::BlockDef;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const PALETTE_WIDTH: f32 = 228.0;

/// Muestra la paleta lateral izquierda filtrada por `selected_category`.
/// Si el usuario empieza a arrastrar un bloque, actualiza `dragging_opcode`.
pub fn show_palette_panel(
    ui: &mut Ui,
    catalog: &BlockCatalog,
    selected_category: &str,
    dragging_opcode: &mut Option<String>,
) {
    let specs = catalog.blocks_in_category(selected_category);
    let preview_zoom = 0.82;
    let m = shapes::BlockMetrics::scaled(preview_zoom);
    let font = FontId::proportional(10.5);

    ui.vertical(|ui| {
        ui.set_width(PALETTE_WIDTH);
        ui.label(
            egui::RichText::new(format!("Paleta ({})", specs.len()))
                .small()
                .strong(),
        );
        ui.add_space(4.0);

        ScrollArea::vertical()
            .id_salt("rusti_blocks_palette_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for spec in specs {
                    let (fill, stroke_col) = catalog.colors_for_opcode(&spec.opcode);
                    let stroke = Stroke::new(1.1_f32, stroke_col);
                    let header_h = 26.0;
                    let w = (PALETTE_WIDTH - 18.0).max(140.0);
                    let overhang = shapes::top_overhang(spec.shape, preview_zoom);
                    let total_h = match spec.shape {
                        BlockShape::CBlock => header_h + 14.0 + m.bottom_arm_h,
                        BlockShape::CElse => header_h + 12.0 + m.mid_bar_h + 10.0 + m.bottom_arm_h,
                        _ => overhang + header_h,
                    };

                    let alloc_h = total_h + if spec.shape == BlockShape::Cap { 2.0 } else { 5.0 };
                    let (rect, response) = ui.allocate_exact_size(
                        Vec2::new(w, alloc_h),
                        Sense::click_and_drag(),
                    );
                    let painter = ui.painter_at(rect.expand(4.0));
                    let body_rect = Rect::from_min_size(
                        Pos2::new(rect.min.x, rect.min.y + overhang),
                        Vec2::new(w, header_h),
                    );

                    draw_palette_block_shape(
                        &painter,
                        body_rect,
                        spec,
                        preview_zoom,
                        fill,
                        stroke,
                    );

                    let label = format_spec_label(&spec.label);
                    let text_y_off = match spec.shape {
                        BlockShape::Hat | BlockShape::Reporter | BlockShape::Boolean => 0.0,
                        _ => 1.2,
                    };
                    painter.text(
                        Pos2::new(body_rect.min.x + 10.0, body_rect.center().y + text_y_off),
                        Align2::LEFT_CENTER,
                        label,
                        font.clone(),
                        Color32::WHITE,
                    );

                    if response.drag_started() {
                        *dragging_opcode = Some(spec.opcode.clone());
                    }
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                    ui.add_space(6.0);
                }
            });
    });
}

/// Dibuja una vista previa flotante del bloque mientras se arrastra hacia el lienzo.
pub fn draw_drag_ghost(
    ctx: &Context,
    catalog: &BlockCatalog,
    opcode: &str,
    pointer_pos: Pos2,
    zoom: f32,
) {
    let Some(spec) = catalog.get_block(opcode) else {
        return;
    };
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("rusti_block_ghost")));
    let (fill, stroke_col) = catalog.colors_for_opcode(opcode);
    let fill = fill.gamma_multiply(0.92);
    let stroke = Stroke::new(1.4_f32, stroke_col);
    let w = (240.0 * zoom).clamp(160.0, 320.0);
    let h = (28.0 * zoom).clamp(22.0, 42.0);
    let header_rect = Rect::from_min_size(pointer_pos - Vec2::new(24.0, h * 0.5), Vec2::new(w, h));

    draw_palette_block_shape(&painter, header_rect, spec, zoom, fill, stroke);
    let font = FontId::proportional((11.0 * zoom).clamp(9.0, 16.0));
    painter.text(
        Pos2::new(header_rect.min.x + 10.0 * zoom, header_rect.center().y),
        Align2::LEFT_CENTER,
        format_spec_label(&spec.label),
        font,
        Color32::WHITE,
    );
}

/// Crea un nuevo `BlockDef` en `blocks` a partir de un `BlockSpec` del catálogo y devuelve su ID.
pub fn instantiate_block(
    spec: &BlockSpec,
    blocks: &mut HashMap<String, BlockDef>,
) -> String {
    let id = next_unique_block_id(blocks);
    let mut inputs = HashMap::new();
    let mut fields = HashMap::new();

    for inp in &spec.inputs {
        match inp.kind.as_str() {
            "substack" | "boolean" => {}
            "field" => {
                fields.insert(inp.name.clone(), json!([inp.default, Value::Null]));
            }
            "number" => {
                inputs.insert(inp.name.clone(), json!([1, [4, inp.default]]));
            }
            "color" => {
                inputs.insert(inp.name.clone(), json!([1, [9, inp.default]]));
            }
            _ => {
                inputs.insert(inp.name.clone(), json!([1, [10, inp.default]]));
            }
        }
    }

    blocks.insert(
        id.clone(),
        BlockDef {
            opcode: spec.opcode.clone(),
            next: None,
            parent: None,
            inputs,
            fields,
            shadow: false,
            top_level: true,
        },
    );
    id
}

fn next_unique_block_id(blocks: &HashMap<String, BlockDef>) -> String {
    let mut n = blocks.len() + 1;
    loop {
        let candidate = format!("blk_{}", n);
        if !blocks.contains_key(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

fn draw_palette_block_shape(
    painter: &egui::Painter,
    body_rect: Rect,
    spec: &BlockSpec,
    zoom: f32,
    fill: Color32,
    stroke: Stroke,
) {
    let is_cap_bottom = spec.shape == BlockShape::Cap || spec.opcode == "control_forever";
    match spec.shape {
        BlockShape::CBlock => {
            shapes::draw_c_block_shape(painter, body_rect, 14.0, None, is_cap_bottom, zoom, fill, stroke);
        }
        BlockShape::CElse => {
            shapes::draw_c_block_shape(painter, body_rect, 12.0, Some(10.0), false, zoom, fill, stroke);
        }
        _ => {
            shapes::draw_block_shape(painter, body_rect, spec.shape, zoom, fill, stroke);
        }
    }
}

fn format_spec_label(label: &str) -> String {
    let clean = label.split(" / ").next().unwrap_or(label);
    if clean.chars().count() > 28 {
        let mut s: String = clean.chars().take(26).collect();
        s.push_str("...");
        return s;
    }
    clean.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instantiate_block_creates_unique_ids_and_defaults() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let mut blocks = HashMap::new();

        let move_spec = cat.get_block("motion_movesteps").unwrap();
        let id1 = instantiate_block(move_spec, &mut blocks);
        let id2 = instantiate_block(move_spec, &mut blocks);
        assert_ne!(id1, id2);
        assert_eq!(blocks.len(), 2);

        let b1 = blocks.get(&id1).unwrap();
        assert_eq!(b1.opcode, "motion_movesteps");
        assert!(b1.top_level);
        assert!(b1.inputs.contains_key("STEPS"));

        let forever_spec = cat.get_block("control_forever").unwrap();
        let id3 = instantiate_block(forever_spec, &mut blocks);
        let b3 = blocks.get(&id3).unwrap();
        assert_eq!(b3.opcode, "control_forever");
        assert!(b3.inputs.is_empty());
    }
}

