use crate::catalog::{BlockCatalog, BlockShape};
use crate::layout::{extract_input_block_id, layout_stack, BlockLayout};
use crate::shapes::{self, BlockMetrics};
use crate::snap::{self, SnapTarget};
use egui::{Pos2, Rect, Vec2};
use rusti_player::project::BlockDef;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct ActiveStackDrag {
    pub root_id: String, pub grab_offset: Vec2, pub world_pos: Pos2, pub start_world_pos: Pos2,
    pub subtree_ids: HashSet<String>, pub snap_target: Option<SnapTarget>,
    pub sticky_drag: bool, pub cancel_deletes_root: bool, pub started_frame: u64,
}

#[derive(Debug, Clone)]
pub struct HitBlock {
    pub id: String,
    pub origin_screen: Pos2,
}

/// Mueve `id` al final de `z_order` para dibujarlo siempre encima de las demás pilas.
pub fn bring_to_front(z_order: &mut Vec<String>, id: &str) {
    z_order.retain(|x| x != id);
    z_order.push(id.to_string());
}

/// Ordena `(id, origin)` de fondo a frente respetando `z_order` y poniendo `active_drag_id` al final.
pub fn sort_origins_by_z(
    origins: &mut [(String, Pos2)],
    z_order: &[String],
    active_drag_id: Option<&str>,
) {
    let rank = |id: &str| -> (u8, usize) {
        if active_drag_id == Some(id) {
            return (2, 0);
        }
        z_order.iter().position(|z| z == id).map_or((0, 0), |i| (1, i))
    };
    origins.sort_by(|a, b| rank(&a.0).cmp(&rank(&b.0)).then_with(|| a.0.cmp(&b.0)));
}

/// Calcula los orígenes de pantalla en orden estable por ID (evita que las columnas salten).
pub fn compute_top_origins(
    blocks: &HashMap<String, BlockDef>,
    dropped_positions: &HashMap<String, Pos2>,
    canvas_min: Pos2,
    pan: Vec2,
    zoom: f32,
) -> Vec<(String, Pos2)> {
    let mut top_ids: Vec<String> = blocks.iter().filter(|(_, b)| b.top_level && !b.shadow).map(|(id, _)| id.clone()).collect();
    top_ids.sort();
    let col_w = 290.0 * zoom;
    let mut auto_col = 0usize;
    top_ids
        .into_iter()
        .map(|id| {
            let origin = dropped_positions.get(&id).map_or_else(
                || {
                    let o = canvas_min + pan + Vec2::new((auto_col as f32) * (col_w + 28.0 * zoom), 0.0);
                    auto_col += 1;
                    o
                },
                |p| canvas_min + pan + p.to_vec2() * zoom,
            );
            (id, origin)
        })
        .collect()
}

/// Fija en `dropped_positions` las pilas auto-colocadas antes de iniciar un arrastre.
pub fn pin_auto_positions(
    origins: &[(String, Pos2)],
    dropped_positions: &mut HashMap<String, Pos2>,
    canvas_min: Pos2,
    pan: Vec2,
    zoom: f32,
) {
    let z = zoom.max(0.1);
    for (id, origin) in origins {
        dropped_positions.entry(id.clone()).or_insert_with(|| {
            let w = (*origin - canvas_min - pan) / z;
            Pos2::new(w.x, w.y)
        });
    }
}

pub fn hit_test_single_stack(pointer: Pos2, layouts: &[BlockLayout], zoom: f32) -> Option<HitBlock> {
    hit_test_layouts(pointer, layouts, &BlockMetrics::scaled(zoom), zoom)
}

/// Hit-test de pilas en orden inverso (frente → fondo), comprobando bloques internos primero.
pub fn hit_test_stacks(pointer: Pos2, stacks: &[Vec<BlockLayout>], zoom: f32) -> Option<HitBlock> {
    let m = BlockMetrics::scaled(zoom);
    for layouts in stacks.iter().rev() {
        if let Some(hit) = hit_test_layouts(pointer, layouts, &m, zoom) { return Some(hit); }
    }
    None
}

fn hit_test_layouts(
    pointer: Pos2,
    layouts: &[BlockLayout],
    m: &BlockMetrics,
    zoom: f32,
) -> Option<HitBlock> {
    for item in layouts.iter().rev() {
        for br in item.extra_branches.iter().rev() {
            if let Some(hit) = hit_test_layouts(pointer, &br.blocks, m, zoom) { return Some(hit); }
        }
        if let Some(hit) = hit_test_layouts(pointer, &item.sub2, m, zoom) { return Some(hit); }
        if let Some(hit) = hit_test_layouts(pointer, &item.sub1, m, zoom) { return Some(hit); }
        if block_contains(item, pointer, m, zoom) {
            let overhang = shapes::top_overhang(item.shape, zoom);
            return Some(HitBlock {
                id: item.id.clone(),
                origin_screen: Pos2::new(item.pos.x, item.pos.y - overhang),
            });
        }
    }
    None
}

fn block_contains(item: &BlockLayout, pointer: Pos2, m: &BlockMetrics, zoom: f32) -> bool {
    let hdr = Rect::from_min_size(item.pos, Vec2::new(item.width, item.header_h));
    match item.shape {
        BlockShape::CBlock => {
            let col = Rect::from_min_size(
                Pos2::new(item.pos.x, item.pos.y + item.header_h),
                Vec2::new(m.c_col_w, item.sub1_h),
            );
            let bot = Rect::from_min_size(
                Pos2::new(item.pos.x, item.pos.y + item.header_h + item.sub1_h),
                Vec2::new(item.width, m.bottom_arm_h),
            );
            hdr.contains(pointer) || col.contains(pointer) || bot.contains(pointer)
        }
        BlockShape::CElse => {
            let y_mid = item.pos.y + item.header_h + item.sub1_h;
            let col = Rect::from_min_size(
                Pos2::new(item.pos.x, item.pos.y + item.header_h),
                Vec2::new(m.c_col_w, item.sub1_h + m.mid_bar_h + item.sub2_h),
            );
            let mid = Rect::from_min_size(Pos2::new(item.pos.x, y_mid), Vec2::new(item.width, m.mid_bar_h));
            let bot = Rect::from_min_size(
                Pos2::new(item.pos.x, y_mid + m.mid_bar_h + item.sub2_h),
                Vec2::new(item.width, m.bottom_arm_h),
            );
            hdr.contains(pointer) || col.contains(pointer) || mid.contains(pointer) || bot.contains(pointer)
        }
        BlockShape::CMulti => {
            let mut y = item.pos.y + item.header_h + item.sub1_h;
            if hdr.contains(pointer) { return true; }
            for br in &item.extra_branches {
                if Rect::from_min_size(Pos2::new(item.pos.x, y), Vec2::new(item.width, br.bar_h)).contains(pointer) { return true; }
                y += br.bar_h + br.cavity_h;
            }
            let col = Rect::from_min_size(Pos2::new(item.pos.x, item.pos.y + item.header_h), Vec2::new(m.c_col_w, y - (item.pos.y + item.header_h)));
            let bot = Rect::from_min_size(Pos2::new(item.pos.x, y), Vec2::new(item.width, m.bottom_arm_h));
            col.contains(pointer) || bot.contains(pointer)
        }
        _ => {
            let overhang = shapes::top_overhang(item.shape, zoom);
            Rect::from_min_max(
                Pos2::new(item.pos.x, item.pos.y - overhang),
                Pos2::new(item.pos.x + item.width, item.pos.y + item.header_h),
            )
            .contains(pointer)
        }
    }
}

/// Recoge todos los IDs que cuelgan de `root_id` (por `next`, `SUBSTACK` y `SUBSTACK2`).
pub fn collect_subtree_ids(root_id: &str, blocks: &HashMap<String, BlockDef>) -> HashSet<String> {
    let mut visited = HashSet::new();
    let mut stack = vec![root_id.to_string()];
    while let Some(id) = stack.pop() {
        if !visited.insert(id.clone()) {
            continue;
        }
        let Some(blk) = blocks.get(&id) else { continue };
        if let Some(next_id) = &blk.next {
            stack.push(next_id.clone());
        }
        for key in blk.inputs.keys().filter(|k| crate::multi_branch::is_substack_key(k)) {
            if let Some(child_id) = extract_input_block_id(&blk.inputs, key) { stack.push(child_id); }
        }
    }
    visited
}

/// Devuelve `(tail_id, ends_in_cap)` siguiendo la cadena `next` desde `start_id`.
pub fn find_tail_info(
    start_id: &str,
    blocks: &HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
) -> (String, bool) {
    let mut cur = start_id.to_string();
    let mut visited = HashSet::from([cur.clone()]);
    loop {
        let Some(blk) = blocks.get(&cur) else {
            return (cur, false);
        };
        match &blk.next {
            Some(next_id) if blocks.contains_key(next_id) && visited.insert(next_id.clone()) => {
                cur = next_id.clone();
            }
            _ => return (cur.clone(), is_cap_bottom(blk, catalog)),
        }
    }
}

pub fn is_cap_bottom(block: &BlockDef, catalog: &BlockCatalog) -> bool { block.opcode == "control_forever" || catalog.get_block(&block.opcode).is_some_and(|s| s.shape == BlockShape::Cap) }
pub fn block_shape(block: &BlockDef, catalog: &BlockCatalog) -> BlockShape { catalog.get_block(&block.opcode).map(|s| s.shape).unwrap_or(BlockShape::Stack) }

/// Desconecta `id` de su `parent` (o de `SUBSTACK`/`SUBSTACK2`) y lo convierte en pila `top_level`.
pub fn detach_block(id: &str, blocks: &mut HashMap<String, BlockDef>) -> bool {
    let (was_top, parent_id) = match blocks.get(id) {
        Some(b) => (b.top_level && b.parent.is_none(), b.parent.clone()),
        None => return false,
    };
    if let Some(pid) = parent_id {
        if let Some(parent) = blocks.get_mut(&pid) {
            if parent.next.as_deref() == Some(id) {
                parent.next = None;
            }
            let rm: Vec<String> = parent.inputs.keys().filter(|k| crate::multi_branch::is_substack_key(k) && extract_input_block_id(&parent.inputs, k).as_deref() == Some(id)).cloned().collect();
            for key in rm { parent.inputs.remove(&key); }
        }
    }
    if let Some(blk) = blocks.get_mut(id) {
        blk.parent = None;
        blk.top_level = true;
    }
    !was_top
}

/// Calcula todos los layouts de las pilas top-level en orden de Z (`fondo → frente`).
pub fn layout_all_stacks(
    blocks: &HashMap<String, BlockDef>,
    dropped_positions: &HashMap<String, Pos2>,
    z_order: &[String],
    active_drag_id: Option<&str>,
    canvas_min: Pos2,
    pan: Vec2,
    zoom: f32,
    catalog: &BlockCatalog,
) -> (Vec<(String, Pos2)>, Vec<(String, Vec<BlockLayout>)>) {
    let mut origins = compute_top_origins(blocks, dropped_positions, canvas_min, pan, zoom);
    sort_origins_by_z(&mut origins, z_order, active_drag_id);
    let mut visited = HashSet::new();
    let layouts = origins
        .iter()
        .map(|(id, o)| {
            let (l, _) = layout_stack(id, *o, catalog, blocks, zoom, &mut visited);
            (id.clone(), l)
        })
        .collect();
    (origins, layouts)
}

/// Inicia el arrastre a partir de un `HitBlock` ya resuelto por Z-order.
#[allow(clippy::too_many_arguments)]
pub fn begin_drag_from_hit(
    hit: HitBlock, press_pos: Pos2, origins: &[(String, Pos2)],
    blocks: &mut HashMap<String, BlockDef>, dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>, selected_block_id: &mut Option<String>,
    canvas_min: Pos2, pan: Vec2, zoom: f32, single_only: bool,
) -> (ActiveStackDrag, bool) {
    pin_auto_positions(origins, dropped_positions, canvas_min, pan, zoom);
    let origin_w = (hit.origin_screen - canvas_min - pan) / zoom;
    let grab_offset = (press_pos - canvas_min - pan) / zoom - origin_w;
    let detached = if single_only {
        let (mod_flag, promoted) = crate::ops::detach_single_block(&hit.id, blocks);
        if let Some(nid) = promoted { dropped_positions.entry(nid).or_insert(Pos2::new(origin_w.x, origin_w.y + 30.0)); }
        mod_flag
    } else {
        detach_block(&hit.id, blocks)
    };
    let world_pos = Pos2::new(origin_w.x, origin_w.y);
    dropped_positions.insert(hit.id.clone(), world_pos);
    let subtree_ids = collect_subtree_ids(&hit.id, blocks);
    bring_to_front(z_order, &hit.id);
    *selected_block_id = Some(hit.id.clone());
    (ActiveStackDrag { root_id: hit.id, grab_offset, world_pos, start_world_pos: world_pos, subtree_ids, snap_target: None, sticky_drag: false, cancel_deletes_root: false, started_frame: 0 }, detached)
}

/// Intenta iniciar el arrastre de una pila (o un solo bloque si `single_only` es `true`, p. ej. `Alt`).
#[allow(clippy::too_many_arguments)]
pub fn try_begin_drag(
    press_pos: Pos2, origins: &[(String, Pos2)], layouts_by_stack: &[(String, Vec<BlockLayout>)],
    blocks: &mut HashMap<String, BlockDef>, dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>, selected_block_id: &mut Option<String>,
    canvas_min: Pos2, pan: Vec2, zoom: f32, single_only: bool,
) -> Option<(ActiveStackDrag, bool)> {
    let only: Vec<Vec<BlockLayout>> = layouts_by_stack.iter().map(|(_, l)| l.clone()).collect();
    let hit = hit_test_stacks(press_pos, &only, zoom)?;
    Some(begin_drag_from_hit(hit, press_pos, origins, blocks, dropped_positions, z_order, selected_block_id, canvas_min, pan, zoom, single_only))
}

/// Actualiza posición y objetivo de snapping magnético de la pila arrastrada.
#[allow(clippy::too_many_arguments)]
pub fn update_drag(
    active: &mut ActiveStackDrag,
    pointer_pos: Pos2,
    layouts_by_stack: &[(String, Vec<BlockLayout>)],
    blocks: &HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    catalog: &BlockCatalog,
    canvas_min: Pos2,
    pan: Vec2,
    zoom: f32,
) {
    let other: Vec<Vec<BlockLayout>> = layouts_by_stack
        .iter()
        .filter(|(id, _)| *id != active.root_id)
        .map(|(_, l)| l.clone())
        .collect();
    let w = (pointer_pos - canvas_min - pan) / zoom - active.grab_offset;
    active.world_pos = Pos2::new(w.x, w.y);
    let drag_screen = canvas_min + pan + w * zoom;
    active.snap_target = snap::find_snap_target(active, drag_screen, &other, blocks, catalog, zoom);
    dropped_positions.insert(active.root_id.clone(), active.world_pos);
}

/// Finaliza el arrastre: aplica snapping magnético si hay objetivo o suelta libremente al frente.
pub fn finish_drag(
    active: ActiveStackDrag,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    catalog: &BlockCatalog,
) -> bool {
    let snapped = active.snap_target.as_ref().is_some_and(|t| {
        snap::apply_snap(&active.root_id, t, blocks, dropped_positions, z_order, catalog)
    });
    let moved = (active.world_pos - active.start_world_pos).length_sq() > 0.01;
    if !snapped {
        dropped_positions.insert(active.root_id.clone(), active.world_pos);
        bring_to_front(z_order, &active.root_id);
    }
    snapped || moved || active.cancel_deletes_root
}
