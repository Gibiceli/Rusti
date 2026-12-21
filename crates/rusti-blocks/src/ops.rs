use crate::layout::extract_input_block_id;
use egui::Pos2;
use rusti_player::project::BlockDef;
use serde_json::json;
use std::collections::{HashMap, HashSet};

/// Desconecta únicamente `id` sin arrastrar su cadena `next`.
/// Reconecta `parent` con `next` (ya sea por `parent.next` o `SUBSTACK`/`SUBSTACK2`).
/// Devuelve `(modified, promoted_next_id)` donde `promoted_next_id` es `Some(next_id)`
/// cuando `id` no tenía padre y `next` pasó a ser `top_level`.
pub fn detach_single_block(
    id: &str,
    blocks: &mut HashMap<String, BlockDef>,
) -> (bool, Option<String>) {
    let (parent_id, next_id, was_top) = match blocks.get(id) {
        Some(b) => (b.parent.clone(), b.next.clone(), b.top_level && b.parent.is_none()),
        None => return (false, None),
    };
    let next_valid = next_id.filter(|n| n != id && blocks.contains_key(n));
    let mut promoted_next = None;

    if let Some(pid) = parent_id.as_deref() {
        let mut linked_via_substack = false;
        if let Some(parent) = blocks.get_mut(pid) {
            if parent.next.as_deref() == Some(id) {
                parent.next = next_valid.clone();
            }
            let sub_keys: Vec<String> = parent.inputs.keys().filter(|k| crate::multi_branch::is_substack_key(k)).cloned().collect();
            for key in sub_keys {
                if extract_input_block_id(&parent.inputs, &key).as_deref() == Some(id) {
                    linked_via_substack = true;
                    if let Some(ref nid) = next_valid { parent.inputs.insert(key, json!([2, nid])); } else { parent.inputs.remove(&key); }
                }
            }
        }
        if let Some(ref nid) = next_valid {
            if let Some(nblk) = blocks.get_mut(nid) {
                nblk.parent = Some(pid.to_string());
                nblk.top_level = false;
            }
        }
        let _ = linked_via_substack;
    } else if let Some(ref nid) = next_valid {
        if let Some(nblk) = blocks.get_mut(nid) {
            nblk.parent = None;
            nblk.top_level = true;
        }
        promoted_next = Some(nid.clone());
    }

    if let Some(blk) = blocks.get_mut(id) {
        blk.parent = None;
        blk.next = None;
        blk.top_level = true;
    }

    let modified = !was_top || next_valid.is_some();
    (modified, promoted_next)
}

/// Recoge todos los IDs de una pila desde `root_id`, incluyendo `next` y cualquier bloque hijo en `inputs`.
pub fn collect_full_subtree_ids(root_id: &str, blocks: &HashMap<String, BlockDef>) -> HashSet<String> {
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
        for key in blk.inputs.keys() {
            if let Some(child_id) = extract_input_block_id(&blk.inputs, key) {
                stack.push(child_id);
            }
        }
    }
    visited
}

/// Elimina únicamente `id`, reconectando `parent` ↔ `next`.
/// También elimina cualquier sub-bloque reportero/booleano que cuelgue solo de los inputs no-substack de `id`.
pub fn delete_single_block(
    id: &str,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
) -> Option<String> {
    if !blocks.contains_key(id) {
        return None;
    }
    let old_pos = dropped_positions.get(id).copied();
    let (_, promoted_next) = detach_single_block(id, blocks);

    // Recoge bloques referenciados en inputs propios (p. ej. SUBSTACK vaciado a top-level o reporters).
    let child_refs: Vec<(String, String)> = blocks
        .get(id)
        .map(|blk| {
            blk.inputs
                .keys()
                .filter_map(|k| extract_input_block_id(&blk.inputs, k).map(|cid| (k.clone(), cid)))
                .collect()
        })
        .unwrap_or_default();
    let mut to_remove = vec![id.to_string()];
    for (key, cid) in child_refs {
        if crate::multi_branch::is_substack_key(&key) {
            // Promueve la sub-pila interior a top_level para no perder bloques del usuario.
            if let Some(child) = blocks.get_mut(&cid) {
                child.parent = None;
                child.top_level = true;
                if let Some(p) = old_pos {
                    dropped_positions.entry(cid.clone()).or_insert(Pos2::new(p.x + 16.0, p.y + 32.0));
                }
            }
        } else {
            for sub in collect_full_subtree_ids(&cid, blocks) {
                to_remove.push(sub);
            }
        }
    }

    if let (Some(nid), Some(p)) = (promoted_next.as_ref(), old_pos) {
        dropped_positions.entry(nid.clone()).or_insert(p);
    }
    for rid in &to_remove {
        blocks.remove(rid);
        dropped_positions.remove(rid);
        z_order.retain(|z| z != rid);
    }
    promoted_next
}

/// Elimina `root_id` y toda su pila descendiente (`next`, `SUBSTACK`, `SUBSTACK2` y reporters/booleans).
pub fn delete_stack(
    root_id: &str,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
) -> usize {
    if !blocks.contains_key(root_id) {
        return 0;
    }
    // Primero desvincula `root_id` de su padre si lo tenía.
    crate::drag::detach_block(root_id, blocks);
    let ids = collect_full_subtree_ids(root_id, blocks);
    let count = ids.len();
    for rid in &ids {
        blocks.remove(rid);
        dropped_positions.remove(rid);
        z_order.retain(|z| z != rid);
    }
    count
}

/// Clona la pila que empieza en `root_id` con nuevos IDs únicos, desplazada (+24, +24).
/// Devuelve el ID de la nueva raíz si existía `root_id`.
pub fn duplicate_stack(
    root_id: &str,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    origin_world: Pos2,
) -> Option<String> {
    if !blocks.contains_key(root_id) {
        return None;
    }
    let subtree = collect_full_subtree_ids(root_id, blocks);
    let mut id_list: Vec<String> = subtree.into_iter().collect();
    id_list.sort();

    let mut id_map: HashMap<String, String> = HashMap::new();
    let mut next_n = blocks.len() + 1;
    for old_id in &id_list {
        let new_id = loop {
            let cand = format!("blk_{}", next_n);
            next_n += 1;
            if !blocks.contains_key(&cand) && !id_map.values().any(|v| v == &cand) {
                break cand;
            }
        };
        id_map.insert(old_id.clone(), new_id);
    }

    for old_id in &id_list {
        let Some(orig) = blocks.get(old_id) else { continue };
        let new_id = id_map[old_id].clone();
        let is_root = old_id == root_id;
        let mut cloned = orig.clone();
        cloned.top_level = is_root;
        cloned.parent = if is_root {
            None
        } else {
            orig.parent.as_ref().and_then(|p| id_map.get(p).cloned())
        };
        cloned.next = orig.next.as_ref().and_then(|n| id_map.get(n).cloned());
        for val in cloned.inputs.values_mut() {
            if let Some(arr) = val.as_array_mut() {
                if arr.len() >= 2 {
                    if let Some(old_ref) = arr[1].as_str().map(|s| s.to_string()) {
                        if let Some(new_ref) = id_map.get(&old_ref) {
                            arr[1] = json!(new_ref);
                        }
                    }
                }
            }
        }
        blocks.insert(new_id, cloned);
    }

    let new_root = id_map.get(root_id)?.clone();
    dropped_positions.insert(new_root.clone(), Pos2::new(origin_world.x + 24.0, origin_world.y + 24.0));
    crate::drag::bring_to_front(z_order, &new_root);
    Some(new_root)
}

/// Verifica la integridad de todos los enlaces (`parent`, `next`, `inputs`, `top_level` y ciclos).
pub fn verify_links_integrity(blocks: &HashMap<String, BlockDef>) -> Result<(), String> {
    for (id, blk) in blocks {
        if blk.top_level && blk.parent.is_some() {
            return Err(format!("{id}: top_level=true pero parent={:?}", blk.parent));
        }
        if let Some(ref pid) = blk.parent {
            let parent = blocks.get(pid).ok_or_else(|| format!("{id}: parent {pid} no existe"))?;
            let in_next = parent.next.as_deref() == Some(id.as_str());
            let in_input = parent.inputs.keys().any(|k| extract_input_block_id(&parent.inputs, k).as_deref() == Some(id.as_str()));
            if !in_next && !in_input {
                return Err(format!("{id}: parent {pid} no referencia a {id} ni en next ni en inputs"));
            }
        }
        if let Some(ref nid) = blk.next {
            let nxt = blocks.get(nid).ok_or_else(|| format!("{id}: next {nid} no existe"))?;
            if nxt.parent.as_deref() != Some(id.as_str()) {
                return Err(format!("{id}: next {nid} tiene parent={:?} (esperado {id})", nxt.parent));
            }
            if nxt.top_level {
                return Err(format!("{id}: next {nid} tiene top_level=true"));
            }
        }
        for key in blk.inputs.keys() {
            if let Some(cid) = extract_input_block_id(&blk.inputs, key) {
                let child = blocks.get(&cid).ok_or_else(|| format!("{id}.inputs[{key}]: {cid} no existe"))?;
                if child.parent.as_deref() != Some(id.as_str()) {
                    return Err(format!("{id}.inputs[{key}]: {cid} tiene parent={:?} (esperado {id})", child.parent));
                }
            }
        }
        // Detector de ciclos en `next`
        let (mut seen, mut cur) = (HashSet::new(), Some(id.as_str()));
        while let Some(c) = cur {
            if !seen.insert(c) {
                return Err(format!("ciclo en next detectado pasando por {c}"));
            }
            cur = blocks.get(c).and_then(|b| b.next.as_deref());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(opcode: &str, parent: Option<&str>, next: Option<&str>, top: bool) -> BlockDef {
        BlockDef {
            opcode: opcode.into(),
            parent: parent.map(str::to_string),
            next: next.map(str::to_string),
            inputs: HashMap::new(),
            fields: HashMap::new(),
            shadow: false,
            top_level: top,
            collapsed: false,
        }
    }

    fn sample_stack() -> HashMap<String, BlockDef> {
        let mut b = HashMap::new();
        b.insert("a".into(), mk("event_whenflagclicked", None, Some("b"), true));
        let mut c = mk("control_if", Some("a"), Some("d"), false);
        c.inputs.insert("SUBSTACK".into(), json!([2, "s1"]));
        b.insert("b".into(), c);
        b.insert("s1".into(), mk("motion_movesteps", Some("b"), None, false));
        b.insert("d".into(), mk("motion_turnright", Some("b"), None, false));
        b
    }

    #[test]
    fn duplicate_and_delete_preserve_link_integrity() {
        let mut blocks = sample_stack();
        let (mut pos, mut z) = (HashMap::new(), Vec::new());
        assert!(verify_links_integrity(&blocks).is_ok());

        let dup = duplicate_stack("b", &mut blocks, &mut pos, &mut z, Pos2::ZERO).unwrap();
        assert!(verify_links_integrity(&blocks).is_ok());
        assert_eq!(blocks.len(), 7);
        assert!(blocks[&dup].top_level);

        delete_stack(&dup, &mut blocks, &mut pos, &mut z);
        assert!(verify_links_integrity(&blocks).is_ok());
        assert_eq!(blocks.len(), 4);
    }

    #[test]
    fn alt_detach_single_block_reconnects_parent_and_next() {
        let mut blocks = sample_stack();
        let (modified, promoted) = detach_single_block("b", &mut blocks);
        assert!(modified);
        assert!(promoted.is_none());
        assert_eq!(blocks["a"].next.as_deref(), Some("d"));
        assert_eq!(blocks["d"].parent.as_deref(), Some("a"));
        assert!(blocks["b"].parent.is_none());
        assert!(blocks["b"].next.is_none());
        assert!(blocks["b"].top_level);
        assert!(verify_links_integrity(&blocks).is_ok());
    }

    #[test]
    fn delete_single_middle_block_keeps_substack_and_reconnects_next() {
        let mut blocks = sample_stack();
        let (mut pos, mut z) = (HashMap::new(), Vec::new());
        delete_single_block("b", &mut blocks, &mut pos, &mut z);
        assert!(!blocks.contains_key("b"));
        assert_eq!(blocks["a"].next.as_deref(), Some("d"));
        assert_eq!(blocks["d"].parent.as_deref(), Some("a"));
        assert!(blocks["s1"].top_level);
        assert!(blocks["s1"].parent.is_none());
        assert!(verify_links_integrity(&blocks).is_ok());
    }
}
