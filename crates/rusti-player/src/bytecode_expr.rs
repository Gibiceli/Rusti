use crate::bytecode::{ExprId, ExprOp, MathOp, VarSlot};
use crate::vm::RustiEngine;
use crate::vm_helpers::{val_equals, val_to_bool, val_to_f32, val_to_str};
use crate::vm_text::utf8_letter_of;
use serde_json::{json, Value};
use std::sync::Arc;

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
        if sp.hitboxes.is_empty() {
            let Some(h) = crate::physics_scale::instance_primary_hitbox_world(sp) else {
                return false;
            };
            let b = h.bounds;
            return b.left <= -hw || b.right >= hw || b.bottom <= -hh || b.top >= hh;
        }
        let mine = crate::physics_scale::instance_active_hitboxes_world(sp);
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
            ExprOp::Lte(a, b) => if self.eval_expr_num(inst_id, exprs, *a) <= self.eval_expr_num(inst_id, exprs, *b) { 1.0 } else { 0.0 },
            ExprOp::Gte(a, b) => if self.eval_expr_num(inst_id, exprs, *a) >= self.eval_expr_num(inst_id, exprs, *b) { 1.0 } else { 0.0 },
            ExprOp::Eq(a, b) => if self.eval_expr_eq(inst_id, exprs, *a, *b) { 1.0 } else { 0.0 },
            ExprOp::Neq(a, b) => if !self.eval_expr_eq(inst_id, exprs, *a, *b) { 1.0 } else { 0.0 },
            ExprOp::And(a, b) => if self.eval_expr_bool(inst_id, exprs, *a) && self.eval_expr_bool(inst_id, exprs, *b) { 1.0 } else { 0.0 },
            ExprOp::Or(a, b) => if self.eval_expr_bool(inst_id, exprs, *a) || self.eval_expr_bool(inst_id, exprs, *b) { 1.0 } else { 0.0 },
            ExprOp::Not(a) => if !self.eval_expr_bool(inst_id, exprs, *a) { 1.0 } else { 0.0 },
            ExprOp::StrLen(s) => { let v = self.eval_expr_value(inst_id, exprs, *s); val_to_str(&v).chars().count() as f64 }
            ExprOp::Join(_, _) | ExprOp::LetterOf(_, _) => value_to_f64(&self.eval_expr_value(inst_id, exprs, id)),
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
            ExprOp::MyId => inst_id as f64,
            ExprOp::GetGlobalVar(slot) => self.read_global_var_f64(*slot),
            ExprOp::GetLocalVar(slot) => self.pool.items.get(&inst_id).map(|i| i.variables.get_slot_f64(*slot)).unwrap_or(0.0),
            ExprOp::MapGet(m, k) => value_to_f64(&self.eval_map_get_ref(inst_id, exprs, *m, *k)),
            ExprOp::ObjectVar { target, name } => value_to_f64(&self.eval_obj_var_ref(inst_id, exprs, *target, *name)),
            ExprOp::KeyPressedConst(k) => if self.input.is_key_pressed(k) { 1.0 } else { 0.0 },
            ExprOp::KeyPressed(e) => { let v = self.eval_expr_value(inst_id, exprs, *e); if self.input.is_key_pressed(&val_to_str(&v)) { 1.0 } else { 0.0 } }
            ExprOp::KeyJustPressedConst(k) => if self.input.is_key_just_pressed(k) { 1.0 } else { 0.0 },
            ExprOp::KeyJustPressed(e) => { let v = self.eval_expr_value(inst_id, exprs, *e); if self.input.is_key_just_pressed(&val_to_str(&v)) { 1.0 } else { 0.0 } }
            ExprOp::KeyJustReleased(e) => { let v = self.eval_expr_value(inst_id, exprs, *e); if self.input.is_key_just_released(&val_to_str(&v)) { 1.0 } else { 0.0 } }
            ExprOp::MouseX => self.input.mouse_x as f64,
            ExprOp::MouseY => self.input.mouse_y as f64,
            ExprOp::MouseJustPressed => if self.input.is_mouse_just_pressed() { 1.0 } else { 0.0 },
            ExprOp::MouseJustReleased => if self.input.is_mouse_just_released() { 1.0 } else { 0.0 },
            ExprOp::GuiMouseX => self.input.gui_mouse_x as f64,
            ExprOp::GuiMouseY => self.input.gui_mouse_y as f64,
            ExprOp::GuiWidth => self.stage_w as f64,
            ExprOp::GuiHeight => self.stage_h as f64,
            ExprOp::Timer => self.elapsed as f64,
            ExprOp::TouchingEdge => if self.is_touching_edge_fast(inst_id) { 1.0 } else { 0.0 },
            ExprOp::RoomCurrent => self.active_room_name().unwrap_or("").trim().parse::<f64>().unwrap_or(0.0),
            ExprOp::RoomWidth => self.room_width() as f64,
            ExprOp::RoomHeight => self.room_height() as f64,
            ExprOp::GetAntialiasing => if self.smooth_textures_runtime { 1.0 } else { 0.0 },
            ExprOp::FallbackBlock(block) => {
                let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else { return 0.0 };
                let b = Arc::clone(block);
                value_to_f64(&self.eval_reporter_block(inst_id, tpl_idx, &b))
            }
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
            ExprOp::Lte(a, b) => self.eval_expr_num(inst_id, exprs, *a) <= self.eval_expr_num(inst_id, exprs, *b),
            ExprOp::Gte(a, b) => self.eval_expr_num(inst_id, exprs, *a) >= self.eval_expr_num(inst_id, exprs, *b),
            ExprOp::Eq(a, b) => self.eval_expr_eq(inst_id, exprs, *a, *b),
            ExprOp::Neq(a, b) => !self.eval_expr_eq(inst_id, exprs, *a, *b),
            ExprOp::And(a, b) => self.eval_expr_bool(inst_id, exprs, *a) && self.eval_expr_bool(inst_id, exprs, *b),
            ExprOp::Or(a, b) => self.eval_expr_bool(inst_id, exprs, *a) || self.eval_expr_bool(inst_id, exprs, *b),
            ExprOp::Not(a) => !self.eval_expr_bool(inst_id, exprs, *a),
            ExprOp::KeyPressedConst(k) => self.input.is_key_pressed(k),
            ExprOp::KeyPressed(e) => { let v = self.eval_expr_value(inst_id, exprs, *e); self.input.is_key_pressed(&val_to_str(&v)) }
            ExprOp::KeyJustPressedConst(k) => self.input.is_key_just_pressed(k),
            ExprOp::KeyJustPressed(e) => { let v = self.eval_expr_value(inst_id, exprs, *e); self.input.is_key_just_pressed(&val_to_str(&v)) }
            ExprOp::KeyJustReleased(e) => { let v = self.eval_expr_value(inst_id, exprs, *e); self.input.is_key_just_released(&val_to_str(&v)) }
            ExprOp::MouseJustPressed => self.input.is_mouse_just_pressed(),
            ExprOp::MouseJustReleased => self.input.is_mouse_just_released(),
            ExprOp::TouchingEdge => self.is_touching_edge_fast(inst_id),
            ExprOp::GetAntialiasing => self.smooth_textures_runtime,
            ExprOp::GetGlobalVar(slot) => self.read_global_var_slot(*slot).is_some_and(val_to_bool),
            ExprOp::GetLocalVar(slot) => self.pool.items.get(&inst_id).and_then(|i| i.variables.get_slot(*slot)).is_some_and(val_to_bool),
            ExprOp::MapGet(m, k) => val_to_bool(&self.eval_map_get_ref(inst_id, exprs, *m, *k)),
            ExprOp::ObjectVar { target, name } => val_to_bool(&self.eval_obj_var_ref(inst_id, exprs, *target, *name)),
            ExprOp::FallbackBlock(block) => {
                let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else { return false };
                let b = Arc::clone(block);
                val_to_bool(&self.eval_reporter_block(inst_id, tpl_idx, &b))
            }
            _ => self.eval_expr_num(inst_id, exprs, id) != 0.0,
        }
    }

    #[inline]
    fn eval_map_get_ref(&mut self, inst_id: u64, exprs: &[ExprOp], m: ExprId, k: ExprId) -> Value {
        let m_owned;
        let ms = match exprs.get(m as usize) { Some(ExprOp::ConstStr(s)) => s.as_str(), _ => { m_owned = val_to_str(&self.eval_expr_value(inst_id, exprs, m)); m_owned.as_str() } };
        let k_owned;
        let ks = match exprs.get(k as usize) { Some(ExprOp::ConstStr(s)) => s.as_str(), _ => { k_owned = val_to_str(&self.eval_expr_value(inst_id, exprs, k)); k_owned.as_str() } };
        self.map_get(ms, ks)
    }

    #[inline]
    fn eval_obj_var_ref(&mut self, inst_id: u64, exprs: &[ExprOp], target: ExprId, name: ExprId) -> Value {
        let tv = self.eval_expr_value(inst_id, exprs, target);
        let n_owned;
        let ns = match exprs.get(name as usize) { Some(ExprOp::ConstStr(s)) => s.as_str(), _ => { n_owned = val_to_str(&self.eval_expr_value(inst_id, exprs, name)); n_owned.as_str() } };
        self.eval_object_var_val(inst_id, &tv, ns)
    }

    #[inline]
    fn eval_expr_eq(&mut self, inst_id: u64, exprs: &[ExprOp], a: ExprId, b: ExprId) -> bool {
        let (na, nb) = (exprs.get(a as usize), exprs.get(b as usize));
        let fast_num = |op: &ExprOp| -> Option<f64> {
            match op {
                ExprOp::ConstNum(n) => Some(*n),
                ExprOp::ConstBool(v) => Some(if *v { 1.0 } else { 0.0 }),
                ExprOp::GetGlobalVar(s) => self.read_global_var_slot(*s).and_then(crate::vm_helpers::val_as_f64),
                ExprOp::GetLocalVar(s) => self.pool.items.get(&inst_id).and_then(|i| i.variables.get_slot(*s)).and_then(crate::vm_helpers::val_as_f64),
                _ => None,
            }
        };
        if let (Some(oa), Some(ob)) = (na, nb) {
            if let (Some(xa), Some(xb)) = (fast_num(oa), fast_num(ob)) { return (xa - xb).abs() < 1e-6; }
        }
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
            ExprOp::Lte(a, b) => json!(self.eval_expr_num(inst_id, exprs, *a) <= self.eval_expr_num(inst_id, exprs, *b)),
            ExprOp::Gte(a, b) => json!(self.eval_expr_num(inst_id, exprs, *a) >= self.eval_expr_num(inst_id, exprs, *b)),
            ExprOp::Eq(a, b) => json!(self.eval_expr_eq(inst_id, exprs, *a, *b)),
            ExprOp::Neq(a, b) => json!(!self.eval_expr_eq(inst_id, exprs, *a, *b)),
            ExprOp::And(a, b) => json!(self.eval_expr_bool(inst_id, exprs, *a) && self.eval_expr_bool(inst_id, exprs, *b)),
            ExprOp::Or(a, b) => json!(self.eval_expr_bool(inst_id, exprs, *a) || self.eval_expr_bool(inst_id, exprs, *b)),
            ExprOp::Not(a) => json!(!self.eval_expr_bool(inst_id, exprs, *a)),
            ExprOp::Join(a, b) => {
                let mut s = val_to_str(&self.eval_expr_value(inst_id, exprs, *a));
                s.push_str(&val_to_str(&self.eval_expr_value(inst_id, exprs, *b)));
                Value::String(s)
            }
            ExprOp::LetterOf(s, i) => {
                let sv = val_to_str(&self.eval_expr_value(inst_id, exprs, *s));
                let iv = val_to_f32(&self.eval_expr_value(inst_id, exprs, *i), 1.0);
                Value::String(utf8_letter_of(&sv, iv))
            }
            ExprOp::StrLen(s) => json!(val_to_str(&self.eval_expr_value(inst_id, exprs, *s)).chars().count()),
            ExprOp::KeyPressedConst(k) => json!(self.input.is_key_pressed(k)),
            ExprOp::KeyPressed(e) => { let v = self.eval_expr_value(inst_id, exprs, *e); json!(self.input.is_key_pressed(&val_to_str(&v))) }
            ExprOp::KeyJustPressedConst(k) => json!(self.input.is_key_just_pressed(k)),
            ExprOp::KeyJustPressed(e) => { let v = self.eval_expr_value(inst_id, exprs, *e); json!(self.input.is_key_just_pressed(&val_to_str(&v))) }
            ExprOp::KeyJustReleased(e) => { let v = self.eval_expr_value(inst_id, exprs, *e); json!(self.input.is_key_just_released(&val_to_str(&v))) }
            ExprOp::MouseJustPressed => json!(self.input.is_mouse_just_pressed()),
            ExprOp::MouseJustReleased => json!(self.input.is_mouse_just_released()),
            ExprOp::GuiMouseX => json!(self.input.gui_mouse_x),
            ExprOp::GuiMouseY => json!(self.input.gui_mouse_y),
            ExprOp::GuiWidth => json!(self.stage_w),
            ExprOp::GuiHeight => json!(self.stage_h),
            ExprOp::TouchingEdge => json!(self.is_touching_edge_fast(inst_id)),
            ExprOp::RoomCurrent => json!(self.active_room_name().unwrap_or("")),
            ExprOp::RoomWidth => json!(self.room_width()),
            ExprOp::RoomHeight => json!(self.room_height()),
            ExprOp::GetAntialiasing => json!(self.smooth_textures_runtime),
            ExprOp::MyId => json!(inst_id),
            ExprOp::GetGlobalVar(slot) => self.read_global_var_slot(*slot).cloned().unwrap_or_else(|| json!(0)),
            ExprOp::GetLocalVar(slot) => self.pool.items.get(&inst_id).and_then(|i| i.variables.get_slot(*slot)).cloned().unwrap_or_else(|| json!(0)),
            ExprOp::MapGet(m, k) => self.eval_map_get_ref(inst_id, exprs, *m, *k),
            ExprOp::ObjectVar { target, name } => self.eval_obj_var_ref(inst_id, exprs, *target, *name),
            ExprOp::FallbackBlock(block) => {
                let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else { return Value::Null };
                let b = Arc::clone(block);
                self.eval_reporter_block(inst_id, tpl_idx, &b)
            }
            _ => json!(self.eval_expr_num(inst_id, exprs, id)),
        }
    }
}
