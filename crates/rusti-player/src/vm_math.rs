use crate::vm::RustiEngine;
use crate::vm_helpers::val_equals;
use serde_json::{json, Value};
use std::collections::HashMap;

pub(crate) fn parse_rgb_hex(raw: &str) -> (u8, u8, u8) {
    let s = raw.trim().trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(0);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(0);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(0);
        return (r, g, b);
    }
    if s.len() == 3 {
        let expand = |c: &str| {
            let n = u8::from_str_radix(c, 16).unwrap_or(0);
            n * 17
        };
        return (expand(&s[0..1]), expand(&s[1..2]), expand(&s[2..3]));
    }
    (0, 0, 0)
}

pub(crate) fn merge_hex_colors(hex1: &str, hex2: &str, t: f32) -> String {
    let (r1, g1, b1) = parse_rgb_hex(hex1);
    let (r2, g2, b2) = parse_rgb_hex(hex2);
    let k = t.clamp(0.0, 1.0);
    let lerp_ch = |a: u8, b: u8| -> u8 {
        ((a as f32) + ((b as f32) - (a as f32)) * k).round().clamp(0.0, 255.0) as u8
    };
    format!("#{:02X}{:02X}{:02X}", lerp_ch(r1, r2), lerp_ch(g1, g2), lerp_ch(b1, b2))
}

pub(crate) fn indexed_keys(inputs: &HashMap<String, Value>, prefix: &str) -> Vec<String> {
    let mut numbered: Vec<(usize, String)> = Vec::new();
    let mut other: Vec<String> = Vec::new();
    for k in inputs.keys() {
        if let Some(rest) = k.strip_prefix(prefix) {
            if let Ok(n) = rest.parse::<usize>() {
                numbered.push((n, k.clone()));
                continue;
            }
        }
        other.push(k.clone());
    }
    numbered.sort_by_key(|(n, k)| (*n, k.clone()));
    if !numbered.is_empty() {
        return numbered.into_iter().map(|(_, k)| k).collect();
    }
    other.sort();
    other
}

impl RustiEngine {
    pub(crate) fn try_eval_math_operator(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> Option<Value> {
        let val = match opcode {
            "operator_neq" => {
                let a = self.eval_value_input(inst_id, inputs, "OPERAND1");
                let b = self.eval_value_input(inst_id, inputs, "OPERAND2");
                json!(!val_equals(&a, &b))
            }
            "operator_lte" => json!(
                self.eval_num_input(inst_id, inputs, "OPERAND1", 0.0)
                    <= self.eval_num_input(inst_id, inputs, "OPERAND2", 0.0)
            ),
            "operator_gte" => json!(
                self.eval_num_input(inst_id, inputs, "OPERAND1", 0.0)
                    >= self.eval_num_input(inst_id, inputs, "OPERAND2", 0.0)
            ),
            "operator_pow" => {
                let base = self.eval_num_input(inst_id, inputs, "NUM1", 0.0);
                let exp = self.eval_num_input(inst_id, inputs, "NUM2", 1.0);
                let r = base.powf(exp);
                json!(if r.is_finite() { r } else { 0.0 })
            }
            "operator_atan2" => {
                let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
                let x = self.eval_num_input(inst_id, inputs, "X", 1.0);
                json!(y.atan2(x).to_degrees())
            }
            "operator_sign" => {
                let n = self.eval_num_input(inst_id, inputs, "NUM", 0.0);
                let s = if n > 0.0 { 1 } else if n < 0.0 { -1 } else { 0 };
                json!(s)
            }
            "operator_lerp" => {
                let a = self.eval_num_input(inst_id, inputs, "A", 0.0);
                let b = self.eval_num_input(inst_id, inputs, "B", 1.0);
                let t = self.eval_num_input(inst_id, inputs, "T", 0.5);
                json!(a + (b - a) * t)
            }
            "operator_clamp" => {
                let v = self.eval_num_input(inst_id, inputs, "VAL", 0.0);
                let a = self.eval_num_input(inst_id, inputs, "MIN", 0.0);
                let b = self.eval_num_input(inst_id, inputs, "MAX", 1.0);
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                json!(v.clamp(lo, hi))
            }
            "operator_lengthdir_x" => {
                let len = self.eval_num_input(inst_id, inputs, "LEN", 0.0);
                let dir = self.eval_num_input(inst_id, inputs, "DIR", 0.0);
                json!(len * dir.to_radians().cos())
            }
            "operator_lengthdir_y" => {
                let len = self.eval_num_input(inst_id, inputs, "LEN", 0.0);
                let dir = self.eval_num_input(inst_id, inputs, "DIR", 0.0);
                json!(len * dir.to_radians().sin())
            }
            "operator_point_direction" => {
                let x1 = self.eval_num_input(inst_id, inputs, "X1", 0.0);
                let y1 = self.eval_num_input(inst_id, inputs, "Y1", 0.0);
                let x2 = self.eval_num_input(inst_id, inputs, "X2", 0.0);
                let y2 = self.eval_num_input(inst_id, inputs, "Y2", 0.0);
                json!((y2 - y1).atan2(x2 - x1).to_degrees().rem_euclid(360.0))
            }
            "operator_point_distance" => {
                let x1 = self.eval_num_input(inst_id, inputs, "X1", 0.0);
                let y1 = self.eval_num_input(inst_id, inputs, "Y1", 0.0);
                let x2 = self.eval_num_input(inst_id, inputs, "X2", 0.0);
                let y2 = self.eval_num_input(inst_id, inputs, "Y2", 0.0);
                json!((x2 - x1).hypot(y2 - y1))
            }
            "operator_random_range" => {
                let a = self.eval_num_input(inst_id, inputs, "MIN", 0.0);
                let b = self.eval_num_input(inst_id, inputs, "MAX", 1.0);
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                let t = self.next_rand_01();
                json!(lo + t * (hi - lo))
            }
            "operator_choose" => {
                let keys = indexed_keys(inputs, "ITEM");
                if keys.is_empty() {
                    return Some(Value::Null);
                }
                let t = self.next_rand_01();
                let idx = ((t * keys.len() as f32).floor() as usize).min(keys.len() - 1);
                self.eval_value_input(inst_id, inputs, &keys[idx])
            }
            "operator_merge_color" => {
                let c1 = self.eval_str_input(inst_id, inputs, "COLOR1");
                let c2 = self.eval_str_input(inst_id, inputs, "COLOR2");
                let t = self.eval_num_input(inst_id, inputs, "T", 0.5);
                json!(merge_hex_colors(&c1, &c2, t))
            }
            "operator_ternary" => {
                if self.eval_bool_input(inst_id, inputs, "CONDITION") {
                    self.eval_value_input(inst_id, inputs, "THEN")
                } else {
                    self.eval_value_input(inst_id, inputs, "ELSE")
                }
            }
            _ => return self.try_eval_easing_operator(inst_id, opcode, inputs),
        };
        Some(val)
    }
}

