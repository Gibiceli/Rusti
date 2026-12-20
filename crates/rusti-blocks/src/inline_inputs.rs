use crate::catalog::{BlockCatalog, BlockShape, BlockSpec};
use egui::text::{CCursor, CCursorRange};
use egui::{Align2, Color32, Context, FontId, Frame, Id, Key, Order, Painter, Pos2, Rect, Rounding, Stroke, TextEdit, Vec2};
use rusti_player::project::BlockDef;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineKind {
    Number,
    Text,
    Dropdown,
    Connected,
    EmptyBool,
}

#[derive(Debug, Clone)]
pub struct InputSlotHit {
    pub rect: Rect,
    pub block_id: String,
    pub slot_name: String,
    pub is_field: bool,
    pub kind: InlineKind,
    pub value: String,
    pub opcode: String,
}

#[derive(Debug, Clone)]
pub struct ActiveInlineEdit {
    pub block_id: String,
    pub slot_name: String,
    pub is_field: bool,
    pub kind: InlineKind,
    pub opcode: String,
    pub buffer: String,
    pub original: String,
    pub anchor: Rect,
    pub focus_requested: bool,
}

#[derive(Debug, Clone, Default)]
pub struct InlineInputState {
    pub active: Option<ActiveInlineEdit>,
    pub hits: Vec<InputSlotHit>,
}

impl InlineInputState {
    pub fn is_editing(&self) -> bool { self.active.is_some() }
    pub fn hit_test(&self, pos: Pos2) -> Option<&InputSlotHit> { self.hits.iter().rev().find(|h| h.rect.contains(pos) && is_editable(h.kind)) }
    pub fn begin_edit(&mut self, hit: &InputSlotHit) {
        if !is_editable(hit.kind) { return; }
        self.active = Some(ActiveInlineEdit {
            block_id: hit.block_id.clone(), slot_name: hit.slot_name.clone(),
            is_field: hit.is_field, kind: hit.kind, opcode: hit.opcode.clone(),
            buffer: hit.value.clone(), original: hit.value.clone(), anchor: hit.rect, focus_requested: false,
        });
    }
    pub fn cancel(&mut self) { self.active = None; }
    pub fn show_active_editor(&mut self, ctx: &Context, blocks: &mut HashMap<String, BlockDef>, var_names: &[String]) -> bool {
        let Some(mut edit) = self.active.take() else { return false };
        let is_key_picker = edit.kind == InlineKind::Dropdown && edit.slot_name == "KEY_OPTION";
        if !blocks.contains_key(&edit.block_id) || (!is_key_picker && ctx.input(|i| i.key_pressed(Key::Escape))) { return false; }
        let (mut committed, mut keep_open) = (None::<String>, true);
        match edit.kind {
            InlineKind::Dropdown if is_key_picker => {
                if !edit.focus_requested { crate::key_picker::reset_capture_state(ctx); edit.focus_requested = true; }
                (committed, keep_open) = crate::key_picker::show_key_dropdown(ctx, edit.anchor, &edit.original);
            }
            InlineKind::Dropdown => {
                let options = dropdown_options(&edit.opcode, &edit.slot_name, &edit.original, var_names);
                let area_resp = egui::Area::new(Id::new("rusti_inline_dropdown"))
                    .order(Order::Foreground)
                    .fixed_pos(Pos2::new(edit.anchor.min.x, edit.anchor.max.y + 2.0))
                    .show(ctx, |ui| {
                        Frame::popup(ui.style()).rounding(Rounding::same(5.0)).inner_margin(4.0).show(ui, |ui| {
                            ui.set_min_width(edit.anchor.width().max(96.0));
                            for opt in &options {
                                if ui.selectable_label(opt == &edit.original, opt).clicked() {
                                    committed = Some(opt.clone());
                                    keep_open = false;
                                }
                            }
                        });
                    });
                let outside = ctx.input(|i| i.pointer.any_pressed())
                    && ctx.pointer_interact_pos().is_some_and(|p| !area_resp.response.rect.contains(p) && !edit.anchor.contains(p));
                if outside { keep_open = false; }
            }
            InlineKind::Number | InlineKind::Text => {
                let edit_id = Id::new(("rusti_inline_input", &edit.block_id, &edit.slot_name));
                let w = edit.anchor.width().max(38.0) + 12.0;
                let area_resp = egui::Area::new(Id::new("rusti_inline_text_edit"))
                    .order(Order::Foreground)
                    .fixed_pos(edit.anchor.min - Vec2::new(2.0, 2.0))
                    .show(ctx, |ui| {
                        let resp = ui.add(
                            TextEdit::singleline(&mut edit.buffer)
                                .id(edit_id).desired_width(w)
                                .font(FontId::proportional(11.5)).margin(Vec2::new(5.0, 2.0)),
                        );
                        if !edit.focus_requested {
                            resp.request_focus();
                            edit.focus_requested = true;
                        }
                        if resp.gained_focus() {
                            if let Some(mut state) = TextEdit::load_state(ui.ctx(), resp.id) {
                                state.cursor.set_char_range(Some(CCursorRange::two(
                                    CCursor::new(0),
                                    CCursor::new(edit.buffer.chars().count()),
                                )));
                                state.store(ui.ctx(), resp.id);
                            }
                        }
                        if ui.input(|i| i.key_pressed(Key::Enter)) || resp.lost_focus() {
                            committed = Some(edit.buffer.clone());
                            keep_open = false;
                        }
                    });
                if keep_open && edit.focus_requested && ctx.input(|i| i.pointer.any_pressed())
                    && ctx.pointer_interact_pos().is_some_and(|p| !area_resp.response.rect.contains(p))
                {
                    committed = Some(edit.buffer.clone());
                    keep_open = false;
                }
            }
            _ => keep_open = false,
        }

        if let Some(new_val) = committed {
            let changed = new_val != edit.original;
            if changed {
                apply_inline_value(blocks, &edit.block_id, &edit.slot_name, edit.is_field, edit.kind, &new_val);
            }
            return changed;
        }
        if keep_open { self.active = Some(edit); }
        false
    }
}

pub fn is_editable(kind: InlineKind) -> bool {
    matches!(kind, InlineKind::Number | InlineKind::Text | InlineKind::Dropdown)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelSegment {
    Text(String),
    Slot(String),
}

pub fn tokenize_label(template: &str) -> Vec<LabelSegment> {
    let clean = template.split(" / ").next().unwrap_or(template);
    let (mut out, mut cur, mut in_slot) = (Vec::new(), String::new(), false);
    for ch in clean.chars() {
        match ch {
            '[' if !in_slot => {
                if !cur.is_empty() { out.push(LabelSegment::Text(std::mem::take(&mut cur))); }
                in_slot = true;
            }
            ']' if in_slot => {
                if !cur.is_empty() { out.push(LabelSegment::Slot(std::mem::take(&mut cur))); }
                in_slot = false;
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(if in_slot { LabelSegment::Slot(cur) } else { LabelSegment::Text(cur) });
    }
    out
}

pub fn resolve_slot(block: &BlockDef, spec: Option<&BlockSpec>, slot: &str, blocks: &HashMap<String, BlockDef>) -> (InlineKind, bool, String) {
    let spec_kind = spec.and_then(|s| s.inputs.iter().find(|i| i.name == slot)).map(|i| i.kind.as_str());
    if let Some(fv) = block.fields.get(slot) {
        let s = fv.as_array().and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or("").to_string();
        return (InlineKind::Dropdown, true, s);
    }
    if let Some(iv) = block.inputs.get(slot) {
        if iv.as_array().is_some_and(|a| a.len() >= 2 && a[1].is_string()) {
            return (InlineKind::Connected, false, resolve_input_preview(iv, blocks));
        }
        let val = resolve_input_preview(iv, blocks);
        let kind = match spec_kind {
            Some("menu") | Some("field") => InlineKind::Dropdown,
            Some("number") | Some("angle") => InlineKind::Number,
            Some("boolean") => InlineKind::EmptyBool,
            _ => {
                let tag = iv.as_array().and_then(|a| a.get(1)).and_then(|v| v.as_array()).and_then(|l| l.first()).and_then(|t| t.as_u64());
                if matches!(tag, Some(4) | Some(5) | Some(8)) { InlineKind::Number } else { InlineKind::Text }
            }
        };
        return (kind, false, val);
    }
    let default = spec.and_then(|s| s.inputs.iter().find(|i| i.name == slot)).map(|i| i.default.clone()).unwrap_or_default();
    match spec_kind {
        Some("boolean") => (InlineKind::EmptyBool, false, String::new()),
        Some("field") => (InlineKind::Dropdown, true, default),
        Some("menu") => (InlineKind::Dropdown, false, default),
        Some("number") | Some("angle") => (InlineKind::Number, false, default),
        _ => (InlineKind::Text, false, default),
    }
}

pub fn apply_inline_value(blocks: &mut HashMap<String, BlockDef>, block_id: &str, slot: &str, is_field: bool, kind: InlineKind, val: &str) {
    let Some(blk) = blocks.get_mut(block_id) else { return };
    if is_field {
        blk.fields.insert(slot.to_string(), json!([val, Value::Null]));
        return;
    }
    let tag = blk.inputs.get(slot).and_then(|v| v.as_array()).and_then(|a| a.get(1))
        .and_then(|v| v.as_array()).and_then(|l| l.first()).and_then(|t| t.as_u64())
        .unwrap_or(if kind == InlineKind::Number { 4 } else { 10 });
    blk.inputs.insert(slot.to_string(), json!([1, [tag, val]]));
}

pub fn estimate_header_width(block: &BlockDef, spec: Option<&BlockSpec>, blocks: &HashMap<String, BlockDef>, zoom: f32) -> f32 {
    let mut w = 20.0;
    for seg in tokenize_label(spec.map(|s| s.label.as_str()).unwrap_or(&block.opcode)) {
        w += match seg {
            LabelSegment::Text(t) => (t.chars().count() as f32) * 6.4,
            LabelSegment::Slot(name) => {
                let (kind, _, val) = resolve_slot(block, spec, &name, blocks);
                let extra = if kind == InlineKind::Dropdown { 22.0 } else { 14.0 };
                ((val.chars().count().max(2) as f32) * 6.4 + extra).max(28.0)
            }
        } + 4.0;
    }
    (w * zoom).max(168.0 * zoom)
}

#[allow(clippy::too_many_arguments)]
pub fn paint_block_header(
    painter: &Painter, block_id: &str, block: &BlockDef, hdr: Rect, shape: BlockShape,
    catalog: &BlockCatalog, blocks: &HashMap<String, BlockDef>, zoom: f32, hits: &mut Vec<InputSlotHit>,
) {
    let spec = catalog.get_block(&block.opcode);
    let font = FontId::proportional((11.2 * zoom).clamp(8.5, 17.0));
    let pill_font = FontId::proportional((10.8 * zoom).clamp(8.0, 16.0));
    let y_off = if matches!(shape, BlockShape::Hat | BlockShape::Reporter | BlockShape::Boolean) { 0.0 } else { 1.2 * zoom };
    let cy = hdr.center().y + y_off;
    let mut x = hdr.min.x + 10.0 * zoom;
    let pill_h = (20.0 * zoom).min(hdr.height() - 5.0 * zoom).max(14.0);

    for seg in tokenize_label(spec.map(|s| s.label.as_str()).unwrap_or(&block.opcode)) {
        match seg {
            LabelSegment::Text(t) => {
                let text = t.trim();
                if text.is_empty() { continue; }
                let g = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
                painter.text(Pos2::new(x, cy), Align2::LEFT_CENTER, text, font.clone(), Color32::WHITE);
                x += g.size().x + 5.0 * zoom;
            }
            LabelSegment::Slot(name) => {
                let (kind, is_field, val) = resolve_slot(block, spec, &name, blocks);
                let disp = if kind == InlineKind::Dropdown {
                    if val.is_empty() { "...".to_string() } else { val.clone() }
                } else if val.is_empty() { " ".to_string() } else { val.clone() };
                let g = painter.layout_no_wrap(disp.clone(), pill_font.clone(), Color32::WHITE);
                let pill_w = if kind == InlineKind::EmptyBool { 28.0 * zoom } else { (g.size().x + 12.0 * zoom).max(26.0 * zoom) };
                let pr = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(pill_w, pill_h));
                match kind {
                    InlineKind::Number | InlineKind::Text => {
                        painter.rect_filled(pr, Rounding::same(pill_h * 0.5), Color32::from_rgb(248, 250, 249));
                        painter.rect_stroke(pr, Rounding::same(pill_h * 0.5), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 55)));
                        painter.text(pr.center(), Align2::CENTER_CENTER, &disp, pill_font.clone(), Color32::from_rgb(32, 40, 36));
                    }
                    InlineKind::Dropdown => {
                        painter.rect_filled(pr, Rounding::same(pill_h * 0.35), Color32::from_rgba_unmultiplied(0, 0, 0, 52));
                        painter.rect_stroke(pr, Rounding::same(pill_h * 0.35), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)));
                        painter.text(Pos2::new(pr.min.x + 7.0 * zoom, pr.center().y), Align2::LEFT_CENTER, &disp, pill_font.clone(), Color32::WHITE);
                        crate::reporters::draw_dropdown_arrow(painter, Pos2::new(pr.max.x - 8.5 * zoom, pr.center().y), 7.0 * zoom, Color32::WHITE);
                    }
                    InlineKind::Connected => {
                        painter.rect_filled(pr, Rounding::same(pill_h * 0.5), Color32::from_rgba_unmultiplied(0, 0, 0, 72));
                        painter.text(pr.center(), Align2::CENTER_CENTER, &disp, pill_font.clone(), Color32::from_rgb(235, 245, 240));
                    }
                    InlineKind::EmptyBool => {
                        painter.rect_filled(pr, Rounding::same(pill_h * 0.5), Color32::from_rgba_unmultiplied(0, 0, 0, 70));
                    }
                }
                if is_editable(kind) {
                    hits.push(InputSlotHit { rect: pr, block_id: block_id.to_string(), slot_name: name, is_field, kind, value: val, opcode: block.opcode.clone() });
                }
                x += pill_w + 5.0 * zoom;
            }
        }
    }
}

pub fn resolve_input_preview(val: &Value, blocks: &HashMap<String, BlockDef>) -> String {
    let Some(arr) = val.as_array() else { return String::new() };
    if arr.len() < 2 { return String::new(); }
    if let Some(bid) = arr[1].as_str() {
        return blocks.get(bid).map_or_else(|| bid.to_string(), |c| {
            c.fields.values().next().and_then(|fv| fv.as_array()).and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or(&c.opcode).to_string()
        });
    }
    arr[1].as_array().and_then(|lit| lit.get(1)).map(|v| match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }).unwrap_or_default()
}

pub fn dropdown_options(opcode: &str, slot: &str, current: &str, var_names: &[String]) -> Vec<String> {
    if slot == "KEY_OPTION" {
        let mut opts: Vec<String> = crate::key_picker::key_options().iter().map(|s| s.to_string()).collect();
        if !current.is_empty() && !opts.iter().any(|o| o == current) { opts.insert(0, current.to_string()); }
        return opts;
    }
    if slot == "VARIABLE" {
        let mut opts: Vec<String> = var_names.to_vec();
        if !current.is_empty() && !opts.iter().any(|o| o == current) { opts.insert(0, current.to_string()); }
        if opts.is_empty() { opts.push("mi variable".to_string()); }
        return opts;
    }
    let mut opts: Vec<&str> = match (opcode, slot) {
        (_, "STOP_OPTION") => vec!["this script", "all", "other scripts in sprite"],
        ("operator_mathop", "OPERATOR") => vec!["abs", "floor", "ceiling", "sqrt", "sin", "cos", "tan", "asin", "acos", "atan", "ln", "log", "e ^", "10 ^"],
        (_, "TOUCHINGOBJECTMENU") => vec!["_edge_", "_mouse_"],
        (_, "TARGET") => vec!["Dango", "_mouse_"],
        (_, "COSTUME") => vec!["dango"],
        (_, "VIS") => vec!["mostrar", "ocultar"],
        (_, "LAYER") => vec!["ground"],
        _ => vec![],
    };
    if !current.is_empty() && !opts.contains(&current) { opts.insert(0, current); }
    if opts.is_empty() { opts.push(if current.is_empty() { "opcion1" } else { current }); }
    opts.into_iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_label_and_applies_numeric_and_field_edits() {
        let segs = tokenize_label("mover [STEPS] pasos");
        assert_eq!(segs, vec![LabelSegment::Text("mover ".into()), LabelSegment::Slot("STEPS".into()), LabelSegment::Text(" pasos".into())]);
        let mut blocks = HashMap::from([("b1".into(), BlockDef {
            opcode: "motion_movesteps".into(), next: None, parent: None,
            inputs: HashMap::from([("STEPS".into(), json!([1, [4, "10"]]))]),
            fields: HashMap::new(), shadow: false, top_level: true,
        })]);
        apply_inline_value(&mut blocks, "b1", "STEPS", false, InlineKind::Number, "42");
        assert_eq!(blocks["b1"].inputs["STEPS"], json!([1, [4, "42"]]));
        apply_inline_value(&mut blocks, "b1", "KEY_OPTION", true, InlineKind::Dropdown, "space");
        assert_eq!(blocks["b1"].fields["KEY_OPTION"], json!(["space", null]));
    }
}
