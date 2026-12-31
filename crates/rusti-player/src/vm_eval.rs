use crate::physics;
use crate::vm::RustiEngine;
use crate::vm_helpers::{
    extract_field_val, field_str, val_equals, val_to_bool, val_to_f32, val_to_str,
};
use serde_json::{json, Value};
use std::collections::HashMap;

impl RustiEngine {
    pub(crate) fn eval_reporter(&mut self, inst_id: u64, block_id: &str) -> Value {
        let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else {
            return Value::Null;
        };
        let Some(block) = self.templates.get(tpl_idx).and_then(|t| t.blocks.get(block_id)).cloned()
        else {
            return Value::Null;
        };
        self.eval_reporter_block(inst_id, tpl_idx, &block)
    }

    pub(crate) fn eval_reporter_block(&mut self, inst_id: u64, tpl_idx: usize, block: &crate::project::BlockDef) -> Value {

        if let Some(v) = block.fields.values().next() {
            if matches!(
                block.opcode.as_str(),
                "sensing_keyoptions"
                    | "sensing_touchingobjectmenu"
                    | "motion_pointtowards_menu"
                    | "looks_costume"
                    | "pmCamera_menu_FOLLOW_TARGETS"
                    | "pmCamera_menu_BINDABLE_TARGETS"
                    | "rustiTilemap_menu_LAYERS"
                    | "rustiTilemap_menu_VIS_MODES"
            ) {
                return extract_field_val(v);
            }
        }

        match block.opcode.as_str() {
            // Motion reporters
            "motion_xposition" => json!(self.pool.items.get(&inst_id).map(|i| i.x).unwrap_or(0.0)),
            "motion_yposition" => json!(self.pool.items.get(&inst_id).map(|i| i.y).unwrap_or(0.0)),
            "motion_direction" => {
                json!(self.pool.items.get(&inst_id).map(|i| i.direction).unwrap_or(90.0))
            }
            // Looks reporters
            "looks_size" => {
                json!(self.pool.items.get(&inst_id).map(|i| i.size_pct).unwrap_or(100.0))
            }
            // Variables
            "data_variable" => field_str(&block.fields, "VARIABLE")
                .map(|name| self.get_variable(inst_id, &name))
                .unwrap_or_else(|| json!(0)),
            // Sensing
            "sensing_keypressed" => {
                let key = self.eval_str_input(inst_id, &block.inputs, "KEY_OPTION");
                json!(self.input.is_key_pressed(&key))
            }
            "sensing_key_just_pressed" => {
                let key = self.eval_str_input(inst_id, &block.inputs, "KEY_OPTION");
                json!(self.input.is_key_just_pressed(&key))
            }
            "sensing_key_just_released" => {
                let key = self.eval_str_input(inst_id, &block.inputs, "KEY_OPTION");
                json!(self.input.is_key_just_released(&key))
            }
            "sensing_collided_last_move" => {
                json!(self.pool.items.get(&inst_id).is_some_and(|i| i.last_move_collided))
            }
            "sensing_collision_group" => {
                let tag = self.eval_str_input(inst_id, &block.inputs, "TAG");
                json!(self.collisions_enabled && crate::physics_ext::is_touching_group(inst_id, &tag, &self.pool.items))
            }
            "sensing_collision_line" => {
                let (x1, y1) = (self.eval_num_input(inst_id, &block.inputs, "X1", 0.0), self.eval_num_input(inst_id, &block.inputs, "Y1", 0.0));
                let (x2, y2) = (self.eval_num_input(inst_id, &block.inputs, "X2", 0.0), self.eval_num_input(inst_id, &block.inputs, "Y2", 0.0));
                let target = self.eval_str_input(inst_id, &block.inputs, "TARGET");
                let mut hit = if self.collisions_enabled { crate::raycast::collision_line(inst_id, x1, y1, x2, y2, &target, &self.pool.items, None) } else { None };
                if self.collisions_enabled && self.active_room().is_some() {
                    for (m, ox, oy) in self.active_room_tilemaps() {
                        if let Some(mut th) = crate::raycast::collision_line(inst_id, x1 - ox, y1 - oy, x2 - ox, y2 - oy, "tilemap", &self.pool.items, Some(m)) {
                            th.hit_x += ox; th.hit_y += oy;
                            if hit.is_none_or(|cur| th.distance < cur.distance) { hit = Some(th); }
                        }
                    }
                } else if self.collisions_enabled { if let Some(m) = self.tilemaps.get(self.active_tilemap) {
                    hit = crate::raycast::collision_line(inst_id, x1, y1, x2, y2, &target, &self.pool.items, Some(m));
                } }
                if let Some(inst) = self.pool.items.get_mut(&inst_id) { inst.last_raycast = hit; }
                json!(hit.is_some())
            }
            "sensing_raycast_hit_x" => {
                json!(self.pool.items.get(&inst_id).and_then(|i| i.last_raycast).map(|h| h.hit_x).unwrap_or(0.0))
            }
            "sensing_raycast_hit_y" => {
                json!(self.pool.items.get(&inst_id).and_then(|i| i.last_raycast).map(|h| h.hit_y).unwrap_or(0.0))
            }
            "sensing_raycast_distance" => {
                json!(self.pool.items.get(&inst_id).and_then(|i| i.last_raycast).map(|h| h.distance).unwrap_or(0.0))
            }
            "sensing_raycast_hit_id" => {
                json!(self.pool.items.get(&inst_id).and_then(|i| i.last_raycast).map(|h| h.hit_id).unwrap_or(0))
            }
            "sensing_touchingobject" => {
                let target = self.eval_str_input(inst_id, &block.inputs, "TOUCHINGOBJECTMENU");
                json!(self.is_touching_object_multi(inst_id, &target))
            }
            "hitbox_touching" => {
                let hb_name = self.eval_str_input(inst_id, &block.inputs, "NAME");
                let target = self.eval_str_input(inst_id, &block.inputs, "TARGET");
                json!(self.is_hitbox_touching_object(inst_id, &hb_name, &target))
            }
            // Events v2 reporters
            "event_received_data" => self.current_event_payload(inst_id),
            "event_last_return" => self
                .pool
                .items
                .get(&inst_id)
                .map(|i| i.last_event_return.clone())
                .unwrap_or_else(|| self.last_event_return.clone()),
            "sensing_mousex" => json!(self.input.mouse_x), "sensing_mousey" => json!(self.input.mouse_y),
            "sensing_mousedown" => json!(self.input.mouse_down),
            "sensing_mouse_just_pressed" => json!(self.input.is_mouse_just_pressed()),
            "sensing_mouse_just_released" => json!(self.input.is_mouse_just_released()),
            "sensing_gui_mouse_x" => json!(self.input.gui_mouse_x), "sensing_gui_mouse_y" => json!(self.input.gui_mouse_y),
            "sensing_gui_width" => json!(self.stage_w), "sensing_gui_height" => json!(self.stage_h),
            "sensing_point_in_rect" => {
                let (px, py) = (self.eval_num_input(inst_id, &block.inputs, "PX", 0.0), self.eval_num_input(inst_id, &block.inputs, "PY", 0.0));
                let (x, y) = (self.eval_num_input(inst_id, &block.inputs, "X", 0.0), self.eval_num_input(inst_id, &block.inputs, "Y", 0.0));
                let (w, h) = (self.eval_num_input(inst_id, &block.inputs, "W", 0.0).abs(), self.eval_num_input(inst_id, &block.inputs, "H", 0.0).abs());
                json!((px - x).abs() <= w * 0.5 && (py - y).abs() <= h * 0.5)
            }
            "sensing_timer" => json!(self.elapsed),
            // Instances
            "instance_my_id" => json!(inst_id),
            "instance_last_created" => json!(self.pool.last_created_id),
            "instance_exists" => {
                let raw = self.eval_value_input(inst_id, &block.inputs, "ID");
                json!(self.eval_instance_exists_any(inst_id, &raw))
            }
            "instance_count" => {
                let obj = self.eval_str_input(inst_id, &block.inputs, "OBJECT");
                json!(self.eval_instance_count_any(&obj))
            }
            "instance_has_tag" => {
                let tag = self.eval_str_input(inst_id, &block.inputs, "TAG");
                let has = self.pool.items.get(&inst_id).is_some_and(|i| i.has_tag(&tag));
                json!(has)
            }
            // Operators
            "operator_add" => {
                json!(
                    self.eval_num_input(inst_id, &block.inputs, "NUM1", 0.0)
                        + self.eval_num_input(inst_id, &block.inputs, "NUM2", 0.0)
                )
            }
            "operator_subtract" => {
                json!(
                    self.eval_num_input(inst_id, &block.inputs, "NUM1", 0.0)
                        - self.eval_num_input(inst_id, &block.inputs, "NUM2", 0.0)
                )
            }
            "operator_multiply" => {
                json!(
                    self.eval_num_input(inst_id, &block.inputs, "NUM1", 0.0)
                        * self.eval_num_input(inst_id, &block.inputs, "NUM2", 0.0)
                )
            }
            "operator_divide" => {
                let a = self.eval_num_input(inst_id, &block.inputs, "NUM1", 0.0);
                let b = self.eval_num_input(inst_id, &block.inputs, "NUM2", 1.0);
                json!(if b.abs() < 1e-9 { 0.0 } else { a / b })
            }
            "operator_mod" => {
                let a = self.eval_num_input(inst_id, &block.inputs, "NUM1", 0.0);
                let b = self.eval_num_input(inst_id, &block.inputs, "NUM2", 1.0);
                json!(if b.abs() < 1e-9 { 0.0 } else { a.rem_euclid(b) })
            }
            "operator_round" => json!(self.eval_num_input(inst_id, &block.inputs, "NUM", 0.0).round()),
            "operator_mathop" => {
                let op = field_str(&block.fields, "OPERATOR").unwrap_or_default();
                let n = self.eval_num_input(inst_id, &block.inputs, "NUM", 0.0);
                let res = match op.as_str() {
                    "abs" => n.abs(),
                    "floor" => n.floor(),
                    "ceiling" => n.ceil(),
                    "sqrt" => n.max(0.0).sqrt(),
                    "sin" => n.to_radians().sin(),
                    "cos" => n.to_radians().cos(),
                    "tan" => n.to_radians().tan(),
                    _ => n,
                };
                json!(res)
            }
            "operator_equals" => {
                let a = self.eval_value_input(inst_id, &block.inputs, "OPERAND1");
                let b = self.eval_value_input(inst_id, &block.inputs, "OPERAND2");
                json!(val_equals(&a, &b))
            }
            "operator_lt" => json!(
                self.eval_num_input(inst_id, &block.inputs, "OPERAND1", 0.0)
                    < self.eval_num_input(inst_id, &block.inputs, "OPERAND2", 0.0)
            ),
            "operator_gt" => json!(
                self.eval_num_input(inst_id, &block.inputs, "OPERAND1", 0.0)
                    > self.eval_num_input(inst_id, &block.inputs, "OPERAND2", 0.0)
            ),
            "operator_and" => json!(
                self.eval_bool_input(inst_id, &block.inputs, "OPERAND1")
                    && self.eval_bool_input(inst_id, &block.inputs, "OPERAND2")
            ),
            "operator_or" => json!(
                self.eval_bool_input(inst_id, &block.inputs, "OPERAND1")
                    || self.eval_bool_input(inst_id, &block.inputs, "OPERAND2")
            ),
            "operator_not" => json!(!self.eval_bool_input(inst_id, &block.inputs, "OPERAND")),
            "operator_random" => {
                let lo = self.eval_num_input(inst_id, &block.inputs, "FROM", 1.0);
                let hi = self.eval_num_input(inst_id, &block.inputs, "TO", 10.0);
                let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                let t = self.next_rand_01();
                if lo.fract().abs() < 1e-6 && hi.fract().abs() < 1e-6 {
                    json!((min_v + t * (max_v - min_v + 1.0)).floor().clamp(min_v, max_v))
                } else {
                    json!(min_v + t * (max_v - min_v))
                }
            }
            // Camera reporters
            "pmCamera_xPosition" => json!(self.camera.x), "pmCamera_yPosition" => json!(self.camera.y),
            "pmCamera_direction" => json!(self.camera.dir), "pmCamera_getSize" => json!(self.camera.scale * 100.0),
            "camera_get_gui_zoom" => json!(self.gui_zoom),
            // Tilemap reporters
            "rustiTilemap_getTileAt" => {
                let col = self.eval_num_input(inst_id, &block.inputs, "COL", 0.0).floor() as isize;
                let row = self.eval_num_input(inst_id, &block.inputs, "ROW", 0.0).floor() as isize;
                let layer = self.eval_str_input(inst_id, &block.inputs, "LAYER");
                json!(self.active_primary_tilemap_with_offset().map(|(m, _, _)| m.get_tile(&layer, col, row)).unwrap_or(0))
            }
            "rustiTilemap_getTileAtXY" => {
                let x = self.eval_num_input(inst_id, &block.inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, &block.inputs, "Y", 0.0);
                let layer = self.eval_str_input(inst_id, &block.inputs, "LAYER");
                json!(self.active_primary_tilemap_with_offset().map(|(m, ox, oy)| {
                    let (c, r) = physics::world_to_tile(x - ox, y - oy, m); m.get_tile(&layer, c, r)
                }).unwrap_or(0))
            }
            "rustiTilemap_isTouchingSolid" => {
                let hit = self.collisions_enabled && self.pool.items.get(&inst_id).is_some_and(|sp| {
                    let hb = physics::effective_hitbox_for_instance(sp);
                    self.any_active_tilemap(|m, ox, oy| crate::physics_scale::is_any_hitbox_touching_solid_scaled(sp.x - ox, sp.y - oy, sp.size_pct, sp.scale_x, sp.scale_y, sp.flip_x_lr(), &hb, sp.hitbox_enabled, &sp.hitboxes, m))
                });
                json!(hit)
            }
            "rustiTilemap_isPointSolid" => {
                let x = self.eval_num_input(inst_id, &block.inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, &block.inputs, "Y", 0.0);
                json!(self.collisions_enabled && self.any_active_tilemap(|m, ox, oy| physics::is_point_solid(x - ox, y - oy, m)))
            }
            "rustiTilemap_mapCols" => json!(self.active_primary_tilemap_with_offset().map(|(m, _, _)| m.cols).unwrap_or(0)),
            "rustiTilemap_mapRows" => json!(self.active_primary_tilemap_with_offset().map(|(m, _, _)| m.rows).unwrap_or(0)),
            "rustiTilemap_mapTileSize" => json!(self.active_primary_tilemap_with_offset().map(|(m, _, _)| m.tile_size).unwrap_or(32.0)),
            // Delta time reporters
            "rustiTime_getDeltaTime" => json!(self.dt),
            "rustiTime_getFps" => json!(self.smooth_fps.round()),
            "rustiTime_speedWithDt" => json!(self.eval_num_input(inst_id, &block.inputs, "PX_SEG", 0.0) * self.dt),
            "rustiTime_getElapsed" => json!(self.elapsed),
            other => {
                if let Some(v) = self.try_eval_visual_reporter(inst_id, other) {
                    return v;
                }
                if let Some(v) = self.try_eval_room_reporter(other) {
                    return v;
                }
                if let Some(v) = self.try_eval_object_sense_reporter(inst_id, other, &block) {
                    return v;
                }
                if let Some(v) = self.try_eval_anim_reporter(inst_id, other) {
                    return v;
                }
                if let Some(v) = self.try_eval_surface_reporter(inst_id, other, &block.inputs) {
                    return v;
                }
                if let Some(v) = self.try_eval_text_reporter(inst_id, other, &block.inputs) {
                    return v;
                }
                if let Some(v) = self.try_eval_proc_reporter(inst_id, tpl_idx, &block) {
                    return v;
                }
                if let Some(v) = self.try_eval_collection_reporter(inst_id, other, &block.inputs) {
                    return v;
                }
                if let Some(v) = self.try_eval_sound_reporter(inst_id, other, &block.inputs) {
                    return v;
                }
                if let Some(v) = self.try_eval_extension_reporter(inst_id, other, &block.inputs) {
                    return v;
                }
                if let Some(v) = self.try_eval_math_operator(inst_id, other, &block.inputs) {
                    return v;
                }
                if let Some(v) = self.try_eval_text_input_reporter(other) { return v; }
                if let Some(v) = self.try_eval_text_operator(inst_id, other, &block.inputs) {
                    return v;
                }
                Value::Null
            }
        }
    }

    pub(crate) fn eval_value_input(&mut self, inst_id: u64, inputs: &HashMap<String, Value>, name: &str) -> Value {
        let Some(arr) = inputs.get(name).and_then(|v| v.as_array()) else {
            return inputs.get(name).cloned().unwrap_or(Value::Null);
        };
        if arr.len() < 2 {
            return Value::Null;
        }
        let payload = &arr[1];
        if let Some(block_id) = payload.as_str() {
            return self.eval_reporter(inst_id, block_id);
        }
        if let Some(lit_arr) = payload.as_array() {
            if lit_arr.len() >= 2 {
                if lit_arr[0].as_u64() == Some(12) {
                    if let Some(vname) = lit_arr[1].as_str() {
                        return self.get_variable(inst_id, vname);
                    }
                }
                return lit_arr[1].clone();
            }
        }
        payload.clone()
    }

    pub(crate) fn eval_num_input(&mut self, inst_id: u64, inputs: &HashMap<String, Value>, name: &str, fallback: f32) -> f32 {
        val_to_f32(&self.eval_value_input(inst_id, inputs, name), fallback)
    }

    pub(crate) fn eval_str_input(&mut self, inst_id: u64, inputs: &HashMap<String, Value>, name: &str) -> String {
        val_to_str(&self.eval_value_input(inst_id, inputs, name))
    }

    pub(crate) fn eval_bool_input(&mut self, inst_id: u64, inputs: &HashMap<String, Value>, name: &str) -> bool {
        val_to_bool(&self.eval_value_input(inst_id, inputs, name))
    }
}

