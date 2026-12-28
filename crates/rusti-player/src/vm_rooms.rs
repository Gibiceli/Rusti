//! Runtime room management, safe deferred transitions, and `room_*` block ops.

use crate::rooms::{RoomDef, RoomLayerKind};
use crate::vm::RustiEngine;
use crate::vm_helpers::{wrap_dir, CameraState};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Clamps camera `(cam_x, cam_y)` to keep the visible viewport `(vp_w/scale, vp_h/scale)`
/// inside `[-room_w/2..+room_w/2, -room_h/2..+room_h/2]`. Centers axes smaller than the viewport.
pub fn clamp_camera_to_room_bounds(
    cam_x: f32,
    cam_y: f32,
    cam_scale: f32,
    vp_w: f32,
    vp_h: f32,
    room_w: f32,
    room_h: f32,
) -> (f32, f32) {
    let scale = if cam_scale.is_finite() { cam_scale.max(0.01) } else { 1.0 };
    let vis_w = vp_w.max(1.0) / scale;
    let vis_h = vp_h.max(1.0) / scale;
    let cx = if room_w > vis_w {
        let lim = (room_w - vis_w) * 0.5;
        cam_x.clamp(-lim, lim)
    } else {
        0.0
    };
    let cy = if room_h > vis_h {
        let lim = (room_h - vis_h) * 0.5;
        cam_y.clamp(-lim, lim)
    } else {
        0.0
    };
    (cx, cy)
}

impl RustiEngine {
    pub fn clamp_camera_to_active_room(&mut self) {
        let Some(room) = self.active_room() else { return };
        if !room.clamp_camera {
            return;
        }
        let (rw, rh) = (self.room_width(), self.room_height());
        let (cx, cy) = clamp_camera_to_room_bounds(
            self.camera.x, self.camera.y, self.camera.scale,
            self.stage_w, self.stage_h, rw, rh,
        );
        self.camera.x = cx;
        self.camera.y = cy;
    }

    pub fn active_room(&self) -> Option<&RoomDef> {
        let idx = self.room_state.active_room_idx?;
        self.project.rooms.get(idx)
    }

    pub fn active_room_name(&self) -> Option<&str> {
        self.room_state.active_room_name.as_deref()
    }

    pub fn room_width(&self) -> f32 {
        if self.room_state.active_room_idx.is_some() {
            self.room_state.active_room_width.max(1) as f32
        } else {
            self.stage_w
        }
    }

    pub fn room_height(&self) -> f32 {
        if self.room_state.active_room_idx.is_some() {
            self.room_state.active_room_height.max(1) as f32
        } else {
            self.stage_h
        }
    }

    pub fn find_room_idx(&self, name: &str) -> Option<usize> {
        let target = name.trim();
        if target.is_empty() {
            return None;
        }
        self.project.rooms.iter().position(|r| r.name.eq_ignore_ascii_case(target))
    }

    /// Queues a safe deferred transition to `name` (ignored if room does not exist).
    /// Returns `true` if a valid room transition was queued.
    pub fn goto_room(&mut self, name: &str) -> bool {
        if let Some(idx) = self.find_room_idx(name) {
            self.room_state.pending_room_goto = Some(self.project.rooms[idx].name.clone());
            return true;
        }
        false
    }

    /// Queues a safe deferred restart of the currently active room.
    /// Returns `true` if an active room was queued for restart.
    pub fn restart_room(&mut self) -> bool {
        if let Some(name) = self.room_state.active_room_name.clone() {
            self.room_state.pending_room_goto = Some(name);
            return true;
        }
        false
    }

    /// Tilemaps (with layer offsets) active for collision and debug overlay in the current room.
    pub fn active_room_tilemaps(&self) -> Vec<(&crate::tilemap::TilemapData, f32, f32)> {
        if let Some(room) = self.active_room() {
            let mut out = Vec::new();
            for layer in &room.layers {
                if let RoomLayerKind::Tilemap { tilemap, offset_x, offset_y } = &layer.kind {
                    if let Some(map) = self.tilemaps.iter().find(|t| t.name.eq_ignore_ascii_case(tilemap.trim())) {
                        let ox = if offset_x.is_finite() { *offset_x } else { 0.0 };
                        let oy = if offset_y.is_finite() { *offset_y } else { 0.0 };
                        out.push((map, ox, oy));
                    }
                }
            }
            return out;
        }
        self.tilemaps.get(self.active_tilemap).map(|m| vec![(m, 0.0, 0.0)]).unwrap_or_default()
    }

    /// Primary tilemap index for legacy single-map ops (`None` if active room has no tilemap layer).
    pub fn active_primary_tilemap_index(&self) -> Option<usize> {
        if self.room_state.active_room_idx.is_some() {
            return self.room_state.active_tilemap_indices.first().copied();
        }
        (self.active_tilemap < self.tilemaps.len()).then_some(self.active_tilemap)
    }

    pub(crate) fn active_primary_tilemap_with_offset(&self) -> Option<(&crate::tilemap::TilemapData, f32, f32)> {
        self.active_room_tilemaps().into_iter().next()
    }

    pub(crate) fn any_active_tilemap(&self, mut f: impl FnMut(&crate::tilemap::TilemapData, f32, f32) -> bool) -> bool {
        if let Some(room) = self.active_room() {
            for layer in &room.layers {
                if let RoomLayerKind::Tilemap { tilemap, offset_x, offset_y } = &layer.kind {
                    if let Some(map) = self.tilemaps.iter().find(|t| t.name.eq_ignore_ascii_case(tilemap.trim())) {
                        let ox = if offset_x.is_finite() { *offset_x } else { 0.0 };
                        let oy = if offset_y.is_finite() { *offset_y } else { 0.0 };
                        if f(map, ox, oy) { return true; }
                    }
                }
            }
            return false;
        }
        self.tilemaps.get(self.active_tilemap).is_some_and(|m| f(m, 0.0, 0.0))
    }

    /// Selects and loads the initial room on project start/reset.
    /// Returns `false` if the project defines no rooms (legacy path unchanged).
    pub(crate) fn init_initial_room(&mut self) -> bool {
        if self.project.rooms.is_empty() {
            self.room_state.active_room_name = None;
            self.room_state.active_room_idx = None;
            self.room_state.pending_room_goto = None;
            self.room_state.active_room_width = self.stage_w.round() as u32;
            self.room_state.active_room_height = self.stage_h.round() as u32;
            self.room_state.active_tilemap_indices.clear();
            return false;
        }
        let idx = self
            .project
            .initial_room
            .as_deref()
            .and_then(|n| self.find_room_idx(n))
            .unwrap_or(0);
        self.enter_room_now(idx, false);
        true
    }

    pub(crate) fn enter_room_now(&mut self, room_idx: usize, fire_create: bool) {
        let Some(room) = self.project.rooms.get(room_idx).cloned() else { return };

        // Preserve stage global variables across room transitions.
        let saved_stage_vars = self
            .stage_id
            .and_then(|sid| self.pool.items.get(&sid))
            .map(|s| s.variables.clone());

        self.pool.clear_keep_ids();
        self.stage_id = None;
        self.threads.clear();
        self.bc_threads.clear();
        self.broadcast_queue.clear();
        self.active_event_payload = Value::Null;
        self.active_thread_idx = None;
        self.proc_base_depth = 0;
        self.event_depth = 0;
        self.in_draw_gui = false;
        self.draw_queue.clear();
        self.gui_draw_queue.clear();
        self.surfaces.reset_target();
        self.camera = CameraState::default();

        // Update logical room dimensions WITHOUT altering viewport `stage_w`/`stage_h`.
        let rw = room.width.clamp(160, 32768);
        let rh = room.height.clamp(160, 32768);
        self.room_state.active_room_name = Some(room.name.clone());
        self.room_state.active_room_idx = Some(room_idx);
        self.room_state.active_room_width = rw;
        self.room_state.active_room_height = rh;
        self.clamp_camera_to_active_room();

        // Activate tilemaps referenced by the room's Tilemap layers.
        self.room_state.active_tilemap_indices.clear();
        for layer in &room.layers {
            if let RoomLayerKind::Tilemap { tilemap, .. } = &layer.kind {
                if let Some(ti) = self.tilemaps.iter().position(|t| t.name.eq_ignore_ascii_case(tilemap.trim())) {
                    if !self.room_state.active_tilemap_indices.contains(&ti) {
                        self.room_state.active_tilemap_indices.push(ti);
                    }
                }
            }
        }
        if let Some(&first_tm) = self.room_state.active_tilemap_indices.first() {
            self.active_tilemap = first_tm;
        }

        // Re-spawn stage instance (if any) preserving global variables.
        if let Some(stage_tpl) = self.templates.iter().find(|t| t.is_stage).cloned() {
            let sid = self.pool.spawn_immediate(&stage_tpl, stage_tpl.x, stage_tpl.y);
            self.stage_id = Some(sid);
            self.bind_instance_var_table(sid);
            if let (Some(vars), Some(stage)) = (saved_stage_vars, self.pool.items.get_mut(&sid)) {
                stage.variables.copy_from(&vars);
            }
        }

        // Instantiate `Instances` layers in order, applying layer `depth` and overrides.
        let mut spawned_ids = Vec::new();
        for layer in &room.layers {
            let RoomLayerKind::Instances { items } = &layer.kind else { continue };
            for def in items {
                let Some(tpl_idx) = self.find_template_idx(&def.object) else { continue };
                if self.templates[tpl_idx].is_stage {
                    continue;
                }
                let tpl = self.templates[tpl_idx].clone();
                let id = self.pool.spawn_immediate(&tpl, def.x, def.y);
                self.bind_instance_var_table(id);
                if let Some(inst) = self.pool.items.get_mut(&id) {
                    inst.depth = layer.depth;
                    if let Some(sx) = def.scale_x.filter(|v| v.is_finite()) { inst.scale_x = sx; }
                    if let Some(sy) = def.scale_y.filter(|v| v.is_finite()) { inst.scale_y = sy; }
                    if let Some(rot) = def.rotation.filter(|v| v.is_finite()) { inst.direction = wrap_dir(rot); }
                    if let Some(vis) = def.visible { inst.visible = vis; }
                }
                spawned_ids.push(id);
            }
        }

        if fire_create {
            for id in spawned_ids {
                if let Some(inst) = self.pool.items.get_mut(&id) {
                    inst.create_event_fired = true;
                }
                self.run_lifecycle_hat_now(id, "event_on_create", true);
            }
        }
        self.sync_sprites_mirror();
    }

    /// Applies any queued room transition cleanly at the end of a tick and clamps camera if enabled.
    pub(crate) fn flush_pending_room_goto(&mut self) {
        if let Some(target) = self.room_state.pending_room_goto.take() {
            if let Some(idx) = self.find_room_idx(&target) {
                self.enter_room_now(idx, true);
            }
        }
        self.clamp_camera_to_active_room();
    }

    pub(crate) fn try_exec_room_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "room_goto" => {
                let room = self.eval_str_input(inst_id, inputs, "ROOM");
                let _ = self.goto_room(&room);
                true
            }
            "room_restart" => {
                let _ = self.restart_room();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn try_eval_room_reporter(&self, opcode: &str) -> Option<Value> {
        match opcode {
            "room_current" => Some(json!(self.active_room_name().unwrap_or(""))),
            "room_width" => Some(json!(self.room_width())),
            "room_height" => Some(json!(self.room_height())),
            _ => None,
        }
    }
}

