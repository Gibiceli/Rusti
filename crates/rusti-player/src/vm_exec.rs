use crate::physics;
use crate::vm::{Frame, RustiEngine, MAX_OPS_PER_TICK};
use crate::vm_helpers::{field_str, input_block_id, wrap_dir};
use serde_json::{json, Value};
use std::collections::HashMap;

impl RustiEngine {
    pub(crate) fn step_thread(&mut self, ti: usize) {
        let inst_id = self.threads[ti].instance_id;
        let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else {
            self.threads[ti].done = true;
            return;
        };
        let saved_payload = std::mem::replace(
            &mut self.active_event_payload,
            self.threads[ti].event_payload.clone(),
        );
        self.step_thread_inner(ti, inst_id, tpl_idx);
        self.active_event_payload = saved_payload;
    }

    fn step_thread_inner(&mut self, ti: usize, inst_id: u64, tpl_idx: usize) {
        let mut ops = 0usize;

        while ops < MAX_OPS_PER_TICK {
            if !self.pool.exists(inst_id) {
                self.threads[ti].done = true;
                return;
            }
            if let Some(Frame::Wait { remaining: rem }) = self.threads[ti].stack.last_mut() {
                *rem -= self.dt;
                if *rem > 0.0 {
                    return;
                }
                self.threads[ti].stack.pop();
                continue;
            }

            let Some(block_id) = self.threads[ti].current.take() else {
                match self.threads[ti].stack.pop() {
                    Some(Frame::Chain { next_block }) => {
                        self.threads[ti].current = next_block;
                        continue;
                    }
                    Some(Frame::Forever { body_start }) => {
                        self.threads[ti].stack.push(Frame::Forever { body_start: body_start.clone() });
                        self.threads[ti].current = Some(body_start);
                        return;
                    }
                    Some(Frame::Repeat { body_start, remaining }) => {
                        if remaining > 1 {
                            self.threads[ti].stack.push(Frame::Repeat {
                                body_start: body_start.clone(),
                                remaining: remaining - 1,
                            });
                            self.threads[ti].current = Some(body_start);
                            return;
                        }
                        continue;
                    }
                    Some(Frame::RepeatUntil { body_start, condition_block }) => {
                        if !self.eval_bool_block(inst_id, &condition_block) {
                            self.threads[ti].stack.push(Frame::RepeatUntil {
                                body_start: body_start.clone(),
                                condition_block,
                            });
                            self.threads[ti].current = Some(body_start);
                            return;
                        }
                        continue;
                    }
                    Some(Frame::Wait { .. }) => continue,
                    None => {
                        self.threads[ti].done = true;
                        return;
                    }
                }
            };

            let Some(block) = self.templates.get(tpl_idx).and_then(|t| t.blocks.get(&block_id)).cloned()
            else {
                continue;
            };
            ops += 1;

            match block.opcode.as_str() {
                "control_forever" => {
                    if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                        self.threads[ti].stack.push(Frame::Forever { body_start: body.clone() });
                        self.threads[ti].current = Some(body);
                    }
                }
                "control_repeat" => {
                    let times = self.eval_num_input(inst_id, &block.inputs, "TIMES", 0.0).round() as i64;
                    if let Some(next) = block.next {
                        self.threads[ti].stack.push(Frame::Chain { next_block: Some(next) });
                    }
                    if times > 0 {
                        if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                            self.threads[ti].stack.push(Frame::Repeat { body_start: body.clone(), remaining: times });
                            self.threads[ti].current = Some(body);
                        }
                    }
                }
                "control_repeat_until" => {
                    if let Some(next) = block.next {
                        self.threads[ti].stack.push(Frame::Chain { next_block: Some(next) });
                    }
                    let cond_block = input_block_id(&block.inputs, "CONDITION");
                    let cond = cond_block.as_deref().map(|cid| self.eval_bool_block(inst_id, cid)).unwrap_or(true);
                    if !cond {
                        if let (Some(body), Some(cid)) = (input_block_id(&block.inputs, "SUBSTACK"), cond_block) {
                            self.threads[ti].stack.push(Frame::RepeatUntil { body_start: body.clone(), condition_block: cid });
                            self.threads[ti].current = Some(body);
                        }
                    }
                }
                "control_if" => {
                    let cond = self.eval_bool_input(inst_id, &block.inputs, "CONDITION");
                    if cond {
                        if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                            self.threads[ti].stack.push(Frame::Chain { next_block: block.next });
                            self.threads[ti].current = Some(body);
                        } else {
                            self.threads[ti].current = block.next;
                        }
                    } else {
                        self.threads[ti].current = block.next;
                    }
                }
                "control_if_else" => {
                    let cond = self.eval_bool_input(inst_id, &block.inputs, "CONDITION");
                    let chosen = if cond {
                        input_block_id(&block.inputs, "SUBSTACK")
                    } else {
                        input_block_id(&block.inputs, "SUBSTACK2")
                    };
                    if let Some(body) = chosen {
                        self.threads[ti].stack.push(Frame::Chain { next_block: block.next });
                        self.threads[ti].current = Some(body);
                    } else {
                        self.threads[ti].current = block.next;
                    }
                }
                "control_wait" => {
                    let secs = self.eval_num_input(inst_id, &block.inputs, "DURATION", 0.0).max(0.0);
                    self.threads[ti].current = block.next;
                    if secs > 0.0 {
                        self.threads[ti].stack.push(Frame::Wait { remaining: secs });
                        return;
                    }
                }
                "control_stop" => {
                    let opt = field_str(&block.fields, "STOP_OPTION").unwrap_or_else(|| "this script".to_string());
                    if opt.contains("all") {
                        for t in &mut self.threads {
                            t.done = true;
                        }
                        return;
                    }
                    self.threads[ti].done = true;
                    return;
                }
                "event_broadcast" | "event_broadcast_data" | "event_broadcast_to"
                | "event_broadcastandwait" | "event_broadcast_wait_v2" | "event_broadcast_data_wait" => {
                    self.exec_event_opcode(ti, inst_id, &block.opcode, &block.inputs, block.next);
                }
                "event_return" => {
                    self.exec_event_opcode(ti, inst_id, &block.opcode, &block.inputs, None);
                    return;
                }
                _ => {
                    self.exec_command(inst_id, tpl_idx, &block.opcode, &block.inputs, &block.fields);
                    self.threads[ti].current = block.next;
                }
            }
        }
    }

    pub(crate) fn exec_command(
        &mut self,
        inst_id: u64,
        tpl_idx: usize,
        opcode: &str,
        inputs: &HashMap<String, Value>,
        fields: &HashMap<String, Value>,
    ) {
        match opcode {
            // === Motion ===
            "motion_movesteps" => {
                let steps = self.eval_num_input(inst_id, inputs, "STEPS", 0.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    let rad = (90.0 - sp.direction).to_radians();
                    sp.x += rad.cos() * steps;
                    sp.y += rad.sin() * steps;
                }
            }
            "motion_turnright" => {
                let deg = self.eval_num_input(inst_id, inputs, "DEGREES", 0.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.direction = wrap_dir(sp.direction + deg);
                }
            }
            "motion_turnleft" => {
                let deg = self.eval_num_input(inst_id, inputs, "DEGREES", 0.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.direction = wrap_dir(sp.direction - deg);
                }
            }
            "motion_gotoxy" => {
                let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.x = x;
                    sp.y = y;
                }
            }
            "motion_changexby" => {
                let dx = self.eval_num_input(inst_id, inputs, "DX", 0.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.x += dx; }
            }
            "motion_setx" => {
                let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.x = x; }
            }
            "motion_changeyby" => {
                let dy = self.eval_num_input(inst_id, inputs, "DY", 0.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.y += dy; }
            }
            "motion_sety" => {
                let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.y = y; }
            }
            "motion_pointindirection" => {
                let dir = self.eval_num_input(inst_id, inputs, "DIRECTION", 90.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.direction = wrap_dir(dir); }
            }
            "motion_ifonedgebounce" => {
                let res = self.pool.items.get(&inst_id).and_then(|sp| {
                    physics::bounce_off_edge(sp.x, sp.y, sp.direction, sp.size_pct, &sp.hitbox, self.stage_w, self.stage_h)
                });
                if let (Some((nx, ny, ndir)), Some(sp)) = (res, self.pool.items.get_mut(&inst_id)) {
                    sp.x = nx;
                    sp.y = ny;
                    sp.direction = ndir;
                }
            }

            // === Looks ===
            "looks_show" => if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.visible = true; },
            "looks_hide" => if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.visible = false; },
            "looks_setsizeto" => {
                let s = self.eval_num_input(inst_id, inputs, "SIZE", 100.0).max(1.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.size_pct = s; }
            }
            "looks_changesizeby" => {
                let ds = self.eval_num_input(inst_id, inputs, "CHANGE", 0.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.size_pct = (sp.size_pct + ds).max(1.0); }
            }
            "looks_nextcostume" => {
                let n = self.templates.get(tpl_idx).map(|t| t.costumes.len()).unwrap_or(0);
                if n > 0 {
                    if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                        sp.current_costume = (sp.current_costume + 1) % n;
                    }
                }
            }
            "looks_switchcostumeto" => {
                let name = self.eval_str_input(inst_id, inputs, "COSTUME");
                if let Some(pos) = self.templates.get(tpl_idx).and_then(|t| t.costumes.iter().position(|c| c.name.eq_ignore_ascii_case(&name))) {
                    if let Some(sp) = self.pool.items.get_mut(&inst_id) { sp.current_costume = pos; }
                }
            }

            // === Data / Variables ===
            "data_setvariableto" => {
                if let Some(vname) = field_str(fields, "VARIABLE") {
                    let val = self.eval_value_input(inst_id, inputs, "VALUE");
                    self.set_variable(inst_id, &vname, val);
                }
            }
            "data_changevariableby" => {
                if let Some(vname) = field_str(fields, "VARIABLE") {
                    let delta = self.eval_num_input(inst_id, inputs, "VALUE", 0.0);
                    let cur = self.get_variable_num(inst_id, &vname);
                    self.set_variable(inst_id, &vname, json!(cur + delta));
                }
            }

            // === Instances & Hierarchy ===
            "instance_create" => {
                let obj = self.eval_str_input(inst_id, inputs, "OBJECT");
                let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
                let _ = self.instance_create(&obj, x, y);
            }
            "instance_destroy" => {
                let raw = self.eval_str_input(inst_id, inputs, "ID");
                let t = raw.trim().to_lowercase();
                if t.is_empty() || t == "esta" || t == "self" || t == "_myself_" {
                    self.instance_destroy(inst_id);
                } else if let Ok(v) = t.parse::<f32>() {
                    if v > 0.0 {
                        self.instance_destroy(v.round() as u64);
                    }
                }
            }
            "instance_set_depth" => {
                let depth = self.eval_num_input(inst_id, inputs, "DEPTH", 0.0).round() as i32;
                self.instance_set_depth(inst_id, depth);
            }
            "instance_add_tag" => {
                let tag = self.eval_str_input(inst_id, inputs, "TAG");
                self.instance_add_tag(inst_id, &tag);
            }
            "instance_remove_tag" => {
                let tag = self.eval_str_input(inst_id, inputs, "TAG");
                self.instance_remove_tag(inst_id, &tag);
            }
            "instance_set_parent" => {
                let pid = self.eval_num_input(inst_id, inputs, "PARENT_ID", 0.0).round().max(0.0) as u64;
                if pid == 0 {
                    self.instance_detach_parent(inst_id);
                } else {
                    let ox = self.eval_num_input(inst_id, inputs, "OFFSET_X", 0.0);
                    let oy = self.eval_num_input(inst_id, inputs, "OFFSET_Y", 0.0);
                    let inherit_rot = self.eval_bool_input(inst_id, inputs, "INHERIT_ROT");
                    let destroy_with = self.eval_bool_input(inst_id, inputs, "DESTROY_WITH_PARENT");
                    self.instance_set_parent(inst_id, pid, (ox, oy), inherit_rot, destroy_with);
                }
            }
            "instance_detach_parent" => self.instance_detach_parent(inst_id),
            // === Hitboxes ===
            "hitbox_enable" => {
                let name = self.eval_str_input(inst_id, inputs, "NAME");
                self.set_instance_hitbox_enabled(inst_id, &name, true);
            }
            "hitbox_disable" => {
                let name = self.eval_str_input(inst_id, inputs, "NAME");
                self.set_instance_hitbox_enabled(inst_id, &name, false);
            }

            _ => self.exec_world_command(inst_id, opcode, inputs),
        }
    }
}

