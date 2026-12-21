use crate::catalog::BlockCatalog;
use crate::drag;
use crate::layout::BlockLayout;
use crate::shapes;
use egui::{Pos2, Rect, Vec2};
use rusti_player::project::BlockDef;
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// Caché del pase recursivo de layout en espacio base (sin `canvas_min` ni `pan`).
/// Se invalida automáticamente al cambiar `blocks`, `dropped_positions`, `z_order`,
/// `active_drag_id`, `zoom`, o explícitamente con `invalidate()`.
#[derive(Debug, Default, Clone)]
pub struct LayoutCache {
    valid: bool,
    sig: u64,
    base_origins: Vec<(String, Pos2)>,
    base_layouts: Vec<(String, Vec<BlockLayout>)>,
    base_bounds: Vec<Rect>,
    pub recompute_count: usize,
    pub last_culled_stacks: usize,
}

impl LayoutCache {
    pub fn invalidate(&mut self) {
        self.valid = false;
    }

    pub fn is_valid(&self) -> bool {
        self.valid
    }

    /// Garantiza que el layout en espacio base esté actualizado.
    /// No recalcula cuando solo cambia `pan` o `canvas_min`.
    #[allow(clippy::too_many_arguments)]
    pub fn ensure(
        &mut self,
        blocks: &HashMap<String, BlockDef>,
        dropped_positions: &HashMap<String, Pos2>,
        z_order: &[String],
        active_drag_id: Option<&str>,
        zoom: f32,
        catalog: &BlockCatalog,
    ) -> bool {
        let sig = compute_layout_sig(blocks, dropped_positions, z_order, active_drag_id, zoom);
        if self.valid && self.sig == sig {
            return false;
        }
        let (origins, layouts) = drag::layout_all_stacks(
            blocks,
            dropped_positions,
            z_order,
            active_drag_id,
            Pos2::ZERO,
            Vec2::ZERO,
            zoom,
            catalog,
        );
        let bounds = layouts
            .iter()
            .map(|(_, ls)| compute_stack_bounds(ls, zoom))
            .collect();
        self.base_origins = origins;
        self.base_layouts = layouts;
        self.base_bounds = bounds;
        self.sig = sig;
        self.valid = true;
        self.recompute_count += 1;
        true
    }

    /// Devuelve los orígenes trasladados a coordenadas de pantalla.
    pub fn screen_origins(&self, offset: Vec2) -> Vec<(String, Pos2)> {
        self.base_origins
            .iter()
            .map(|(id, p)| (id.clone(), *p + offset))
            .collect()
    }

    /// Devuelve los layouts de cada pila trasladados a coordenadas de pantalla junto con su `Rect`.
    pub fn screen_stacks(&self, offset: Vec2) -> (Vec<(String, Vec<BlockLayout>)>, Vec<Rect>) {
        let stacks = self
            .base_layouts
            .iter()
            .map(|(id, ls)| (id.clone(), translate_layouts(ls, offset)))
            .collect();
        let bounds = self.base_bounds.iter().map(|r| r.translate(offset)).collect();
        (stacks, bounds)
    }

    /// Devuelve solo los índices y límites de pilas que intersectan `viewport` (viewport culling).
    pub fn visible_stack_indices(&self, offset: Vec2, viewport: Rect) -> Vec<usize> {
        self.base_bounds
            .iter()
            .enumerate()
            .filter_map(|(idx, r)| is_stack_visible(r.translate(offset), viewport).then_some(idx))
            .collect()
    }
}

/// Comprueba si la caja envolvente de una pila intersecta el área visible del lienzo.
pub fn is_stack_visible(bounds: Rect, viewport: Rect) -> bool {
    if !bounds.is_positive() {
        return false;
    }
    bounds.intersects(viewport)
}

/// Calcula la caja envolvente exacta de un bloque (incluyendo sombrero `Hat` y brazos `C`).
pub fn compute_block_bounds(item: &BlockLayout, zoom: f32) -> Rect {
    let overhang = shapes::top_overhang(item.shape, zoom);
    let min = Pos2::new(item.pos.x, item.pos.y - overhang);
    let max = Pos2::new(item.pos.x + item.width, item.pos.y + item.total_h);
    Rect::from_min_max(min, max).expand(2.0 * zoom)
}

/// Calcula la caja envolvente de una pila completa de bloques (y todas sus sub-pilas).
pub fn compute_stack_bounds(layouts: &[BlockLayout], zoom: f32) -> Rect {
    let mut bounds = Rect::NOTHING;
    for item in layouts {
        bounds = bounds.union(compute_block_bounds(item, zoom));
        if !item.sub1.is_empty() {
            bounds = bounds.union(compute_stack_bounds(&item.sub1, zoom));
        }
        if !item.sub2.is_empty() {
            bounds = bounds.union(compute_stack_bounds(&item.sub2, zoom));
        }
        for br in &item.extra_branches {
            if !br.blocks.is_empty() {
                bounds = bounds.union(compute_stack_bounds(&br.blocks, zoom));
            }
        }
    }
    bounds
}

fn translate_layouts(layouts: &[BlockLayout], offset: Vec2) -> Vec<BlockLayout> {
    layouts
        .iter()
        .map(|item| {
            let mut copy = item.clone();
            copy.pos += offset;
            if !copy.sub1.is_empty() {
                copy.sub1 = translate_layouts(&copy.sub1, offset);
            }
            if !copy.sub2.is_empty() {
                copy.sub2 = translate_layouts(&copy.sub2, offset);
            }
            for br in &mut copy.extra_branches {
                if !br.blocks.is_empty() {
                    br.blocks = translate_layouts(&br.blocks, offset);
                }
            }
            copy
        })
        .collect()
}

fn compute_layout_sig(
    blocks: &HashMap<String, BlockDef>,
    dropped_positions: &HashMap<String, Pos2>,
    z_order: &[String],
    active_drag_id: Option<&str>,
    zoom: f32,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    zoom.to_bits().hash(&mut hasher);
    active_drag_id.hash(&mut hasher);
    z_order.hash(&mut hasher);

    let mut pos_keys: Vec<&String> = dropped_positions.keys().collect();
    pos_keys.sort();
    pos_keys.len().hash(&mut hasher);
    for k in pos_keys {
        let p = dropped_positions[k];
        k.hash(&mut hasher);
        p.x.to_bits().hash(&mut hasher);
        p.y.to_bits().hash(&mut hasher);
    }

    let mut blk_keys: Vec<&String> = blocks.keys().collect();
    blk_keys.sort();
    blk_keys.len().hash(&mut hasher);
    for id in blk_keys {
        let b = &blocks[id];
        id.hash(&mut hasher);
        b.opcode.hash(&mut hasher);
        b.parent.hash(&mut hasher);
        b.next.hash(&mut hasher);
        b.top_level.hash(&mut hasher);
        b.shadow.hash(&mut hasher);
        b.collapsed.hash(&mut hasher);
        hash_value_map(&b.inputs, &mut hasher);
        hash_value_map(&b.fields, &mut hasher);
    }
    hasher.finish()
}

fn hash_value_map(map: &HashMap<String, Value>, hasher: &mut DefaultHasher) {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    keys.len().hash(hasher);
    for k in keys {
        k.hash(hasher);
        hash_json_value(&map[k], hasher);
    }
}

fn hash_json_value(val: &Value, hasher: &mut DefaultHasher) {
    match val {
        Value::Null => 0u8.hash(hasher),
        Value::Bool(b) => {
            1u8.hash(hasher);
            b.hash(hasher);
        }
        Value::Number(n) => {
            2u8.hash(hasher);
            n.to_string().hash(hasher);
        }
        Value::String(s) => {
            3u8.hash(hasher);
            s.hash(hasher);
        }
        Value::Array(arr) => {
            4u8.hash(hasher);
            arr.len().hash(hasher);
            for item in arr {
                hash_json_value(item, hasher);
            }
        }
        Value::Object(obj) => {
            5u8.hash(hasher);
            obj.len().hash(hasher);
            for (k, v) in obj {
                k.hash(hasher);
                hash_json_value(v, hasher);
            }
        }
    }
}

