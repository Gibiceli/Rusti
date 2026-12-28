use crate::bytecode::{CompiledProgram, Op};
use crate::bytecode_compiler::compile_program;
use crate::physics;
use crate::vm::{RustiEngine, ThreadState, MAX_ALL_AT_ONCE_OPS_PER_TICK, MAX_OPS_PER_TICK};
use crate::vm_helpers::{val_to_str, wrap_dir};
use serde_json::Value;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub(crate) struct BcThreadState {
    pub(crate) instance_id: u64,
    pub(crate) tpl_idx: usize,
    pub(crate) script_idx: usize,
    pub(crate) pc: usize,
    pub(crate) repeat_stack: Vec<i64>,
    pub(crate) wait_remaining: Option<f32>,
    pub(crate) warp_depth: u16,
    pub(crate) done: bool,
}

impl RustiEngine {
    pub fn compiled_program(&self) -> &CompiledProgram { &self.compiled }
    pub fn invalidate_bytecode(&mut self) { self.recompile_bytecode(); }

    /// Recompila todos los scripts desde `self.templates` y reenlaza `VarStore` sin perder valores.
    pub fn recompile_bytecode(&mut self) {
        self.stage_id = self.pool.items.values().find(|i| i.is_stage).map(|i| i.id);
        let extra_globals: Vec<String> = self
            .stage_id
            .and_then(|sid| self.pool.items.get(&sid))
            .map(|s| s.variables.keys().cloned().collect())
            .unwrap_or_default();
        let next_gen = self.compiled.generation.wrapping_add(1);
        let prog = Arc::new(compile_program(&self.templates, &extra_globals, next_gen));
        self.global_vars.rebind_table(Arc::clone(&prog.global_table));
        for inst in self.pool.items.values_mut() {
            let tbl = if inst.is_stage { Arc::clone(&prog.global_table) }
                else if let Some(ct) = prog.templates.get(inst.template_idx) { Arc::clone(&ct.local_table) }
                else { continue };
            inst.variables.rebind_table(tbl);
        }
        self.compiled = prog;
    }

    pub(crate) fn bind_instance_var_table(&mut self, inst_id: u64) {
        let Some(inst) = self.pool.items.get_mut(&inst_id) else { return };
        if inst.is_stage {
            self.stage_id = Some(inst_id);
            inst.variables.rebind_table(Arc::clone(&self.compiled.global_table));
        } else if let Some(ct) = self.compiled.templates.get(inst.template_idx) {
            inst.variables.rebind_table(Arc::clone(&ct.local_table));
        }
    }

    pub(crate) fn queue_compiled_scripts(&mut self, inst_id: u64, tpl_idx: usize, indices: &[usize]) {
        let prog = Arc::clone(&self.compiled);
        let Some(ct) = prog.templates.get(tpl_idx) else { return };
        for &si in indices {
            let Some(script) = ct.scripts.get(si) else { continue };
            if script.fallback_only {
                self.threads.push(ThreadState {
                    instance_id: inst_id, stack: Vec::new(), current: Some(script.first_block_id.clone()),
                    done: false, event_payload: Value::Null, event_return: None,
                });
            } else {
                self.bc_threads.push(BcThreadState {
                    instance_id: inst_id, tpl_idx, script_idx: si, pc: 0,
                    repeat_stack: Vec::new(), wait_remaining: None, warp_depth: 0, done: false,
                });
            }
        }
    }

    pub(crate) fn run_compiled_scripts_now(&mut self, inst_id: u64, tpl_idx: usize, indices: &[usize], keep_alive: bool) {
        let prog = Arc::clone(&self.compiled);
        let Some(ct) = prog.templates.get(tpl_idx) else { return };
        for &si in indices {
            let Some(script) = ct.scripts.get(si) else { continue };
            if script.fallback_only {
                let ti = self.threads.len();
                self.threads.push(ThreadState {
                    instance_id: inst_id, stack: Vec::new(), current: Some(script.first_block_id.clone()),
                    done: false, event_payload: Value::Null, event_return: None,
                });
                self.step_thread(ti);
                if !keep_alive && ti < self.threads.len() { self.threads[ti].done = true; }
            } else {
                let bti = self.bc_threads.len();
                self.bc_threads.push(BcThreadState {
                    instance_id: inst_id, tpl_idx, script_idx: si, pc: 0,
                    repeat_stack: Vec::new(), wait_remaining: None, warp_depth: 0, done: false,
                });
                self.step_bc_thread(bti);
                if !keep_alive && bti < self.bc_threads.len() { self.bc_threads[bti].done = true; }
            }
        }
        self.bc_threads.retain(|t| !t.done);
        self.threads.retain(|t| !t.done);
    }

    pub(crate) fn step_bc_threads(&mut self) {
        for bti in 0..self.bc_threads.len() {
            if self.room_state.pending_room_goto.is_some() { break; }
            self.step_bc_thread(bti);
        }
        self.bc_threads.retain(|t| !t.done);
    }

    pub(crate) fn step_bc_thread(&mut self, bti: usize) {
        let Some(head) = self.bc_threads.get(bti) else { return };
        if head.done { return; }
        let (inst_id, tpl_idx, script_idx) = (head.instance_id, head.tpl_idx, head.script_idx);
        let prog = Arc::clone(&self.compiled);
        let Some(script) = prog.templates.get(tpl_idx).and_then(|t| t.scripts.get(script_idx)) else {
            self.bc_threads[bti].done = true; return;
        };
        let (ops_slice, exprs) = (&script.ops, &script.exprs);
        let mut ops_executed = 0usize;
        let mut loop_iters = 0usize;

        loop {
            if !self.pool.exists(inst_id) { self.bc_threads[bti].done = true; return; }
            if self.bc_threads[bti].done { return; }
            let max_ops = if self.bc_threads[bti].warp_depth > 0 { MAX_ALL_AT_ONCE_OPS_PER_TICK } else { MAX_OPS_PER_TICK };
            if ops_executed >= max_ops { return; }
            if let Some(rem) = self.bc_threads[bti].wait_remaining.as_mut() {
                *rem -= self.dt;
                if *rem > 0.0 { return; }
                self.bc_threads[bti].wait_remaining = None;
                self.bc_threads[bti].pc += 1;
                continue;
            }
            let pc = self.bc_threads[bti].pc;
            let Some(op) = ops_slice.get(pc) else { self.bc_threads[bti].done = true; return; };
            ops_executed += 1;

            match op {
                Op::Jump(target) => {
                    self.bc_threads[bti].pc = *target;
                    if *target <= pc {
                        loop_iters += 1;
                        if loop_iters >= crate::vm::MAX_LOOP_ITERS_PER_TICK { return; }
                    }
                    continue;
                }
                Op::JumpIfFalse(cond, target) => {
                    let ok = self.eval_expr_bool(inst_id, exprs, *cond);
                    self.bc_threads[bti].pc = if ok { pc + 1 } else { *target };
                    continue;
                }
                Op::RepeatInit { count, end_pc } => {
                    let n = self.eval_expr_num(inst_id, exprs, *count).round() as i64;
                    if n <= 0 { self.bc_threads[bti].pc = *end_pc; }
                    else { self.bc_threads[bti].repeat_stack.push(n); self.bc_threads[bti].pc = pc + 1; }
                    continue;
                }
                Op::RepeatNext { body_pc, yield_in_loop } => {
                    let keep = if let Some(rem) = self.bc_threads[bti].repeat_stack.last_mut() {
                        *rem -= 1;
                        if *rem > 0 { true } else { self.bc_threads[bti].repeat_stack.pop(); false }
                    } else { false };
                    if keep {
                        self.bc_threads[bti].pc = *body_pc;
                        if *yield_in_loop { return; }
                    } else { self.bc_threads[bti].pc = pc + 1; }
                    continue;
                }
                Op::Yield => { self.bc_threads[bti].pc = pc + 1; return; }
                Op::Wait(dur_e) => {
                    let dur = self.eval_expr_num(inst_id, exprs, *dur_e) as f32;
                    if dur.is_finite() && dur > 0.0 { self.bc_threads[bti].wait_remaining = Some(dur); return; }
                }
                Op::WaitUntil(cond) => { if !self.eval_expr_bool(inst_id, exprs, *cond) { return; } }
                Op::EnterWarp => self.bc_threads[bti].warp_depth = self.bc_threads[bti].warp_depth.saturating_add(1),
                Op::ExitWarp => self.bc_threads[bti].warp_depth = self.bc_threads[bti].warp_depth.saturating_sub(1),
                Op::StopThisScript => { self.bc_threads[bti].done = true; return; }
                Op::StopOtherScripts => {
                    for (j, t) in self.bc_threads.iter_mut().enumerate() { if j != bti && t.instance_id == inst_id { t.done = true; } }
                    for t in self.threads.iter_mut() { if t.instance_id == inst_id { t.done = true; } }
                }
                Op::StopAll => {
                    for t in self.bc_threads.iter_mut() { t.done = true; }
                    for t in self.threads.iter_mut() { t.done = true; }
                    self.broadcast_queue.clear();
                    return;
                }
                Op::SetX(e) => { let x = self.eval_expr_num(inst_id, exprs, *e) as f32; if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.x = x; } }
                Op::ChangeX(e) => { let dx = self.eval_expr_num(inst_id, exprs, *e) as f32; if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.x += dx; } }
                Op::SetY(e) => { let y = self.eval_expr_num(inst_id, exprs, *e) as f32; if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.y = y; } }
                Op::ChangeY(e) => { let dy = self.eval_expr_num(inst_id, exprs, *e) as f32; if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.y += dy; } }
                Op::GoToXY(ex, ey) => {
                    let (x, y) = (self.eval_expr_num(inst_id, exprs, *ex) as f32, self.eval_expr_num(inst_id, exprs, *ey) as f32);
                    if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.x = x; sp.y = y; }
                }
                Op::MoveSteps(e) => {
                    let steps = self.eval_expr_num(inst_id, exprs, *e) as f32;
                    if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                        let (sin, cos) = (90.0 - sp.direction).to_radians().sin_cos();
                        sp.x += cos * steps; sp.y += sin * steps;
                    }
                }
                Op::SetDirection(e) | Op::PointInDirection(e) => {
                    let d = self.eval_expr_num(inst_id, exprs, *e) as f32;
                    if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.direction = wrap_dir(d); }
                }
                Op::TurnRight(e) => { let d = self.eval_expr_num(inst_id, exprs, *e) as f32; if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.direction = wrap_dir(sp.direction + d); } }
                Op::TurnLeft(e) => { let d = self.eval_expr_num(inst_id, exprs, *e) as f32; if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.direction = wrap_dir(sp.direction - d); } }
                Op::IfOnEdgeBounce => {
                    let res = self.pool.items.get(&inst_id).and_then(|sp| {
                        let hb = physics::effective_hitbox_for_instance(sp);
                        physics::bounce_off_edge(sp.x, sp.y, sp.direction, sp.size_pct, &hb, self.stage_w, self.stage_h)
                    });
                    if let (Some((nx, ny, ndir)), Some(sp)) = (res, self.pool.items.get_mut(&inst_id)) { sp.x = nx; sp.y = ny; sp.direction = ndir; }
                }
                Op::SetGlobalVar(slot, e) => { let v = self.eval_expr_value(inst_id, exprs, *e); self.write_global_var_slot(*slot, v); }
                Op::ChangeGlobalVar(slot, e) => { let dv = self.eval_expr_num(inst_id, exprs, *e); self.change_global_var_slot(*slot, dv); }
                Op::SetLocalVar(slot, e) => { let v = self.eval_expr_value(inst_id, exprs, *e); if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.variables.set_slot(*slot, v); } }
                Op::ChangeLocalVar(slot, e) => { let dv = self.eval_expr_num(inst_id, exprs, *e); if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.variables.change_slot_f64(*slot, dv); } }
                Op::Show => if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.visible = true; },
                Op::Hide => if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.visible = false; },
                Op::SetSize(e) => { let s = (self.eval_expr_num(inst_id, exprs, *e) as f32).max(1.0); if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.size_pct = s; } }
                Op::SwitchCostumeIdx(idx) => if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.current_costume = *idx; },
                Op::SwitchCostumeExpr(e) => {
                    let name = val_to_str(&self.eval_expr_value(inst_id, exprs, *e));
                    if let Some(pos) = self.templates.get(tpl_idx).and_then(|t| t.costumes.iter().position(|c| c.name.eq_ignore_ascii_case(&name))) {
                        if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.current_costume = pos; }
                    }
                }
                Op::NextCostume => {
                    let n = self.templates.get(tpl_idx).map(|t| t.costumes.len()).unwrap_or(0);
                    if n > 0 { if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.current_costume = (sp.current_costume + 1) % n; } }
                }
                Op::SetAlpha(e) => { let a = (self.eval_expr_num(inst_id, exprs, *e) as f32 / 100.0).clamp(0.0, 1.0); if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.alpha = a; } }
                Op::SetScaleXY(ex, ey) => {
                    let (sx, sy) = (self.eval_expr_num(inst_id, exprs, *ex) as f32, self.eval_expr_num(inst_id, exprs, *ey) as f32);
                    if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                        sp.scale_x = if sx.is_finite() { sx } else { 1.0 };
                        sp.scale_y = if sy.is_finite() { sy } else { 1.0 };
                    }
                }
                Op::CreateInstanceIdx { tpl_idx: target_idx, x, y } => {
                    let (px, py) = (self.eval_expr_num(inst_id, exprs, *x) as f32, self.eval_expr_num(inst_id, exprs, *y) as f32);
                    if let Some(tpl_name) = self.templates.get(*target_idx).map(|t| t.name.clone()) { let _ = self.pool.queue_create(tpl_name, px, py); }
                }
                Op::DestroySelf => self.pool.queue_destroy(inst_id),
                Op::MapSet(m, k, v) => {
                    let mv = val_to_str(&self.eval_expr_value(inst_id, exprs, *m));
                    let kv = val_to_str(&self.eval_expr_value(inst_id, exprs, *k));
                    let vv = self.eval_expr_value(inst_id, exprs, *v);
                    self.map_set(&mv, &kv, vv);
                }
                Op::InstanceSetVar { name, target, val } => {
                    let nv = val_to_str(&self.eval_expr_value(inst_id, exprs, *name));
                    let tv = self.eval_expr_value(inst_id, exprs, *target);
                    let vv = self.eval_expr_value(inst_id, exprs, *val);
                    self.exec_instance_set_var_val(inst_id, &tv, &nv, vv);
                }
                Op::RoomGoto(e) => {
                    let target = val_to_str(&self.eval_expr_value(inst_id, exprs, *e));
                    if self.goto_room(&target) { self.bc_threads[bti].done = true; return; }
                }
                Op::RoomRestart => {
                    if self.restart_room() { self.bc_threads[bti].done = true; return; }
                }
                Op::SetAntialiasing(e) => {
                    let raw = self.eval_expr_value(inst_id, exprs, *e);
                    let smooth = crate::vm_visuals::parse_antialiasing_flag(&raw, self.smooth_textures_runtime);
                    self.set_smooth_textures(smooth);
                }
                Op::FallbackBlock { block } => {
                    let b = Arc::clone(block);
                    self.exec_command(inst_id, tpl_idx, &b.opcode, &b.inputs, &b.fields);
                    if self.room_state.pending_room_goto.is_some() { self.bc_threads[bti].done = true; return; }
                }
            }
            self.bc_threads[bti].pc = pc + 1;
        }
    }
}
