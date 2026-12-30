use crate::catalog::BlockCatalog;
use crate::layout::layout_stack;
use crate::layout_cache::compute_stack_bounds;
use egui::{Context, Id, Key, Order, Pos2, Rounding};
use rusti_player::project::BlockDef;
use std::collections::{HashMap, HashSet};

const START_X: f32 = 32.0;
const START_Y: f32 = 32.0;
const GAP_X: f32 = 44.0;
const GAP_Y: f32 = 32.0;
const MAX_COL_HEIGHT: f32 = 760.0;

/// Ordena manualmente todas las pilas/bloques raíz en columnas limpias sin solapamiento
/// usando sus medidas reales de layout (incluyendo sombrero `Hat` y brazos `C`).
/// Solo debe invocarse cuando el usuario pulsa explícitamente "Ordenar bloques".
pub fn arrange_root_blocks(
    blocks: &HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    catalog: &BlockCatalog,
) -> bool {
    let mut root_ids: Vec<String> = blocks
        .iter()
        .filter(|(_, b)| b.top_level && !b.shadow)
        .map(|(id, _)| id.clone())
        .collect();
    if root_ids.is_empty() {
        return false;
    }
    // Orden determinista: hats/definir primero, luego por (x, y) actual e ID.
    root_ids.sort_by(|a, b| {
        let ba = &blocks[a];
        let bb = &blocks[b];
        let pa = dropped_positions.get(a).copied().unwrap_or(Pos2::ZERO);
        let pb = dropped_positions.get(b).copied().unwrap_or(Pos2::ZERO);
        let hat_rank = |op: &str| {
            let is_hat = catalog.get_block(op).is_some_and(|s| s.shape == crate::catalog::BlockShape::Hat);
            if is_hat { 0u8 } else { 1u8 }
        };
        hat_rank(&ba.opcode)
            .cmp(&hat_rank(&bb.opcode))
            .then_with(|| pa.y.total_cmp(&pb.y))
            .then_with(|| pa.x.total_cmp(&pb.x))
            .then_with(|| a.cmp(b))
    });

    let mut visited = HashSet::new();
    let mut cur_x = START_X;
    let mut cur_y = START_Y;
    let mut col_max_w = 0.0_f32;
    let mut changed = false;

    for id in root_ids {
        let (layouts, _) = layout_stack(&id, Pos2::ZERO, catalog, blocks, 1.0, &mut visited);
        let bounds = compute_stack_bounds(&layouts, 1.0);
        let (w, h, top_pad) = if bounds.is_positive() {
            (bounds.width(), bounds.height(), (-bounds.min.y).max(0.0))
        } else {
            (180.0, 32.0, 0.0)
        };
        if cur_y > START_Y && cur_y + h > START_Y + MAX_COL_HEIGHT {
            cur_x += col_max_w + GAP_X;
            cur_y = START_Y;
            col_max_w = 0.0;
        }
        let target = Pos2::new(cur_x, cur_y + top_pad);
        let prev = dropped_positions.get(&id).copied();
        if prev.is_none_or(|p| (p - target).length_sq() > 0.01) {
            changed = true;
        }
        dropped_positions.insert(id, target);
        col_max_w = col_max_w.max(w);
        cur_y += h + GAP_Y;
    }
    changed
}

/// Acción elegida desde el menú contextual del fondo vacío del lienzo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyMenuAction {
    ArrangeBlocks,
    AddNote(Pos2),
}

/// Dibuja el menú contextual compacto de espacio vacío con "Ordenar bloques" y "Añadir nota (//)".
pub fn show_empty_canvas_menu_ext(
    ctx: &Context,
    menu_pos: &mut Option<Pos2>,
    blocks: &HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    catalog: &BlockCatalog,
) -> Option<EmptyMenuAction> {
    let pos = (*menu_pos)?;
    let mut chosen: Option<EmptyMenuAction> = None;
    let mut close = false;
    let has_roots = blocks.values().any(|b| b.top_level && !b.shadow);

    let area_resp = egui::Area::new(Id::new("rusti_empty_canvas_menu"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .rounding(Rounding::same(6.0))
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.set_min_width(166.0);
                    if ui.button("Añadir nota (//)").clicked() {
                        chosen = Some(EmptyMenuAction::AddNote(pos));
                        close = true;
                    }
                    ui.separator();
                    if ui
                        .add_enabled(has_roots, egui::Button::new("Ordenar bloques"))
                        .clicked()
                    {
                        chosen = Some(EmptyMenuAction::ArrangeBlocks);
                        close = true;
                    }
                });
        });

    let esc = ctx.input(|i| i.key_pressed(Key::Escape));
    let outside = ctx.input(|i| i.pointer.any_pressed())
        && ctx.pointer_interact_pos().is_some_and(|p| !area_resp.response.rect.contains(p));
    if esc || outside { close = true; }
    if close { *menu_pos = None; }
    if matches!(chosen, Some(EmptyMenuAction::ArrangeBlocks)) {
        return arrange_root_blocks(blocks, dropped_positions, catalog).then_some(EmptyMenuAction::ArrangeBlocks);
    }
    chosen
}

/// Dibuja el menú contextual compacto de espacio vacío con la acción manual "Ordenar bloques".
pub fn show_empty_canvas_menu(
    ctx: &Context,
    menu_pos: &mut Option<Pos2>,
    blocks: &HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    catalog: &BlockCatalog,
) -> bool {
    matches!(show_empty_canvas_menu_ext(ctx, menu_pos, blocks, dropped_positions, catalog), Some(EmptyMenuAction::ArrangeBlocks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Rect;
    use serde_json::json;

    fn mk(opcode: &str, parent: Option<&str>, next: Option<&str>, top: bool) -> BlockDef {
        BlockDef {
            opcode: opcode.to_string(),
            parent: parent.map(str::to_string),
            next: next.map(str::to_string),
            inputs: HashMap::new(),
            fields: HashMap::new(),
            shadow: false,
            top_level: top,
            collapsed: false,
        }
    }

    #[test]
    fn arrange_root_blocks_separates_overlapping_stacks_without_overlap() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let mut blocks = HashMap::from([
            ("h1".into(), mk("event_whenflagclicked", None, Some("m1"), true)),
            ("m1".into(), mk("motion_movesteps", Some("h1"), None, false)),
            ("h2".into(), mk("event_on_step", None, Some("c1"), true)),
            ("c1".into(), {
                let mut b = mk("control_if", Some("h2"), None, false);
                b.inputs.insert("SUBSTACK".into(), json!([2, "m2"]));
                b
            }),
            ("m2".into(), mk("motion_turnright", Some("c1"), None, false)),
            ("r1".into(), mk("looks_alpha", None, None, true)),
        ]);
        let mut pos = HashMap::from([
            ("h1".into(), Pos2::new(50.0, 50.0)),
            ("h2".into(), Pos2::new(50.0, 50.0)),
            ("r1".into(), Pos2::new(50.0, 50.0)),
        ]);

        assert!(arrange_root_blocks(&blocks, &mut pos, &cat));

        let mut rects: Vec<Rect> = Vec::new();
        for id in ["h1", "h2", "r1"] {
            let mut visited = HashSet::new();
            let (ls, _) = layout_stack(id, pos[id], &cat, &blocks, 1.0, &mut visited);
            rects.push(compute_stack_bounds(&ls, 1.0));
        }
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                assert!(
                    !rects[i].intersects(rects[j]),
                    "las pilas {} ({:?}) y {} ({:?}) no deben solaparse",
                    i, rects[i], j, rects[j]
                );
            }
        }
        // Una segunda ejecución inmediata es idempotente.
        assert!(!arrange_root_blocks(&blocks, &mut pos, &cat));
        let _ = &mut blocks;
    }
}

