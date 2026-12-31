use crate::catalog::BlockSpec;
use egui::text::{CCursor, CCursorRange};
use egui::{Context, FontId, Frame, Id, Key, Order, Pos2, Rect, Rounding, TextEdit, Vec2};
use rusti_player::project::BlockDef;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineKind { Number, Text, Dropdown, Color, Connected, EmptyBool }

#[derive(Debug, Clone)]
pub struct InputSlotHit {
    pub rect: Rect, pub block_id: String, pub slot_name: String,
    pub is_field: bool, pub kind: InlineKind, pub value: String, pub opcode: String,
}

#[derive(Debug, Clone)]
pub struct ActiveInlineEdit {
    pub block_id: String, pub slot_name: String, pub is_field: bool,
    pub kind: InlineKind, pub opcode: String, pub buffer: String,
    pub original: String, pub search_query: String, pub anchor: Rect,
    pub hsva: egui::ecolor::Hsva, pub focus_requested: bool,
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
        let rgb = crate::color_input::parse_hex_or_default(&hit.value, [255, 255, 255]);
        let buffer = if hit.kind == InlineKind::Color { crate::color_input::format_hex_rgb(rgb) } else { hit.value.clone() };
        self.active = Some(ActiveInlineEdit {
            block_id: hit.block_id.clone(), slot_name: hit.slot_name.clone(),
            is_field: hit.is_field, kind: hit.kind, opcode: hit.opcode.clone(),
            buffer, original: hit.value.clone(), search_query: String::new(),
            anchor: hit.rect, hsva: crate::color_input::rgb_to_hsva(rgb), focus_requested: false,
        });
    }
    pub fn cancel(&mut self) { self.active = None; }
    #[allow(clippy::too_many_arguments)]
    pub fn show_active_editor(
        &mut self, ctx: &Context, blocks: &mut HashMap<String, BlockDef>,
        var_names: &[String], object_names: &[String], current_object: &str,
        sound_names: &[String], costume_names: &[String], anim_names: &[String],
        sensor_names: &[String], room_names: &[String], font_names: &[String],
    ) -> bool {
        let Some(mut edit) = self.active.take() else { return false };
        let is_key_picker = edit.kind == InlineKind::Dropdown && edit.slot_name == "KEY_OPTION";
        let is_ctx_picker = edit.kind == InlineKind::Dropdown
            && (crate::searchable_dropdown::is_searchable_anim_slot(&edit.opcode, &edit.slot_name)
                || crate::searchable_dropdown::is_sensor_name_slot(&edit.opcode, &edit.slot_name)
                || crate::searchable_dropdown::is_room_name_slot(&edit.opcode, &edit.slot_name)
                || crate::searchable_dropdown::is_font_name_slot(&edit.opcode, &edit.slot_name));
        if !blocks.contains_key(&edit.block_id) || (edit.kind != InlineKind::Color && !is_key_picker && !is_ctx_picker && ctx.input(|i| i.key_pressed(Key::Escape))) { return false; }
        let (mut committed, mut keep_open, mut live_changed) = (None::<String>, true, false);
        match edit.kind {
            InlineKind::Color => {
                let out = crate::color_input::show_color_popup(ctx, edit.anchor, &edit.original, &mut edit.buffer, &mut edit.hsva, &mut edit.focus_requested);
                if let Some(orig) = out.revert_hex {
                    apply_inline_value(blocks, &edit.block_id, &edit.slot_name, edit.is_field, edit.kind, &orig);
                    return edit.buffer != orig;
                }
                if let Some(hex) = out.live_hex {
                    apply_inline_value(blocks, &edit.block_id, &edit.slot_name, edit.is_field, edit.kind, &hex);
                    live_changed = true;
                }
                if out.keep_open { self.active = Some(edit); }
                return live_changed;
            }
            InlineKind::Dropdown if is_key_picker => {
                if !edit.focus_requested { crate::key_picker::reset_capture_state(ctx); edit.focus_requested = true; }
                (committed, keep_open) = crate::key_picker::show_key_dropdown(ctx, edit.anchor, &edit.original);
            }
            InlineKind::Dropdown if is_ctx_picker => {
                if let Some(res) = crate::searchable_dropdown::try_show_contextual_dropdown(
                    ctx, &edit.opcode, &edit.slot_name, edit.anchor, &edit.original,
                    anim_names, sensor_names, room_names, font_names, &mut edit.search_query, &mut edit.focus_requested,
                ) { (committed, keep_open) = res; }
            }
            InlineKind::Dropdown => {
                let options = dropdown_options(&edit.opcode, &edit.slot_name, &edit.original, var_names, object_names, current_object, sound_names, costume_names);
                let manual = crate::object_drop::allows_manual_target_input(&edit.opcode, &edit.slot_name);
                let area_resp = egui::Area::new(Id::new("rusti_inline_dropdown"))
                    .order(Order::Foreground)
                    .fixed_pos(Pos2::new(edit.anchor.min.x, edit.anchor.max.y + 2.0))
                    .show(ctx, |ui| {
                        Frame::popup(ui.style()).rounding(Rounding::same(5.0)).inner_margin(4.0).show(ui, |ui| {
                            ui.set_min_width(edit.anchor.width().max(116.0));
                            if manual {
                                let ed = ui.add(TextEdit::singleline(&mut edit.buffer).desired_width(edit.anchor.width().max(110.0)).hint_text("Objeto o ID..."));
                                if !edit.focus_requested { ed.request_focus(); edit.focus_requested = true; }
                                if ui.input(|i| i.key_pressed(Key::Enter)) { committed = Some(edit.buffer.trim().to_string()); keep_open = false; }
                                ui.separator();
                            }
                            if options.is_empty() && !manual { ui.label(egui::RichText::new("Sin disfraces").small().weak()); }
                            for opt in &options {
                                let label = dropdown_display_label(&edit.slot_name, opt);
                                if ui.selectable_label(opt == &edit.original, label).clicked() { committed = Some(opt.clone()); keep_open = false; }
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
    matches!(kind, InlineKind::Number | InlineKind::Text | InlineKind::Dropdown | InlineKind::Color)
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
            Some("color") => InlineKind::Color,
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
        Some("color") => (InlineKind::Color, false, default),
        Some("boolean") => (InlineKind::EmptyBool, false, String::new()),
        Some("field") => (InlineKind::Dropdown, true, default),
        Some("menu") => (InlineKind::Dropdown, false, default),
        Some("number") | Some("angle") => (InlineKind::Number, false, default),
        _ => (InlineKind::Text, false, default),
    }
}

pub fn apply_inline_value(blocks: &mut HashMap<String, BlockDef>, block_id: &str, slot: &str, is_field: bool, kind: InlineKind, val: &str) {
    let Some(blk) = blocks.get_mut(block_id) else { return };
    if is_field { blk.fields.insert(slot.to_string(), json!([val, Value::Null])); return; }
    let tag = blk.inputs.get(slot).and_then(|v| v.as_array()).and_then(|a| a.get(1))
        .and_then(|v| v.as_array()).and_then(|l| l.first()).and_then(|t| t.as_u64())
        .unwrap_or(match kind { InlineKind::Number => 4, InlineKind::Color => 9, _ => 10 });
    blk.inputs.insert(slot.to_string(), json!([1, [tag, val]]));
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

pub fn dropdown_display_label<'a>(slot: &str, value: &'a str) -> &'a str {
    if slot == "ATTR" {
        return crate::object_drop::object_attr_label(value);
    }
    if crate::object_drop::is_object_target_slot(slot) {
        match value {
            "_edge_" => "borde",
            "_mouse_" => "ratón",
            other => other,
        }
    } else {
        value
    }
}

#[allow(clippy::too_many_arguments)]
pub fn dropdown_options(
    opcode: &str, slot: &str, current: &str, var_names: &[String],
    object_names: &[String], current_object: &str, sound_names: &[String], costume_names: &[String],
) -> Vec<String> {
    if slot == "COSTUME" {
        return crate::searchable_dropdown::build_costume_dropdown_options(costume_names, current);
    }
    if slot == "SOUND" || slot == "SOUND1" || slot == "SOUND2" {
        let mut opts: Vec<String> = sound_names.to_vec();
        if !current.is_empty() && !opts.iter().any(|o| o == current) { opts.insert(0, current.to_string()); }
        if opts.is_empty() { opts.push(if current.is_empty() { "efecto.wav".to_string() } else { current.to_string() }); }
        return opts;
    }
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
    if slot == "TOUCHINGOBJECTMENU" {
        let mut opts = vec!["_edge_".to_string(), "_mouse_".to_string()];
        for obj in object_names {
            if obj != current_object && !opts.iter().any(|o| o == obj) { opts.push(obj.clone()); }
        }
        if !current.is_empty() && !opts.iter().any(|o| o == current) { opts.insert(0, current.to_string()); }
        return opts;
    }
    if slot == "TARGET" {
        let mut opts: Vec<String> = object_names.to_vec();
        if !crate::object_drop::allows_manual_target_input(opcode, slot) && !opts.iter().any(|o| o == "_mouse_") {
            opts.push("_mouse_".to_string());
        }
        if !current.is_empty() && !opts.iter().any(|o| o == current) { opts.insert(0, current.to_string()); }
        return opts;
    }
    if opcode == "sensing_object_attr" && slot == "ATTR" {
        let mut opts: Vec<String> = crate::object_drop::OBJECT_ATTR_OPTIONS.iter().map(|s| s.to_string()).collect();
        if !current.is_empty() && !opts.iter().any(|o| o == current) { opts.insert(0, current.to_string()); }
        return opts;
    }
    let mut opts: Vec<&str> = match (opcode, slot) {
        (_, "STOP_OPTION") => vec!["this script", "all", "other scripts in sprite"],
        ("operator_mathop", "OPERATOR") => vec!["abs", "floor", "ceiling", "sqrt", "sin", "cos", "tan", "asin", "acos", "atan", "ln", "log", "e ^", "10 ^"],
        ("looks_set_antialiasing", "MODE") => vec!["activado", "desactivado"],
        ("looks_set_blend_mode", "MODE") => vec!["normal", "add", "subtract", "multiply", "screen"],
        ("fx_set_wiggle", "MODE") => vec!["dreamy", "wavy", "heat_h", "heat_v", "flag"],
        ("fx_set_mask", "MODE") => vec!["left", "right", "top", "bottom", "angle"],
        ("screenfx_set_wipe", "MODE") => vec!["left", "right", "top", "bottom", "circle"],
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
        assert_eq!(tokenize_label("mover [STEPS] pasos"), vec![LabelSegment::Text("mover ".into()), LabelSegment::Slot("STEPS".into()), LabelSegment::Text(" pasos".into())]);
        let mut blocks = HashMap::from([("b1".into(), BlockDef { opcode: "motion_movesteps".into(), next: None, parent: None, inputs: HashMap::from([("STEPS".into(), json!([1, [4, "10"]]))]), fields: HashMap::new(), shadow: false, top_level: true, collapsed: false })]);
        apply_inline_value(&mut blocks, "b1", "STEPS", false, InlineKind::Number, "42"); assert_eq!(blocks["b1"].inputs["STEPS"], json!([1, [4, "42"]]));
        apply_inline_value(&mut blocks, "b1", "KEY_OPTION", true, InlineKind::Dropdown, "space"); assert_eq!(blocks["b1"].fields["KEY_OPTION"], json!(["space", null]));
        let objs = vec!["Dango".into(), "Enemigo".into(), "Moneda".into()];
        assert_eq!(dropdown_options("sensing_touchingobject", "TOUCHINGOBJECTMENU", "_edge_", &[], &objs, "Dango", &[], &[]), vec!["_edge_", "_mouse_", "Enemigo", "Moneda"]);
        assert_eq!((dropdown_display_label("TOUCHINGOBJECTMENU", "_edge_"), dropdown_display_label("TOUCHINGOBJECTMENU", "_mouse_"), dropdown_display_label("TOUCHINGOBJECTMENU", "Enemigo")), ("borde", "ratón", "Enemigo"));
        assert_eq!(dropdown_options("sound_play", "SOUND", "ply_salto", &[], &[], "", &["ply_salto".into(), "bgm_tema".into()], &[]), vec!["ply_salto", "bgm_tema"]);
        assert_eq!(dropdown_options("looks_switchcostumeto", "COSTUME", "", &[], &[], "", &[], &["idle".into(), "run".into()]), vec!["idle", "run"]);
        assert_eq!(dropdown_options("sensing_object_var", "TARGET", "", &[], &objs, "Dango", &[], &[]), objs);
        assert_eq!((dropdown_options("sensing_object_attr", "ATTR", "x", &[], &[], "", &[], &[]).len(), dropdown_display_label("ATTR", "costume")), (7, "disfraz"));
    }
}
