use crate::vm::RustiEngine;
use crate::vm_helpers::{wrap_dir, CameraState};
use serde_json::Value;
use std::collections::HashMap;

impl RustiEngine {
    /// Fija el zoom de la capa GUI con clamping seguro `[0.1, 8.0]`.
    pub fn set_gui_zoom(&mut self, z: f32) {
        self.gui_zoom = if z.is_finite() { z.clamp(0.1, 8.0) } else { 1.0 };
    }

    pub(crate) fn exec_world_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) {
        match opcode {
            // === Camera (pmCamera) ===
            "pmCamera_gotoXY" => {
                self.camera.x = self.eval_num_input(inst_id, inputs, "X", 0.0);
                self.camera.y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
            }
            "pmCamera_changeXpos" => self.camera.x += self.eval_num_input(inst_id, inputs, "X", 0.0),
            "pmCamera_setXpos" => self.camera.x = self.eval_num_input(inst_id, inputs, "X", 0.0),
            "pmCamera_changeYpos" => self.camera.y += self.eval_num_input(inst_id, inputs, "Y", 0.0),
            "pmCamera_setYpos" => self.camera.y = self.eval_num_input(inst_id, inputs, "Y", 0.0),
            "pmCamera_moveSteps" => {
                let steps = self.eval_num_input(inst_id, inputs, "STEPS", 0.0);
                let rad = (90.0 - self.camera.dir).to_radians();
                self.camera.x += rad.cos() * steps;
                self.camera.y += rad.sin() * steps;
            }
            "pmCamera_turnRight" => {
                self.camera.dir = wrap_dir(self.camera.dir + self.eval_num_input(inst_id, inputs, "DEGREES", 0.0));
            }
            "pmCamera_turnLeft" => {
                self.camera.dir = wrap_dir(self.camera.dir - self.eval_num_input(inst_id, inputs, "DEGREES", 0.0));
            }
            "pmCamera_setSize" => {
                self.camera.scale = (self.eval_num_input(inst_id, inputs, "ZOOM", 100.0) / 100.0).clamp(0.01, 100.0);
            }
            "pmCamera_changeSize" => {
                let cur = self.camera.scale * 100.0;
                self.camera.scale = ((cur + self.eval_num_input(inst_id, inputs, "ZOOM", 0.0)) / 100.0).clamp(0.01, 100.0);
            }
            "pmCamera_pointTowards" => {
                self.camera.dir = wrap_dir(self.eval_num_input(inst_id, inputs, "DIRECTION", 0.0));
            }
            "pmCamera_pointTowardsPoint" => {
                let dx = self.eval_num_input(inst_id, inputs, "X", 0.0) - self.camera.x;
                let dy = self.eval_num_input(inst_id, inputs, "Y", 0.0) - self.camera.y;
                if dx.abs() > 1e-5 || dy.abs() > 1e-5 {
                    self.camera.dir = wrap_dir(90.0 - dy.atan2(dx).to_degrees());
                }
            }
            "pmCamera_followTargetSmooth" => {
                let target_name = self.eval_str_input(inst_id, inputs, "TARGET");
                let smooth = self.eval_num_input(inst_id, inputs, "SMOOTH", 0.15).clamp(0.01, 1.0);
                let target_pos = if target_name.is_empty()
                    || target_name == "_myself_"
                    || target_name == "este objeto"
                {
                    self.pool.items.get(&inst_id).map(|s| (s.x, s.y))
                } else {
                    self.pool.sorted_ids().into_iter().find_map(|id| {
                        let s = &self.pool.items[&id];
                        s.template_name.eq_ignore_ascii_case(&target_name).then_some((s.x, s.y))
                    })
                };
                if let Some((tx, ty)) = target_pos {
                    self.camera.x += (tx - self.camera.x) * smooth;
                    self.camera.y += (ty - self.camera.y) * smooth;
                }
            }
            "pmCamera_resetCamera" => self.camera = CameraState::default(),
            "camera_set_gui_zoom" => {
                let z = self.eval_num_input(inst_id, inputs, "ZOOM", 1.0);
                self.set_gui_zoom(z);
            }

            // === Tilemap (rustiTilemap) ===
            "rustiTilemap_setTile" => {
                let tile_id = self.eval_num_input(inst_id, inputs, "TILE", 0.0).max(0.0) as u32;
                let col = self.eval_num_input(inst_id, inputs, "COL", 0.0).floor() as isize;
                let row = self.eval_num_input(inst_id, inputs, "ROW", 0.0).floor() as isize;
                let layer = self.eval_str_input(inst_id, inputs, "LAYER");
                if let Some(map) = self.active_primary_tilemap_index().and_then(|i| self.tilemaps.get_mut(i)) {
                    map.set_tile(&layer, col, row, tile_id);
                }
            }
            "rustiTilemap_clearTile" => {
                let col = self.eval_num_input(inst_id, inputs, "COL", 0.0).floor() as isize;
                let row = self.eval_num_input(inst_id, inputs, "ROW", 0.0).floor() as isize;
                let layer = self.eval_str_input(inst_id, inputs, "LAYER");
                if let Some(map) = self.active_primary_tilemap_index().and_then(|i| self.tilemaps.get_mut(i)) {
                    map.set_tile(&layer, col, row, 0);
                }
            }
            "rustiTilemap_setLayerVisible" => {
                let layer = self.eval_str_input(inst_id, inputs, "LAYER");
                let vis = self.eval_str_input(inst_id, inputs, "VIS");
                let visible = vis != "ocultar" && vis != "hide" && vis != "false";
                if let Some(map) = self.active_primary_tilemap_index().and_then(|i| self.tilemaps.get_mut(i)) {
                    if let Some(idx) = map.layer_index(&layer) {
                        map.layers[idx].visible = visible;
                    }
                }
            }

            // === Delta Time (rustiTime) ===
            "rustiTime_setTargetFps" => {
                self.target_fps = self
                    .eval_num_input(inst_id, inputs, "FPS", 60.0)
                    .round()
                    .clamp(10.0, 240.0) as u32;
            }
            "rustiTime_moveWithDt" => {
                let dist = self.eval_num_input(inst_id, inputs, "PX_SEG", 0.0) * self.dt;
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    let rad = (90.0 - sp.direction).to_radians();
                    sp.x += rad.cos() * dist;
                    sp.y += rad.sin() * dist;
                }
            }
            "rustiTime_changeXYWithDt" => {
                let vx = self.eval_num_input(inst_id, inputs, "VX", 0.0);
                let vy = self.eval_num_input(inst_id, inputs, "VY", 0.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.x += vx * self.dt;
                    sp.y += vy * self.dt;
                }
            }
            "rustiTime_resetElapsed" => self.elapsed = 0.0,
            _ => {
                let _ = self.try_exec_room_command(inst_id, opcode, inputs);
            }
        }
    }
}

