use crate::catalog::{BlockCatalog, BlockSpec};
use crate::inline_inputs::{tokenize_label, LabelSegment};
use crate::palette_preview;
use crate::shapes;
use egui::epaint::Shape;
use egui::{
    Align2, Color32, Context, FontId, Id, LayerId, Order, Painter, Pos2, Rect, Rounding,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use rusti_player::project::BlockDef;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const PALETTE_WIDTH: f32 = 264.0;

/// Muestra la paleta lateral izquierda filtrada por `selected_category`.
/// Devuelve el `Rect` ocupado por el panel (usado también como zona de papelera)
/// y una solicitud opcional de globo de inspección si se hizo clic en un reporter/booleano.
#[allow(clippy::too_many_arguments)]
/// Filters palette specs by category, hiding legacy costume blocks when using `.rml`
/// and hiding extension blocks whose extension is not active in the project.
pub fn filter_palette_specs<'a>(
    catalog: &'a BlockCatalog,
    selected_category: &str,
    hide_legacy_costume: bool,
) -> Vec<&'a BlockSpec> {
    filter_palette_specs_ext(catalog, selected_category, hide_legacy_costume, &[])
}

pub fn filter_palette_specs_ext<'a>(
    catalog: &'a BlockCatalog,
    selected_category: &str,
    hide_legacy_costume: bool,
    active_extensions: &[String],
) -> Vec<&'a BlockSpec> {
    catalog
        .blocks_in_category_for_extensions(selected_category, active_extensions)
        .into_iter()
        .filter(|s| {
            !(hide_legacy_costume && crate::searchable_dropdown::is_legacy_costume_opcode(&s.opcode))
                && (selected_category != "myblocks"
                    || !matches!(
                        s.opcode.as_str(),
                        "procedures_definition"
                            | "procedures_call"
                            | "argument_reporter_string_number"
                            | "argument_reporter_boolean"
                    ))
        })
        .collect()
}

pub fn show_palette_panel(
    ui: &mut Ui,
    catalog: &BlockCatalog,
    selected_category: &str,
    dragging_opcode: &mut Option<String>,
    vars_ui: &mut crate::variables_ui::VariablesUiState,
    vars: &[crate::variables_ui::VariableItem],
    events_ui: &mut crate::events_ui::EventsUiState,
    events: &[String],
    custom_ui: &mut crate::custom_blocks_modal::CustomBlocksUiState,
    custom_blocks: &[crate::custom_blocks::CustomBlockDef],
    active_blocks: &HashMap<String, BlockDef>,
    is_stage: bool,
    hide_legacy_costume: bool,
    active_extensions: &[String],
    dragging_var_name: &mut Option<String>,
) -> (Rect, Option<crate::bubble::BubbleRequest>) {
    let specs = filter_palette_specs_ext(catalog, selected_category, hide_legacy_costume, active_extensions);
    let preview_zoom = 0.86;
    let font = FontId::proportional(10.6);
    let pill_font = FontId::proportional(9.8);
    let mut inspect_req = None;

    let inner = ui.vertical(|ui| {
        ui.set_width(PALETTE_WIDTH);
        ui.label(
            egui::RichText::new(format!("Paleta ({})", specs.len()))
                .small()
                .strong(),
        );
        ui.add_space(4.0);

        ScrollArea::both()
            .id_salt("rusti_blocks_palette_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if selected_category == "variables" {
                    crate::variables_ui::show_variables_palette_section(
                        ui, vars_ui, vars, is_stage, dragging_var_name,
                    );
                } else if selected_category == "events" {
                    crate::events_ui::show_events_palette_section(ui, events_ui, events);
                } else if selected_category == "myblocks" {
                    crate::custom_blocks_modal::show_myblocks_palette_section(
                        ui, custom_ui, custom_blocks, active_blocks,
                    );
                }
                for spec in specs {
                    let (fill, stroke_col) = catalog.colors_for_opcode(&spec.opcode);
                    let stroke = Stroke::new(1.1_f32, stroke_col);
                    let header_h = 27.0;
                    let w = measure_spec_width(ui.painter(), spec, &font, &pill_font, preview_zoom)
                        .max((PALETTE_WIDTH - 22.0).max(160.0));
                    let overhang = shapes::top_overhang(spec.shape, preview_zoom);
                    let total_h = palette_preview::preview_total_height(spec, header_h, preview_zoom);

                    let alloc_h = total_h + if spec.shape == crate::catalog::BlockShape::Cap { 2.0 } else { 5.0 };
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(w + 6.0, alloc_h), Sense::click_and_drag());
                    let painter = ui.painter_at(rect.expand(4.0));
                    let body_rect = Rect::from_min_size(
                        Pos2::new(rect.min.x + 2.0, rect.min.y + overhang),
                        Vec2::new(w, header_h),
                    );

                    draw_palette_block_shape(&painter, body_rect, spec, preview_zoom, fill, stroke);
                    paint_spec_preview(&painter, body_rect, spec, &font, &pill_font, preview_zoom);

                    if response.drag_started() {
                        *dragging_opcode = Some(spec.opcode.clone());
                    } else if response.clicked() && crate::reporters::is_expr_shape(spec.shape) {
                        inspect_req = Some(crate::bubble::BubbleRequest::Palette {
                            opcode: spec.opcode.clone(),
                            rect: body_rect,
                        });
                    }
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                    if w > PALETTE_WIDTH - 16.0 {
                        response.on_hover_text(&spec.label);
                    }
                    ui.add_space(6.0);
                }
            });
    });
    (inner.response.rect, inspect_req)
}

/// Dibuja una vista previa flotante del bloque mientras se arrastra hacia el lienzo.
pub fn draw_drag_ghost(
    ctx: &Context,
    catalog: &BlockCatalog,
    opcode: &str,
    pointer_pos: Pos2,
    zoom: f32,
) {
    let Some(spec) = catalog.get_block(opcode) else { return };
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("rusti_block_ghost")));
    let (fill, stroke_col) = catalog.colors_for_opcode(opcode);
    let fill = fill.gamma_multiply(0.92);
    let stroke = Stroke::new(1.4_f32, stroke_col);
    let font = FontId::proportional((11.0 * zoom).clamp(9.0, 16.0));
    let pill_font = FontId::proportional((10.2 * zoom).clamp(8.5, 15.0));
    let w = measure_spec_width(&painter, spec, &font, &pill_font, zoom).clamp(160.0, 680.0);
    let h = (28.0 * zoom).clamp(22.0, 42.0);
    let header_rect = Rect::from_min_size(pointer_pos - Vec2::new(24.0, h * 0.5), Vec2::new(w, h));

    draw_palette_block_shape(&painter, header_rect, spec, zoom, fill, stroke);
    paint_spec_preview(&painter, header_rect, spec, &font, &pill_font, zoom);
}

fn spec_slot_info<'a>(spec: &'a BlockSpec, slot: &str) -> (&'a str, &'a str) {
    spec.inputs
        .iter()
        .find(|i| i.name == slot)
        .map(|i| (i.kind.as_str(), i.default.as_str()))
        .unwrap_or(("text", ""))
}

pub fn measure_spec_width(
    painter: &Painter,
    spec: &BlockSpec,
    font: &FontId,
    pill_font: &FontId,
    zoom: f32,
) -> f32 {
    palette_preview::measure_preview_width(painter, spec, font, pill_font, zoom)
}

pub fn paint_spec_preview(
    painter: &Painter,
    hdr: Rect,
    spec: &BlockSpec,
    font: &FontId,
    pill_font: &FontId,
    zoom: f32,
) {
    use crate::catalog::BlockShape;
    let y_off = match spec.shape {
        BlockShape::Hat | BlockShape::Reporter | BlockShape::Boolean => 0.0,
        _ => 1.1 * zoom,
    };
    let cy = hdr.center().y + y_off;
    let mut x = hdr.min.x + 10.0 * zoom;
    let pill_h = (18.5 * zoom).min(hdr.height() - 6.0).max(14.0);

    for seg in tokenize_label(palette_preview::effective_header_label(spec)) {
        match seg {
            LabelSegment::Text(t) => {
                let text = t.trim();
                if text.is_empty() { continue; }
                let g = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
                painter.text(Pos2::new(x, cy), Align2::LEFT_CENTER, text, font.clone(), Color32::WHITE);
                x += g.size().x + 5.0 * zoom;
            }
            LabelSegment::Slot(name) => {
                let (kind, default) = spec_slot_info(spec, &name);
                match kind {
                    "boolean" => {
                        let pr = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(26.0 * zoom, pill_h));
                        let hex = crate::join_controls::build_hex_rect(pr);
                        painter.add(Shape::convex_polygon(hex, Color32::from_rgba_unmultiplied(0, 0, 0, 72), Stroke::NONE));
                        x += pr.width() + 5.0 * zoom;
                    }
                    "field" | "menu" => {
                        let disp = if default.is_empty() { "..." } else { default };
                        let g = painter.layout_no_wrap(disp.to_string(), pill_font.clone(), Color32::WHITE);
                        let pw = (g.size().x + 20.0 * zoom).max(32.0 * zoom);
                        let pr = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(pw, pill_h));
                        painter.rect_filled(pr, Rounding::same(pill_h * 0.35), Color32::from_rgba_unmultiplied(0, 0, 0, 52));
                        painter.rect_stroke(pr, Rounding::same(pill_h * 0.35), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)));
                        painter.text(Pos2::new(pr.min.x + 6.5 * zoom, pr.center().y), Align2::LEFT_CENTER, disp, pill_font.clone(), Color32::WHITE);
                        crate::reporters::draw_dropdown_arrow(painter, Pos2::new(pr.max.x - 8.5 * zoom, pr.center().y), 6.5 * zoom, Color32::WHITE);
                        x += pw + 5.0 * zoom;
                    }
                    "color" => {
                        let pr = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(24.0 * zoom, pill_h));
                        crate::color_input::paint_color_swatch(painter, pr, default, zoom);
                        x += pr.width() + 5.0 * zoom;
                    }
                    _ => {
                        let disp = if default.is_empty() { " " } else { default };
                        let g = painter.layout_no_wrap(disp.to_string(), pill_font.clone(), Color32::WHITE);
                        let pw = (g.size().x + 12.0 * zoom).max(24.0 * zoom);
                        let pr = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(pw, pill_h));
                        painter.rect_filled(pr, Rounding::same(pill_h * 0.5), Color32::from_rgb(248, 250, 249));
                        painter.rect_stroke(pr, Rounding::same(pill_h * 0.5), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 55)));
                        painter.text(pr.center(), Align2::CENTER_CENTER, disp, pill_font.clone(), Color32::from_rgb(32, 40, 36));
                        x += pw + 5.0 * zoom;
                    }
                }
            }
        }
    }
    palette_preview::paint_preview_badges(painter, x, cy, &spec.opcode, zoom);
    palette_preview::paint_preview_branches(painter, hdr, spec, font, pill_font, zoom);
}

/// Crea un nuevo `BlockDef` en `blocks` a partir de un `BlockSpec` del catálogo y devuelve su ID.
pub fn instantiate_block(spec: &BlockSpec, blocks: &mut HashMap<String, BlockDef>) -> String {
    let id = next_unique_block_id(blocks);
    let mut inputs = HashMap::new();
    let mut fields = HashMap::new();

    for inp in &spec.inputs {
        match inp.kind.as_str() {
            "substack" | "boolean" => {}
            "field" => { fields.insert(inp.name.clone(), json!([inp.default, Value::Null])); }
            "number" => { inputs.insert(inp.name.clone(), json!([1, [4, inp.default]])); }
            "color" => { inputs.insert(inp.name.clone(), json!([1, [9, inp.default]])); }
            _ => { inputs.insert(inp.name.clone(), json!([1, [10, inp.default]])); }
        }
    }
    if spec.opcode == "control_if_else_if" {
        fields.insert("BRANCHES".to_string(), json!(["1", Value::Null]));
        fields.insert("HAS_ELSE".to_string(), json!(["true", Value::Null]));
    } else if spec.opcode == "control_switch" {
        fields.insert("BRANCHES".to_string(), json!(["1", Value::Null]));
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
            collapsed: false,
        },
    );
    id
}

fn next_unique_block_id(blocks: &HashMap<String, BlockDef>) -> String {
    let mut n = blocks.len() + 1;
    loop {
        let candidate = format!("blk_{}", n);
        if !blocks.contains_key(&candidate) { return candidate; }
        n += 1;
    }
}

pub fn draw_palette_block_shape(
    painter: &Painter,
    body_rect: Rect,
    spec: &BlockSpec,
    zoom: f32,
    fill: Color32,
    stroke: Stroke,
) {
    palette_preview::draw_preview_block_shape(painter, body_rect, spec, zoom, fill, stroke);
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
        assert_eq!(blocks[&id1].opcode, "motion_movesteps");
        assert!(blocks[&id1].top_level);
        assert!(blocks[&id1].inputs.contains_key("STEPS"));

        let forever_spec = cat.get_block("control_forever").unwrap();
        let id3 = instantiate_block(forever_spec, &mut blocks);
        assert_eq!(blocks[&id3].opcode, "control_forever");
        assert!(blocks[&id3].inputs.is_empty());
    }

    #[test]
    fn hides_legacy_costume_blocks_when_rml_context_enabled() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let legacy = filter_palette_specs(&cat, "looks", false);
        assert!(legacy.iter().any(|b| b.opcode == "looks_switchcostumeto"));
        assert!(legacy.iter().any(|b| b.opcode == "looks_nextcostume"));
        let rml = filter_palette_specs(&cat, "looks", true);
        assert!(!rml.iter().any(|b| b.opcode == "looks_switchcostumeto"));
        assert!(!rml.iter().any(|b| b.opcode == "looks_nextcostume"));
        assert!(rml.iter().any(|b| b.opcode == "looks_set_alpha"));
        assert!(rml.iter().any(|b| b.opcode == "anim_play"));
    }
}
