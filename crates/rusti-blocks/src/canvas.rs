use crate::catalog::{BlockCatalog, BlockShape};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use rusti_player::project::BlockDef;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct BlocksCanvas {
    pub pan: Vec2,
    pub zoom: f32,
    pub selected_category: String,
    pub selected_block_id: Option<String>,
}

impl Default for BlocksCanvas {
    fn default() -> Self {
        Self {
            pan: Vec2::new(32.0, 28.0),
            zoom: 1.0,
            selected_category: "motion".to_string(),
            selected_block_id: None,
        }
    }
}

impl BlocksCanvas {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        catalog: &BlockCatalog,
        object_name: &str,
        blocks: &HashMap<String, BlockDef>,
    ) {
        // Header toolbar: category filter + pan/zoom controls
        ui.horizontal(|ui| {
            ui.strong(format!("Bloques · {}", object_name));
            ui.separator();
            ui.label(format!("{} bloques", blocks.len()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Reset vista").clicked() {
                    self.pan = Vec2::new(32.0, 28.0);
                    self.zoom = 1.0;
                }
                if ui.small_button("+").clicked() {
                    self.zoom = (self.zoom * 1.15).clamp(0.45, 2.2);
                }
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                if ui.small_button("-").clicked() {
                    self.zoom = (self.zoom / 1.15).clamp(0.45, 2.2);
                }
            });
        });
        ui.separator();

        // Compact category palette strip on top (Phase 1 will add drag-from-palette)
        ui.horizontal_wrapped(|ui| {
            for cat in &catalog.categories {
                let (fill, _) = catalog.colors_for_opcode(
                    catalog
                        .blocks_in_category(&cat.id)
                        .first()
                        .map(|b| b.opcode.as_str())
                        .unwrap_or(""),
                );
                let active = self.selected_category == cat.id;
                let btn = egui::Button::new(
                    egui::RichText::new(&cat.name)
                        .size(11.0)
                        .color(Color32::WHITE),
                )
                .fill(if active { fill } else { fill.gamma_multiply(0.55) })
                .rounding(Rounding::same(5.0));
                if ui.add(btn).clicked() {
                    self.selected_category = cat.id.clone();
                }
            }
        });
        ui.add_space(4.0);

        // Interactive pan/zoom canvas rendered via egui::Painter (zero OpenGL dependency)
        let avail = ui.available_size().max(Vec2::new(200.0, 180.0));
        let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let painter = ui.painter_at(rect);

        // Pan on drag, zoom on scroll wheel
        if response.dragged() {
            self.pan += response.drag_delta();
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.5 {
                let factor = if scroll > 0.0 { 1.08 } else { 1.0 / 1.08 };
                self.zoom = (self.zoom * factor).clamp(0.45, 2.2);
            }
        }

        // Canvas background + dot grid
        let bg = ui.visuals().extreme_bg_color;
        painter.rect_filled(rect, 6.0, bg);
        self.draw_dot_grid(&painter, rect, ui.visuals().widgets.noninteractive.bg_stroke.color);

        // Collect top-level non-shadow blocks in deterministic order
        let mut tops: Vec<(&String, &BlockDef)> = blocks
            .iter()
            .filter(|(_, b)| b.top_level && !b.shadow)
            .collect();
        tops.sort_by(|a, b| a.0.cmp(b.0));

        if tops.is_empty() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Sin bloques en este objeto (arrastra para mover, rueda para zoom)",
                FontId::proportional(13.0),
                ui.visuals().weak_text_color(),
            );
            return;
        }

        // Draw each top-level stack in columns so none overlap
        let col_w = 290.0 * self.zoom;
        let mut visited = HashSet::new();
        for (col_idx, (top_id, _)) in tops.iter().enumerate() {
            let origin = rect.min
                + self.pan
                + Vec2::new((col_idx as f32) * (col_w + 28.0 * self.zoom), 0.0);
            self.draw_stack(
                &painter,
                catalog,
                blocks,
                top_id,
                origin,
                0,
                &mut visited,
            );
        }

        painter.rect_stroke(
            rect,
            6.0,
            Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
        );
    }

    fn draw_dot_grid(&self, painter: &egui::Painter, rect: Rect, color: Color32) {
        let step = (24.0 * self.zoom).clamp(12.0, 64.0);
        let ox = self.pan.x.rem_euclid(step);
        let oy = self.pan.y.rem_euclid(step);
        let dot_color = color.gamma_multiply(0.55);
        let mut y = rect.min.y + oy;
        while y < rect.max.y {
            let mut x = rect.min.x + ox;
            while x < rect.max.x {
                painter.circle_filled(Pos2::new(x, y), 1.2, dot_color);
                x += step;
            }
            y += step;
        }
    }

    fn draw_stack(
        &self,
        painter: &egui::Painter,
        catalog: &BlockCatalog,
        blocks: &HashMap<String, BlockDef>,
        start_id: &str,
        mut cursor: Pos2,
        depth: usize,
        visited: &mut HashSet<String>,
    ) -> f32 {
        if depth > 12 {
            return 0.0;
        }
        let start_y = cursor.y;
        let mut cur_id = Some(start_id.to_string());
        let block_h = 30.0 * self.zoom;
        let block_w = 276.0 * self.zoom;
        let indent = 18.0 * self.zoom;

        while let Some(id) = cur_id {
            if !visited.insert(id.clone()) {
                break;
            }
            let Some(block) = blocks.get(&id) else {
                break;
            };
            let (fill, stroke_col) = catalog.colors_for_opcode(&block.opcode);
            let spec = catalog.get_block(&block.opcode);
            let shape = spec.map(|s| s.shape).unwrap_or(BlockShape::Stack);
            let text = format_block_summary(block, spec.map(|s| s.label.as_str()), blocks);

            let rounding = match shape {
                BlockShape::Hat => Rounding {
                    nw: 14.0 * self.zoom,
                    ne: 14.0 * self.zoom,
                    sw: 4.0 * self.zoom,
                    se: 4.0 * self.zoom,
                },
                BlockShape::Reporter | BlockShape::Boolean => Rounding::same(block_h * 0.5),
                _ => Rounding::same(5.0 * self.zoom),
            };

            let w = (block_w - (depth as f32) * 10.0 * self.zoom).max(160.0 * self.zoom);
            let b_rect = Rect::from_min_size(cursor, Vec2::new(w, block_h));
            painter.rect(b_rect, rounding, fill, Stroke::new(1.2_f32, stroke_col));

            let font = FontId::proportional((11.5 * self.zoom).clamp(8.5, 18.0));
            painter.text(
                Pos2::new(b_rect.min.x + 10.0 * self.zoom, b_rect.center().y),
                Align2::LEFT_CENTER,
                text,
                font,
                Color32::WHITE,
            );

            cursor.y += block_h + 2.0 * self.zoom;

            // Render nested SUBSTACK / SUBSTACK2 for C-blocks cleanly
            for sub_key in ["SUBSTACK", "SUBSTACK2"] {
                if let Some(sub_id) = extract_input_block_id(&block.inputs, sub_key) {
                    let bar_start = cursor.y;
                    let sub_h = self.draw_stack(
                        painter,
                        catalog,
                        blocks,
                        &sub_id,
                        Pos2::new(cursor.x + indent, cursor.y),
                        depth + 1,
                        visited,
                    );
                    let bar_rect = Rect::from_min_size(
                        Pos2::new(cursor.x, bar_start - 2.0 * self.zoom),
                        Vec2::new(8.0 * self.zoom, (sub_h + 4.0 * self.zoom).max(10.0 * self.zoom)),
                    );
                    painter.rect_filled(bar_rect, 2.0, fill);
                    cursor.y += sub_h + 4.0 * self.zoom;
                }
            }

            cur_id = block.next.clone();
        }

        (cursor.y - start_y).max(0.0)
    }
}

fn extract_input_block_id(inputs: &HashMap<String, Value>, key: &str) -> Option<String> {
    let arr = inputs.get(key)?.as_array()?;
    if arr.len() >= 2 {
        return arr[1].as_str().map(|s| s.to_string());
    }
    None
}

fn resolve_input_preview(val: &Value, blocks: &HashMap<String, BlockDef>) -> String {
    let Some(arr) = val.as_array() else {
        return String::new();
    };
    if arr.len() < 2 {
        return String::new();
    }
    if let Some(bid) = arr[1].as_str() {
        if let Some(child) = blocks.get(bid) {
            if let Some(fv) = child.fields.values().next() {
                if let Some(farr) = fv.as_array() {
                    if let Some(s) = farr.first().and_then(|v| v.as_str()) {
                        return s.to_string();
                    }
                }
            }
            return child.opcode.clone();
        }
        return bid.to_string();
    }
    if let Some(lit) = arr[1].as_array() {
        if lit.len() >= 2 {
            return match &lit[1] {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                other => other.to_string(),
            };
        }
    }
    String::new()
}

fn format_block_summary(
    block: &BlockDef,
    label_opt: Option<&str>,
    blocks: &HashMap<String, BlockDef>,
) -> String {
    let mut text = label_opt.unwrap_or(&block.opcode).to_string();
    for (k, v) in &block.fields {
        let val = v
            .as_array()
            .and_then(|a| a.first())
            .and_then(|x| x.as_str())
            .unwrap_or("");
        text = text.replace(&format!("[{}]", k), val);
    }
    for (k, v) in &block.inputs {
        if k == "SUBSTACK" || k == "SUBSTACK2" {
            continue;
        }
        let preview = resolve_input_preview(v, blocks);
        if !preview.is_empty() {
            text = text.replace(&format!("[{}]", k), &preview);
        }
    }
    if text.chars().count() > 42 {
        let mut s: String = text.chars().take(40).collect();
        s.push_str("...");
        return s;
    }
    text
}

