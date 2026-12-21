use crate::project::BlockDef;
use crate::vm::{Frame, RustiEngine, MAX_LOOP_ITERS_PER_TICK};
use crate::vm_helpers::{field_str, input_block_id, val_equals};
use serde_json::Value;
use std::collections::HashMap;

pub(crate) enum ControlFlow {
    Continue,
    Yield,
    NotControl,
}

impl RustiEngine {
    pub(crate) fn is_in_all_at_once(&self, ti: usize) -> bool {
        self.threads
            .get(ti)
            .is_some_and(|t| t.stack.iter().any(|f| matches!(f, Frame::AllAtOnce | Frame::Proc { warp: true, .. })))
    }

    pub(crate) fn eval_control_cond(
        &mut self,
        inst_id: u64,
        tpl_idx: usize,
        block_id: &str,
        empty_default: bool,
    ) -> bool {
        let Some(inputs) = self
            .templates
            .get(tpl_idx)
            .and_then(|t| t.blocks.get(block_id))
            .map(|b| b.inputs.clone())
        else {
            return empty_default;
        };
        if !inputs.contains_key("CONDITION") {
            return empty_default;
        }
        self.eval_bool_input(inst_id, &inputs, "CONDITION")
    }

    /// Maneja el cierre de iteración cuando `current == None`.
    /// Devuelve `true` para ceder el tick (`return`), `false` para seguir (`continue`).
    pub(crate) fn handle_popped_frame(
        &mut self,
        ti: usize,
        inst_id: u64,
        tpl_idx: usize,
        frame: Frame,
        in_aao: bool,
        loop_iters: &mut usize,
    ) -> bool {
        match frame {
            Frame::Chain { next_block } | Frame::Proc { next_block, .. } => {
                self.threads[ti].current = next_block;
                false
            }
            Frame::Switch | Frame::AllAtOnce | Frame::Wait { .. } | Frame::WaitUntil { .. } => false,
            Frame::Forever { body_start } => {
                self.threads[ti].stack.push(Frame::Forever { body_start: body_start.clone() });
                self.threads[ti].current = Some(body_start);
                self.yield_or_continue_loop(in_aao, loop_iters)
            }
            Frame::Repeat { body_start, remaining } => {
                if remaining > 1 {
                    self.threads[ti].stack.push(Frame::Repeat { body_start: body_start.clone(), remaining: remaining - 1 });
                    self.threads[ti].current = Some(body_start);
                    return self.yield_or_continue_loop(in_aao, loop_iters);
                }
                false
            }
            Frame::RepeatUntil { body_start, control_block } => {
                if !self.eval_control_cond(inst_id, tpl_idx, &control_block, true) {
                    self.threads[ti].stack.push(Frame::RepeatUntil { body_start: body_start.clone(), control_block });
                    self.threads[ti].current = Some(body_start);
                    return self.yield_or_continue_loop(in_aao, loop_iters);
                }
                false
            }
            Frame::While { body_start, control_block } => {
                if self.eval_control_cond(inst_id, tpl_idx, &control_block, false) {
                    self.threads[ti].stack.push(Frame::While { body_start: body_start.clone(), control_block });
                    self.threads[ti].current = Some(body_start);
                    return self.yield_or_continue_loop(in_aao, loop_iters);
                }
                false
            }
            Frame::For { body_start, var_name, current, end, step } => {
                let next_val = current + step;
                let keep_going = if step > 0.0 { next_val <= end + 1e-5 } else { next_val >= end - 1e-5 };
                if keep_going {
                    self.threads[ti].stack.push(Frame::For { body_start: body_start.clone(), var_name, current: next_val, end, step });
                    self.threads[ti].current = Some(body_start);
                    return self.yield_or_continue_loop(in_aao, loop_iters);
                }
                false
            }
        }
    }

    fn yield_or_continue_loop(&self, in_aao: bool, loop_iters: &mut usize) -> bool {
        if in_aao {
            *loop_iters += 1;
            *loop_iters >= MAX_LOOP_ITERS_PER_TICK
        } else {
            true
        }
    }

    pub(crate) fn exec_control_opcode(
        &mut self,
        ti: usize,
        inst_id: u64,
        tpl_idx: usize,
        block_id: &str,
        block: &BlockDef,
    ) -> ControlFlow {
        let next = block.next.clone();
        match block.opcode.as_str() {
            "control_forever" => {
                if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                    self.threads[ti].stack.push(Frame::Forever { body_start: body.clone() });
                    self.threads[ti].current = Some(body);
                }
                ControlFlow::Continue
            }
            "control_repeat" => {
                let times = self.eval_num_input(inst_id, &block.inputs, "TIMES", 0.0).round() as i64;
                if let Some(n) = next { self.threads[ti].stack.push(Frame::Chain { next_block: Some(n) }); }
                if times > 0 {
                    if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                        self.threads[ti].stack.push(Frame::Repeat { body_start: body.clone(), remaining: times });
                        self.threads[ti].current = Some(body);
                    }
                }
                ControlFlow::Continue
            }
            "control_repeat_until" => {
                if let Some(n) = next { self.threads[ti].stack.push(Frame::Chain { next_block: Some(n) }); }
                if !self.eval_control_cond(inst_id, tpl_idx, block_id, true) {
                    if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                        self.threads[ti].stack.push(Frame::RepeatUntil { body_start: body.clone(), control_block: block_id.to_string() });
                        self.threads[ti].current = Some(body);
                    }
                }
                ControlFlow::Continue
            }
            "control_while" => {
                if let Some(n) = next { self.threads[ti].stack.push(Frame::Chain { next_block: Some(n) }); }
                if self.eval_control_cond(inst_id, tpl_idx, block_id, false) {
                    if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                        self.threads[ti].stack.push(Frame::While { body_start: body.clone(), control_block: block_id.to_string() });
                        self.threads[ti].current = Some(body);
                    }
                }
                ControlFlow::Continue
            }
            "control_for" => {
                let raw_var = field_str(&block.fields, "VAR")
                    .unwrap_or_else(|| self.eval_str_input(inst_id, &block.inputs, "VAR"));
                let var_name = if raw_var.trim().is_empty() { "i".to_string() } else { raw_var.trim().to_string() };
                let start = self.eval_num_input(inst_id, &block.inputs, "FROM", 1.0);
                let end = self.eval_num_input(inst_id, &block.inputs, "TO", 10.0);
                let step = if start <= end { 1.0 } else { -1.0 };
                if let Some(n) = next { self.threads[ti].stack.push(Frame::Chain { next_block: Some(n) }); }
                if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                    self.threads[ti].stack.push(Frame::For { body_start: body.clone(), var_name, current: start, end, step });
                    self.threads[ti].current = Some(body);
                }
                ControlFlow::Continue
            }
            "control_if" => {
                let body = if self.eval_bool_input(inst_id, &block.inputs, "CONDITION") {
                    input_block_id(&block.inputs, "SUBSTACK")
                } else {
                    None
                };
                self.enter_branch(ti, body, next, false);
                ControlFlow::Continue
            }
            "control_if_else" => {
                let chosen = if self.eval_bool_input(inst_id, &block.inputs, "CONDITION") {
                    input_block_id(&block.inputs, "SUBSTACK")
                } else {
                    input_block_id(&block.inputs, "SUBSTACK2")
                };
                self.enter_branch(ti, chosen, next, false);
                ControlFlow::Continue
            }
            "control_if_else_if" => {
                let (mut chosen, mut matched) = (None, false);
                if self.eval_bool_input(inst_id, &block.inputs, "CONDITION") {
                    chosen = input_block_id(&block.inputs, "SUBSTACK");
                    matched = true;
                } else {
                    for idx in indexed_input_nums(&block.inputs, "CONDITION_") {
                        if self.eval_bool_input(inst_id, &block.inputs, &format!("CONDITION_{}", idx)) {
                            chosen = input_block_id(&block.inputs, &format!("SUBSTACK_{}", idx));
                            matched = true;
                            break;
                        }
                    }
                }
                if !matched && has_else_branch(block) {
                    chosen = input_block_id(&block.inputs, "SUBSTACK_ELSE");
                }
                self.enter_branch(ti, chosen, next, false);
                ControlFlow::Continue
            }
            "control_switch" => {
                let target = self.eval_value_input(inst_id, &block.inputs, "VALUE");
                let (mut chosen, mut matched) = (None, false);
                for idx in indexed_input_nums(&block.inputs, "CASE_") {
                    let case_val = self.eval_value_input(inst_id, &block.inputs, &format!("CASE_{}", idx));
                    if val_equals(&target, &case_val) {
                        chosen = input_block_id(&block.inputs, &format!("SUBSTACK_{}", idx));
                        matched = true;
                        break;
                    }
                }
                if !matched {
                    chosen = input_block_id(&block.inputs, "SUBSTACK_DEFAULT");
                }
                self.enter_branch(ti, chosen, next, true);
                ControlFlow::Continue
            }
            "control_all_at_once" => {
                if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                    self.threads[ti].stack.push(Frame::Chain { next_block: next });
                    self.threads[ti].stack.push(Frame::AllAtOnce);
                    self.threads[ti].current = Some(body);
                } else {
                    self.threads[ti].current = next;
                }
                ControlFlow::Continue
            }
            "control_wait" => {
                let secs = self.eval_num_input(inst_id, &block.inputs, "DURATION", 0.0).max(0.0);
                self.threads[ti].current = next;
                if secs > 0.0 {
                    self.threads[ti].stack.push(Frame::Wait { remaining: secs });
                    return ControlFlow::Yield;
                }
                ControlFlow::Continue
            }
            "control_wait_until" => {
                self.threads[ti].current = next;
                if !self.eval_control_cond(inst_id, tpl_idx, block_id, false) {
                    self.threads[ti].stack.push(Frame::WaitUntil { control_block: block_id.to_string() });
                    return ControlFlow::Yield;
                }
                ControlFlow::Continue
            }
            "control_break" => {
                let target = self.threads[ti].stack.iter().rev().enumerate()
                    .take_while(|(_, f)| !matches!(f, Frame::Proc { .. }))
                    .find(|(_, f)| is_breakable_frame(f))
                    .map(|(rev_i, _)| self.threads[ti].stack.len() - 1 - rev_i);
                if let Some(idx) = target {
                    self.threads[ti].stack.truncate(idx);
                    self.threads[ti].current = None;
                    ControlFlow::Continue
                } else if self.threads[ti].stack.iter().any(|f| matches!(f, Frame::Proc { .. })) {
                    self.threads[ti].current = next;
                    ControlFlow::Continue
                } else {
                    self.threads[ti].done = true;
                    ControlFlow::Yield
                }
            }
            "control_continue" => {
                let target = self.threads[ti].stack.iter().rev().enumerate()
                    .take_while(|(_, f)| !matches!(f, Frame::Proc { .. }))
                    .find(|(_, f)| is_loop_frame(f))
                    .map(|(rev_i, _)| self.threads[ti].stack.len() - 1 - rev_i);
                if let Some(idx) = target {
                    self.threads[ti].stack.truncate(idx + 1);
                    self.threads[ti].current = None;
                } else {
                    self.threads[ti].current = next;
                }
                ControlFlow::Continue
            }
            "control_stop" => {
                let opt = field_str(&block.fields, "STOP_OPTION").unwrap_or_else(|| "this script".to_string());
                if opt.contains("all") {
                    for t in &mut self.threads { t.done = true; }
                } else {
                    self.threads[ti].done = true;
                }
                ControlFlow::Yield
            }
            _ => ControlFlow::NotControl,
        }
    }

    fn enter_branch(&mut self, ti: usize, body: Option<String>, next: Option<String>, is_switch: bool) {
        if let Some(b) = body {
            self.threads[ti].stack.push(Frame::Chain { next_block: next });
            if is_switch { self.threads[ti].stack.push(Frame::Switch); }
            self.threads[ti].current = Some(b);
        } else {
            self.threads[ti].current = next;
        }
    }
}

fn is_loop_frame(frame: &Frame) -> bool {
    matches!(frame, Frame::Forever { .. } | Frame::Repeat { .. } | Frame::RepeatUntil { .. } | Frame::While { .. } | Frame::For { .. })
}

fn is_breakable_frame(frame: &Frame) -> bool {
    is_loop_frame(frame) || matches!(frame, Frame::Switch)
}

fn has_else_branch(block: &BlockDef) -> bool {
    match field_str(&block.fields, "HAS_ELSE") {
        Some(s) => !s.eq_ignore_ascii_case("false") && s != "0",
        None => true,
    }
}

fn indexed_input_nums(inputs: &HashMap<String, Value>, prefix: &str) -> Vec<usize> {
    let mut nums: Vec<usize> = inputs.keys().filter_map(|k| k.strip_prefix(prefix)?.parse::<usize>().ok()).collect();
    nums.sort_unstable();
    nums.dedup();
    nums
}
