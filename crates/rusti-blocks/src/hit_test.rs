use crate::drag::{self, HitBlock};
use crate::inline_inputs::{is_editable, InputSlotHit};
use crate::layout::BlockLayout;
use crate::reporters::EmbeddedExprHit;
use egui::Pos2;
use rusti_player::project::BlockDef;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub enum TopCanvasHit {
    Input { hit: InputSlotHit, stack_root_id: String },
    Embedded { hit: EmbeddedExprHit, stack_root_id: String },
    Block { hit: HitBlock, stack_root_id: String },
}

impl TopCanvasHit {
    pub fn stack_root_id(&self) -> &str {
        match self {
            Self::Input { stack_root_id, .. }
            | Self::Embedded { stack_root_id, .. }
            | Self::Block { stack_root_id, .. } => stack_root_id,
        }
    }
}

/// Resuelve el ID raíz (top-level) de la pila a la que pertenece `id`.
pub fn stack_root_id<'a>(mut id: &'a str, blocks: &'a HashMap<String, BlockDef>) -> &'a str {
    for _ in 0..64 {
        let Some(pid) = blocks.get(id).and_then(|b| b.parent.as_deref()) else {
            break;
        };
        if !blocks.contains_key(pid) {
            break;
        }
        id = pid;
    }
    id
}

/// Hit-test estricto en orden inverso al de dibujado (`layouts_by_stack.iter().rev()`):
/// evalúa cada pila de frente a fondo; dentro de la pila superior comprueba primero
/// inputs editables, luego reporteros anidados más profundos y por último el bloque contenedor.
pub fn hit_test_canvas_topmost(
    pos: Pos2,
    layouts_by_stack: &[(String, Vec<BlockLayout>)],
    blocks: &HashMap<String, BlockDef>,
    inline_hits: &[InputSlotHit],
    embedded_hits: &[EmbeddedExprHit],
    zoom: f32,
    allow_inputs: bool,
) -> Option<TopCanvasHit> {
    for (root_id, layouts) in layouts_by_stack.iter().rev() {
        if allow_inputs {
            if let Some(h) = inline_hits.iter().rev().find(|h| {
                is_editable(h.kind)
                    && h.rect.contains(pos)
                    && stack_root_id(&h.block_id, blocks) == root_id.as_str()
            }) {
                return Some(TopCanvasHit::Input {
                    hit: h.clone(),
                    stack_root_id: root_id.clone(),
                });
            }
        }
        if let Some(eh) = embedded_hits.iter().rev().find(|e| {
            e.rect.contains(pos) && stack_root_id(&e.block_id, blocks) == root_id.as_str()
        }) {
            return Some(TopCanvasHit::Embedded {
                hit: eh.clone(),
                stack_root_id: root_id.clone(),
            });
        }
        if let Some(hit) = drag::hit_test_single_stack(pos, layouts, zoom) {
            return Some(TopCanvasHit::Block {
                hit,
                stack_root_id: root_id.clone(),
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{BlockCatalog, BlockShape};
    use crate::inline_inputs::InlineKind;
    use egui::{Rect, Vec2};
    use serde_json::json;

    #[test]
    fn overlapping_stacks_always_pick_frontmost_even_over_back_reporter() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let blocks = HashMap::from([
            ("back_stack".into(), BlockDef {
                opcode: "motion_movesteps".into(), next: None, parent: None,
                inputs: HashMap::from([("STEPS".into(), json!([2, "back_rep"]))]),
                fields: HashMap::new(), shadow: false, top_level: true, collapsed: false,
            }),
            ("back_rep".into(), BlockDef {
                opcode: "motion_xposition".into(), next: None, parent: Some("back_stack".into()),
                inputs: HashMap::new(), fields: HashMap::new(), shadow: false, top_level: false, collapsed: false,
            }),
            ("front_stack".into(), BlockDef {
                opcode: "looks_show".into(), next: None, parent: None,
                inputs: HashMap::new(), fields: HashMap::new(), shadow: false, top_level: true, collapsed: false,
            }),
        ]);
        let dropped = HashMap::from([
            ("back_stack".into(), Pos2::new(40.0, 40.0)),
            ("front_stack".into(), Pos2::new(40.0, 40.0)),
        ]);
        let z_order = vec!["back_stack".into(), "front_stack".into()];
        let (_, layouts) = drag::layout_all_stacks(&blocks, &dropped, &z_order, None, Pos2::ZERO, Vec2::ZERO, 1.0, &cat);
        let back_embedded = vec![EmbeddedExprHit {
            block_id: "back_rep".into(), parent_id: "back_stack".into(), slot_name: "STEPS".into(),
            rect: Rect::from_min_size(Pos2::new(50.0, 44.0), Vec2::new(60.0, 20.0)),
            shape: BlockShape::Reporter,
        }];
        let back_input = vec![InputSlotHit {
            rect: Rect::from_min_size(Pos2::new(50.0, 44.0), Vec2::new(60.0, 20.0)),
            block_id: "back_stack".into(), slot_name: "STEPS".into(), is_field: false,
            kind: InlineKind::Number, value: "10".into(), opcode: "motion_movesteps".into(),
        }];

        let pt = Pos2::new(65.0, 52.0);
        let hit = hit_test_canvas_topmost(pt, &layouts, &blocks, &back_input, &back_embedded, 1.0, true).unwrap();
        match hit {
            TopCanvasHit::Block { hit, stack_root_id } => {
                assert_eq!(hit.id, "front_stack");
                assert_eq!(stack_root_id, "front_stack");
            }
            other => panic!("Esperaba front_stack, obtuve {:?}", other),
        }

        // Si invertimos z_order, ahora back_stack (y su reportero anidado) está al frente.
        let z_rev = vec!["front_stack".into(), "back_stack".into()];
        let (_, layouts_rev) = drag::layout_all_stacks(&blocks, &dropped, &z_rev, None, Pos2::ZERO, Vec2::ZERO, 1.0, &cat);
        let hit2 = hit_test_canvas_topmost(pt, &layouts_rev, &blocks, &[], &back_embedded, 1.0, true).unwrap();
        match hit2 {
            TopCanvasHit::Embedded { hit, stack_root_id } => {
                assert_eq!(hit.block_id, "back_rep");
                assert_eq!(stack_root_id, "back_stack");
            }
            other => panic!("Esperaba back_rep al frente, obtuve {:?}", other),
        }
    }
}

