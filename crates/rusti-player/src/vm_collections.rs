use crate::vm::RustiEngine;
use crate::vm_helpers::val_equals;
use serde_json::{json, Value};
use std::collections::HashMap;

fn xorshift64(mut state: u64) -> u64 {
    if state == 0 {
        state = 0x9E37_79B9_7F4A_7C15;
    }
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    state
}

fn to_zero_based(index_1based: f32, len: usize) -> Option<usize> {
    if !index_1based.is_finite() {
        return None;
    }
    let idx = index_1based.floor() as i64;
    if idx < 1 {
        return None;
    }
    let pos = (idx - 1) as usize;
    if pos < len { Some(pos) } else { None }
}

/// Mezcla Fisher-Yates determinista sobre un slice usando xorshift64.
/// Devuelve el nuevo estado del PRNG para encadenar múltiples llamadas.
pub fn shuffle_slice_seeded<T>(items: &mut [T], mut state: u64) -> u64 {
    if state == 0 {
        state = 0x9E37_79B9_7F4A_7C15;
    }
    for i in (1..items.len()).rev() {
        state = xorshift64(state);
        let j = (state as usize) % (i + 1);
        items.swap(i, j);
    }
    state
}

impl RustiEngine {
    // === API pública de Listas (1-indexed estilo Scratch) ===

    pub fn list_add(&mut self, name: &str, value: Value) {
        let key = name.trim();
        if key.is_empty() {
            return;
        }
        self.lists.entry(key.to_string()).or_default().push(value);
    }

    pub fn list_get(&self, name: &str, index_1based: f32) -> Value {
        let key = name.trim();
        if key.is_empty() {
            return json!("");
        }
        self.lists
            .get(key)
            .and_then(|items| to_zero_based(index_1based, items.len()).map(|i| items[i].clone()))
            .unwrap_or_else(|| json!(""))
    }

    pub fn list_replace(&mut self, name: &str, index_1based: f32, value: Value) {
        let key = name.trim();
        if key.is_empty() {
            return;
        }
        if let Some(items) = self.lists.get_mut(key) {
            if let Some(pos) = to_zero_based(index_1based, items.len()) {
                items[pos] = value;
            }
        }
    }

    pub fn list_delete(&mut self, name: &str, index_1based: f32) {
        let key = name.trim();
        if key.is_empty() {
            return;
        }
        if let Some(items) = self.lists.get_mut(key) {
            if let Some(pos) = to_zero_based(index_1based, items.len()) {
                items.remove(pos);
            }
        }
    }

    pub fn list_clear(&mut self, name: &str) {
        let key = name.trim();
        if key.is_empty() {
            return;
        }
        self.lists.remove(key);
    }

    pub fn list_len(&self, name: &str) -> usize {
        let key = name.trim();
        if key.is_empty() {
            return 0;
        }
        self.lists.get(key).map(|v| v.len()).unwrap_or(0)
    }

    pub fn list_contains(&self, name: &str, value: &Value) -> bool {
        let key = name.trim();
        if key.is_empty() {
            return false;
        }
        self.lists
            .get(key)
            .is_some_and(|items| items.iter().any(|item| val_equals(item, value)))
    }

    pub fn list_shuffle(&mut self, name: &str) {
        let key = name.trim();
        if key.is_empty() {
            return;
        }
        let seed = self.rng_state;
        if let Some(items) = self.lists.get_mut(key) {
            if items.len() > 1 {
                self.rng_state = shuffle_slice_seeded(items, seed);
            }
        }
    }

    pub fn list_shuffle_seeded(&mut self, name: &str, seed: u64) {
        let key = name.trim();
        if key.is_empty() {
            return;
        }
        if let Some(items) = self.lists.get_mut(key) {
            if items.len() > 1 {
                let _ = shuffle_slice_seeded(items, seed);
            }
        }
    }

    // === API pública de Mapas / Diccionarios ===

    pub fn map_set(&mut self, name: &str, map_key: &str, value: Value) {
        let key = name.trim();
        if key.is_empty() {
            return;
        }
        self.maps
            .entry(key.to_string())
            .or_default()
            .insert(map_key.to_string(), value);
    }

    pub fn map_get(&self, name: &str, map_key: &str) -> Value {
        let key = name.trim();
        if key.is_empty() {
            return json!("");
        }
        self.maps
            .get(key)
            .and_then(|m| m.get(map_key))
            .cloned()
            .unwrap_or_else(|| json!(""))
    }

    pub fn map_has(&self, name: &str, map_key: &str) -> bool {
        let key = name.trim();
        if key.is_empty() {
            return false;
        }
        self.maps.get(key).is_some_and(|m| m.contains_key(map_key))
    }

    pub fn map_delete(&mut self, name: &str, map_key: &str) {
        let key = name.trim();
        if key.is_empty() {
            return;
        }
        if let Some(m) = self.maps.get_mut(key) {
            m.remove(map_key);
        }
    }

    pub fn map_clear(&mut self, name: &str) {
        let key = name.trim();
        if key.is_empty() {
            return;
        }
        self.maps.remove(key);
    }

    pub fn map_len(&self, name: &str) -> usize {
        let key = name.trim();
        if key.is_empty() {
            return 0;
        }
        self.maps.get(key).map(|m| m.len()).unwrap_or(0)
    }

    // === Despacho VM ===

    pub(crate) fn try_exec_collection_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "list_add" => {
                let list = self.eval_str_input(inst_id, inputs, "LIST");
                let val = self.eval_value_input(inst_id, inputs, "VALUE");
                self.list_add(&list, val);
                true
            }
            "list_replace" => {
                let list = self.eval_str_input(inst_id, inputs, "LIST");
                let idx = self.eval_num_input(inst_id, inputs, "INDEX", 0.0);
                let val = self.eval_value_input(inst_id, inputs, "VALUE");
                self.list_replace(&list, idx, val);
                true
            }
            "list_delete" => {
                let list = self.eval_str_input(inst_id, inputs, "LIST");
                let idx = self.eval_num_input(inst_id, inputs, "INDEX", 0.0);
                self.list_delete(&list, idx);
                true
            }
            "list_clear" => {
                let list = self.eval_str_input(inst_id, inputs, "LIST");
                self.list_clear(&list);
                true
            }
            "list_shuffle" => {
                let list = self.eval_str_input(inst_id, inputs, "LIST");
                self.list_shuffle(&list);
                true
            }
            "map_set" => {
                let map = self.eval_str_input(inst_id, inputs, "MAP");
                let key = self.eval_str_input(inst_id, inputs, "KEY");
                let val = self.eval_value_input(inst_id, inputs, "VALUE");
                self.map_set(&map, &key, val);
                true
            }
            "map_delete" => {
                let map = self.eval_str_input(inst_id, inputs, "MAP");
                let key = self.eval_str_input(inst_id, inputs, "KEY");
                self.map_delete(&map, &key);
                true
            }
            "map_clear" => {
                let map = self.eval_str_input(inst_id, inputs, "MAP");
                self.map_clear(&map);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn try_eval_collection_reporter(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> Option<Value> {
        match opcode {
            "list_get" => {
                let list = self.eval_str_input(inst_id, inputs, "LIST");
                let idx = self.eval_num_input(inst_id, inputs, "INDEX", 0.0);
                Some(self.list_get(&list, idx))
            }
            "list_len" => {
                let list = self.eval_str_input(inst_id, inputs, "LIST");
                Some(json!(self.list_len(&list)))
            }
            "list_contains" => {
                let list = self.eval_str_input(inst_id, inputs, "LIST");
                let val = self.eval_value_input(inst_id, inputs, "VALUE");
                Some(json!(self.list_contains(&list, &val)))
            }
            "map_get" => {
                let map = self.eval_str_input(inst_id, inputs, "MAP");
                let key = self.eval_str_input(inst_id, inputs, "KEY");
                Some(self.map_get(&map, &key))
            }
            "map_has" => {
                let map = self.eval_str_input(inst_id, inputs, "MAP");
                let key = self.eval_str_input(inst_id, inputs, "KEY");
                Some(json!(self.map_has(&map, &key)))
            }
            "map_len" => {
                let map = self.eval_str_input(inst_id, inputs, "MAP");
                Some(json!(self.map_len(&map)))
            }
            _ => None,
        }
    }
}

