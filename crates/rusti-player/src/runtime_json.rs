use crate::vm::RustiEngine;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// Divide rutas como `"notes.normal.0.t"` o `"props[0].zIndex"` en segmentos limpios.
pub fn split_json_path(path: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in path.trim().split('.') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let mut rest = p;
        while let Some(lb) = rest.find('[') {
            let head = rest[..lb].trim();
            if !head.is_empty() {
                out.push(head.to_string());
            }
            if let Some(rb_rel) = rest[lb + 1..].find(']') {
                let idx = rest[lb + 1..lb + 1 + rb_rel].trim();
                if !idx.is_empty() {
                    out.push(idx.to_string());
                }
                rest = &rest[lb + 1 + rb_rel + 1..];
            } else {
                rest = &rest[lb + 1..];
            }
        }
        let tail = rest.trim();
        if !tail.is_empty() {
            out.push(tail.to_string());
        }
    }
    out
}

pub fn json_get_ref<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let segs = split_json_path(path);
    let mut cur = root;
    for seg in &segs {
        cur = match cur {
            Value::Object(map) => map.get(seg.as_str())?,
            Value::Array(arr) => arr.get(seg.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn value_for_reporter(v: &Value) -> Value {
    match v {
        Value::Null => json!(""),
        Value::Bool(b) => json!(*b),
        Value::Number(n) => Value::Number(n.clone()),
        Value::String(s) => Value::String(s.clone()),
        other => Value::String(other.to_string()),
    }
}

fn parse_scalar_or_json(raw: &str) -> Value {
    let t = raw.trim();
    if t.is_empty() {
        return Value::String(String::new());
    }
    if let Ok(parsed) = serde_json::from_str::<Value>(t) {
        return parsed;
    }
    Value::String(raw.to_string())
}

pub fn json_set_path(root: &mut Value, path: &str, new_val: Value) -> bool {
    let segs = split_json_path(path);
    if segs.is_empty() {
        *root = new_val;
        return true;
    }
    let mut cur = root;
    for i in 0..segs.len() {
        let seg = &segs[i];
        let is_last = i + 1 == segs.len();
        let next_is_index = !is_last && segs[i + 1].parse::<usize>().is_ok();
        if let Ok(idx) = seg.parse::<usize>() {
            if !cur.is_array() {
                if !cur.is_null() {
                    return false;
                }
                *cur = Value::Array(Vec::new());
            }
            let arr = cur.as_array_mut().unwrap();
            if arr.len() <= idx {
                if idx > 4096 {
                    return false;
                }
                arr.resize(idx + 1, Value::Null);
            }
            if is_last {
                arr[idx] = new_val;
                return true;
            }
            if arr[idx].is_null() {
                arr[idx] = if next_is_index { Value::Array(Vec::new()) } else { Value::Object(Map::new()) };
            }
            cur = &mut arr[idx];
        } else {
            if !cur.is_object() {
                if !cur.is_null() {
                    return false;
                }
                *cur = Value::Object(Map::new());
            }
            let map = cur.as_object_mut().unwrap();
            if is_last {
                map.insert(seg.clone(), new_val);
                return true;
            }
            let entry = map.entry(seg.clone()).or_insert_with(|| {
                if next_is_index { Value::Array(Vec::new()) } else { Value::Object(Map::new()) }
            });
            if entry.is_null() {
                *entry = if next_is_index { Value::Array(Vec::new()) } else { Value::Object(Map::new()) };
            }
            cur = entry;
        }
    }
    false
}

impl RustiEngine {
    pub(crate) fn try_exec_json_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "json_parse" => {
                let id = self.eval_str_input(inst_id, inputs, "ID").trim().to_string();
                let text = self.eval_str_input(inst_id, inputs, "TEXT");
                if !id.is_empty() {
                    if let Ok(val) = serde_json::from_str::<Value>(&text) {
                        self.json_docs.insert(id, val);
                    } else {
                        self.json_docs.remove(&id);
                    }
                }
                true
            }
            "json_free" => {
                let id = self.eval_str_input(inst_id, inputs, "ID");
                self.json_docs.remove(id.trim());
                true
            }
            "json_set" => {
                let id = self.eval_str_input(inst_id, inputs, "ID").trim().to_string();
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                let raw_val = self.eval_value_input(inst_id, inputs, "VALUE");
                let val = match raw_val {
                    Value::String(s) => parse_scalar_or_json(&s),
                    other => other,
                };
                if !id.is_empty() {
                    let entry = self.json_docs.entry(id).or_insert_with(|| Value::Object(Map::new()));
                    let _ = json_set_path(entry, &path, val);
                }
                true
            }
            _ => false,
        }
    }

    pub(crate) fn try_eval_json_reporter(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> Option<Value> {
        match opcode {
            "json_get" => {
                let id = self.eval_str_input(inst_id, inputs, "ID");
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                let val = self
                    .json_docs
                    .get(id.trim())
                    .and_then(|root| json_get_ref(root, &path))
                    .map(value_for_reporter)
                    .unwrap_or_else(|| json!(""));
                Some(val)
            }
            "json_len" => {
                let id = self.eval_str_input(inst_id, inputs, "ID");
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                let len = self
                    .json_docs
                    .get(id.trim())
                    .and_then(|root| json_get_ref(root, &path))
                    .map(|v| match v {
                        Value::Array(a) => a.len(),
                        Value::Object(m) => m.len(),
                        Value::String(s) => s.chars().count(),
                        _ => 0,
                    })
                    .unwrap_or(0);
                Some(json!(len))
            }
            "json_has" => {
                let id = self.eval_str_input(inst_id, inputs, "ID");
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                let exists = self
                    .json_docs
                    .get(id.trim())
                    .is_some_and(|root| json_get_ref(root, &path).is_some());
                Some(json!(exists))
            }
            "json_keys" => {
                let id = self.eval_str_input(inst_id, inputs, "ID");
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                let sep = self.eval_str_input(inst_id, inputs, "SEP");
                let joined = self
                    .json_docs
                    .get(id.trim())
                    .and_then(|root| json_get_ref(root, &path))
                    .and_then(Value::as_object)
                    .map(|m| m.keys().cloned().collect::<Vec<_>>().join(&sep))
                    .unwrap_or_default();
                Some(json!(joined))
            }
            "json_stringify" => {
                let id = self.eval_str_input(inst_id, inputs, "ID");
                let s = self
                    .json_docs
                    .get(id.trim())
                    .and_then(|v| serde_json::to_string(v).ok())
                    .unwrap_or_default();
                Some(json!(s))
            }
            _ => None,
        }
    }
}
