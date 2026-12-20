use crate::catalog::{BlockCatalog, BlockShape};
use crate::drag::{self, ActiveStackDrag};
use crate::layout::BlockLayout;
use crate::palette;
use crate::shapes;
use crate::snap;
use egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use rusti_player::project::BlockDef;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct BlocksCanvas {
    pub pan: Vec2,
    pub zoom: f32,
    pub selected_category: String,
    pub selected_block_id: Option<String>,
    pub dragging_opcode: Option<String>,
    pub dropped_positions: HashMap<String, Pos2>,
    pub z_order: Vec<String>,
    pub active_drag: Option<ActiveStackDrag>,
}

impl Default for BlocksCanvas {
    fn default() -> Self {
        Self {
            pan: Vec2::new(32.0, 28.0),
            zoom: 1.0,
            selected_category: "motion".to_string(),
            selected_block_id: None,
            dragging_opcode: None,
            dropped_positions: HashMap::new(),
            z_order: Vec::new(),
            active_drag: None,
        }
    }
}

impl BlocksCanvas {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        catalog: &BlockCatalog,
        object_name: &str,
        blocks: &mut HashMap<String, BlockDef>,
    ) -> bool {
        let mut modified = false;
        if self.active_drag.as_ref().is_some_and(|d| !blocks.contains_key(&d.root_id)) {
            self.active_drag = None;
        }

        // Header toolbar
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

        // Category selector strip
        ui.horizontal_wrapped(|ui| {
            for cat in &catalog.categories {
                let (fill, _) = catalog.colors_for_opcode(
                    catalog.blocks_in_category(&cat.id).first().map(|b| b.opcode.as_str()).unwrap_or(""),
                );
                let active = self.selected_category == cat.id;
                let btn = egui::Button::new(egui::RichText::new(&cat.name).size(11.0).color(Color32::WHITE))
                    .fill(if active { fill } else { fill.gamma_multiply(0.55) })
                    .rounding(Rounding::same(5.0));
                if ui.add(btn).clicked() {
                    self.selected_category = cat.id.clone();
                }
            }
        });
        ui.add_space(4.0);

        // Left palette panel + right pan/zoom canvas
        let mut canvas_rect = Rect::NOTHING;
        let row_h = ui.available_height().max(180.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui(Vec2::new(palette::PALETTE_WIDTH, row_h), |ui| {
                palette::show_palette_panel(ui, catalog, &self.selected_category, &mut self.dragging_opcode);
            });
            ui.separator();

            let avail = ui.available_size().max(Vec2::new(200.0, 180.0));
            let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
            canvas_rect = rect;
            let painter = ui.painter_at(rect);

            if response.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.5 {
                    let factor = if scroll > 0.0 { 1.08 } else { 1.0 / 1.08 };
                    self.zoom = (self.zoom * factor).clamp(0.45, 2.2);
                }
            }

            let (mut origins, mut layouts_by_stack) = drag::layout_all_stacks(
                blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()),
                rect.min, self.pan, self.zoom, catalog,
            );

            // Start dragging an existing block from the canvas (never pan at the same time).
            if response.drag_started() && self.dragging_opcode.is_none() && self.active_drag.is_none() {
                let press_pos = ui.input(|i| i.pointer.press_origin()).or_else(|| response.interact_pointer_pos());
                if let Some(pos) = press_pos {
                    if let Some((drag_state, detached)) = drag::try_begin_drag(
                        pos, &origins, &layouts_by_stack, blocks, &mut self.dropped_positions,
                        &mut self.z_order, &mut self.selected_block_id, rect.min, self.pan, self.zoom,
                    ) {
                        if detached { modified = true; }
                        self.active_drag = Some(drag_state);
                        (origins, layouts_by_stack) = drag::layout_all_stacks(
                            blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()),
                            rect.min, self.pan, self.zoom, catalog,
                        );
                    }
                }
            }

            if response.clicked() && self.active_drag.is_none() {
                let only: Vec<Vec<BlockLayout>> = layouts_by_stack.iter().map(|(_, l)| l.clone()).collect();
                self.selected_block_id = response
                    .interact_pointer_pos()
                    .and_then(|p| drag::hit_test_stacks(p, &only, self.zoom))
                    .map(|h| h.id);
            }

            // Move dragged stack OR pan empty canvas (mutually exclusive).
            if self.active_drag.is_some() {
                if let Some(pos) = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos()) {
                    if let Some(active) = self.active_drag.as_mut() {
                        drag::update_drag(
                            active, pos, &layouts_by_stack, blocks, &mut self.dropped_positions,
                            catalog, rect.min, self.pan, self.zoom,
                        );
                    }
                    (_, layouts_by_stack) = drag::layout_all_stacks(
                        blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()),
                        rect.min, self.pan, self.zoom, catalog,
                    );
                }
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if response.dragged() && self.dragging_opcode.is_none() {
                self.pan += response.drag_delta();
                (_, layouts_by_stack) = drag::layout_all_stacks(
                    blocks, &self.dropped_positions, &self.z_order, None, rect.min, self.pan, self.zoom, catalog,
                );
            } else if response.hovered() && self.dragging_opcode.is_none() {
                if let Some(p) = ui.ctx().pointer_hover_pos() {
                    let only: Vec<Vec<BlockLayout>> = layouts_by_stack.iter().map(|(_, l)| l.clone()).collect();
                    if drag::hit_test_stacks(p, &only, self.zoom).is_some() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grab);
                    }
                }
            }

            let _ = &origins;

            // Paint background, grid, non-dragged stacks, snap preview, then dragged stack on top.
            painter.rect_filled(rect, 6.0, ui.visuals().extreme_bg_color);
            self.draw_dot_grid(&painter, rect, ui.visuals().widgets.noninteractive.bg_stroke.color);

            if layouts_by_stack.is_empty() {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Arrastra un bloque desde la paleta izquierda",
                    FontId::proportional(13.0),
                    ui.visuals().weak_text_color(),
                );
            } else {
                let drag_id = self.active_drag.as_ref().map(|d| d.root_id.as_str());
                for (id, layouts) in &layouts_by_stack {
                    if drag_id != Some(id.as_str()) {
                        self.paint_layouts(&painter, catalog, blocks, layouts);
                    }
                }
                if let Some(target) = self.active_drag.as_ref().and_then(|d| d.snap_target.as_ref()) {
                    snap::draw_snap_preview(&painter, target, self.zoom);
                }
                if let Some(did) = drag_id {
                    if let Some((_, layouts)) = layouts_by_stack.iter().find(|(id, _)| id == did) {
                        self.paint_layouts(&painter, catalog, blocks, layouts);
                    }
                }
            }

            let border_col = if self.dragging_opcode.is_some()
                && ui.ctx().pointer_hover_pos().is_some_and(|p| rect.contains(p))
            {
                Color32::from_rgb(92, 180, 138)
            } else {
                ui.visuals().widgets.noninteractive.bg_stroke.color
            };
            painter.rect_stroke(rect, 6.0, Stroke::new(1.2_f32, border_col));
        });

        // Finalize stack drag on pointer release (apply snap or keep free position on top).
        if self.active_drag.is_some() && ui.ctx().input(|i| i.pointer.any_released()) {
            if let Some(active) = self.active_drag.take() {
                if drag::finish_drag(active, blocks, &mut self.dropped_positions, &mut self.z_order, catalog) {
                    modified = true;
                }
            }
        }

        // Handle palette drag ghost & drop onto canvas (always placed on top).
        if let Some(opcode) = self.dragging_opcode.clone() {
            let ctx = ui.ctx();
            let pointer_pos = ctx.pointer_interact_pos().or_else(|| ctx.pointer_hover_pos());
            if let Some(pos) = pointer_pos {
                palette::draw_drag_ghost(ctx, catalog, &opcode, pos, self.zoom);
            }
            if ctx.input(|i| i.pointer.any_released()) {
                if let Some(pos) = pointer_pos {
                    if canvas_rect.contains(pos) {
                        if let Some(spec) = catalog.get_block(&opcode) {
                            let new_id = palette::instantiate_block(spec, blocks);
                            let world = (pos - canvas_rect.min - self.pan) / self.zoom;
                            self.dropped_positions.insert(new_id.clone(), Pos2::new(world.x, world.y));
                            drag::bring_to_front(&mut self.z_order, &new_id);
                            self.selected_block_id = Some(new_id);
                            modified = true;
                        }
                    }
                }
                self.dragging_opcode = None;
            }
        }

        modified
    }

    fn draw_dot_grid(&self, painter: &egui::Painter, rect: Rect, color: Color32) {
        let step = (24.0 * self.zoom).clamp(12.0, 64.0);
        let (ox, oy) = (self.pan.x.rem_euclid(step), self.pan.y.rem_euclid(step));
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

    fn paint_layouts(&self, painter: &egui::Painter, catalog: &BlockCatalog, blocks: &HashMap<String, BlockDef>, layouts: &[BlockLayout]) {
        let m = shapes::BlockMetrics::scaled(self.zoom);
        let font = FontId::proportional((11.5 * self.zoom).clamp(8.5, 18.0));
        let mid_font = FontId::proportional((10.5 * self.zoom).clamp(8.0, 16.0));
        for item in layouts {
            let Some(block) = blocks.get(&item.id) else { continue };
            let (fill, stroke_col) = catalog.colors_for_opcode(&block.opcode);
            let raw_text = format_block_summary(block, catalog.get_block(&block.opcode).map(|s| s.label.as_str()), blocks);
            let hdr = Rect::from_min_size(item.pos, Vec2::new(item.width, item.header_h));
            let stroke = Stroke::new(1.2_f32, stroke_col);
            match item.shape {
                BlockShape::CBlock => {
                    shapes::draw_c_block_shape(painter, hdr, item.sub1_h, None, item.is_cap_bottom, self.zoom, fill, stroke);
                    painter.text(Pos2::new(hdr.min.x + 10.0 * self.zoom, hdr.center().y + 1.5 * self.zoom), Align2::LEFT_CENTER, raw_text, font.clone(), Color32::WHITE);
                    self.paint_layouts(painter, catalog, blocks, &item.sub1);
                }
                BlockShape::CElse => {
                    shapes::draw_c_block_shape(painter, hdr, item.sub1_h, Some(item.sub2_h), item.is_cap_bottom, self.zoom, fill, stroke);
                    let header_text = raw_text.split(" / ").next().unwrap_or(&raw_text).to_string();
                    painter.text(Pos2::new(hdr.min.x + 10.0 * self.zoom, hdr.center().y + 1.5 * self.zoom), Align2::LEFT_CENTER, header_text, font.clone(), Color32::WHITE);
                    let mid_y = hdr.max.y + item.sub1_h + m.mid_bar_h * 0.5;
                    painter.text(Pos2::new(hdr.min.x + 10.0 * self.zoom, mid_y), Align2::LEFT_CENTER, "si no", mid_font.clone(), Color32::WHITE);
                    self.paint_layouts(painter, catalog, blocks, &item.sub1);
                    self.paint_layouts(painter, catalog, blocks, &item.sub2);
                }
                _ => {
                    shapes::draw_block_shape(painter, hdr, item.shape, self.zoom, fill, stroke);
                    let y_off = if matches!(item.shape, BlockShape::Hat | BlockShape::Reporter | BlockShape::Boolean) { 0.0 } else { 1.5 * self.zoom };
                    painter.text(Pos2::new(hdr.min.x + 10.0 * self.zoom, hdr.center().y + y_off), Align2::LEFT_CENTER, raw_text, font.clone(), Color32::WHITE);
                }
            }
        }
    }
}

fn resolve_input_preview(val: &Value, blocks: &HashMap<String, BlockDef>) -> String {
    let Some(arr) = val.as_array() else { return String::new() };
    if arr.len() < 2 { return String::new(); }
    if let Some(bid) = arr[1].as_str() {
        if let Some(child) = blocks.get(bid) {
            if let Some(fv) = child.fields.values().next() {
                if let Some(s) = fv.as_array().and_then(|a| a.first()).and_then(|v| v.as_str()) {
                    return s.to_string();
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

fn format_block_summary(block: &BlockDef, label_opt: Option<&str>, blocks: &HashMap<String, BlockDef>) -> String {
    let mut text = label_opt.unwrap_or(&block.opcode).to_string();
    for (k, v) in &block.fields {
        let val = v.as_array().and_then(|a| a.first()).and_then(|x| x.as_str()).unwrap_or("");
        text = text.replace(&format!("[{}]", k), val);
    }
    for (k, v) in &block.inputs {
        if k == "SUBSTACK" || k == "SUBSTACK2" { continue; }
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
