use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};

fn sanitize(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

fn bounce_out(t: f32) -> f32 {
    const N1: f32 = 7.5625;
    const D1: f32 = 2.75;
    if t < 1.0 / D1 {
        N1 * t * t
    } else if t < 2.0 / D1 {
        let u = t - 1.5 / D1;
        N1 * u * u + 0.75
    } else if t < 2.5 / D1 {
        let u = t - 2.25 / D1;
        N1 * u * u + 0.9375
    } else {
        let u = t - 2.625 / D1;
        N1 * u * u + 0.984375
    }
}

/// Evalúa una curva easing clásica para `raw_t` clampeado en `0.0..=1.0`.
pub fn ease_value(curve: &str, raw_t: f32) -> f32 {
    let t = sanitize(raw_t, 0.0).clamp(0.0, 1.0);
    let key = curve.trim().to_ascii_lowercase().replace(['_', '-', ' '], "");
    let y = match key.as_str() {
        "linear" => t,
        "quadin" => t * t,
        "quadout" => 1.0 - (1.0 - t) * (1.0 - t),
        "quadinout" => {
            if t < 0.5 { 2.0 * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(2) * 0.5 }
        }
        "cubicin" => t * t * t,
        "cubicout" => 1.0 - (1.0 - t).powi(3),
        "cubicinout" => {
            if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) * 0.5 }
        }
        "sinein" => 1.0 - (t * FRAC_PI_2).cos(),
        "sineout" => (t * FRAC_PI_2).sin(),
        "sineinout" => -((PI * t).cos() - 1.0) * 0.5,
        "expoin" => if t <= 0.0 { 0.0 } else { 2.0_f32.powf(10.0 * t - 10.0) },
        "expoout" => if t >= 1.0 { 1.0 } else { 1.0 - 2.0_f32.powf(-10.0 * t) },
        "backout" => {
            const C1: f32 = 1.70158;
            const C3: f32 = C1 + 1.0;
            1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2)
        }
        "elasticout" => {
            if t <= 0.0 {
                0.0
            } else if t >= 1.0 {
                1.0
            } else {
                const C4: f32 = (2.0 * PI) / 3.0;
                2.0_f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * C4).sin() + 1.0
            }
        }
        "bounceout" => bounce_out(t),
        _ => t,
    };
    sanitize(y, t)
}

/// Suavizado exponencial independiente de FPS.
pub fn damp_value(a: f32, b: f32, speed: f32, dt: f32) -> f32 {
    let a = sanitize(a, 0.0);
    let b = sanitize(b, a);
    let s = sanitize(speed, 0.0).max(0.0);
    let d = sanitize(dt, 0.0).max(0.0);
    let k = 1.0 - (-s * d).exp();
    sanitize(a + (b - a) * k, b)
}

/// Remapeo lineal seguro (protegido contra división por cero).
pub fn remap_value(val: f32, in_min: f32, in_max: f32, out_min: f32, out_max: f32) -> f32 {
    let span = in_max - in_min;
    if !span.is_finite() || span.abs() < 1e-9 {
        return sanitize(out_min, 0.0);
    }
    let t = (val - in_min) / span;
    sanitize(out_min + (out_max - out_min) * t, sanitize(out_min, 0.0))
}

/// Envuelve `val` dentro del rango `[min, max)`.
pub fn wrap_value(val: f32, min: f32, max: f32) -> f32 {
    let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
    let span = hi - lo;
    if !span.is_finite() || span.abs() < 1e-9 {
        return sanitize(lo, 0.0);
    }
    sanitize(lo + (val - lo).rem_euclid(span), lo)
}

impl RustiEngine {
    pub(crate) fn try_eval_easing_operator(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> Option<Value> {
        let val = match opcode {
            "operator_ease" => {
                let curve = self.eval_str_input(inst_id, inputs, "CURVE");
                let t = self.eval_num_input(inst_id, inputs, "T", 0.0);
                json!(ease_value(&curve, t))
            }
            "operator_damp" => {
                let a = self.eval_num_input(inst_id, inputs, "A", 0.0);
                let b = self.eval_num_input(inst_id, inputs, "B", 0.0);
                let speed = self.eval_num_input(inst_id, inputs, "SPEED", 8.0);
                let dt = self.eval_num_input(inst_id, inputs, "DT", self.dt);
                json!(damp_value(a, b, speed, dt))
            }
            "operator_remap" => {
                let v = self.eval_num_input(inst_id, inputs, "VAL", 0.0);
                let i0 = self.eval_num_input(inst_id, inputs, "IN_MIN", 0.0);
                let i1 = self.eval_num_input(inst_id, inputs, "IN_MAX", 1.0);
                let o0 = self.eval_num_input(inst_id, inputs, "OUT_MIN", 0.0);
                let o1 = self.eval_num_input(inst_id, inputs, "OUT_MAX", 100.0);
                json!(remap_value(v, i0, i1, o0, o1))
            }
            "operator_wrap" => {
                let v = self.eval_num_input(inst_id, inputs, "VAL", 0.0);
                let lo = self.eval_num_input(inst_id, inputs, "MIN", 0.0);
                let hi = self.eval_num_input(inst_id, inputs, "MAX", 360.0);
                json!(wrap_value(v, lo, hi))
            }
            _ => return None,
        };
        Some(val)
    }
}
