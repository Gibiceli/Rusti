use crate::inline_inputs::{self, LabelSegment};
use crate::layout::extract_input_block_id;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Vec2};
use rusti_player::project::BlockDef;
use serde_json::json;
use std::collections::HashMap;

pub const MIN_JOIN_INPUTS: usize = 2;

#[derive(Debug, Clone)]
pub struct JoinControlHit {
    pub block_id: String,
    pub rect: Rect,
    pub is_add: bool,
}

pub fn is_extensible_join(opcode: &str) -> bool {
    opcode == "operator_join"
}

pub fn dynamic_slot_kind(opcode: &str, slot: &str) -> Option<&'static str> {
    if is_extensible_join(opcode) && slot.starts_with("STRING") {
        if slot["STRING".len()..].parse::<usize>().is_ok() {
            return Some("string");
        }
    }
    None
}

/// Cuenta cuántos slots `STRING1..STRINGn` tiene un `operator_join` (mínimo 2).
pub fn join_input_count(block: &BlockDef) -> usize {
    let mut max_idx = MIN_JOIN_INPUTS;
    for k in block.inputs.keys() {
        if let Some(rest) = k.strip_prefix("STRING") {
            if let Ok(n) = rest.parse::<usize>() {
                if n > max_idx {
                    max_idx = n;
                }
            }
        }
    }
    max_idx
}

/// Segmentos de cabecera para `operator_join` (dinámico `STRING1..STRINGn`) o el resto del catálogo.
pub fn effective_label_segments(
    opcode: &str,
    block: &BlockDef,
    spec_label: &str,
) -> Vec<LabelSegment> {
    if !is_extensible_join(opcode) {
        return inline_inputs::tokenize_label(spec_label);
    }
    let count = join_input_count(block);
    let mut segs = Vec::with_capacity(count + 1);
    segs.push(LabelSegment::Text("unir ".to_string()));
    for i in 1..=count {
        segs.push(LabelSegment::Slot(format!("STRING{}", i)));
    }
    segs
}

pub fn buttons_total_width(zoom: f32) -> f32 {
    let sz = (15.5 * zoom).clamp(11.0, 22.0);
    let gap = 3.0 * zoom;
    sz * 2.0 + gap + 3.0 * zoom
}

pub fn draw_join_buttons(
    painter: &Painter,
    x: f32,
    cy: f32,
    can_remove: bool,
    zoom: f32,
    block_id: &str,
    out: &mut Vec<JoinControlHit>,
) -> f32 {
    let sz = (15.5 * zoom).clamp(11.0, 22.0);
    let gap = 3.0 * zoom;
    let font = FontId::proportional((12.0 * zoom).clamp(9.0, 17.0));

    let minus_rect = Rect::from_min_size(Pos2::new(x, cy - sz * 0.5), Vec2::splat(sz));
    let minus_alpha = if can_remove { 95 } else { 36 };
    let minus_fg = if can_remove {
        Color32::WHITE
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 110)
    };
    painter.rect_filled(
        minus_rect,
        Rounding::same(sz * 0.35),
        Color32::from_rgba_unmultiplied(0, 0, 0, minus_alpha),
    );
    painter.text(minus_rect.center(), Align2::CENTER_CENTER, "-", font.clone(), minus_fg);
    if can_remove {
        out.push(JoinControlHit {
            block_id: block_id.to_string(),
            rect: minus_rect,
            is_add: false,
        });
    }

    let plus_rect = Rect::from_min_size(Pos2::new(minus_rect.max.x + gap, cy - sz * 0.5), Vec2::splat(sz));
    painter.rect_filled(
        plus_rect,
        Rounding::same(sz * 0.35),
        Color32::from_rgba_unmultiplied(0, 0, 0, 95),
    );
    painter.text(plus_rect.center(), Align2::CENTER_CENTER, "+", font, Color32::WHITE);
    out.push(JoinControlHit {
        block_id: block_id.to_string(),
        rect: plus_rect,
        is_add: true,
    });

    sz * 2.0 + gap + 3.0 * zoom
}

/// Añade `STRING{n+1}` al bloque `operator_join` y devuelve el nombre del nuevo slot.
pub fn add_join_input(block: &mut BlockDef) -> Option<String> {
    if !is_extensible_join(&block.opcode) {
        return None;
    }
    let next = join_input_count(block) + 1;
    let name = format!("STRING{}", next);
    block.inputs.insert(name.clone(), json!([1, [10, ""]]));
    Some(name)
}

/// Quita el último slot `STRING{n}` si `n > 2`. Si tenía un bloque anidado, lo expulsa al lienzo.
pub fn remove_join_input(
    block_id: &str,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    eject_world_pos: Pos2,
) -> bool {
    let count = match blocks.get(block_id) {
        Some(b) if is_extensible_join(&b.opcode) => join_input_count(b),
        _ => return false,
    };
    if count <= MIN_JOIN_INPUTS {
        return false;
    }
    let slot = format!("STRING{}", count);
    let detached_id = blocks
        .get_mut(block_id)
        .and_then(|b| {
            let cid = extract_input_block_id(&b.inputs, &slot);
            b.inputs.remove(&slot);
            cid
        });
    if let Some(cid) = detached_id {
        if let Some(child) = blocks.get_mut(&cid) {
            child.parent = None;
            child.top_level = true;
        }
        dropped_positions.insert(
            cid.clone(),
            Pos2::new(eject_world_pos.x + 28.0, eject_world_pos.y + 18.0),
        );
        crate::drag::bring_to_front(z_order, &cid);
    }
    true
}

/// Aplica el clic en un botón `-` o `+` de `operator_join`.
pub fn apply_join_button(
    hit: &JoinControlHit,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    eject_world_pos: Pos2,
) -> bool {
    if hit.is_add {
        blocks
            .get_mut(&hit.block_id)
            .and_then(add_join_input)
            .is_some()
    } else {
        remove_join_input(&hit.block_id, blocks, dropped_positions, z_order, eject_world_pos)
    }
}

pub fn build_hex_rect(rect: Rect) -> Vec<Pos2> {
    let tip = (rect.height() * 0.45).min(rect.width() * 0.35);
    let cy = rect.center().y;
    vec![
        Pos2::new(rect.min.x, cy),
        Pos2::new(rect.min.x + tip, rect.min.y),
        Pos2::new(rect.max.x - tip, rect.min.y),
        Pos2::new(rect.max.x, cy),
        Pos2::new(rect.max.x - tip, rect.max.y),
        Pos2::new(rect.min.x + tip, rect.max.y),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::BlockCatalog;
    use crate::ops;
    use crate::reporters;
    use std::collections::HashSet;

    fn mk_join(inputs: HashMap<String, serde_json::Value>) -> BlockDef {
        BlockDef {
            opcode: "operator_join".into(),
            next: None,
            parent: None,
            inputs,
            fields: HashMap::new(),
            shadow: false,
            top_level: true,
            collapsed: false,
        }
    }

    #[test]
    fn join_add_and_remove_inputs_respect_min_2_and_preserve_layout_and_links() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let mut blocks = HashMap::from([(
            "j1".into(),
            mk_join(HashMap::from([
                ("STRING1".into(), json!([1, [10, "hola "]])),
                ("STRING2".into(), json!([1, [10, "mundo"]])),
            ])),
        )]);
        let (mut dropped, mut z) = (HashMap::new(), Vec::new());

        assert_eq!(join_input_count(&blocks["j1"]), 2);
        let (w2, h2) = reporters::measure_block_header("j1", &cat, &blocks, 1.0, 0);

        // No puede bajar de 2 inputs.
        assert!(!remove_join_input("j1", &mut blocks, &mut dropped, &mut z, Pos2::ZERO));
        assert_eq!(join_input_count(&blocks["j1"]), 2);

        // Añadir STRING3 y STRING4 debe expandir el ancho sin romper layout.
        assert_eq!(add_join_input(blocks.get_mut("j1").unwrap()).as_deref(), Some("STRING3"));
        assert_eq!(add_join_input(blocks.get_mut("j1").unwrap()).as_deref(), Some("STRING4"));
        assert_eq!(join_input_count(&blocks["j1"]), 4);
        assert_eq!(
            reporters::slot_kind_for(cat.get_block("operator_join"), "STRING4"),
            "string"
        );
        let (w4, h4) = reporters::measure_block_header("j1", &cat, &blocks, 1.0, 0);
        assert!(w4 > w2, "expected width with 4 inputs ({w4}) > 2 inputs ({w2})");
        assert!(h4 >= h2);

        // Anidar un reporter dentro de STRING4 y luego pulsar '-': debe expulsarlo sin romper enlaces.
        blocks.insert(
            "rep".into(),
            BlockDef {
                opcode: "motion_xposition".into(),
                next: None,
                parent: Some("j1".into()),
                inputs: HashMap::new(),
                fields: HashMap::new(),
                shadow: false,
                top_level: false,
                collapsed: false,
            },
        );
        blocks.get_mut("j1").unwrap().inputs.insert("STRING4".into(), json!([2, "rep"]));
        assert!(ops::verify_links_integrity(&blocks).is_ok());

        let mut visited = HashSet::new();
        let (ls, _) = crate::layout::layout_stack("j1", Pos2::ZERO, &cat, &blocks, 1.0, &mut visited);
        assert_eq!(ls.len(), 1);
        assert!(ls[0].width > w2);

        assert!(remove_join_input("j1", &mut blocks, &mut dropped, &mut z, Pos2::new(50.0, 50.0)));
        assert_eq!(join_input_count(&blocks["j1"]), 3);
        assert!(blocks["rep"].top_level && blocks["rep"].parent.is_none());
        assert!(dropped.contains_key("rep"));
        assert!(ops::verify_links_integrity(&blocks).is_ok());

        // Quitar STRING3 deja 2 inputs y bloquea otro '-'.
        assert!(remove_join_input("j1", &mut blocks, &mut dropped, &mut z, Pos2::ZERO));
        assert_eq!(join_input_count(&blocks["j1"]), 2);
        assert!(!remove_join_input("j1", &mut blocks, &mut dropped, &mut z, Pos2::ZERO));
        assert_eq!(join_input_count(&blocks["j1"]), 2);
        assert!(ops::verify_links_integrity(&blocks).is_ok());
    }
}
