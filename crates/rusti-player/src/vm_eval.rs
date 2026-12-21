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
            "sensing_touchingobject" => {
                let target = self.eval_str_input(inst_id, &block.inputs, "TOUCHINGOBJECTMENU");
                json!(self.is_touching_object(inst_id, &target))
            }
            "sensing_mousex" => json!(self.input.mouse_x),
            "sensing_mousey" => json!(self.input.mouse_y),
            "sensing_mousedown" => json!(self.input.mouse_down),
            "sensing_timer" => json!(self.elapsed),
            // Instances
            "instance_my_id" => json!(inst_id),
            "instance_last_created" => json!(self.pool.last_created_id),
            "instance_exists" => {
                let raw = self.eval_num_input(inst_id, &block.inputs, "ID", 0.0);
                let id = if raw > 0.0 { raw.round() as u64 } else { 0 };
                json!(id > 0 && self.pool.exists(id))
            }
            "instance_count" => {
                let obj = self.eval_str_input(inst_id, &block.inputs, "OBJECT");
                json!(self.pool.count_by_template(&obj))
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
            "operator_join" => {
                let a = self.eval_str_input(inst_id, &block.inputs, "STRING1");
                let b = self.eval_str_input(inst_id, &block.inputs, "STRING2");
                json!(format!("{}{}", a, b))
            }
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
            "pmCamera_xPosition" => json!(self.camera.x),
            "pmCamera_yPosition" => json!(self.camera.y),
            "pmCamera_direction" => json!(self.camera.dir),
            "pmCamera_getSize" => json!(self.camera.scale * 100.0),
            // Tilemap reporters
            "rustiTilemap_getTileAt" => {
                let col = self.eval_num_input(inst_id, &block.inputs, "COL", 0.0).floor() as isize;
                let row = self.eval_num_input(inst_id, &block.inputs, "ROW", 0.0).floor() as isize;
                let layer = self.eval_str_input(inst_id, &block.inputs, "LAYER");
                json!(self.tilemaps.get(self.active_tilemap).map(|m| m.get_tile(&layer, col, row)).unwrap_or(0))
            }
            "rustiTilemap_getTileAtXY" => {
                let x = self.eval_num_input(inst_id, &block.inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, &block.inputs, "Y", 0.0);
                let layer = self.eval_str_input(inst_id, &block.inputs, "LAYER");
                json!(
                    self.tilemaps
                        .get(self.active_tilemap)
                        .map(|m| {
                            let (c, r) = physics::world_to_tile(x, y, m);
                            m.get_tile(&layer, c, r)
                        })
                        .unwrap_or(0)
                )
            }
            "rustiTilemap_isTouchingSolid" => {
                let hit = self.pool.items.get(&inst_id).is_some_and(|sp| {
                    self.tilemaps
                        .get(self.active_tilemap)
                        .is_some_and(|m| physics::is_hitbox_touching_solid(sp.x, sp.y, sp.size_pct, &sp.hitbox, m))
                });
                json!(hit)
            }
            "rustiTilemap_isPointSolid" => {
                let x = self.eval_num_input(inst_id, &block.inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, &block.inputs, "Y", 0.0);
                json!(self.tilemaps.get(self.active_tilemap).is_some_and(|m| physics::is_point_solid(x, y, m)))
            }
            "rustiTilemap_mapCols" => json!(self.tilemaps.get(self.active_tilemap).map(|m| m.cols).unwrap_or(0)),
            "rustiTilemap_mapRows" => json!(self.tilemaps.get(self.active_tilemap).map(|m| m.rows).unwrap_or(0)),
            "rustiTilemap_mapTileSize" => json!(self.tilemaps.get(self.active_tilemap).map(|m| m.tile_size).unwrap_or(32.0)),
            // Delta time reporters
            "rustiTime_getDeltaTime" => json!(self.dt),
            "rustiTime_getFps" => json!(self.smooth_fps.round()),
            "rustiTime_speedWithDt" => json!(self.eval_num_input(inst_id, &block.inputs, "PX_SEG", 0.0) * self.dt),
            "rustiTime_getElapsed" => json!(self.elapsed),
            _ => Value::Null,
        }
    }

    pub(crate) fn is_touching_object(&self, inst_id: u64, target: &str) -> bool {
        let Some(sp) = self.pool.items.get(&inst_id) else {
            return false;
        };
        if target == "_edge_" || target == "edge" || target == "borde" {
            return physics::is_touching_edge(sp.x, sp.y, sp.size_pct, &sp.hitbox, self.stage_w, self.stage_h);
        }
        let Some(hb_a) = physics::get_hitbox_world(sp.x, sp.y, sp.size_pct, &sp.hitbox) else {
            return false;
        };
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
            if other.template_name.eq_ignore_ascii_case(target) {
                if let Some(hb_b) =
                    physics::get_hitbox_world(other.x, other.y, other.size_pct, &other.hitbox)
                {
                    if physics::hitboxes_intersect(hb_a, hb_b) {
                        return true;
                    }
                }
            }
        }
        false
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

    pub(crate) fn eval_bool_block(&mut self, inst_id: u64, block_id: &str) -> bool {
        val_to_bool(&self.eval_reporter(inst_id, block_id))
    }
}

