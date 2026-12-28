use crate::instances::DeferredOp;
use crate::project::BlockDef;
use crate::vm::RustiEngine;
use crate::vm_helpers::{field_str, val_to_bool, val_to_f32, wrap_dir};
use serde_json::{json, Value};
use std::collections::HashMap;

impl RustiEngine {
    fn is_pending_create_id(&self, id: u64) -> Option<(String, f32, f32)> {
        if id == 0 {
            return None;
        }
        let mut found = None;
        for op in &self.pool.deferred {
            match op {
                DeferredOp::Create { id: cid, template_name, x, y } if *cid == id => {
                    found = Some((template_name.clone(), *x, *y));
                }
                DeferredOp::Destroy { id: did } if *did == id => found = None,
                _ => {}
            }
        }
        found
    }

    /// Resolves `target` into `(live_ids, deferred_create_ids)` supporting numeric IDs, `"esta"`, and template names.
    pub(crate) fn resolve_target_instance_ids(&self, caller_id: u64, target: &Value) -> (Vec<u64>, Vec<u64>) {
        let resolve_id = |id: u64| -> (Vec<u64>, Vec<u64>) {
            if id == 0 {
                (Vec::new(), Vec::new())
            } else if self.pool.exists(id) {
                (vec![id], Vec::new())
            } else if self.is_pending_create_id(id).is_some() {
                (Vec::new(), vec![id])
            } else {
                (Vec::new(), Vec::new())
            }
        };
        match target {
            Value::Number(n) => {
                let id = n
                    .as_u64()
                    .or_else(|| n.as_f64().filter(|f| f.is_finite() && *f > 0.0).map(|f| f.round() as u64))
                    .unwrap_or(0);
                resolve_id(id)
            }
            Value::String(s) => {
                let t = s.trim();
                if t.is_empty() {
                    return (Vec::new(), Vec::new());
                }
                if t.eq_ignore_ascii_case("_myself_") || t.eq_ignore_ascii_case("self") || t.eq_ignore_ascii_case("esta") {
                    return resolve_id(caller_id);
                }
                if let Ok(id) = t.parse::<u64>() {
                    return resolve_id(id);
                }
                if let Ok(f) = t.parse::<f64>() {
                    if f.is_finite() && f > 0.0 && f.fract() == 0.0 {
                        return resolve_id(f as u64);
                    }
                }
                let Some(ti) = self.find_template_idx(t) else {
                    return (Vec::new(), Vec::new());
                };
                let tpl_name = &self.templates[ti].name;
                let live = self.pool.live_ids_by_template(ti).to_vec();
                let mut pending = Vec::new();
                if !self.pool.deferred.is_empty() {
                    for op in &self.pool.deferred {
                        match op {
                            DeferredOp::Create { id, template_name, .. } if template_name.eq_ignore_ascii_case(tpl_name) => {
                                pending.push(*id);
                            }
                            DeferredOp::Destroy { id } => pending.retain(|x| x != id),
                            _ => {}
                        }
                    }
                }
                (live, pending)
            }
            _ => (Vec::new(), Vec::new()),
        }
    }

    pub(crate) fn resolve_target_instance_id(&self, caller_id: u64, target: &Value) -> Option<u64> {
        let check_id = |id: u64| -> Option<u64> {
            if id == 0 { None }
            else if self.pool.exists(id) { Some(id) }
            else if self.is_pending_create_id(id).is_some() { Some(id) }
            else { None }
        };
        match target {
            Value::Number(n) => {
                let id = n.as_u64().or_else(|| n.as_f64().filter(|f| f.is_finite() && *f > 0.0).map(|f| f.round() as u64)).unwrap_or(0);
                check_id(id)
            }
            Value::String(s) => {
                let t = s.trim();
                if t.is_empty() { return None; }
                if t.eq_ignore_ascii_case("_myself_") || t.eq_ignore_ascii_case("self") || t.eq_ignore_ascii_case("esta") {
                    return check_id(caller_id);
                }
                if let Ok(id) = t.parse::<u64>() { return check_id(id); }
                if let Ok(f) = t.parse::<f64>() {
                    if f.is_finite() && f > 0.0 && f.fract() == 0.0 { return check_id(f as u64); }
                }
                let ti = self.find_template_idx(t)?;
                if let Some(&first) = self.pool.live_ids_by_template(ti).first() { return Some(first); }
                if self.pool.deferred.is_empty() { return None; }
                let (_, pending) = self.resolve_target_instance_ids(caller_id, target);
                pending.into_iter().next()
            }
            _ => None,
        }
    }

    pub(crate) fn eval_object_var_val(&self, caller_id: u64, target_val: &Value, var_name: &str) -> Value {
        if let Some(id) = self.resolve_target_instance_id(caller_id, target_val) {
            if let Some(v) = self.pool.items.get(&id).and_then(|i| i.variables.get(var_name)) {
                return v.clone();
            }
            if let Some(entries) = self.pool.pending_init.get(&id) {
                if let Some((_, _, v)) = entries.iter().rev().find(|(ia, k, _)| !*ia && k == var_name) {
                    return v.clone();
                }
            }
        }
        json!(0)
    }

    pub(crate) fn exec_instance_set_var_val(&mut self, caller_id: u64, target_val: &Value, var_name: &str, val: Value) {
        if var_name.trim().is_empty() { return; }
        let (live, pending) = self.resolve_target_instance_ids(caller_id, target_val);
        for id in live { self.set_variable(id, var_name, val.clone()); }
        for id in pending { self.pool.pending_init.entry(id).or_default().push((false, var_name.to_string(), val.clone())); }
    }

    pub(crate) fn eval_instance_exists_any(&self, caller_id: u64, target: &Value) -> bool {
        let (live, pending) = self.resolve_target_instance_ids(caller_id, target);
        !live.is_empty() || !pending.is_empty()
    }

    pub(crate) fn eval_instance_count_any(&self, obj_name: &str) -> usize {
        let t = obj_name.trim();
        if t.is_empty() {
            let live = self.pool.count_by_template("");
            let pend = self.pool.deferred.iter().filter(|op| matches!(op, DeferredOp::Create { .. })).count();
            return live + pend;
        }
        let (live, pending) = self.resolve_target_instance_ids(0, &Value::String(t.to_string()));
        live.len() + pending.len()
    }

    pub(crate) fn eval_instance_nth_id(&self, obj_name: &str, index_1based: f32) -> u64 {
        let idx = index_1based.floor() as isize;
        if idx < 1 {
            return 0;
        }
        let t = obj_name.trim();
        let all = if t.is_empty() || t.eq_ignore_ascii_case("all") || t.eq_ignore_ascii_case("todos") {
            let mut ids: Vec<u64> = self.pool.items.values().filter(|i| !i.is_stage).map(|i| i.id).collect();
            for op in &self.pool.deferred {
                if let DeferredOp::Create { id, .. } = op {
                    ids.push(*id);
                }
            }
            ids.sort_unstable();
            ids.dedup();
            ids
        } else {
            let (mut live, pending) = self.resolve_target_instance_ids(0, &Value::String(t.to_string()));
            live.extend(pending);
            live.sort_unstable();
            live.dedup();
            live
        };
        all.get((idx - 1) as usize).copied().unwrap_or(0)
    }

    fn apply_attr_to_live(&mut self, id: u64, attr: &str, val: &Value) {
        let Some(inst) = self.pool.items.get_mut(&id) else { return };
        let num = val_to_f32(val, 0.0);
        match attr.trim().to_lowercase().as_str() {
            "x" | "posición x" | "posicion x" => inst.x = num,
            "y" | "posición y" | "posicion y" => inst.y = num,
            "depth" | "profundidad" => inst.depth = num.round() as i32,
            "direction" | "dirección" | "direccion" => inst.direction = wrap_dir(num),
            "size" | "tamaño" | "tamano" => inst.size_pct = num.max(1.0),
            "visible" => inst.visible = val_to_bool(val),
            "alpha" | "opacidad" => inst.alpha = (num / 100.0).clamp(0.0, 1.0),
            "scale_x" => if num.is_finite() { inst.scale_x = num; },
            "scale_y" => if num.is_finite() { inst.scale_y = num; },
            _ => {}
        }
    }

    pub(crate) fn exec_instance_set_var(&mut self, caller_id: u64, inputs: &HashMap<String, Value>, fields: &HashMap<String, Value>) {
        let var_name = if inputs.contains_key("NAME") {
            self.eval_str_input(caller_id, inputs, "NAME")
        } else if let Some(v) = field_str(fields, "VARIABLE") {
            v
        } else {
            self.eval_str_input(caller_id, inputs, "VARIABLE")
        };
        if var_name.trim().is_empty() { return; }
        let target_val = self.eval_value_input(caller_id, inputs, "TARGET");
        let val = self.eval_value_input(caller_id, inputs, "VALUE");
        self.exec_instance_set_var_val(caller_id, &target_val, &var_name, val);
    }

    pub(crate) fn exec_instance_set_attr(&mut self, caller_id: u64, inputs: &HashMap<String, Value>, fields: &HashMap<String, Value>) {
        let attr = field_str(fields, "ATTR").unwrap_or_else(|| self.eval_str_input(caller_id, inputs, "ATTR"));
        if attr.trim().is_empty() {
            return;
        }
        let target_val = self.eval_value_input(caller_id, inputs, "TARGET");
        let val = self.eval_value_input(caller_id, inputs, "VALUE");
        let (live, pending) = self.resolve_target_instance_ids(caller_id, &target_val);
        for id in live {
            self.apply_attr_to_live(id, &attr, &val);
        }
        for id in pending {
            self.pool.pending_init.entry(id).or_default().push((true, attr.clone(), val.clone()));
        }
    }

    pub(crate) fn exec_instance_destroy_target(&mut self, caller_id: u64, raw_target: &Value) {
        let (live, pending) = self.resolve_target_instance_ids(caller_id, raw_target);
        for id in live {
            self.instance_destroy(id);
        }
        if !pending.is_empty() {
            self.pool.deferred.retain(|op| !matches!(op, DeferredOp::Create { id, .. } if pending.contains(id)));
            for id in pending {
                self.pool.pending_init.remove(&id);
            }
        }
    }

    pub(crate) fn apply_pending_init(&mut self, id: u64) {
        let Some(entries) = self.pool.pending_init.remove(&id) else { return };
        for (is_attr, key, val) in entries {
            if is_attr {
                self.apply_attr_to_live(id, &key, &val);
            } else {
                self.set_variable(id, &key, val);
            }
        }
    }

    pub(crate) fn try_eval_object_sense_reporter(&mut self, inst_id: u64, opcode: &str, block: &BlockDef) -> Option<Value> {
        match opcode {
            "instance_nth_id" => {
                let idx = self.eval_num_input(inst_id, &block.inputs, "INDEX", 1.0);
                let obj = self.eval_str_input(inst_id, &block.inputs, "OBJECT");
                Some(json!(self.eval_instance_nth_id(&obj, idx)))
            }
            "sensing_object_attr" => {
                let attr = field_str(&block.fields, "ATTR").unwrap_or_else(|| self.eval_str_input(inst_id, &block.inputs, "ATTR"));
                let target_val = self.eval_value_input(inst_id, &block.inputs, "TARGET");
                let tid = self.resolve_target_instance_id(inst_id, &target_val);
                let attr_norm = attr.trim().to_lowercase();
                if let Some(id) = tid {
                    if let Some(inst) = self.pool.items.get(&id) {
                        let out = match attr_norm.as_str() {
                            "x" | "posición x" | "posicion x" => json!(inst.x),
                            "y" | "posición y" | "posicion y" => json!(inst.y),
                            "direction" | "dirección" | "direccion" => json!(inst.direction),
                            "size" | "tamaño" | "tamano" => json!(inst.size_pct),
                            "depth" | "profundidad" => json!(inst.depth),
                            "alpha" | "opacidad" => json!(inst.alpha * 100.0),
                            "scale_x" => json!(inst.scale_x),
                            "scale_y" => json!(inst.scale_y),
                            "visible" => json!(inst.visible),
                            "costume" | "disfraz" => self.templates.get(inst.template_idx)
                                .and_then(|t| t.costumes.get(inst.current_costume))
                                .map(|c| json!(c.name)).unwrap_or_else(|| json!("")),
                            "animation" | "animación" | "animacion" => inst.anim.current_anim.as_deref().map(|a| json!(a)).unwrap_or_else(|| json!("")),
                            "frame" => json!(inst.anim.frame_index),
                            _ => json!(0),
                        };
                        return Some(out);
                    }
                    if let Some( entries ) = self.pool.pending_init.get(&id) {
                        if let Some((_, _, v)) = entries.iter().rev().find(|(ia, k, _)| *ia && k.eq_ignore_ascii_case(&attr_norm)) {
                            return Some(v.clone());
                        }
                    }
                    if let Some((_, px, py)) = self.is_pending_create_id(id) {
                        if attr_norm == "x" { return Some(json!(px)); }
                        if attr_norm == "y" { return Some(json!(py)); }
                    }
                }
                Some(if matches!(attr_norm.as_str(), "costume" | "disfraz" | "animation" | "animación" | "animacion") { json!("") } else { json!(0) })
            }
            "sensing_object_var" => {
                let var_name = if block.inputs.contains_key("NAME") {
                    self.eval_str_input(inst_id, &block.inputs, "NAME")
                } else if let Some(v) = field_str(&block.fields, "VARIABLE") {
                    v
                } else {
                    self.eval_str_input(inst_id, &block.inputs, "VARIABLE")
                };
                let target_val = self.eval_value_input(inst_id, &block.inputs, "TARGET");
                Some(self.eval_object_var_val(inst_id, &target_val, &var_name))
            }
            _ => None,
        }
    }
}
