use crate::canvas::BlocksCanvas;
use crate::catalog::{BlockCatalog, BlockShape};
use crate::custom_blocks::{self, ParamChipHit};
use crate::drag::{self, ActiveStackDrag};
use crate::hit_test::TopCanvasHit;
use crate::layout::BlockLayout;
use crate::ops;
use crate::reporters::{self, SlotDropTarget};
use crate::snap::{self, SnapTarget};
use crate::viewport_nav;
use egui::{Context, Key, PointerButton, Pos2, Rect, Vec2};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

/// Busca el `ParamChipHit` perteneciente al `def_block_id` indicado (sin desbordar ni tocar el plegado).
pub fn find_param_chip_for_block<'a>(
    pos: Pos2,
    def_block_id: &str,
    chip_hits: &'a [ParamChipHit],
    collapse_hits: &[(String, Rect)],
) -> Option<&'a ParamChipHit> {
    if collapse_hits.iter().any(|(_, cr)| cr.contains(pos)) {
        return None;
    }
    chip_hits
        .iter()
        .rev()
        .find(|h| h.def_block_id == def_block_id && h.rect.contains(pos))
}

/// Resuelve el `Rect` visual actual de un bloque (sea raíz o anidado dentro de un slot).
pub fn find_block_screen_rect(
    block_id: &str,
    layouts_by_stack: &[(String, Vec<BlockLayout>)],
    embedded_hits: &[reporters::EmbeddedExprHit],
) -> Option<(Rect, bool)> {
    if let Some(eh) = embedded_hits.iter().rev().find(|h| h.block_id == block_id) {
        return Some((eh.rect, true));
    }
    fn search(layouts: &[BlockLayout], target: &str) -> Option<(Rect, bool)> {
        for item in layouts {
            if item.id == target {
                let is_expr = reporters::is_expr_shape(item.shape);
                return Some((Rect::from_min_size(item.pos, Vec2::new(item.width, item.header_h)), is_expr));
            }
            if let Some(r) = search(&item.sub1, target) { return Some(r); }
            if let Some(r) = search(&item.sub2, target) { return Some(r); }
            for br in &item.extra_branches {
                if let Some(r) = search(&br.blocks, target) { return Some(r); }
            }
        }
        None
    }
    for (_, ls) in layouts_by_stack.iter().rev() {
        if let Some(r) = search(ls, block_id) {
            return Some(r);
        }
    }
    None
}

/// Calcula el `grab_offset` natural respecto al cursor (centrado verticalmente y cerca del borde izquierdo).
pub fn natural_grab_offset(block_size_world: Vec2, is_expr: bool) -> Vec2 {
    let gx: f32 = if is_expr { 14.0 } else { 26.0 };
    Vec2::new(gx.min((block_size_world.x * 0.5).max(8.0)), (block_size_world.y * 0.5).max(10.0))
}

/// Inicia un duplicado pegado al cursor (`sticky_drag = true`) para cualquier bloque
/// (pilas, C-blocks, hats, reporteros, booleanos y Mis Bloques, sueltos o dentro de un slot).
#[allow(clippy::too_many_arguments)]
pub fn start_sticky_duplicate(
    canvas: &mut BlocksCanvas,
    source_id: &str,
    cursor_screen: Pos2,
    layouts_by_stack: &[(String, Vec<BlockLayout>)],
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
    frame_nr: u64,
) -> Option<String> {
    let canvas_min = canvas.last_canvas_rect.min;
    let origins = canvas.layout_cache.screen_origins(canvas_min.to_vec2() + canvas.pan);
    drag::pin_auto_positions(&origins, &mut canvas.dropped_positions, canvas_min, canvas.pan, canvas.zoom);

    let (src_rect, is_expr) = find_block_screen_rect(source_id, layouts_by_stack, &canvas.exprs.embedded_hits)
        .unwrap_or_else(|| {
            let is_e = blocks.get(source_id).is_some_and(|b| {
                let s = drag::block_shape(b, catalog);
                reporters::is_expr_shape(s) || custom_blocks::is_callable_expr(&b.opcode)
            });
            let (w, h) = reporters::measure_block_header(source_id, catalog, blocks, canvas.zoom, 0);
            let wp = canvas.dropped_positions.get(source_id).copied().unwrap_or(Pos2::new(40.0, 40.0));
            let sp = canvas_min + canvas.pan + wp.to_vec2() * canvas.zoom;
            (Rect::from_min_size(sp, Vec2::new(w, h)), is_e)
        });
    let size_world = src_rect.size() / canvas.zoom.max(0.1);
    let grab_offset = natural_grab_offset(size_world, is_expr);
    let cursor_world = viewport_nav::screen_to_world(canvas_min, canvas.pan, canvas.zoom, cursor_screen);
    let world_pos = Pos2::new(cursor_world.x - grab_offset.x, cursor_world.y - grab_offset.y);

    let new_id = ops::duplicate_stack(source_id, blocks, &mut canvas.dropped_positions, &mut canvas.z_order, world_pos)?;
    canvas.dropped_positions.insert(new_id.clone(), world_pos);
    drag::bring_to_front(&mut canvas.z_order, &new_id);
    canvas.selected_block_id = Some(new_id.clone());
    canvas.inline_inputs.cancel();
    canvas.inspect_bubble = None;
    canvas.active_drag = Some(ActiveStackDrag {
        root_id: new_id.clone(),
        grab_offset,
        world_pos,
        start_world_pos: world_pos,
        subtree_ids: drag::collect_subtree_ids(&new_id, blocks),
        snap_target: None,
        sticky_drag: true,
        cancel_deletes_root: true,
        started_frame: frame_nr,
    });
    canvas.layout_cache.invalidate();
    Some(new_id)
}

/// Crea un reporter/booleano a partir de `ParamChipHit` y lo engancha al arrastre activo
/// usando su borde izquierdo como ancla natural (para encajar en slots de inmediato).
#[allow(clippy::too_many_arguments)]
pub fn begin_param_chip_drag(
    canvas: &mut BlocksCanvas,
    chip: &ParamChipHit,
    press_pos: Pos2,
    origins: &[(String, Pos2)],
    blocks: &mut HashMap<String, BlockDef>,
    canvas_min: Pos2,
    frame_nr: u64,
) -> String {
    drag::pin_auto_positions(origins, &mut canvas.dropped_positions, canvas_min, canvas.pan, canvas.zoom);
    let new_id = custom_blocks::instantiate_param_reporter(blocks, &chip.name, chip.kind);
    let chip_size_world = chip.rect.size() / canvas.zoom.max(0.1);
    let grab_offset = natural_grab_offset(chip_size_world, true);
    let cursor_w = viewport_nav::screen_to_world(canvas_min, canvas.pan, canvas.zoom, press_pos);
    let world_pos = Pos2::new(cursor_w.x - grab_offset.x, cursor_w.y - grab_offset.y);
    canvas.dropped_positions.insert(new_id.clone(), world_pos);
    drag::bring_to_front(&mut canvas.z_order, &new_id);
    canvas.selected_block_id = Some(new_id.clone());
    canvas.active_drag = Some(ActiveStackDrag {
        root_id: new_id.clone(),
        grab_offset,
        world_pos,
        start_world_pos: world_pos,
        subtree_ids: drag::collect_subtree_ids(&new_id, blocks),
        snap_target: None,
        sticky_drag: false,
        cancel_deletes_root: true,
        started_frame: frame_nr,
    });
    canvas.layout_cache.invalidate();
    new_id
}

/// Resuelve el inicio de arrastre respetando estrictamente el orden visual frente → fondo:
/// 1) Bloques frontmost, 2) Reporteros/booleanos anidados, 3) `ParamChipHit` de `definir`, 4) Cuerpo del contenedor.
#[allow(clippy::too_many_arguments)]
pub fn handle_drag_start(
    canvas: &mut BlocksCanvas,
    press_pos: Pos2,
    top_hit: TopCanvasHit,
    origins: &[(String, Pos2)],
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
    canvas_min: Pos2,
    single_only: bool,
    frame_nr: u64,
) -> bool {
    match top_hit {
        TopCanvasHit::Embedded { hit: eh, .. } => {
            drag::pin_auto_positions(origins, &mut canvas.dropped_positions, canvas_min, canvas.pan, canvas.zoom);
            reporters::detach_expr_from_parent(&eh.block_id, &eh.parent_id, &eh.slot_name, blocks, catalog);
            let ow = (eh.rect.min - canvas_min - canvas.pan) / canvas.zoom;
            let wp = Pos2::new(ow.x, ow.y);
            canvas.dropped_positions.insert(eh.block_id.clone(), wp);
            drag::bring_to_front(&mut canvas.z_order, &eh.block_id);
            canvas.selected_block_id = Some(eh.block_id.clone());
            canvas.active_drag = Some(ActiveStackDrag {
                root_id: eh.block_id.clone(),
                grab_offset: (press_pos - canvas_min - canvas.pan) / canvas.zoom - ow,
                world_pos: wp,
                start_world_pos: wp,
                subtree_ids: drag::collect_subtree_ids(&eh.block_id, blocks),
                snap_target: None,
                sticky_drag: false,
                cancel_deletes_root: false,
                started_frame: frame_nr,
            });
            canvas.layout_cache.invalidate();
            true
        }
        TopCanvasHit::Block { hit, .. } => {
            if let Some(chip) = find_param_chip_for_block(press_pos, &hit.id, &canvas.exprs.param_chip_hits, &canvas.collapse_hits).cloned() {
                begin_param_chip_drag(canvas, &chip, press_pos, origins, blocks, canvas_min, frame_nr);
                return false;
            }
            let (mut drag_state, detached) = drag::begin_drag_from_hit(
                hit, press_pos, origins, blocks, &mut canvas.dropped_positions,
                &mut canvas.z_order, &mut canvas.selected_block_id,
                canvas_min, canvas.pan, canvas.zoom, single_only,
            );
            drag_state.started_frame = frame_nr;
            canvas.active_drag = Some(drag_state);
            canvas.layout_cache.invalidate();
            detached
        }
        TopCanvasHit::Input { .. } => false,
    }
}

/// Cancela un `active_drag` (y elimina la copia si era un duplicado o chip recién creado).
pub fn cancel_active_drag(canvas: &mut BlocksCanvas, blocks: &mut HashMap<String, BlockDef>) -> bool {
    let Some(active) = canvas.active_drag.take() else { return false };
    if active.cancel_deletes_root {
        ops::delete_stack(&active.root_id, blocks, &mut canvas.dropped_positions, &mut canvas.z_order);
        if canvas.selected_block_id.as_deref() == Some(active.root_id.as_str()) {
            canvas.selected_block_id = None;
        }
    } else {
        canvas.dropped_positions.insert(active.root_id.clone(), active.start_world_pos);
    }
    canvas.context_menu = None;
    canvas.layout_cache.invalidate();
    true
}

/// Confirma y suelta un `active_drag` (papelera, slot de expresión, snap magnético o libre al frente).
pub fn commit_active_drag(
    canvas: &mut BlocksCanvas,
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
    over_trash: bool,
    expr_drop: Option<&SlotDropTarget>,
) -> bool {
    let Some(active) = canvas.active_drag.take() else { return false };
    let mut modified = false;
    if over_trash {
        if ops::delete_stack(&active.root_id, blocks, &mut canvas.dropped_positions, &mut canvas.z_order) > 0 {
            modified = true;
        }
        if canvas.selected_block_id.as_deref() == Some(active.root_id.as_str()) {
            canvas.selected_block_id = None;
        }
    } else if let Some(ed) = expr_drop {
        reporters::apply_expr_drop(
            &active.root_id, ed, blocks, &mut canvas.dropped_positions, &mut canvas.z_order, active.world_pos,
        );
        modified = true;
    } else if drag::finish_drag(active, blocks, &mut canvas.dropped_positions, &mut canvas.z_order, catalog) {
        modified = true;
    }
    canvas.layout_cache.invalidate();
    modified
}

/// Gestiona cancelación (`Esc` / clic derecho) y suelta (liberación normal o siguiente clic en `sticky_drag`).
/// Devuelve `(modified, consumed_pointer_event)`.
pub fn handle_active_drag_events(
    canvas: &mut BlocksCanvas,
    ctx: &Context,
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
    over_trash: bool,
    expr_drop: Option<&SlotDropTarget>,
) -> (bool, bool) {
    let Some(active) = canvas.active_drag.as_ref() else { return (false, false) };
    let frame_nr = ctx.cumulative_pass_nr();
    let is_sticky = active.sticky_drag;
    let esc = ctx.input(|i| i.key_pressed(Key::Escape));
    let right_click = ctx.input(|i| i.pointer.button_pressed(PointerButton::Secondary));
    if esc || (is_sticky && right_click && frame_nr > active.started_frame) {
        cancel_active_drag(canvas, blocks);
        return (false, true);
    }
    if is_sticky {
        if frame_nr > active.started_frame && ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
            return (commit_active_drag(canvas, blocks, catalog, over_trash, expr_drop), true);
        }
        return (false, false);
    }
    if ctx.input(|i| i.pointer.any_released()) {
        return (commit_active_drag(canvas, blocks, catalog, over_trash, expr_drop), false);
    }
    (false, false)
}

/// Calcula el `SlotDropTarget` de un bloque o arrastre activo anclado al borde izquierdo.
pub fn compute_active_expr_drop(
    canvas: &BlocksCanvas,
    ptr: Pos2,
    layouts_by_stack: &[(String, Vec<BlockLayout>)],
    blocks: &HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
) -> Option<SlotDropTarget> {
    if let Some(d) = canvas.active_drag.as_ref() {
        let sh = blocks.get(&d.root_id).map(|b| if custom_blocks::is_callable_expr(&b.opcode) { BlockShape::Reporter } else { drag::block_shape(b, catalog) }).unwrap_or(BlockShape::Stack);
        let anchor = layouts_by_stack.iter().find(|(id, _)| id == &d.root_id).and_then(|(_, ls)| ls.first())
            .map(|l| snap::expr_left_anchor(l.pos, l.header_h, canvas.zoom))
            .unwrap_or_else(|| snap::expr_left_anchor(ptr - Vec2::new(14.0, 14.0 * canvas.zoom), 28.0 * canvas.zoom, canvas.zoom));
        return reporters::find_expr_drop_target(anchor, sh, &d.subtree_ids, &canvas.exprs, blocks, catalog);
    }
    if let Some(op) = canvas.dragging_opcode.as_deref() {
        let sh = if custom_blocks::is_callable_expr(op) { BlockShape::Reporter } else { catalog.get_block(op).map(|s| s.shape).unwrap_or(BlockShape::Stack) };
        let h = (28.0 * canvas.zoom).clamp(22.0, 42.0);
        return reporters::find_expr_drop_target(snap::expr_left_anchor(ptr - Vec2::new(24.0, h * 0.5), h, canvas.zoom), sh, &std::collections::HashSet::new(), &canvas.exprs, blocks, catalog);
    }
    if canvas.dragging_var_name.is_some() {
        let h = (24.0 * canvas.zoom).clamp(20.0, 36.0);
        return reporters::find_expr_drop_target(snap::expr_left_anchor(ptr - Vec2::new(24.0, h * 0.5), h, canvas.zoom), BlockShape::Reporter, &std::collections::HashSet::new(), &canvas.exprs, blocks, catalog);
    }
    if let Some(cd) = canvas.custom_blocks_ui.dragging.as_ref() {
        let sh = if matches!(cd, custom_blocks::CustomBlockDrag::Param { kind: custom_blocks::ParamKind::Boolean, .. }) { BlockShape::Boolean } else { BlockShape::Reporter };
        let h = (24.0 * canvas.zoom).clamp(20.0, 36.0);
        return reporters::find_expr_drop_target(snap::expr_left_anchor(ptr - Vec2::new(18.0, h * 0.5), h, canvas.zoom), sh, &std::collections::HashSet::new(), &canvas.exprs, blocks, catalog);
    }
    None
}

/// Si un `BlockContextMenu` devuelve `DuplicateStack`, lo convierte en arrastre pegajoso (`sticky_drag`).
pub fn resolve_context_menu_sticky(
    canvas: &mut BlocksCanvas,
    ctx: &Context,
    layouts_by_stack: &[(String, Vec<BlockLayout>)],
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
) -> bool {
    let Some((bid, action)) = crate::context_menu::poll_context_action(ctx, &mut canvas.context_menu, blocks, catalog) else {
        return false;
    };
    if action == crate::context_menu::ContextAction::DuplicateStack {
        let ptr = ctx.pointer_hover_pos().or_else(|| ctx.pointer_interact_pos()).unwrap_or(canvas.last_canvas_rect.center());
        start_sticky_duplicate(canvas, &bid, ptr, layouts_by_stack, blocks, catalog, ctx.cumulative_pass_nr());
        return false;
    }
    let modified = crate::context_menu::execute_non_dup_action(
        &bid, action, blocks, catalog,
        &mut canvas.dropped_positions, &mut canvas.z_order, &mut canvas.selected_block_id,
    );
    if modified { canvas.layout_cache.invalidate(); }
    modified
}

/// Re-exporta `SnapTarget` para callers que deseen inspeccionar snaps desde drag.
pub type DragSnap = SnapTarget;

