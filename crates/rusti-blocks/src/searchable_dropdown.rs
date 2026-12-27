use egui::{
    Area, Context, FontId, Frame, Id, Key, Order, Pos2, Rect, RichText, Rounding, ScrollArea,
    TextEdit,
};
use rusti_player::project::BlockDef;
use serde_json::json;
use std::collections::HashMap;

pub const ANY_ANIM_OPTION: &str = "cualquiera";
pub const PRIMARY_SENSOR_OPTION: &str = "principal";

/// Returns `true` for legacy costume blocks hidden on `.rml` or brand-new empty objects.
pub fn is_legacy_costume_opcode(opcode: &str) -> bool {
    matches!(opcode, "looks_switchcostumeto" | "looks_nextcostume")
}

pub fn is_font_name_slot(opcode: &str, slot: &str) -> bool {
    slot == "FONT" && opcode == "looks_set_font"
}

pub fn build_font_dropdown_options(font_names: &[String], current: &str) -> Vec<String> {
    let mut opts = vec!["default".to_string()];
    for name in font_names {
        let t = name.trim();
        if !t.is_empty() && !opts.iter().any(|o| o.eq_ignore_ascii_case(t)) { opts.push(t.to_string()); }
    }
    let cur = current.trim();
    if !cur.is_empty() && !opts.iter().any(|o| o.eq_ignore_ascii_case(cur)) { opts.push(cur.to_string()); }
    opts
}

/// Returns `true` when `(opcode, slot)` should open a searchable room dropdown popup.
pub fn is_room_name_slot(opcode: &str, slot: &str) -> bool { slot == "ROOM" && opcode == "room_goto" }

/// Builds deduplicated room name options preserving project room order (plus current custom value).
pub fn build_room_dropdown_options(room_names: &[String], current: &str) -> Vec<String> {
    let mut opts = Vec::new();
    for name in room_names {
        let trimmed = name.trim();
        if !trimmed.is_empty() && !opts.iter().any(|o: &String| o.eq_ignore_ascii_case(trimmed)) { opts.push(trimmed.to_string()); }
    }
    let cur = current.trim();
    if !cur.is_empty() && !opts.iter().any(|o: &String| o.eq_ignore_ascii_case(cur)) { opts.insert(0, cur.to_string()); }
    opts
}

/// Returns `true` when `(opcode, slot)` should open a searchable sensor hitbox dropdown popup.
pub fn is_sensor_name_slot(opcode: &str, slot: &str) -> bool {
    slot == "NAME" && matches!(opcode, "hitbox_enable" | "hitbox_disable" | "hitbox_touching")
}

/// Builds deduplicated sensor name suggestions plus `"principal"` (and current custom value).
pub fn build_sensor_dropdown_options(sensor_names: &[String], current: &str) -> Vec<String> {
    let mut opts = Vec::new();
    let mut push_unique = |val: &str| {
        if !val.is_empty() && !opts.iter().any(|o: &String| o.eq_ignore_ascii_case(val)) { opts.push(val.to_string()); }
    };
    for name in sensor_names { push_unique(name); }
    push_unique(PRIMARY_SENSOR_OPTION);
    if !current.is_empty() { push_unique(current); }
    opts
}

/// Returns `true` when `(opcode, slot)` should open a searchable animation dropdown popup.
pub fn is_searchable_anim_slot(opcode: &str, slot: &str) -> bool {
    slot == "ANIM" && matches!(opcode, "anim_play" | "anim_play_restart" | "anim_play_mode" | "event_on_anim_end")
}

/// Builds deduplicated dynamic animation options for the selected object (`event_on_anim_end` includes `"cualquiera"`).
pub fn build_animation_dropdown_options(opcode: &str, anim_names: &[String], current: &str) -> Vec<String> {
    let mut opts = Vec::new();
    let mut push_unique = |val: &str| { if !val.is_empty() && !opts.iter().any(|o: &String| o == val) { opts.push(val.to_string()); } };
    if opcode == "event_on_anim_end" { push_unique(ANY_ANIM_OPTION); }
    for name in anim_names { push_unique(name); }
    if !current.is_empty() { push_unique(current); }
    opts
}

/// Builds dynamic costume options for the selected object without hardcoded placeholders.
pub fn build_costume_dropdown_options(costume_names: &[String], current: &str) -> Vec<String> {
    let mut opts = Vec::new();
    for name in costume_names { if !name.is_empty() && !opts.iter().any(|o| o == name) { opts.push(name.clone()); } }
    if !current.is_empty() && !opts.iter().any(|o| o == current) { opts.insert(0, current.to_string()); }
    opts
}

/// Case-insensitive substring filter for searchable dropdown popups.
pub fn filter_dropdown_options(options: &[String], query: &str) -> Vec<String> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() { return options.to_vec(); }
    options.iter().filter(|o| o.to_lowercase().contains(&needle)).cloned().collect()
}

/// Auto-fills newly inserted blocks with the selected object's first real costume/animation.
pub fn apply_context_defaults(
    block_id: &str,
    blocks: &mut HashMap<String, BlockDef>,
    costume_names: &[String],
    anim_names: &[String],
) {
    let Some(blk) = blocks.get_mut(block_id) else { return };
    if blk.opcode == "looks_switchcostumeto" {
        if let Some(first) = costume_names.first() {
            blk.inputs.insert("COSTUME".to_string(), json!([1, [10, first]]));
        }
    } else if matches!(
        blk.opcode.as_str(),
        "anim_play" | "anim_play_restart" | "anim_play_mode"
    ) {
        if let Some(first) = anim_names.first() {
            let cur = blk
                .inputs
                .get("ANIM")
                .and_then(|v| v.as_array())
                .and_then(|a| a.get(1))
                .and_then(|v| v.as_array())
                .and_then(|l| l.get(1))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if cur.is_empty() || !anim_names.iter().any(|n| n == cur) {
                blk.inputs.insert("ANIM".to_string(), json!([1, [10, first]]));
            }
        }
    }
}

/// Unified searchable popup dispatch for animation categories, sensor hitboxes, rooms, and fonts.
#[allow(clippy::too_many_arguments)]
pub fn try_show_contextual_dropdown(
    ctx: &Context, opcode: &str, slot: &str, anchor: Rect, original: &str,
    anim_names: &[String], sensor_names: &[String], room_names: &[String], font_names: &[String],
    query: &mut String, focus_requested: &mut bool,
) -> Option<(Option<String>, bool)> {
    if is_searchable_anim_slot(opcode, slot) {
        return Some(show_searchable_dropdown(ctx, anchor, original, &build_animation_dropdown_options(opcode, anim_names, original), query, focus_requested, true));
    }
    if is_sensor_name_slot(opcode, slot) {
        return Some(show_searchable_dropdown(ctx, anchor, original, &build_sensor_dropdown_options(sensor_names, original), query, focus_requested, true));
    }
    if is_room_name_slot(opcode, slot) {
        return Some(show_searchable_dropdown(ctx, anchor, original, &build_room_dropdown_options(room_names, original), query, focus_requested, true));
    }
    if is_font_name_slot(opcode, slot) {
        return Some(show_searchable_dropdown(ctx, anchor, original, &build_font_dropdown_options(font_names, original), query, focus_requested, true));
    }
    None
}

/// Shows a searchable dropdown popup anchored below `anchor`.
/// Returns `(committed_value, keep_open)`.
pub fn show_searchable_dropdown(
    ctx: &Context,
    anchor: Rect,
    current: &str,
    options: &[String],
    query: &mut String,
    focus_requested: &mut bool,
    allow_custom: bool,
) -> (Option<String>, bool) {
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        return (None, false);
    }
    let filtered = filter_dropdown_options(options, query);
    let trimmed = query.trim().to_string();
    let exact_match = !trimmed.is_empty()
        && options.iter().any(|o| o.eq_ignore_ascii_case(&trimmed));
    let mut committed: Option<String> = None;
    let mut keep_open = true;

    let area_resp = Area::new(Id::new("rusti_searchable_dropdown"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(anchor.min.x, anchor.max.y + 2.0))
        .constrain(true)
        .show(ctx, |ui| {
            Frame::popup(ui.style())
                .rounding(Rounding::same(6.0))
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.set_min_width(anchor.width().max(196.0));
                    ui.set_max_width(280.0);
                    let ed = ui.add(
                        TextEdit::singleline(query)
                            .id(Id::new("rusti_searchable_dd_input"))
                            .hint_text("Buscar...")
                            .font(FontId::proportional(11.0))
                            .desired_width(f32::INFINITY),
                    );
                    if !*focus_requested {
                        ed.request_focus();
                        *focus_requested = true;
                    }
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        if let Some(first) = filtered.first() {
                            committed = Some(first.clone());
                            keep_open = false;
                        } else if allow_custom && !trimmed.is_empty() {
                            committed = Some(trimmed.clone());
                            keep_open = false;
                        }
                    }
                    ui.add_space(4.0);
                    ScrollArea::vertical()
                        .id_salt("rusti_searchable_dd_scroll")
                        .max_height(210.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            if filtered.is_empty() && !(allow_custom && !trimmed.is_empty()) {
                                let msg = if options.is_empty() {
                                    "Sin elementos disponibles"
                                } else {
                                    "Sin coincidencias"
                                };
                                ui.label(RichText::new(msg).small().weak());
                            }
                            for opt in &filtered {
                                if ui.selectable_label(opt == current, opt).clicked() {
                                    committed = Some(opt.clone());
                                    keep_open = false;
                                }
                            }
                            if allow_custom && !trimmed.is_empty() && !exact_match {
                                ui.separator();
                                let custom_lbl = format!("Usar: \"{}\"", trimmed);
                                if ui.selectable_label(false, RichText::new(custom_lbl).italics()).clicked() {
                                    committed = Some(trimmed.clone());
                                    keep_open = false;
                                }
                            }
                        });
                });
        });

    let outside = ctx.input(|i| i.pointer.any_pressed())
        && ctx.pointer_interact_pos().is_some_and(|p| {
            !area_resp.response.rect.contains(p) && !anchor.contains(p)
        });
    if outside {
        keep_open = false;
    }
    (committed, keep_open)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::BlockCatalog;
    use crate::palette::instantiate_block;

    #[test]
    fn filters_animation_names_case_insensitive_partial_and_empty() {
        let anims = vec![
            "BF idle shaking".to_string(),
            "BF NOTE UP".to_string(),
            "BF NOTE DOWN".to_string(),
            "BF NOTE LEFT".to_string(),
            "boyfriend hit".to_string(),
        ];
        assert_eq!(filter_dropdown_options(&anims, ""), anims);
        assert_eq!(filter_dropdown_options(&anims, "idle"), vec!["BF idle shaking"]);
        assert_eq!(filter_dropdown_options(&anims, "DoWn"), vec!["BF NOTE DOWN"]);
        assert_eq!(filter_dropdown_options(&anims, "bf note").len(), 3);
        assert!(filter_dropdown_options(&anims, "zzz_no_match").is_empty());
        assert!(filter_dropdown_options(&[], "idle").is_empty());

        let end_opts = build_animation_dropdown_options("event_on_anim_end", &anims, "cualquiera");
        assert_eq!(end_opts[0], "cualquiera");
        assert!(end_opts.contains(&"BF idle shaking".to_string()));
        assert!(is_searchable_anim_slot("anim_play", "ANIM"));
        assert!(is_searchable_anim_slot("anim_play_restart", "ANIM"));
        assert!(is_searchable_anim_slot("anim_play_mode", "ANIM"));
        assert!(is_searchable_anim_slot("event_on_anim_end", "ANIM"));
        assert!(!is_searchable_anim_slot("looks_switchcostumeto", "COSTUME"));
    }

    #[test]
    fn costume_catalog_and_dynamic_options_have_no_hardcoded_dango() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let spec = cat.get_block("looks_switchcostumeto").unwrap();
        assert_ne!(spec.inputs[0].default, "dango");
        assert!(build_costume_dropdown_options(&[], "").is_empty());

        let costumes = vec!["idle_svg".to_string(), "BOYFRIEND".to_string()];
        assert_eq!(build_costume_dropdown_options(&costumes, ""), costumes);

        let anims = vec!["BF idle shaking".to_string()];
        let mut blocks = HashMap::new();
        let cid = instantiate_block(spec, &mut blocks);
        apply_context_defaults(&cid, &mut blocks, &costumes, &anims);
        assert_eq!(blocks[&cid].inputs["COSTUME"], json!([1, [10, "idle_svg"]]));

        let play_spec = cat.get_block("anim_play").unwrap();
        assert_eq!(play_spec.inputs[0].kind, "menu");
        let pid = instantiate_block(play_spec, &mut blocks);
        apply_context_defaults(&pid, &mut blocks, &costumes, &anims);
        assert_eq!(blocks[&pid].inputs["ANIM"], json!([1, [10, "BF idle shaking"]]));

        let s_opts = build_sensor_dropdown_options(&["espada".into(), "escudo".into(), "ESPADA".into()], "");
        assert_eq!(s_opts, vec!["espada", "escudo", "principal"]);
        assert!(is_sensor_name_slot("hitbox_enable", "NAME"));
        assert!(is_sensor_name_slot("hitbox_disable", "NAME"));
        assert!(is_sensor_name_slot("hitbox_touching", "NAME"));
        assert!(is_legacy_costume_opcode("looks_switchcostumeto") && is_legacy_costume_opcode("looks_nextcostume"));
        assert!(!is_legacy_costume_opcode("looks_set_alpha"));
        assert_eq!(cat.get_block("hitbox_touching").unwrap().inputs[0].kind, "menu");
        assert!(is_font_name_slot("looks_set_font", "FONT"));
        assert_eq!(cat.get_block("looks_set_font").unwrap().inputs[0].kind, "menu");
        assert_eq!(build_font_dropdown_options(&["pixel".into(), "DEFAULT".into(), "titulo".into()], ""), vec!["default", "pixel", "titulo"]);
        assert_eq!(build_font_dropdown_options(&["titulo".into()], "custom"), vec!["default", "titulo", "custom"]);
    }
}

