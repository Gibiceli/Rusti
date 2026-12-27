use crate::bytecode::{ExprId, ExprOp, MathOp, VarSlot};
use crate::physics;
use crate::vm::RustiEngine;
use crate::vm_helpers::{val_equals, val_to_bool, val_to_str};
use serde_json::{json, Value};

#[inline]
fn value_to_f64(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.trim().parse::<f64>().unwrap_or(0.0),
        Value::Bool(b) => if *b { 1.0 } else { 0.0 },
        _ => 0.0,
    }
}

impl RustiEngine {
    #[inline]
    pub(crate) fn read_global_var_slot(&self, slot: VarSlot) -> Option<&Value> {
        match self.stage_id.and_then(|sid| self.pool.items.get(&sid)) {
            Some(stage) => stage.variables.get_slot(slot),
            None => self.global_vars.get_slot(slot),
        }
    }

    #[inline]
    pub(crate) fn read_global_var_f64(&self, slot: VarSlot) -> f64 {
        match self.stage_id.and_then(|sid| self.pool.items.get(&sid)) {
            Some(stage) => stage.variables.get_slot_f64(slot),
            None => self.global_vars.get_slot_f64(slot),
        }
    }

    #[inline]
    pub(crate) fn write_global_var_slot(&mut self, slot: VarSlot, val: Value) {
        if let Some(sid) = self.stage_id {
            if let Some(stage) = self.pool.items.get_mut(&sid) {
                stage.variables.set_slot(slot, val);
                return;
            }
        }
        self.global_vars.set_slot(slot, val);
    }

    #[inline]
    pub(crate) fn change_global_var_slot(&mut self, slot: VarSlot, delta: f64) {
        if let Some(sid) = self.stage_id {
            if let Some(stage) = self.pool.items.get_mut(&sid) {
                stage.variables.change_slot_f64(slot, delta);
                return;
            }
        }
        self.global_vars.change_slot_f64(slot, delta);
    }

    #[inline]
    fn is_touching_edge_fast(&self, inst_id: u64) -> bool {
        let Some(sp) = self.pool.items.get(&inst_id) else { return false };
        let (hw, hh) = (self.stage_w * 0.5, self.stage_h * 0.5);
        let hb_sp = physics::effective_hitbox_for_instance(sp);
        if sp.hitboxes.is_empty() {
            if !sp.hitbox_enabled {
                return false;
            }
            let Some(h) = physics::get_hitbox_world(sp.x, sp.y, sp.size_pct, &hb_sp) else {
                return false;
            };
            let b = h.bounds;
            return b.left <= -hw || b.right >= hw || b.bottom <= -hh || b.top >= hh;
        }
        let mine = physics::active_hitboxes_world(
            sp.x, sp.y, sp.size_pct, &hb_sp, sp.hitbox_enabled, &sp.hitboxes,
        );
        mine.iter().any(|(_, _, _, h)| {
            let b = h.bounds;
            b.left <= -hw || b.right >= hw || b.bottom <= -hh || b.top >= hh
        })
    }

    #[inline]
    pub(crate) fn eval_expr_num(&mut self, inst_id: u64, exprs: &[ExprOp], id: ExprId) -> f64 {
        let Some(node) = exprs.get(id as usize) else { return 0.0 };
        match node {
            ExprOp::ConstNum(n) => *n,
            ExprOp::ConstBool(b) => if *b { 1.0 } else { 0.0 },
            ExprOp::ConstStr(s) => s.trim().parse::<f64>().unwrap_or(0.0),
            ExprOp::Add(a, b) => self.eval_expr_num(inst_id, exprs, *a) + self.eval_expr_num(inst_id, exprs, *b),
            ExprOp::Sub(a, b) => self.eval_expr_num(inst_id, exprs, *a) - self.eval_expr_num(inst_id, exprs, *b),
            ExprOp::Mul(a, b) => self.eval_expr_num(inst_id, exprs, *a) * self.eval_expr_num(inst_id, exprs, *b),
            ExprOp::Div(a, b) => {
                let lhs = self.eval_expr_num(inst_id, exprs, *a);
                let rhs = self.eval_expr_num(inst_id, exprs, *b);
                if rhs.abs() < 1e-9 { 0.0 } else { lhs / rhs }
            }
            ExprOp::Mod(a, b) => {
                let lhs = self.eval_expr_num(inst_id, exprs, *a);
                let rhs = self.eval_expr_num(inst_id, exprs, *b);
                if rhs.abs() < 1e-9 { 0.0 } else { lhs.rem_euclid(rhs) }
            }
            ExprOp::Lt(a, b) => if self.eval_expr_num(inst_id, exprs, *a) < self.eval_expr_num(inst_id, exprs, *b) { 1.0 } else { 0.0 },
            ExprOp::Gt(a, b) => if self.eval_expr_num(inst_id, exprs, *a) > self.eval_expr_num(inst_id, exprs, *b) { 1.0 } else { 0.0 },
            ExprOp::Eq(a, b) => if self.eval_expr_eq(inst_id, exprs, *a, *b) { 1.0 } else { 0.0 },
            ExprOp::And(a, b) => if self.eval_expr_bool(inst_id, exprs, *a) && self.eval_expr_bool(inst_id, exprs, *b) { 1.0 } else { 0.0 },
            ExprOp::Or(a, b) => if self.eval_expr_bool(inst_id, exprs, *a) || self.eval_expr_bool(inst_id, exprs, *b) { 1.0 } else { 0.0 },
            ExprOp::Not(a) => if !self.eval_expr_bool(inst_id, exprs, *a) { 1.0 } else { 0.0 },
            ExprOp::Random(a, b) => {
                let lo = self.eval_expr_num(inst_id, exprs, *a);
                let hi = self.eval_expr_num(inst_id, exprs, *b);
                let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                let t = self.next_rand_01() as f64;
                if lo.fract().abs() < 1e-6 && hi.fract().abs() < 1e-6 {
                    (min_v + t * (max_v - min_v + 1.0)).floor().clamp(min_v, max_v)
                } else {
                    min_v + t * (max_v - min_v)
                }
            }
            ExprOp::Math(op, a) => {
                let n = self.eval_expr_num(inst_id, exprs, *a);
                match op {
                    MathOp::Abs => n.abs(),
                    MathOp::Floor => n.floor(),
                    MathOp::Ceiling => n.ceil(),
                    MathOp::Sqrt => n.max(0.0).sqrt(),
                    MathOp::Sin => n.to_radians().sin(),
                    MathOp::Cos => n.to_radians().cos(),
                    MathOp::Tan => n.to_radians().tan(),
                    MathOp::Round => n.round(),
                }
            }
            ExprOp::XPos => self.pool.items.get(&inst_id).map(|i| i.x as f64).unwrap_or(0.0),
            ExprOp::YPos => self.pool.items.get(&inst_id).map(|i| i.y as f64).unwrap_or(0.0),
            ExprOp::Direction => self.pool.items.get(&inst_id).map(|i| i.direction as f64).unwrap_or(90.0),
            ExprOp::Size => self.pool.items.get(&inst_id).map(|i| i.size_pct as f64).unwrap_or(100.0),
            ExprOp::Alpha => self.pool.items.get(&inst_id).map(|i| i.alpha as f64 * 100.0).unwrap_or(100.0),
            ExprOp::ScaleX => self.pool.items.get(&inst_id).map(|i| i.scale_x as f64).unwrap_or(1.0),
            ExprOp::ScaleY => self.pool.items.get(&inst_id).map(|i| i.scale_y as f64).unwrap_or(1.0),
            ExprOp::GetGlobalVar(slot) => self.read_global_var_f64(*slot),
            ExprOp::GetLocalVar(slot) => self.pool.items.get(&inst_id).map(|i| i.variables.get_slot_f64(*slot)).unwrap_or(0.0),
            ExprOp::KeyPressedConst(k) => if self.input.is_key_pressed(k) { 1.0 } else { 0.0 },
            ExprOp::KeyPressed(e) => {
                let v = self.eval_expr_value(inst_id, exprs, *e);
                let s = val_to_str(&v);
                if self.input.is_key_pressed(&s) { 1.0 } else { 0.0 }
            }
            ExprOp::MouseX => self.input.mouse_x as f64,
            ExprOp::MouseY => self.input.mouse_y as f64,
            ExprOp::Timer => self.elapsed as f64,
            ExprOp::TouchingEdge => if self.is_touching_edge_fast(inst_id) { 1.0 } else { 0.0 },
            ExprOp::RoomCurrent => self.active_room_name().unwrap_or("").trim().parse::<f64>().unwrap_or(0.0),
            ExprOp::RoomWidth => self.room_width() as f64,
            ExprOp::RoomHeight => self.room_height() as f64,
            ExprOp::GetAntialiasing => if self.smooth_textures_runtime { 1.0 } else { 0.0 },
            ExprOp::FallbackBlock(bid) => value_to_f64(&self.eval_reporter(inst_id, bid)),
        }
    }

    #[inline]
    pub(crate) fn eval_expr_bool(&mut self, inst_id: u64, exprs: &[ExprOp], id: ExprId) -> bool {
        let Some(node) = exprs.get(id as usize) else { return false };
        match node {
            ExprOp::ConstBool(b) => *b,
            ExprOp::ConstNum(n) => *n != 0.0,
            ExprOp::ConstStr(s) => {
                let t = s.trim();
                !t.is_empty() && !t.eq_ignore_ascii_case("false") && t != "0"
            }
            ExprOp::Lt(a, b) => self.eval_expr_num(inst_id, exprs, *a) < self.eval_expr_num(inst_id, exprs, *b),
            ExprOp::Gt(a, b) => self.eval_expr_num(inst_id, exprs, *a) > self.eval_expr_num(inst_id, exprs, *b),
            ExprOp::Eq(a, b) => self.eval_expr_eq(inst_id, exprs, *a, *b),
            ExprOp::And(a, b) => self.eval_expr_bool(inst_id, exprs, *a) && self.eval_expr_bool(inst_id, exprs, *b),
            ExprOp::Or(a, b) => self.eval_expr_bool(inst_id, exprs, *a) || self.eval_expr_bool(inst_id, exprs, *b),
            ExprOp::Not(a) => !self.eval_expr_bool(inst_id, exprs, *a),
            ExprOp::KeyPressedConst(k) => self.input.is_key_pressed(k),
            ExprOp::KeyPressed(e) => {
                let v = self.eval_expr_value(inst_id, exprs, *e);
                self.input.is_key_pressed(&val_to_str(&v))
            }
            ExprOp::TouchingEdge => self.is_touching_edge_fast(inst_id),
            ExprOp::GetAntialiasing => self.smooth_textures_runtime,
            ExprOp::GetGlobalVar(slot) => self.read_global_var_slot(*slot).is_some_and(val_to_bool),
            ExprOp::GetLocalVar(slot) => self.pool.items.get(&inst_id).and_then(|i| i.variables.get_slot(*slot)).is_some_and(val_to_bool),
            ExprOp::FallbackBlock(bid) => val_to_bool(&self.eval_reporter(inst_id, bid)),
            _ => self.eval_expr_num(inst_id, exprs, id) != 0.0,
        }
    }

    #[inline]
    fn eval_expr_eq(&mut self, inst_id: u64, exprs: &[ExprOp], a: ExprId, b: ExprId) -> bool {
        let va = self.eval_expr_value(inst_id, exprs, a);
        let vb = self.eval_expr_value(inst_id, exprs, b);
        val_equals(&va, &vb)
    }

    #[inline]
    pub(crate) fn eval_expr_value(&mut self, inst_id: u64, exprs: &[ExprOp], id: ExprId) -> Value {
        let Some(node) = exprs.get(id as usize) else { return Value::Null };
        match node {
            ExprOp::ConstNum(n) => json!(*n),
            ExprOp::ConstBool(b) => json!(*b),
            ExprOp::ConstStr(s) => Value::String(s.clone()),
            ExprOp::Lt(a, b) => json!(self.eval_expr_num(inst_id, exprs, *a) < self.eval_expr_num(inst_id, exprs, *b)),
            ExprOp::Gt(a, b) => json!(self.eval_expr_num(inst_id, exprs, *a) > self.eval_expr_num(inst_id, exprs, *b)),
            ExprOp::Eq(a, b) => json!(self.eval_expr_eq(inst_id, exprs, *a, *b)),
            ExprOp::And(a, b) => json!(self.eval_expr_bool(inst_id, exprs, *a) && self.eval_expr_bool(inst_id, exprs, *b)),
            ExprOp::Or(a, b) => json!(self.eval_expr_bool(inst_id, exprs, *a) || self.eval_expr_bool(inst_id, exprs, *b)),
            ExprOp::Not(a) => json!(!self.eval_expr_bool(inst_id, exprs, *a)),
            ExprOp::KeyPressedConst(k) => json!(self.input.is_key_pressed(k)),
            ExprOp::KeyPressed(e) => {
                let v = self.eval_expr_value(inst_id, exprs, *e);
                json!(self.input.is_key_pressed(&val_to_str(&v)))
            }
            ExprOp::TouchingEdge => json!(self.is_touching_edge_fast(inst_id)),
            ExprOp::RoomCurrent => json!(self.active_room_name().unwrap_or("")),
            ExprOp::RoomWidth => json!(self.room_width()),
            ExprOp::RoomHeight => json!(self.room_height()),
            ExprOp::GetAntialiasing => json!(self.smooth_textures_runtime),
            ExprOp::GetGlobalVar(slot) => self.read_global_var_slot(*slot).cloned().unwrap_or_else(|| json!(0)),
            ExprOp::GetLocalVar(slot) => self.pool.items.get(&inst_id).and_then(|i| i.variables.get_slot(*slot)).cloned().unwrap_or_else(|| json!(0)),
            ExprOp::FallbackBlock(bid) => self.eval_reporter(inst_id, bid),
            _ => json!(self.eval_expr_num(inst_id, exprs, id)),
        }
    }
}
