use crate::project::BlockDef;
use crate::vm::RustiEngine;
use crate::vm_helpers::field_str;
use serde_json::{json, Value};

impl RustiEngine {
    /// Resolves a target value (instance ID number/string, `"esta"`/`"self"`, or template name)
    /// to a live instance ID. Template names deterministically pick the lowest live ID.
    pub(crate) fn resolve_target_instance_id(&self, caller_id: u64, target: &Value) -> Option<u64> {
        match target {
            Value::Number(n) => {
                let id = n
                    .as_u64()
                    .or_else(|| n.as_f64().filter(|f| f.is_finite() && *f > 0.0).map(|f| f.round() as u64))?;
                (id > 0 && self.pool.exists(id)).then_some(id)
            }
            Value::String(s) => {
                let t = s.trim();
                if t.is_empty() {
                    return None;
                }
                if t.eq_ignore_ascii_case("_myself_")
                    || t.eq_ignore_ascii_case("self")
                    || t.eq_ignore_ascii_case("esta")
                {
                    return self.pool.exists(caller_id).then_some(caller_id);
                }
                if let Ok(id) = t.parse::<u64>() {
                    return (id > 0 && self.pool.exists(id)).then_some(id);
                }
                let ti = self.find_template_idx(t)?;
                self.pool
                    .items
                    .values()
                    .filter(|i| i.template_idx == ti)
                    .map(|i| i.id)
                    .min()
            }
            _ => None,
        }
    }

    /// Evaluates `sensing_object_attr` and `sensing_object_var` safely without panics.
    pub(crate) fn try_eval_object_sense_reporter(
        &mut self,
        inst_id: u64,
        opcode: &str,
        block: &BlockDef,
    ) -> Option<Value> {
        match opcode {
            "sensing_object_attr" => {
                let attr = field_str(&block.fields, "ATTR")
                    .unwrap_or_else(|| self.eval_str_input(inst_id, &block.inputs, "ATTR"));
                let target_val = self.eval_value_input(inst_id, &block.inputs, "TARGET");
                let inst = self
                    .resolve_target_instance_id(inst_id, &target_val)
                    .and_then(|id| self.pool.items.get(&id));
                let attr_norm = attr.trim().to_lowercase();
                let out = match attr_norm.as_str() {
                    "x" | "posición x" | "posicion x" => inst.map(|i| json!(i.x)).unwrap_or_else(|| json!(0)),
                    "y" | "posición y" | "posicion y" => inst.map(|i| json!(i.y)).unwrap_or_else(|| json!(0)),
                    "direction" | "dirección" | "direccion" => {
                        inst.map(|i| json!(i.direction)).unwrap_or_else(|| json!(0))
                    }
                    "size" | "tamaño" | "tamano" => inst.map(|i| json!(i.size_pct)).unwrap_or_else(|| json!(0)),
                    "costume" | "disfraz" => inst
                        .and_then(|i| self.templates.get(i.template_idx)?.costumes.get(i.current_costume))
                        .map(|c| json!(c.name))
                        .unwrap_or_else(|| json!("")),
                    "animation" | "animación" | "animacion" => inst
                        .and_then(|i| i.anim.current_anim.as_deref())
                        .map(|a| json!(a))
                        .unwrap_or_else(|| json!("")),
                    "frame" => inst.map(|i| json!(i.anim.frame_index)).unwrap_or_else(|| json!(0)),
                    _ => json!(0),
                };
                Some(out)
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
                let out = self
                    .resolve_target_instance_id(inst_id, &target_val)
                    .and_then(|id| self.pool.items.get(&id))
                    .and_then(|i| i.variables.get(&var_name))
                    .cloned()
                    .unwrap_or_else(|| json!(0));
                Some(out)
            }
            _ => None,
        }
    }
}

