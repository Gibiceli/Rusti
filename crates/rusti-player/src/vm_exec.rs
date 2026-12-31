use crate::physics;
use crate::vm::{Frame, RustiEngine, MAX_ALL_AT_ONCE_OPS_PER_TICK, MAX_OPS_PER_TICK};
use crate::vm_control::ControlFlow;
use crate::vm_helpers::{field_str, wrap_dir};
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
        let saved_ti = self.active_thread_idx.replace(ti);
        self.step_thread_inner(ti, inst_id, tpl_idx);
        self.active_thread_idx = saved_ti;
        self.active_event_payload = saved_payload;
    }

    fn step_thread_inner(&mut self, ti: usize, inst_id: u64, tpl_idx: usize) {
        let mut ops = 0usize;
        let mut loop_iters = 0usize;

        loop {
            let in_aao = self.is_in_all_at_once(ti);
            let max_ops = if in_aao { MAX_ALL_AT_ONCE_OPS_PER_TICK } else { MAX_OPS_PER_TICK };
            if ops >= max_ops {
                return;
            }
            if !self.pool.exists(inst_id) || self.room_state.pending_room_goto.is_some() {
                self.threads[ti].done = true;
                return;
            }
            match self.threads[ti].stack.last().cloned() {
                Some(Frame::Wait { .. }) => {
                    if let Some(Frame::Wait { remaining: rem }) = self.threads[ti].stack.last_mut() {
                        *rem -= self.dt;
                        if *rem > 0.0 {
                            return;
                        }
                    }
                    self.threads[ti].stack.pop();
                    continue;
                }
                Some(Frame::WaitUntil { control_block }) => {
                    if !self.eval_control_cond(inst_id, tpl_idx, &control_block, false) {
                        return;
                    }
                    self.threads[ti].stack.pop();
                    continue;
                }
                _ => {}
            }

            let Some(block_id) = self.threads[ti].current.take() else {
                let Some(frame) = self.threads[ti].stack.pop() else {
                    self.threads[ti].done = true;
                    return;
                };
                if self.handle_popped_frame(ti, inst_id, tpl_idx, frame, in_aao, &mut loop_iters) {
                    return;
                }
                continue;
            };

            let Some(block) = self.templates.get(tpl_idx).and_then(|t| t.blocks.get(&block_id)).cloned()
            else {
                continue;
            };
            ops += 1;

            match self.exec_control_opcode(ti, inst_id, tpl_idx, &block_id, &block) {
                ControlFlow::Continue => continue,
                ControlFlow::Yield => return,
                ControlFlow::NotControl => {}
            }

            match block.opcode.as_str() {
                "procedures_definition" => {
                    self.register_proc_definition(tpl_idx, &block);
                    self.threads[ti].current = block.next;
                }
                "procedures_call" => {
                    self.exec_proc_call(ti, inst_id, tpl_idx, &block);
                }
                "procedures_return" => {
                    self.exec_proc_return(ti, inst_id, &block.inputs);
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
                if !self.collisions_enabled { return; }
                let res = self.pool.items.get(&inst_id).and_then(|sp| {
                    let hb = physics::effective_hitbox_for_instance(sp);
                    physics::bounce_off_edge(sp.x, sp.y, sp.direction, sp.size_pct, &hb, self.stage_w, self.stage_h)
                });
                if let (Some((nx, ny, ndir)), Some(sp)) = (res, self.pool.items.get_mut(&inst_id)) {
                    sp.x = nx;
                    sp.y = ny;
                    sp.direction = ndir;
                }
            }
            "motion_move_and_collide" => {
                let dx = self.eval_num_input(inst_id, inputs, "DX", 0.0);
                let dy = self.eval_num_input(inst_id, inputs, "DY", 0.0);
                if !self.collisions_enabled {
                    if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                        sp.x += dx; sp.y += dy; sp.last_move_collided = false;
                    }
                    return;
                }
                let target = self.eval_str_input(inst_id, inputs, "TARGET");
                let map = self.active_primary_tilemap_index().and_then(|i| self.tilemaps.get(i));
                let res = crate::physics_ext::move_and_collide(inst_id, dx, dy, &target, &self.pool.items, map);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.x = res.x;
                    sp.y = res.y;
                    sp.last_move_collided = res.collided;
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
                if !inputs.contains_key("ID") {
                    self.instance_destroy(inst_id);
                } else {
                    let raw = self.eval_value_input(inst_id, inputs, "ID");
                    let s = crate::vm_helpers::val_to_str(&raw);
                    let t = s.trim();
                    if t.is_empty() || t.eq_ignore_ascii_case("esta") || t.eq_ignore_ascii_case("self") || t.eq_ignore_ascii_case("_myself_") {
                        self.instance_destroy(inst_id);
                    } else {
                        self.exec_instance_destroy_target(inst_id, &raw);
                    }
                }
            }
            "instance_set_var" => self.exec_instance_set_var(inst_id, inputs, fields),
            "instance_set_attr" => self.exec_instance_set_attr(inst_id, inputs, fields),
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

            _ => {
                if !self.try_exec_visual_command(inst_id, opcode, inputs)
                    && !self.try_exec_anim_command(inst_id, tpl_idx, opcode, inputs)
                    && !self.try_exec_draw_command(inst_id, opcode, inputs)
                    && !self.try_exec_text_command(inst_id, opcode, inputs)
                    && !self.try_exec_surface_command(inst_id, opcode, inputs)
                    && !self.try_exec_collection_command(inst_id, opcode, inputs)
                    && !self.try_exec_sound_command(inst_id, opcode, inputs)
                    && !self.try_exec_text_input_command(inst_id, opcode, inputs)
                    && !self.try_exec_extension_command(inst_id, opcode, inputs)
                {
                    self.exec_world_command(inst_id, opcode, inputs);
                }
            }
        }
    }
}

