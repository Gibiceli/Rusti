use crate::bytecode::VarStore;
use crate::instances::Instance;
use crate::project::{HitboxConfig, SpriteDef};
use serde_json::Value;
use std::collections::HashMap;

pub use crate::input::{normalize_key_name, InputState};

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
    pub alpha: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub blend_mode: crate::draw_2d::BlendMode,
    pub tint: [f32; 3],
    pub flash_color: [f32; 3],
    pub flash_amount: f32,
    pub flash_timer: f32,
    pub flash_duration: f32,
    pub current_costume: usize,
    pub rotation_style: String,
    pub variables: VarStore,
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
            alpha: 1.0,
            scale_x: 1.0,
            scale_y: 1.0,
            blend_mode: crate::draw_2d::BlendMode::Normal,
            tint: [1.0, 1.0, 1.0],
            flash_color: [1.0, 1.0, 1.0],
            flash_amount: 0.0,
            flash_timer: 0.0,
            flash_duration: 0.0,
            current_costume: def.current_costume,
            rotation_style: def.rotation_style.clone(),
            variables: VarStore::from(def.variables.clone()),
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
            alpha: inst.alpha,
            scale_x: inst.scale_x,
            scale_y: inst.scale_y,
            blend_mode: inst.blend_mode,
            tint: inst.tint,
            flash_color: inst.flash_color,
            flash_amount: inst.flash_amount,
            flash_timer: inst.flash_timer,
            flash_duration: inst.flash_duration,
            current_costume: inst.current_costume,
            rotation_style: inst.rotation_style.clone(),
            variables: inst.variables.clone(),
        }
    }

    pub fn update_from_instance(&mut self, inst: &Instance) {
        self.instance_id = inst.id;
        if self.name != inst.template_name { self.name.clone_from(&inst.template_name); }
        self.is_stage = inst.is_stage;
        if self.hitbox != inst.hitbox { self.hitbox = inst.hitbox.clone(); }
        self.x = inst.x;
        self.y = inst.y;
        self.size = inst.size_pct;
        self.direction = inst.direction;
        self.visible = inst.visible;
        self.layer_order = inst.depth;
        self.alpha = inst.alpha;
        self.scale_x = inst.scale_x;
        self.scale_y = inst.scale_y;
        self.blend_mode = inst.blend_mode;
        self.tint = inst.tint;
        self.flash_color = inst.flash_color;
        self.flash_amount = inst.flash_amount;
        self.flash_timer = inst.flash_timer;
        self.flash_duration = inst.flash_duration;
        self.current_costume = inst.current_costume;
        if self.rotation_style != inst.rotation_style { self.rotation_style.clone_from(&inst.rotation_style); }
        self.variables.copy_from(&inst.variables);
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
    val.as_array().and_then(|a| a.first()).cloned().unwrap_or_else(|| val.clone())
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
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                if f.is_finite() && f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
                    return if f == 0.0 { "0".to_string() } else { format!("{:.0}", f) };
                }
            }
            n.to_string()
        }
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

#[inline]
pub(crate) fn val_as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

pub(crate) fn val_equals(a: &Value, b: &Value) -> bool {
    if let (Some(na), Some(nb)) = (val_as_f64(a), val_as_f64(b)) { return (na - nb).abs() < 1e-6; }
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
    while d > 180.0 { d -= 360.0; }
    while d <= -180.0 { d += 360.0; }
    d
}

impl crate::vm::RustiEngine {
    pub(crate) fn get_variable(&self, inst_id: u64, name: &str) -> Value {
        if let Some(ti) = self.active_thread_idx {
            if let Some(thread) = self.threads.get(ti) {
                for frame in thread.stack.iter().rev() {
                    if matches!(frame, crate::vm::Frame::Proc { .. }) { break; }
                    if let crate::vm::Frame::For { var_name, current, .. } = frame {
                        if var_name == name {
                            return serde_json::json!(*current);
                        }
                    }
                }
            }
        }
        if let Some(v) = self.pool.items.get(&inst_id).and_then(|i| i.variables.get_by_name(name)) {
            return v.clone();
        }
        if let Some(sid) = self.stage_id {
            if let Some(v) = self.pool.items.get(&sid).and_then(|i| i.variables.get_by_name(name)) {
                return v.clone();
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
                    if matches!(frame, crate::vm::Frame::Proc { .. }) { break; }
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
                inst.variables.set_by_name(name, value);
                return;
            }
        }
        if let Some(stage_id) = self.stage_id {
            if let Some(stage) = self.pool.items.get_mut(&stage_id) {
                if stage.variables.contains_key(name) {
                    stage.variables.set_by_name(name, value);
                    return;
                }
            }
        }
        if let Some(inst) = self.pool.items.get_mut(&inst_id) {
            inst.variables.set_by_name(name, value);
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

