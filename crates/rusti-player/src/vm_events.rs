use crate::physics;
use crate::vm::{BroadcastMsg, RustiEngine, ThreadState};
use crate::vm_helpers::field_str;
use serde_json::Value;
use std::collections::HashMap;

const MAX_EVENT_WAIT_DEPTH: u8 = 16;

impl RustiEngine {
    pub(crate) fn exec_event_opcode(
        &mut self,
        ti: usize,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
        next: Option<String>,
    ) -> bool {
        match opcode {
            "event_broadcast" => {
                let msg = self.eval_str_input(inst_id, inputs, "BROADCAST_INPUT");
                if !msg.is_empty() {
                    self.broadcast_queue.push(BroadcastMsg { name: msg, target: None, payload: Value::Null });
                }
                self.threads[ti].current = next;
                true
            }
            "event_broadcast_data" => {
                let msg = self.eval_str_input(inst_id, inputs, "EVENT");
                let data = self.eval_value_input(inst_id, inputs, "DATA");
                if !msg.is_empty() {
                    self.broadcast_queue.push(BroadcastMsg { name: msg, target: None, payload: data });
                }
                self.threads[ti].current = next;
                true
            }
            "event_broadcast_to" => {
                let msg = self.eval_str_input(inst_id, inputs, "EVENT");
                let target = self.eval_str_input(inst_id, inputs, "TARGET");
                let data = self.eval_value_input(inst_id, inputs, "DATA");
                if !msg.is_empty() {
                    self.broadcast_queue.push(BroadcastMsg { name: msg, target: Some(target), payload: data });
                }
                self.threads[ti].current = next;
                true
            }
            "event_broadcastandwait" | "event_broadcast_wait_v2" | "event_broadcast_data_wait" => {
                let key = if inputs.contains_key("EVENT") { "EVENT" } else { "BROADCAST_INPUT" };
                let msg = self.eval_str_input(inst_id, inputs, key);
                let data = if inputs.contains_key("DATA") {
                    self.eval_value_input(inst_id, inputs, "DATA")
                } else {
                    Value::Null
                };
                if !msg.is_empty() {
                    self.run_broadcast_and_wait(inst_id, &msg, None, data);
                }
                self.threads[ti].current = next;
                true
            }
            "event_return" => {
                let val = self.eval_value_input(inst_id, inputs, "VALUE");
                self.threads[ti].event_return = Some(val);
                self.threads[ti].done = true;
                true
            }
            _ => false,
        }
    }

    pub(crate) fn matching_broadcast_starts(&self, tpl_idx: usize, target_msg: &str) -> Vec<(String, String)> {
        let mut starts = Vec::new();
        let Some(tpl) = self.templates.get(tpl_idx) else { return starts };
        for (bid, b) in &tpl.blocks {
            if b.top_level && b.opcode == "event_whenbroadcastreceived" {
                let bmsg = field_str(&b.fields, "BROADCAST_OPTION")
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase();
                if bmsg == target_msg {
                    if let Some(next) = &b.next {
                        starts.push((bid.clone(), next.clone()));
                    }
                }
            }
        }
        starts.sort_by(|a, b| a.0.cmp(&b.0));
        starts
    }

    pub(crate) fn resolve_event_targets(&self, target: Option<&str>) -> Vec<u64> {
        let all = self.pool.sorted_ids();
        let Some(raw) = target.map(str::trim) else { return all };
        if raw.is_empty() || raw == "*" || raw.eq_ignore_ascii_case("todos") || raw.eq_ignore_ascii_case("all") {
            return all;
        }
        if let Ok(parsed) = raw.parse::<f64>() {
            if parsed.is_finite() && parsed >= 1.0 && parsed.fract().abs() < 1e-6 {
                let id = parsed.round() as u64;
                return if self.pool.exists(id) { vec![id] } else { Vec::new() };
            }
        }
        all.into_iter()
            .filter(|id| {
                let inst = &self.pool.items[id];
                inst.template_name.eq_ignore_ascii_case(raw) || inst.has_tag(raw)
            })
            .collect()
    }

    /// Retrocompatible global broadcast without payload.
    pub fn trigger_broadcast(&mut self, msg: &str) {
        self.trigger_broadcast_v2(msg, None, Value::Null);
    }

    /// Queues receiver threads for matching targets with optional payload.
    pub fn trigger_broadcast_v2(&mut self, msg: &str, target: Option<&str>, payload: Value) {
        let target_msg = msg.trim().to_lowercase();
        if target_msg.is_empty() { return; }
        let prog = std::sync::Arc::clone(&self.compiled);
        for id in self.resolve_event_targets(target) {
            let Some(tpl_idx) = self.pool.items.get(&id).map(|i| i.template_idx) else { continue };
            let Some(idxs) = prog.templates.get(tpl_idx).and_then(|t| t.broadcasts.get(&target_msg)) else { continue };
            if idxs.is_empty() { continue; }
            if let Some(inst) = self.pool.items.get_mut(&id) { inst.last_event_data = payload.clone(); }
            if payload.is_null() {
                self.queue_compiled_scripts(id, tpl_idx, idxs);
            } else {
                // Con payload no nulo usamos threads con event_payload por si hay event_received_data.
                for (_, first_block) in self.matching_broadcast_starts(tpl_idx, &target_msg) {
                    self.threads.push(ThreadState {
                        instance_id: id, stack: Vec::new(), current: Some(first_block),
                        done: false, event_payload: payload.clone(), event_return: None,
                    });
                }
            }
        }
    }

    pub(crate) fn drain_broadcast_queue(&mut self) {
        let pending: Vec<BroadcastMsg> = std::mem::take(&mut self.broadcast_queue);
        for msg in pending {
            self.trigger_broadcast_v2(&msg.name, msg.target.as_deref(), msg.payload);
        }
    }

    /// Runs matching receivers immediately before returning to the caller.
    /// Returns the last non-null value passed to `event_return` (or `Value::Null`).
    pub fn trigger_broadcast_and_wait(&mut self, msg: &str, target: Option<&str>, payload: Value) -> Value {
        self.run_broadcast_and_wait(0, msg, target, payload)
    }

    pub(crate) fn run_broadcast_and_wait(
        &mut self,
        caller_inst: u64,
        msg: &str,
        target: Option<&str>,
        payload: Value,
    ) -> Value {
        let target_msg = msg.trim().to_lowercase();
        if target_msg.is_empty() || self.event_depth >= MAX_EVENT_WAIT_DEPTH {
            return Value::Null;
        }
        let mut receivers: Vec<(u64, String)> = Vec::new();
        for id in self.resolve_event_targets(target) {
            let Some(tpl_idx) = self.pool.items.get(&id).map(|i| i.template_idx) else { continue };
            for (_, first_block) in self.matching_broadcast_starts(tpl_idx, &target_msg) {
                receivers.push((id, first_block));
            }
        }
        self.event_depth += 1;
        let mut ret_val: Option<Value> = None;
        for (recv_id, first_block) in receivers {
            if let Some(inst) = self.pool.items.get_mut(&recv_id) {
                inst.last_event_data = payload.clone();
            }
            let ti = self.threads.len();
            self.threads.push(ThreadState {
                instance_id: recv_id,
                stack: Vec::new(),
                current: Some(first_block),
                done: false,
                event_payload: payload.clone(),
                event_return: None,
            });
            self.step_thread(ti);
            if let Some(v) = self.threads.get(ti).and_then(|t| t.event_return.clone()) {
                ret_val = Some(v);
            }
        }
        self.event_depth -= 1;
        let final_ret = ret_val.unwrap_or(Value::Null);
        self.last_event_return = final_ret.clone();
        if caller_inst != 0 {
            if let Some(inst) = self.pool.items.get_mut(&caller_inst) {
                inst.last_event_return = final_ret.clone();
            }
        }
        final_ret
    }

    pub(crate) fn current_event_payload(&self, inst_id: u64) -> Value {
        if !self.active_event_payload.is_null() {
            return self.active_event_payload.clone();
        }
        self.pool
            .items
            .get(&inst_id)
            .map(|i| i.last_event_data.clone())
            .unwrap_or(Value::Null)
    }

    pub fn set_instance_hitbox_enabled(&mut self, inst_id: u64, name: &str, enabled: bool) -> bool {
        let Some(inst) = self.pool.items.get_mut(&inst_id) else { return false };
        let trimmed = name.trim();
        if let Some(nh) = inst.hitboxes.iter_mut().find(|h| h.name.eq_ignore_ascii_case(trimmed)) {
            nh.enabled = enabled;
            return true;
        }
        if physics::is_primary_hitbox_alias(trimmed) {
            inst.hitbox_enabled = enabled;
            return true;
        }
        false
    }

    fn target_matches_world(&self, inst_id: u64, hb_a: physics::HitboxWorld, target: &str) -> bool {
        if target == "_mouse_" || target == "mouse" || target == "puntero del ratón" {
            let b = hb_a.bounds;
            return self.input.mouse_x >= b.left
                && self.input.mouse_x <= b.right
                && self.input.mouse_y >= b.bottom
                && self.input.mouse_y <= b.top;
        }
        for other in self.pool.items.values() {
            if other.id == inst_id || other.is_stage || !other.visible {
                continue;
            }
            if !other.template_name.eq_ignore_ascii_case(target) && !other.has_tag(target) {
                continue;
            }
            let hb_other = physics::effective_hitbox_for_instance(other);
            let others = physics::active_hitboxes_world(
                other.x, other.y, other.size_pct, &hb_other, other.hitbox_enabled, &other.hitboxes,
            );
            if others.iter().any(|(_, _, _, hb_b)| physics::hitboxes_intersect(hb_a, *hb_b)) {
                return true;
            }
        }
        false
    }

    pub(crate) fn is_hitbox_touching_object(&self, inst_id: u64, hb_name: &str, target: &str) -> bool {
        let Some(sp) = self.pool.items.get(&inst_id) else { return false };
        let hb_sp = physics::effective_hitbox_for_instance(sp);
        let Some(hb_a) = physics::named_hitbox_world(
            sp.x, sp.y, sp.size_pct, &hb_sp, sp.hitbox_enabled, &sp.hitboxes, hb_name,
        ) else {
            return false;
        };
        if target == "_edge_" || target == "edge" || target == "borde" {
            let (hw, hh) = (self.stage_w * 0.5, self.stage_h * 0.5);
            let b = hb_a.bounds;
            return b.left <= -hw || b.right >= hw || b.bottom <= -hh || b.top >= hh;
        }
        self.target_matches_world(inst_id, hb_a, target)
    }

    pub(crate) fn is_touching_object_multi(&self, inst_id: u64, target: &str) -> bool {
        let Some(sp) = self.pool.items.get(&inst_id) else { return false };
        let hb_sp = physics::effective_hitbox_for_instance(sp);
        let mine = physics::active_hitboxes_world(
            sp.x, sp.y, sp.size_pct, &hb_sp, sp.hitbox_enabled, &sp.hitboxes,
        );
        if mine.is_empty() { return false; }
        if target == "_edge_" || target == "edge" || target == "borde" {
            let (hw, hh) = (self.stage_w * 0.5, self.stage_h * 0.5);
            return mine.iter().any(|(_, _, _, h)| {
                let b = h.bounds;
                b.left <= -hw || b.right >= hw || b.bottom <= -hh || b.top >= hh
            });
        }
        mine.iter().any(|(_, _, _, h)| self.target_matches_world(inst_id, *h, target))
    }

    /// Dispatches `event_whenkeypressed` hats for keys newly pressed this tick.
    /// Zero-cost early return when no new key was pressed since the previous step.
    pub(crate) fn queue_key_pressed_hats(&mut self) {
        if self.input.keys_down.is_empty()
            || self.input.keys_down.iter().all(|k| self.input.prev_keys_down.contains(k))
        {
            return;
        }
        let mut pending: Vec<(usize, String, String)> = Vec::new();
        for (ti, tpl) in self.templates.iter().enumerate() {
            for (bid, b) in &tpl.blocks {
                if !b.top_level || b.opcode != "event_whenkeypressed" {
                    continue;
                }
                let Some(next) = &b.next else { continue };
                let key = field_str(&b.fields, "KEY_OPTION").unwrap_or_default();
                if !key.is_empty() && self.input.is_key_just_pressed(&key) {
                    pending.push((ti, bid.clone(), next.clone()));
                }
            }
        }
        if pending.is_empty() {
            return;
        }
        pending.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let ids = self.pool.sorted_ids();
        for id in ids {
            let Some(tpl_idx) = self.pool.items.get(&id).map(|i| i.template_idx) else { continue };
            for (pti, _, first_block) in &pending {
                if *pti == tpl_idx {
                    self.threads.push(ThreadState {
                        instance_id: id,
                        stack: Vec::new(),
                        current: Some(first_block.clone()),
                        done: false,
                        event_payload: Value::Null,
                        event_return: None,
                    });
                }
            }
        }
    }
}
