use crate::instances::Instance;
use crate::project::{HitboxConfig, SpriteDef};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct CameraState {
    pub x: f32,
    pub y: f32,
    pub dir: f32,
    pub scale: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, dir: 0.0, scale: 1.0 }
    }
}

#[derive(Debug, Clone, Default)]
pub struct InputState {
    pub keys_down: HashSet<String>,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub mouse_down: bool,
}

impl InputState {
    pub fn is_key_pressed(&self, raw_key: &str) -> bool {
        let norm = normalize_key_name(raw_key);
        if norm == "any" {
            return !self.keys_down.is_empty();
        }
        self.keys_down.contains(&norm)
    }

    pub fn set_key(&mut self, raw_key: &str, down: bool) {
        let norm = normalize_key_name(raw_key);
        if down {
            self.keys_down.insert(norm);
        } else {
            self.keys_down.remove(&norm);
        }
    }
}

pub fn normalize_key_name(raw: &str) -> String {
    let k = raw.trim().to_lowercase();
    match k.as_str() {
        "right arrow" | "flecha derecha" | "arrowright" | "right" | "derecha" => {
            "right arrow".to_string()
        }
        "left arrow" | "flecha izquierda" | "arrowleft" | "left" | "izquierda" => {
            "left arrow".to_string()
        }
        "up arrow" | "flecha arriba" | "arrowup" | "up" | "arriba" => "up arrow".to_string(),
        "down arrow" | "flecha abajo" | "arrowdown" | "down" | "abajo" => "down arrow".to_string(),
        "space" | "espacio" | " " => "space".to_string(),
        "any" | "cualquiera" => "any".to_string(),
        "enter" | "return" | "intro" => "enter".to_string(),
        "escape" | "esc" => "escape".to_string(),
        "ctrl" | "control" => "ctrl".to_string(),
        "shift" | "mayus" | "mayús" => "shift".to_string(),
        "alt" | "option" => "alt".to_string(),
        "tab" | "tabulador" => "tab".to_string(),
        "backspace" | "retroceso" => "backspace".to_string(),
        other => other.to_string(),
    }
}

#[derive(Debug, Clone)]
pub struct SpriteState {
    pub instance_id: u64,
    pub name: String,
    pub is_stage: bool,
    pub hitbox: HitboxConfig,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub direction: f32,
    pub visible: bool,
    pub layer_order: i32,
    pub current_costume: usize,
    pub rotation_style: String,
    pub variables: HashMap<String, Value>,
}

impl SpriteState {
    pub fn from_def(def: &SpriteDef) -> Self {
        Self {
            instance_id: 0,
            name: def.name.clone(),
            is_stage: def.is_stage,
            hitbox: def.hitbox.clone(),
            x: def.x,
            y: def.y,
            size: def.size,
            direction: def.direction,
            visible: def.visible,
            layer_order: def.layer_order,
            current_costume: def.current_costume,
            rotation_style: def.rotation_style.clone(),
            variables: def.variables.clone(),
        }
    }

    pub fn from_instance(inst: &Instance) -> Self {
        Self {
            instance_id: inst.id,
            name: inst.template_name.clone(),
            is_stage: inst.is_stage,
            hitbox: inst.hitbox.clone(),
            x: inst.x,
            y: inst.y,
            size: inst.size_pct,
            direction: inst.direction,
            visible: inst.visible,
            layer_order: inst.depth,
            current_costume: inst.current_costume,
            rotation_style: inst.rotation_style.clone(),
            variables: inst.variables.clone(),
        }
    }
}

pub(crate) fn input_block_id(inputs: &HashMap<String, Value>, name: &str) -> Option<String> {
    let arr = inputs.get(name)?.as_array()?;
    if arr.len() < 2 {
        return None;
    }
    arr[1].as_str().map(|s| s.to_string())
}

pub(crate) fn field_str(fields: &HashMap<String, Value>, name: &str) -> Option<String> {
    let val = fields.get(name)?;
    let v = extract_field_val(val);
    let s = val_to_str(&v);
    if s.is_empty() { None } else { Some(s) }
}

pub(crate) fn extract_field_val(val: &Value) -> Value {
    if let Some(arr) = val.as_array() {
        if let Some(first) = arr.first() {
            return first.clone();
        }
    }
    val.clone()
}

pub(crate) fn val_to_f32(v: &Value, fallback: f32) -> f32 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(fallback as f64) as f32,
        Value::String(s) => {
            if s.trim().is_empty() { fallback } else { s.trim().parse::<f32>().unwrap_or(fallback) }
        }
        Value::Bool(b) => if *b { 1.0 } else { 0.0 },
        _ => fallback,
    }
}

pub(crate) fn val_to_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub(crate) fn val_to_bool(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => {
            let t = s.trim().to_lowercase();
            !t.is_empty() && t != "false" && t != "0"
        }
        Value::Null => false,
        _ => true,
    }
}

pub(crate) fn val_equals(a: &Value, b: &Value) -> bool {
    if let (Ok(na), Ok(nb)) = (val_to_str(a).parse::<f64>(), val_to_str(b).parse::<f64>()) {
        return (na - nb).abs() < 1e-6;
    }
    val_to_str(a).eq_ignore_ascii_case(&val_to_str(b))
}

pub(crate) fn format_preview_value(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::Bool(b) => Some(if *b { "true" } else { "false" }.to_string()),
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                if f.fract().abs() < 1e-4 {
                    Some(format!("{:.0}", f))
                } else {
                    let s = format!("{:.3}", f);
                    Some(s.trim_end_matches('0').trim_end_matches('.').to_string())
                }
            } else {
                Some(n.to_string())
            }
        }
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

pub(crate) fn wrap_dir(mut d: f32) -> f32 {
    while d > 180.0 {
        d -= 360.0;
    }
    while d <= -180.0 {
        d += 360.0;
    }
    d
}

impl crate::vm::RustiEngine {
    pub(crate) fn get_variable(&self, inst_id: u64, name: &str) -> Value {
        if let Some(ti) = self.active_thread_idx {
            if let Some(thread) = self.threads.get(ti) {
                for frame in thread.stack.iter().rev() {
                    if let crate::vm::Frame::For { var_name, current, .. } = frame {
                        if var_name == name {
                            return serde_json::json!(*current);
                        }
                    }
                }
            }
        }
        if let Some(v) = self.pool.items.get(&inst_id).and_then(|i| i.variables.get(name)) {
            return v.clone();
        }
        for inst in self.pool.items.values() {
            if inst.is_stage {
                if let Some(v) = inst.variables.get(name) {
                    return v.clone();
                }
            }
        }
        serde_json::json!(0)
    }

    pub(crate) fn get_variable_num(&self, inst_id: u64, name: &str) -> f32 {
        val_to_f32(&self.get_variable(inst_id, name), 0.0)
    }

    pub(crate) fn set_variable(&mut self, inst_id: u64, name: &str, value: Value) {
        if let Some(ti) = self.active_thread_idx {
            if let Some(thread) = self.threads.get_mut(ti) {
                for frame in thread.stack.iter_mut().rev() {
                    if let crate::vm::Frame::For { var_name, current, .. } = frame {
                        if var_name == name {
                            *current = val_to_f32(&value, *current);
                            return;
                        }
                    }
                }
            }
        }
        if let Some(inst) = self.pool.items.get_mut(&inst_id) {
            if inst.variables.contains_key(name) {
                inst.variables.insert(name.to_string(), value);
                return;
            }
        }
        if let Some(stage_id) = self.pool.items.values().find(|i| i.is_stage).map(|i| i.id) {
            if let Some(stage) = self.pool.items.get_mut(&stage_id) {
                if stage.variables.contains_key(name) {
                    stage.variables.insert(name.to_string(), value);
                    return;
                }
            }
        }
        if let Some(inst) = self.pool.items.get_mut(&inst_id) {
            inst.variables.insert(name.to_string(), value);
        }
    }

    pub(crate) fn next_rand_01(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        ((x >> 40) as f32) / ((1u64 << 24) as f32)
    }

    fn first_instance_for_template(&self, object_name: &str) -> Option<u64> {
        self.pool
            .sorted_ids()
            .into_iter()
            .find(|id| self.pool.items[id].template_name.eq_ignore_ascii_case(object_name))
    }

    pub fn eval_block_preview(&self, object_name: &str, block_id: &str) -> Option<String> {
        let inst_id = self.first_instance_for_template(object_name)?;
        let tpl_idx = self.pool.items[&inst_id].template_idx;
        if !self.templates.get(tpl_idx)?.blocks.contains_key(block_id) {
            return None;
        }
        let mut scratch = self.clone();
        format_preview_value(&scratch.eval_reporter(inst_id, block_id))
    }

    pub fn eval_opcode_preview(
        &self,
        object_name: &str,
        opcode: &str,
        inputs: &HashMap<String, Value>,
        fields: &HashMap<String, Value>,
    ) -> Option<String> {
        let inst_id = self.first_instance_for_template(object_name)?;
        let tpl_idx = self.pool.items[&inst_id].template_idx;
        let mut scratch = self.clone();
        let temp_id = "__rusti_preview_tmp__".to_string();
        scratch.templates[tpl_idx].blocks.insert(
            temp_id.clone(),
            crate::project::BlockDef {
                opcode: opcode.to_string(),
                next: None,
                parent: None,
                inputs: inputs.clone(),
                fields: fields.clone(),
                shadow: false,
                top_level: true,
                collapsed: false,
            },
        );
        format_preview_value(&scratch.eval_reporter(inst_id, &temp_id))
    }
}

