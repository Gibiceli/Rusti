use crate::catalog::BlockCatalog;
use crate::inline_inputs::{self, InlineKind, InputSlotHit};
use crate::reporters::{self, ExprRegistry};
use egui::{Align2, Color32, Context, FontId, Id, LayerId, Order, Painter, Pos2, Rect, Rounding, Stroke, Vec2};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct ObjectSlotMatch {
    pub block_id: String,
    pub slot_name: String,
    pub rect: Rect,
    pub is_field: bool,
    pub occupied_expr: Option<String>,
}

pub const OBJECT_ATTR_OPTIONS: &[&str] = &["x", "y", "direction", "size", "costume", "animation", "frame"];

pub fn allows_manual_target_input(opcode: &str, slot: &str) -> bool {
    slot == "TARGET" && matches!(opcode, "sensing_object_attr" | "sensing_object_var")
}

pub fn object_attr_label(raw: &str) -> &str {
    match raw {
        "x" => "posición x",
        "y" => "posición y",
        "direction" => "dirección",
        "size" => "tamaño",
        "costume" => "disfraz",
        "animation" => "animación",
        "frame" => "frame",
        other => other,
    }
}

pub fn is_object_target_slot(slot_name: &str) -> bool {
    matches!(slot_name, "TOUCHINGOBJECTMENU" | "TARGET" | "OBJECT" | "SPRITE" | "TOWARDS" | "TO")
}

pub fn find_object_slot_target(
    ptr: Pos2,
    hits: &[InputSlotHit],
    exprs: &ExprRegistry,
) -> Option<ObjectSlotMatch> {
    if let Some(t) = exprs
        .slot_targets
        .iter()
        .filter(|t| is_object_target_slot(&t.slot_name) && t.rect.expand(6.0).contains(ptr))
        .min_by(|a, b| (a.rect.width() * a.rect.height()).total_cmp(&(b.rect.width() * b.rect.height())))
    {
        return Some(ObjectSlotMatch {
            block_id: t.parent_id.clone(),
            slot_name: t.slot_name.clone(),
            rect: t.rect,
            is_field: false,
            occupied_expr: t.occupied_id.clone(),
        });
    }
    hits.iter()
        .rev()
        .find(|h| is_object_target_slot(&h.slot_name) && h.rect.expand(6.0).contains(ptr))
        .map(|h| ObjectSlotMatch {
            block_id: h.block_id.clone(),
            slot_name: h.slot_name.clone(),
            rect: h.rect,
            is_field: h.is_field,
            occupied_expr: None,
        })
}

pub fn paint_object_drag_overlay(
    ctx: &Context,
    painter: &Painter,
    ptr: Pos2,
    obj_name: &str,
    target: Option<&ObjectSlotMatch>,
    zoom: f32,
) {
    if let Some(t) = target {
        let r = t.rect.expand(3.0);
        let fill = Color32::from_rgba_unmultiplied(112, 212, 162, 72);
        let stroke = Stroke::new((2.2 * zoom).max(1.8), Color32::from_rgb(138, 238, 186));
        painter.rect(r, Rounding::same(r.height() * 0.4), fill, stroke);
    }
    let fg = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("rusti_obj_drag_pill")));
    let font = FontId::proportional(11.5);
    let label = format!("Objeto: {}", obj_name);
    let galley = fg.layout_no_wrap(label, font, Color32::WHITE);
    let pill = Rect::from_min_size(ptr + Vec2::new(14.0, -14.0), galley.size() + Vec2::new(16.0, 8.0));
    let (bg, border) = if target.is_some() {
        (Color32::from_rgb(46, 118, 86), Color32::from_rgb(138, 238, 186))
    } else {
        (Color32::from_rgb(36, 46, 42), Color32::from_rgb(112, 152, 134))
    };
    fg.rect(pill, Rounding::same(6.0), bg, Stroke::new(1.3_f32, border));
    fg.text(pill.center(), Align2::CENTER_CENTER, format!("Objeto: {}", obj_name), FontId::proportional(11.5), Color32::WHITE);
}

#[allow(clippy::too_many_arguments)]
pub fn apply_object_drop(
    obj_name: &str,
    target: &ObjectSlotMatch,
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    eject_world_pos: Pos2,
) -> bool {
    if !blocks.contains_key(&target.block_id) {
        return false;
    }
    if let Some(expr_id) = target.occupied_expr.as_deref() {
        reporters::detach_expr_from_parent(expr_id, &target.block_id, &target.slot_name, blocks, catalog);
        dropped_positions.insert(expr_id.to_string(), Pos2::new(eject_world_pos.x + 24.0, eject_world_pos.y + 16.0));
        crate::drag::bring_to_front(z_order, expr_id);
    }
    inline_inputs::apply_inline_value(
        blocks,
        &target.block_id,
        &target.slot_name,
        target.is_field,
        InlineKind::Dropdown,
        obj_name,
    );
    true
}

#[allow(clippy::too_many_arguments)]
pub fn handle_external_object_drag_drop(
    ctx: &Context,
    painter: &Painter,
    canvas_rect: Rect,
    pan: Vec2,
    zoom: f32,
    drag_obj: Option<&str>,
    drop_obj: &mut Option<String>,
    hits: &[InputSlotHit],
    exprs: &ExprRegistry,
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
) -> bool {
    let dropped = drop_obj.take();
    let Some(obj_name) = drag_obj.or(dropped.as_deref()) else {
        return false;
    };
    let Some(ptr) = ctx.pointer_interact_pos().or_else(|| ctx.pointer_hover_pos()) else {
        return false;
    };
    if !canvas_rect.contains(ptr) {
        return false;
    }
    let target = find_object_slot_target(ptr, hits, exprs);
    if let Some(ref drop_name) = dropped {
        if let Some(ref t) = target {
            let w = (ptr - canvas_rect.min - pan) / zoom;
            return apply_object_drop(drop_name, t, blocks, catalog, dropped_positions, z_order, Pos2::new(w.x, w.y));
        }
        return false;
    }
    paint_object_drag_overlay(ctx, painter, ptr, obj_name, target.as_ref(), zoom);
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reporters::SlotDropTarget;
    use serde_json::json;

    #[test]
    fn assigns_dragged_object_to_touching_slot() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let mut blocks = HashMap::from([(
            "t1".into(),
            BlockDef {
                opcode: "sensing_touchingobject".into(),
                next: None,
                parent: None,
                inputs: HashMap::from([("TOUCHINGOBJECTMENU".into(), json!([1, [10, "_edge_"]]))]),
                fields: HashMap::new(),
                shadow: false,
                top_level: true,
                collapsed: false,
            },
        )]);
        let mut exprs = ExprRegistry::default();
        exprs.slot_targets.push(SlotDropTarget {
            parent_id: "t1".into(),
            slot_name: "TOUCHINGOBJECTMENU".into(),
            rect: Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(70.0, 20.0)),
            is_boolean: false,
            occupied_id: None,
        });
        let matched = find_object_slot_target(Pos2::new(40.0, 28.0), &[], &exprs).expect("slot match");
        let (mut dropped, mut z) = (HashMap::new(), Vec::new());
        assert!(apply_object_drop("Enemigo", &matched, &mut blocks, &cat, &mut dropped, &mut z, Pos2::ZERO));
        assert_eq!(blocks["t1"].inputs["TOUCHINGOBJECTMENU"], json!([1, [10, "Enemigo"]]));
        assert!(allows_manual_target_input("sensing_object_attr", "TARGET"));
        assert!(allows_manual_target_input("sensing_object_var", "TARGET"));
        assert!(!allows_manual_target_input("hitbox_touching", "TARGET"));
        assert_eq!(object_attr_label("direction"), "dirección");
    }
}
