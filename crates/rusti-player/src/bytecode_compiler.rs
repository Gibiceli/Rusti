use crate::bytecode::{
    script_requires_fallback, CompiledProgram, CompiledScript, CompiledTemplate, ExprId, ExprOp, MathOp, Op, ScriptKind, VarSlot, VarTable,
};
use crate::input::normalize_key_name;
use crate::instances::ObjectTemplate;
use crate::project::BlockDef;
use crate::vm_helpers::field_str;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const MAX_EXPR_DEPTH: usize = 64;
enum VarRef { Global(VarSlot), Local(VarSlot) }

pub(super) struct ScriptCompiler<'a> {
    pub(super) tpl: &'a ObjectTemplate,
    all_templates: &'a [ObjectTemplate],
    global_table: &'a VarTable,
    local_table: &'a mut VarTable,
    pub(super) ops: Vec<Op>,
    exprs: Vec<ExprOp>,
    loop_stack: Vec<(usize, Vec<usize>)>,
    max_warp_depth: u16,
}

impl<'a> ScriptCompiler<'a> {
    #[inline] pub(super) fn push_e(&mut self, node: ExprOp) -> ExprId {
        let id = self.exprs.len() as ExprId;
        self.exprs.push(node);
        id
    }

    fn resolve_var(&mut self, name: &str) -> VarRef {
        if self.tpl.variables.contains_key(name) { return VarRef::Local(self.local_table.intern(name)); }
        if let Some(s) = self.global_table.slot_of(name) { return VarRef::Global(s); }
        VarRef::Local(self.local_table.intern(name))
    }

    fn lit_expr(&mut self, raw: &Value, parse_str_num: bool) -> ExprId {
        match raw {
            Value::Number(n) => self.push_e(ExprOp::ConstNum(n.as_f64().unwrap_or(0.0))),
            Value::Bool(b) => self.push_e(ExprOp::ConstBool(*b)),
            Value::String(s) => {
                if parse_str_num {
                    if let Ok(n) = s.trim().parse::<f64>() { if n.is_finite() { return self.push_e(ExprOp::ConstNum(n)); } }
                }
                self.push_e(ExprOp::ConstStr(s.clone()))
            }
            Value::Null => self.push_e(ExprOp::ConstStr(String::new())),
            other => self.push_e(ExprOp::ConstStr(other.to_string())),
        }
    }

    pub(super) fn lit_str(&self, inputs: &HashMap<String, Value>, name: &str) -> Option<String> {
        let payload = inputs.get(name)?.as_array()?.get(1)?;
        if let Some(bid) = payload.as_str() {
            let b = self.tpl.blocks.get(bid)?;
            if !matches!(b.opcode.as_str(), "sensing_keyoptions" | "sensing_touchingobjectmenu" | "looks_costume") { return None; }
            let v = b.fields.values().next()?;
            return v.as_array().and_then(|a| a.first()).unwrap_or(v).as_str().map(str::to_string);
        }
        let lit = payload.as_array()?;
        if lit.len() < 2 || lit[0].as_u64() == Some(12) { return None; }
        Some(match &lit[1] {
            Value::String(s) => s.clone(), Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(), Value::Null => String::new(), o => o.to_string(),
        })
    }

    fn c_in(&mut self, inputs: &HashMap<String, Value>, name: &str, depth: usize, parse_str_num: bool) -> ExprId {
        let Some(arr) = inputs.get(name).and_then(Value::as_array) else {
            return inputs.get(name).map(|v| self.lit_expr(v, parse_str_num)).unwrap_or_else(|| self.push_e(ExprOp::ConstStr(String::new())));
        };
        if arr.len() < 2 { return self.push_e(ExprOp::ConstStr(String::new())); }
        let payload = &arr[1];
        if let Some(bid) = payload.as_str() { return self.c_rep(bid, depth + 1); }
        if let Some(lit) = payload.as_array() {
            if lit.len() >= 2 {
                let tag = lit[0].as_u64().unwrap_or(10);
                if tag == 12 {
                    if let Some(vn) = lit[1].as_str() {
                        return match self.resolve_var(vn) {
                            VarRef::Global(s) => self.push_e(ExprOp::GetGlobalVar(s)),
                            VarRef::Local(s) => self.push_e(ExprOp::GetLocalVar(s)),
                        };
                    }
                }
                return self.lit_expr(&lit[1], parse_str_num || (4..=8).contains(&tag));
            }
        }
        self.lit_expr(payload, parse_str_num)
    }

    #[inline] pub(super) fn c_num(&mut self, ins: &HashMap<String, Value>, name: &str, def: f64, d: usize) -> ExprId {
        if !ins.contains_key(name) { return self.push_e(ExprOp::ConstNum(def)); }
        self.c_in(ins, name, d, true)
    }

    #[inline] pub(super) fn c_val(&mut self, ins: &HashMap<String, Value>, name: &str, d: usize) -> ExprId { self.c_in(ins, name, d, false) }

    fn c_rep(&mut self, bid: &str, d: usize) -> ExprId {
        let Some(b) = self.tpl.blocks.get(bid) else { return self.push_e(ExprOp::ConstNum(0.0)); };
        if d > MAX_EXPR_DEPTH { return self.push_e(Self::fb_expr(b)); }
        let ins = &b.inputs;
        if matches!(
            b.opcode.as_str(),
            "sensing_keyoptions" | "sensing_touchingobjectmenu" | "motion_pointtowards_menu"
                | "looks_costume" | "pmCamera_menu_FOLLOW_TARGETS" | "pmCamera_menu_BINDABLE_TARGETS"
                | "rustiTilemap_menu_LAYERS" | "rustiTilemap_menu_VIS_MODES"
        ) {
            if let Some(v) = b.fields.values().next() {
                let inner = v.as_array().and_then(|a| a.first()).unwrap_or(v);
                return self.push_e(ExprOp::ConstStr(inner.as_str().map(str::to_string).unwrap_or_else(|| inner.to_string())));
            }
        }
        let node = match b.opcode.as_str() {
            "operator_add" => ExprOp::Add(self.c_num(ins, "NUM1", 0.0, d), self.c_num(ins, "NUM2", 0.0, d)),
            "operator_subtract" => ExprOp::Sub(self.c_num(ins, "NUM1", 0.0, d), self.c_num(ins, "NUM2", 0.0, d)),
            "operator_multiply" => ExprOp::Mul(self.c_num(ins, "NUM1", 0.0, d), self.c_num(ins, "NUM2", 0.0, d)),
            "operator_divide" => ExprOp::Div(self.c_num(ins, "NUM1", 0.0, d), self.c_num(ins, "NUM2", 1.0, d)),
            "operator_mod" => ExprOp::Mod(self.c_num(ins, "NUM1", 0.0, d), self.c_num(ins, "NUM2", 1.0, d)),
            "operator_lt" => ExprOp::Lt(self.c_num(ins, "OPERAND1", 0.0, d), self.c_num(ins, "OPERAND2", 0.0, d)),
            "operator_gt" => ExprOp::Gt(self.c_num(ins, "OPERAND1", 0.0, d), self.c_num(ins, "OPERAND2", 0.0, d)),
            "operator_equals" => ExprOp::Eq(self.c_val(ins, "OPERAND1", d), self.c_val(ins, "OPERAND2", d)),
            "operator_and" => ExprOp::And(self.c_val(ins, "OPERAND1", d), self.c_val(ins, "OPERAND2", d)),
            "operator_or" => ExprOp::Or(self.c_val(ins, "OPERAND1", d), self.c_val(ins, "OPERAND2", d)),
            "operator_not" => ExprOp::Not(self.c_val(ins, "OPERAND", d)),
            "operator_random" => ExprOp::Random(self.c_num(ins, "FROM", 1.0, d), self.c_num(ins, "TO", 10.0, d)),
            "operator_round" => ExprOp::Math(MathOp::Round, self.c_num(ins, "NUM", 0.0, d)),
            "operator_mathop" => {
                let op = match field_str(&b.fields, "OPERATOR").unwrap_or_default().as_str() {
                    "abs" => Some(MathOp::Abs), "floor" => Some(MathOp::Floor), "ceiling" => Some(MathOp::Ceiling),
                    "sqrt" => Some(MathOp::Sqrt), "sin" => Some(MathOp::Sin), "cos" => Some(MathOp::Cos),
                    "tan" => Some(MathOp::Tan), "round" => Some(MathOp::Round), _ => None,
                };
                match op {
                    Some(m) => ExprOp::Math(m, self.c_num(ins, "NUM", 0.0, d)),
                    None => Self::fb_expr(b),
                }
            }
            "motion_xposition" => ExprOp::XPos, "motion_yposition" => ExprOp::YPos, "motion_direction" => ExprOp::Direction,
            "looks_size" => ExprOp::Size, "looks_alpha" => ExprOp::Alpha, "looks_scale_x" => ExprOp::ScaleX, "looks_scale_y" => ExprOp::ScaleY,
            "data_variable" => match field_str(&b.fields, "VARIABLE") {
                Some(vn) => match self.resolve_var(&vn) { VarRef::Global(s) => ExprOp::GetGlobalVar(s), VarRef::Local(s) => ExprOp::GetLocalVar(s) },
                None => ExprOp::ConstNum(0.0),
            },
            "sensing_keypressed" => match self.lit_str(ins, "KEY_OPTION") {
                Some(k) => ExprOp::KeyPressedConst(normalize_key_name(&k)),
                None => ExprOp::KeyPressed(self.c_val(ins, "KEY_OPTION", d)),
            },
            "sensing_mousex" => ExprOp::MouseX, "sensing_mousey" => ExprOp::MouseY, "sensing_timer" => ExprOp::Timer,
            "room_current" => ExprOp::RoomCurrent, "room_width" => ExprOp::RoomWidth, "room_height" => ExprOp::RoomHeight,
            "looks_get_antialiasing" => ExprOp::GetAntialiasing,
            "sensing_touchingobject" => match self.lit_str(ins, "TOUCHINGOBJECTMENU") {
                Some(t) if matches!(t.trim().to_lowercase().as_str(), "_edge_" | "edge" | "borde") => ExprOp::TouchingEdge,
                _ => Self::fb_expr(b),
            },
            _ => self.c_ext_rep(b, d).unwrap_or_else(|| Self::fb_expr(b)),
        };
        self.push_e(node)
    }

    fn sub<'b>(b: &'b BlockDef, name: &str) -> Option<&'b str> { b.inputs.get(name)?.as_array()?.get(1)?.as_str() }

    fn c_chain(&mut self, start: Option<&str>, warp: u16, active: &mut HashSet<String>) {
        let mut cur = start.map(str::to_string);
        while let Some(bid) = cur {
            if !active.insert(bid.clone()) { break; }
            let Some(b) = self.tpl.blocks.get(&bid) else { active.remove(&bid); break; };
            self.c_stmt(b, warp, active);
            let next = b.next.clone();
            active.remove(&bid);
            cur = next;
        }
    }

    fn c_stmt(&mut self, b: &BlockDef, warp: u16, active: &mut HashSet<String>) {
        let ins = &b.inputs;
        match b.opcode.as_str() {
            "control_forever" => {
                let lp = self.ops.len(); self.loop_stack.push((lp, Vec::new()));
                self.c_chain(Self::sub(b, "SUBSTACK"), warp, active);
                let (_, breaks) = self.loop_stack.pop().unwrap_or_default();
                if warp == 0 { self.ops.push(Op::Yield); }
                self.ops.push(Op::Jump(lp));
                let end_pc = self.ops.len();
                for bp in breaks { if let Op::Jump(t) = &mut self.ops[bp] { *t = end_pc; } }
            }
            "control_while" | "control_repeat_until" => {
                let is_until = b.opcode == "control_repeat_until";
                let head_pc = self.ops.len();
                let raw_c = if ins.contains_key("CONDITION") { self.c_val(ins, "CONDITION", 0) } else { self.push_e(ExprOp::ConstBool(is_until)) };
                let cond = if is_until { self.push_e(ExprOp::Not(raw_c)) } else { raw_c };
                let jf = self.ops.len(); self.ops.push(Op::JumpIfFalse(cond, 0));
                self.loop_stack.push((head_pc, Vec::new()));
                self.c_chain(Self::sub(b, "SUBSTACK"), warp, active);
                let (_, breaks) = self.loop_stack.pop().unwrap_or_default();
                if warp == 0 { self.ops.push(Op::Yield); }
                self.ops.push(Op::Jump(head_pc));
                let end_pc = self.ops.len();
                if let Op::JumpIfFalse(_, t) = &mut self.ops[jf] { *t = end_pc; }
                for bp in breaks { if let Op::Jump(t) = &mut self.ops[bp] { *t = end_pc; } }
            }
            "control_break" => if let Some((_, breaks)) = self.loop_stack.last_mut() { let jp = self.ops.len(); self.ops.push(Op::Jump(0)); breaks.push(jp); },
            "control_continue" => if let Some(hp) = self.loop_stack.last().map(|x| x.0) { if warp == 0 { self.ops.push(Op::Yield); } self.ops.push(Op::Jump(hp)); },
            "control_repeat" => {
                let count = self.c_num(ins, "TIMES", 0.0, 0);
                let init_pc = self.ops.len(); self.ops.push(Op::RepeatInit { count, end_pc: 0 });
                let body_pc = self.ops.len(); self.c_chain(Self::sub(b, "SUBSTACK"), warp, active);
                self.ops.push(Op::RepeatNext { body_pc, yield_in_loop: warp == 0 });
                let end_pc = self.ops.len(); if let Op::RepeatInit { end_pc: s, .. } = &mut self.ops[init_pc] { *s = end_pc; }
            }
            "control_if" => {
                let cond = self.c_val(ins, "CONDITION", 0);
                let jp = self.ops.len(); self.ops.push(Op::JumpIfFalse(cond, 0));
                self.c_chain(Self::sub(b, "SUBSTACK"), warp, active);
                let end_pc = self.ops.len(); if let Op::JumpIfFalse(_, t) = &mut self.ops[jp] { *t = end_pc; }
            }
            "control_if_else" => {
                let cond = self.c_val(ins, "CONDITION", 0);
                let jf = self.ops.len(); self.ops.push(Op::JumpIfFalse(cond, 0));
                self.c_chain(Self::sub(b, "SUBSTACK"), warp, active);
                let je = self.ops.len(); self.ops.push(Op::Jump(0));
                let else_pc = self.ops.len(); if let Op::JumpIfFalse(_, t) = &mut self.ops[jf] { *t = else_pc; }
                self.c_chain(Self::sub(b, "SUBSTACK2"), warp, active);
                let end_pc = self.ops.len(); if let Op::Jump(t) = &mut self.ops[je] { *t = end_pc; }
            }
            "control_all_at_once" => {
                let nw = warp.saturating_add(1); self.max_warp_depth = self.max_warp_depth.max(nw);
                self.ops.push(Op::EnterWarp); self.c_chain(Self::sub(b, "SUBSTACK"), nw, active); self.ops.push(Op::ExitWarp);
            }
            "control_wait" => { let e = self.c_num(ins, "DURATION", 0.0, 0); self.ops.push(Op::Wait(e)); }
            "control_wait_until" => { let e = self.c_val(ins, "CONDITION", 0); self.ops.push(Op::WaitUntil(e)); }
            "control_stop" => {
                let opt = field_str(&b.fields, "STOP_OPTION").unwrap_or_default().to_lowercase();
                self.ops.push(match opt.as_str() {
                    "this script" | "este programa" | "este script" => Op::StopThisScript,
                    "other scripts in sprite" | "otros programas en el objeto" | "otros scripts" => Op::StopOtherScripts, _ => Op::StopAll,
                });
            }
            "motion_setx" => { let e = self.c_num(ins, "X", 0.0, 0); self.ops.push(Op::SetX(e)); }
            "motion_changexby" => { let e = self.c_num(ins, "DX", 0.0, 0); self.ops.push(Op::ChangeX(e)); }
            "motion_sety" => { let e = self.c_num(ins, "Y", 0.0, 0); self.ops.push(Op::SetY(e)); }
            "motion_changeyby" => { let e = self.c_num(ins, "DY", 0.0, 0); self.ops.push(Op::ChangeY(e)); }
            "motion_gotoxy" => { let (x, y) = (self.c_num(ins, "X", 0.0, 0), self.c_num(ins, "Y", 0.0, 0)); self.ops.push(Op::GoToXY(x, y)); }
            "motion_movesteps" => { let e = self.c_num(ins, "STEPS", 0.0, 0); self.ops.push(Op::MoveSteps(e)); }
            "motion_pointindirection" => { let e = self.c_num(ins, "DIRECTION", 90.0, 0); self.ops.push(Op::PointInDirection(e)); }
            "motion_turnright" => { let e = self.c_num(ins, "DEGREES", 0.0, 0); self.ops.push(Op::TurnRight(e)); }
            "motion_turnleft" => { let e = self.c_num(ins, "DEGREES", 0.0, 0); self.ops.push(Op::TurnLeft(e)); }
            "motion_ifonedgebounce" => self.ops.push(Op::IfOnEdgeBounce),
            "data_setvariableto" => if let Some(vn) = field_str(&b.fields, "VARIABLE") {
                let v = self.c_val(ins, "VALUE", 0);
                let op = match self.resolve_var(&vn) { VarRef::Global(s) => Op::SetGlobalVar(s, v), VarRef::Local(s) => Op::SetLocalVar(s, v) };
                self.ops.push(op);
            },
            "data_changevariableby" => if let Some(vn) = field_str(&b.fields, "VARIABLE") {
                let dv = self.c_num(ins, "VALUE", 0.0, 0);
                let op = match self.resolve_var(&vn) { VarRef::Global(s) => Op::ChangeGlobalVar(s, dv), VarRef::Local(s) => Op::ChangeLocalVar(s, dv) };
                self.ops.push(op);
            },
            "looks_show" => self.ops.push(Op::Show),
            "looks_hide" => self.ops.push(Op::Hide),
            "looks_setsizeto" => { let e = self.c_num(ins, "SIZE", 100.0, 0); self.ops.push(Op::SetSize(e)); }
            "looks_nextcostume" => self.ops.push(Op::NextCostume),
            "looks_switchcostumeto" => {
                if let Some(pos) = self.lit_str(ins, "COSTUME").and_then(|c| self.tpl.costumes.iter().position(|x| x.name.eq_ignore_ascii_case(&c))) {
                    self.ops.push(Op::SwitchCostumeIdx(pos));
                } else { let e = self.c_val(ins, "COSTUME", 0); self.ops.push(Op::SwitchCostumeExpr(e)); }
            }
            "looks_set_alpha" => { let e = self.c_num(ins, "ALPHA", 100.0, 0); self.ops.push(Op::SetAlpha(e)); }
            "looks_set_scale_xy" => { let (sx, sy) = (self.c_num(ins, "SCALE_X", 1.0, 0), self.c_num(ins, "SCALE_Y", 1.0, 0)); self.ops.push(Op::SetScaleXY(sx, sy)); }
            "instance_create" => {
                if let Some(ti) = self.lit_str(ins, "OBJECT").and_then(|o| { let t = o.trim(); self.all_templates.iter().position(|x| x.name.eq_ignore_ascii_case(t)) }) {
                    let (x, y) = (self.c_num(ins, "X", 0.0, 0), self.c_num(ins, "Y", 0.0, 0));
                    self.ops.push(Op::CreateInstanceIdx { tpl_idx: ti, x, y });
                } else { self.ops.push(Self::fb_op(b)); }
            }
            "instance_destroy" => {
                let is_self = !ins.contains_key("ID") || self.lit_str(ins, "ID").is_some_and(|s| matches!(s.trim().to_lowercase().as_str(), "" | "esta" | "self" | "_myself_"));
                self.ops.push(if is_self { Op::DestroySelf } else { Self::fb_op(b) });
            }
            "room_goto" => { let e = self.c_val(ins, "ROOM", 0); self.ops.push(Op::RoomGoto(e)); }
            "room_restart" => self.ops.push(Op::RoomRestart),
            "looks_set_antialiasing" => { let e = self.c_val(ins, "MODE", 0); self.ops.push(Op::SetAntialiasing(e)); }
            _ => if !self.c_ext_stmt(b) { self.ops.push(Self::fb_op(b)); },
        }
    }
}

/// Compila todos los scripts de todas las plantillas en bytecode en < 1 ms.
pub fn compile_program(templates: &[ObjectTemplate], extra_globals: &[String], generation: u64) -> CompiledProgram {
    let mut g_names: Vec<String> = templates.iter().filter(|t| t.is_stage).flat_map(|t| t.variables.keys().cloned()).collect();
    g_names.extend(extra_globals.iter().cloned());
    g_names.sort(); g_names.dedup();
    let mut gt = VarTable::new();
    for n in &g_names { gt.intern(n); }
    let global_table = Arc::new(gt);
    let (mut out_tpls, mut has_step, mut has_gui) = (Vec::with_capacity(templates.len()), false, false);

    for tpl in templates {
        let mut lt = if tpl.is_stage { (*global_table).clone() } else {
            let mut t = VarTable::new();
            let mut ln: Vec<&str> = tpl.variables.keys().map(String::as_str).collect();
            ln.sort_unstable();
            for n in ln { t.intern(n); }
            t
        };
        let mut hats: Vec<(&str, &str, ScriptKind)> = Vec::new();
        for (id, b) in &tpl.blocks {
            if !b.top_level { continue; }
            let Some(next) = b.next.as_deref() else { continue };
            let kind = match b.opcode.as_str() {
                "event_whenflagclicked" => ScriptKind::GreenFlag, "event_on_create" => ScriptKind::OnCreate,
                "event_on_step" => ScriptKind::OnStep, "event_on_destroy" => ScriptKind::OnDestroy,
                "event_on_draw_gui" => ScriptKind::OnDrawGui,
                "event_whenbroadcastreceived" => {
                    let m = field_str(&b.fields, "BROADCAST_OPTION").unwrap_or_default().trim().to_lowercase();
                    if m.is_empty() { continue; }
                    ScriptKind::Broadcast(m)
                }
                _ => continue,
            };
            hats.push((id.as_str(), next, kind));
        }
        hats.sort_by(|a, b| a.0.cmp(b.0));
        let mut ct = CompiledTemplate::default();
        for (hat_id, first_id, kind) in hats {
            let script = if script_requires_fallback(&tpl.blocks, first_id) {
                CompiledScript { hat_id: hat_id.to_string(), first_block_id: first_id.to_string(), kind: kind.clone(), ops: Vec::new(), exprs: Vec::new(), fallback_only: true, max_warp_depth: 0 }
            } else {
                let mut sc = ScriptCompiler { tpl, all_templates: templates, global_table: &global_table, local_table: &mut lt, ops: Vec::new(), exprs: Vec::new(), loop_stack: Vec::new(), max_warp_depth: 0 };
                let mut active = HashSet::new();
                sc.c_chain(Some(first_id), 0, &mut active);
                CompiledScript { hat_id: hat_id.to_string(), first_block_id: first_id.to_string(), kind: kind.clone(), ops: sc.ops, exprs: sc.exprs, fallback_only: false, max_warp_depth: sc.max_warp_depth }
            };
            let idx = ct.scripts.len();
            match &kind {
                ScriptKind::GreenFlag => ct.green_flag.push(idx), ScriptKind::OnCreate => ct.on_create.push(idx),
                ScriptKind::OnStep => { has_step = true; ct.on_step.push(idx); }
                ScriptKind::OnDestroy => ct.on_destroy.push(idx),
                ScriptKind::OnDrawGui => { has_gui = true; ct.on_draw_gui.push(idx); }
                ScriptKind::Broadcast(m) => ct.broadcasts.entry(m.clone()).or_default().push(idx),
            }
            ct.scripts.push(script);
        }
        ct.local_table = if tpl.is_stage { Arc::clone(&global_table) } else { Arc::new(lt) };
        out_tpls.push(ct);
    }
    CompiledProgram { global_table, templates: out_tpls, has_any_on_step: has_step, has_any_draw_gui: has_gui, generation }
}
