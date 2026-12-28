use crate::audio::AudioEngine;
use crate::bytecode::{CompiledProgram, VarStore};
use crate::bytecode_vm::BcThreadState;
use crate::costume_metrics::CostumeMetrics;
use crate::instances::{DeferredOp, InstancePool, ObjectTemplate};
use crate::project::{RustiProject, TilemapData};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

pub use crate::vm_helpers::{normalize_key_name, CameraState, InputState, SpriteState};

pub(crate) const MAX_OPS_PER_TICK: usize = 2000;
pub(crate) const MAX_ALL_AT_ONCE_OPS_PER_TICK: usize = 100_000;
pub(crate) const MAX_LOOP_ITERS_PER_TICK: usize = 10_000;
const MAX_DEFERRED_PASSES: usize = 8;

#[derive(Debug, Clone)]
pub(crate) enum Frame {
    Chain { next_block: Option<String> },
    Forever { body_start: String },
    Repeat { body_start: String, remaining: i64 },
    RepeatUntil { body_start: String, control_block: String },
    While { body_start: String, control_block: String },
    For { body_start: String, var_name: String, current: f32, end: f32, step: f32 },
    Switch,
    AllAtOnce,
    Wait { remaining: f32 },
    WaitUntil { control_block: String },
    Proc { args: HashMap<String, Value>, warp: bool, next_block: Option<String>, is_reporter_root: bool },
}

#[derive(Debug, Clone)]
pub(crate) struct BroadcastMsg {
    pub(crate) name: String,
    pub(crate) target: Option<String>,
    pub(crate) payload: Value,
}

#[derive(Debug, Clone)]
pub(crate) struct ThreadState {
    pub(crate) instance_id: u64,
    pub(crate) stack: Vec<Frame>,
    pub(crate) current: Option<String>,
    pub(crate) done: bool,
    pub(crate) event_payload: Value,
    pub(crate) event_return: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct RustiEngine {
    pub project: RustiProject,
    pub templates: Vec<ObjectTemplate>,
    pub(crate) template_idx_map: HashMap<String, usize>,
    pub pool: InstancePool,
    pub sprites: Vec<SpriteState>,
    sprites_baseline: Vec<SpriteState>,
    pub tilemaps: Vec<TilemapData>,
    pub active_tilemap: usize,
    pub room_state: crate::rooms::RoomRuntimeState,
    pub camera: CameraState, pub audio: AudioEngine,
    pub dt: f32, pub elapsed: f32, pub smooth_fps: f32, pub target_fps: u32, pub stage_w: f32, pub stage_h: f32, pub input: InputState, pub tick_count: u64,
    pub last_event_return: Value, pub lists: HashMap<String, Vec<Value>>, pub maps: HashMap<String, HashMap<String, Value>>,
    pub draw_queue: crate::draw_2d::DrawQueue, pub gui_draw_queue: crate::draw_2d::DrawQueue,
    pub surfaces: crate::surfaces::SurfaceManager, pub smooth_textures: bool, pub smooth_textures_runtime: bool, pub current_font: String,
    pub(crate) font_cache: HashMap<String, std::sync::Arc<crate::bitmap_font_data::BitmapFont>>,
    pub(crate) in_draw_gui: bool, pub(crate) threads: Vec<ThreadState>, pub(crate) bc_threads: Vec<BcThreadState>,
    pub(crate) compiled: Arc<CompiledProgram>,
    pub(crate) stage_id: Option<u64>,
    pub(crate) global_vars: VarStore,
    pub costume_metrics: Vec<Vec<CostumeMetrics>>,
    pub(crate) ids_scratch: Vec<u64>,
    pub(crate) broadcast_queue: Vec<BroadcastMsg>,
    pub(crate) active_event_payload: Value,
    pub(crate) active_thread_idx: Option<usize>,
    pub(crate) proc_base_depth: usize,
    pub(crate) last_proc_return: Value,
    pub(crate) procedures: Vec<HashMap<String, crate::vm_procedures::ProcDef>>,
    pub(crate) event_depth: u8,
    pub(crate) rng_state: u64,
    pub sys_dialog: crate::sys_dialog::SysDialogState,
    pub loading_screen: crate::loading_screen::LoadingScreenState,
    pub render_scale: f32,
    pub antialiasing_strength: f32,
    pub fullscreen_runtime: bool,
    pub time_scale: f32,
    pub pending_fps_cap: Option<u32>,
    pub pending_fullscreen: Option<bool>,
    pub pending_vsync: Option<bool>,
    pub pending_perf_hud: Option<bool>,
}

impl RustiEngine {
    pub fn load_from_folder(path: impl AsRef<Path>) -> Result<Self, String> {
        Ok(Self::from_project(RustiProject::load_from_folder(path)?))
    }

    pub fn from_project(project: RustiProject) -> Self {
        let templates: Vec<ObjectTemplate> = project.objects.iter().enumerate().map(|(i, d)| ObjectTemplate::from_sprite_def(i, d)).collect();
        let template_idx_map: HashMap<String, usize> = templates.iter().map(|t| (t.name.to_ascii_lowercase(), t.template_idx)).collect();
        let tilemaps = project.tilemaps.clone();
        let target_fps = if project.settings.target_fps == 0 { 0 } else { project.settings.target_fps.clamp(10, 240) };
        let init_fps = if target_fps == 0 { 60.0 } else { target_fps as f32 };
        let stage_w = project.settings.stage_width.clamp(160, 4096) as f32;
        let stage_h = project.settings.stage_height.clamp(160, 4096) as f32;
        let smooth_textures = project.settings.smooth_textures;
        let render_scale = if project.settings.render_scale.is_finite() { project.settings.render_scale.clamp(0.25, 1.0) } else { 1.0 };
        let antialiasing_strength = if project.settings.antialiasing_strength.is_finite() { project.settings.antialiasing_strength.clamp(0.0, 1.0) } else { 1.0 };
        let smooth_runtime = smooth_textures && antialiasing_strength > 0.01;
        let fullscreen_runtime = project.settings.fullscreen;
        let root_path = project.root_path.clone();
        let mut audio = AudioEngine::new(root_path);
        audio.set_registry(&project.sounds);
        let mut engine = Self {
            project, templates, template_idx_map, pool: InstancePool::new(),
            sprites: Vec::new(), sprites_baseline: Vec::new(),
            tilemaps, active_tilemap: 0,
            room_state: crate::rooms::RoomRuntimeState::from_stage(stage_w.round() as u32, stage_h.round() as u32),
            camera: CameraState::default(), audio,
            dt: 1.0 / init_fps, elapsed: 0.0, smooth_fps: init_fps,
            target_fps, stage_w, stage_h, input: InputState::default(),
            tick_count: 0, last_event_return: Value::Null,
            lists: HashMap::new(), maps: HashMap::new(),
            draw_queue: crate::draw_2d::DrawQueue::new(), gui_draw_queue: crate::draw_2d::DrawQueue::new(),
            surfaces: crate::surfaces::SurfaceManager::new(), smooth_textures, smooth_textures_runtime: smooth_runtime,
            current_font: crate::bitmap_font_data::DEFAULT_FONT_NAME.to_string(), font_cache: HashMap::new(), in_draw_gui: false,
            threads: Vec::new(), bc_threads: Vec::new(), compiled: Arc::new(CompiledProgram::default()),
            stage_id: None, global_vars: VarStore::new(), costume_metrics: Vec::new(), ids_scratch: Vec::new(),
            broadcast_queue: Vec::new(), active_event_payload: Value::Null, active_thread_idx: None,
            proc_base_depth: 0, last_proc_return: Value::Null,
            procedures: Vec::new(), event_depth: 0, rng_state: 0x9E37_79B9_7F4A_7C15,
            sys_dialog: crate::sys_dialog::SysDialogState::default(),
            loading_screen: crate::loading_screen::LoadingScreenState::default(),
            render_scale, antialiasing_strength, fullscreen_runtime, time_scale: 1.0,
            pending_fps_cap: None, pending_fullscreen: None, pending_vsync: None, pending_perf_hud: None,
        };
        engine.rebuild_costume_metrics();
        engine.rebuild_proc_registry();
        if !engine.init_initial_room() { engine.spawn_initial_instances(); }
        engine.recompile_bytecode();
        engine
    }

    pub(crate) fn rebuild_costume_metrics(&mut self) {
        let prev = std::mem::take(&mut self.costume_metrics);
        self.costume_metrics = self
            .templates
            .iter()
            .enumerate()
            .map(|(ti, tpl)| {
                tpl.costumes
                    .iter()
                    .enumerate()
                    .map(|(ci, c)| match prev.get(ti).and_then(|v| v.get(ci)).copied() {
                        Some(mut m) if m.has_texture => { m.has_nine_slice = c.nine_slice.is_some(); m }
                        _ => CostumeMetrics::from_costume(c, None, false),
                    })
                    .collect()
            })
            .collect();
    }

    pub fn set_costume_texture_metrics(&mut self, tpl_idx: usize, costume_idx: usize, tex_w: usize, tex_h: usize) {
        if let (Some(cref), Some(slot)) = (
            self.templates.get(tpl_idx).and_then(|t| t.costumes.get(costume_idx)),
            self.costume_metrics.get_mut(tpl_idx).and_then(|v| v.get_mut(costume_idx)),
        ) {
            *slot = CostumeMetrics::from_costume(cref, Some((tex_w as f32, tex_h as f32)), true);
        }
    }

    /// Rebuilds `costume_metrics[tpl_idx]` from scratch so re-indexed `.rml` costumes never inherit stale sizes.
    pub fn reset_object_costume_metrics(&mut self, tpl_idx: usize) {
        if let (Some(tpl), Some(slot)) = (self.templates.get(tpl_idx), self.costume_metrics.get_mut(tpl_idx)) {
            *slot = tpl.costumes.iter().map(|c| CostumeMetrics::from_costume(c, None, false)).collect();
        }
    }

    pub fn set_smooth_textures(&mut self, smooth: bool) { self.smooth_textures = smooth; self.smooth_textures_runtime = smooth; }
    fn spawn_initial_instances(&mut self) {
        self.pool.clear();
        self.stage_id = None;
        for tpl in &self.templates {
            if tpl.spawn_on_start {
                let id = self.pool.spawn_immediate(tpl, tpl.x, tpl.y);
                if tpl.is_stage { self.stage_id = Some(id); }
            }
        }
        self.sync_sprites_mirror();
    }

    pub fn reset(&mut self) {
        self.templates = self.project.objects.iter().enumerate().map(|(i, d)| ObjectTemplate::from_sprite_def(i, d)).collect();
        self.template_idx_map = self.templates.iter().map(|t| (t.name.to_ascii_lowercase(), t.template_idx)).collect();
        self.tilemaps = self.project.tilemaps.clone();
        self.camera = CameraState::default();
        self.audio.stop_all(); self.audio.set_registry(&self.project.sounds);
        self.last_event_return = Value::Null; self.elapsed = 0.0; self.tick_count = 0;
        self.lists.clear(); self.maps.clear(); self.draw_queue.clear(); self.gui_draw_queue.clear(); self.surfaces.reset();
        self.current_font = crate::bitmap_font_data::DEFAULT_FONT_NAME.to_string(); self.font_cache.clear();
        self.in_draw_gui = false;
        let init_aa = if self.project.settings.antialiasing_strength.is_finite() { self.project.settings.antialiasing_strength.clamp(0.0, 1.0) } else { 1.0 };
        self.set_smooth_textures(self.project.settings.smooth_textures && init_aa > 0.01);
        self.threads.clear(); self.bc_threads.clear(); self.broadcast_queue.clear(); self.active_event_payload = Value::Null;
        self.global_vars.clear(); self.proc_base_depth = 0; self.last_proc_return = Value::Null; self.event_depth = 0;
        self.input.prev_keys_down.clear();
        self.sys_dialog.reset(); self.loading_screen.reset();
        self.target_fps = if self.project.settings.target_fps == 0 { 0 } else { self.project.settings.target_fps.clamp(10, 240) };
        self.render_scale = if self.project.settings.render_scale.is_finite() { self.project.settings.render_scale.clamp(0.25, 1.0) } else { 1.0 };
        self.antialiasing_strength = if self.project.settings.antialiasing_strength.is_finite() { self.project.settings.antialiasing_strength.clamp(0.0, 1.0) } else { 1.0 };
        self.time_scale = 1.0;
        self.pending_fps_cap = None; self.pending_fullscreen = None; self.pending_vsync = None; self.pending_perf_hud = None;
        self.stage_w = self.project.settings.stage_width.clamp(160, 4096) as f32;
        self.stage_h = self.project.settings.stage_height.clamp(160, 4096) as f32;
        self.rebuild_costume_metrics(); self.rebuild_proc_registry();
        self.pool.clear(); self.stage_id = None;
        if !self.init_initial_room() { self.spawn_initial_instances(); }
        self.recompile_bytecode();
    }

    pub fn start_green_flag(&mut self) {
        self.apply_external_sprite_edits(); self.recompile_bytecode();
        self.draw_queue.clear(); self.gui_draw_queue.clear(); self.surfaces.reset(); self.in_draw_gui = false;
        self.threads.clear(); self.bc_threads.clear(); self.broadcast_queue.clear();
        for id in self.pool.sorted_ids() {
            if self.room_state.pending_room_goto.is_some() { break; }
            if self.pool.items.get(&id).is_some_and(|i| !i.create_event_fired) {
                if let Some(inst) = self.pool.items.get_mut(&id) { inst.create_event_fired = true; }
                self.run_lifecycle_hat_now(id, "event_on_create", true);
            }
        }
        if self.room_state.pending_room_goto.is_none() {
            for id in self.pool.sorted_ids() { self.queue_hat_threads(id, "event_whenflagclicked"); }
            self.flush_deferred_ops(); self.pool.update_hierarchy();
        }
        self.flush_pending_room_goto();
        self.surfaces.reset_target(); self.run_draw_gui_pass(); self.surfaces.reset_target();
        self.sync_sprites_mirror(); self.input.end_step();
    }

    pub(crate) fn find_template_idx(&self, name: &str) -> Option<usize> {
        let t = name.trim();
        self.template_idx_map.get(t).copied().or_else(|| self.template_idx_map.get(&t.to_ascii_lowercase()).copied())
    }

    fn compiled_hat_indices(&self, tpl_idx: usize, opcode: &str) -> &[usize] {
        let Some(ct) = self.compiled.templates.get(tpl_idx) else { return &[] };
        match opcode {
            "event_whenflagclicked" => &ct.green_flag, "event_on_create" => &ct.on_create,
            "event_on_step" => &ct.on_step, "event_on_destroy" => &ct.on_destroy,
            "event_on_draw_gui" => &ct.on_draw_gui, _ => &[],
        }
    }

    fn queue_hat_threads(&mut self, inst_id: u64, opcode: &str) {
        let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else { return };
        let prog = Arc::clone(&self.compiled);
        let Some(ct) = prog.templates.get(tpl_idx) else { return };
        let idxs: &[usize] = match opcode { "event_whenflagclicked" => &ct.green_flag, "event_on_step" => &ct.on_step, _ => return };
        if !idxs.is_empty() { self.queue_compiled_scripts(inst_id, tpl_idx, idxs); }
    }

    pub(crate) fn run_lifecycle_hat_now(&mut self, inst_id: u64, opcode: &str, keep_alive: bool) {
        let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else { return };
        let prog = Arc::clone(&self.compiled);
        let idxs: &[usize] = match prog.templates.get(tpl_idx) {
            Some(ct) => match opcode { "event_on_create" => &ct.on_create, "event_on_destroy" => &ct.on_destroy, "event_on_draw_gui" => &ct.on_draw_gui, _ => &[] },
            None => &[],
        };
        if !idxs.is_empty() { self.run_compiled_scripts_now(inst_id, tpl_idx, idxs, keep_alive); }
    }

    pub fn step(&mut self, raw_dt: f32) {
        self.sys_dialog.poll();
        self.loading_screen.poll();
        self.apply_external_sprite_edits(); self.draw_queue.clear(); self.gui_draw_queue.clear();
        let raw_clamped = raw_dt.clamp(0.0001, 0.1);
        let clamped_dt = raw_clamped * self.time_scale.clamp(0.0, 8.0);
        self.dt = clamped_dt; self.elapsed += clamped_dt;
        self.audio.step(clamped_dt as f64); self.step_visual_timers(clamped_dt); self.step_animations(clamped_dt);
        self.smooth_fps = self.smooth_fps * 0.85 + (1.0 / raw_clamped) * 0.15;
        self.tick_count += 1;
        if self.compiled.has_any_on_step {
            let mut ids = std::mem::take(&mut self.ids_scratch);
            ids.clear(); ids.extend(self.pool.items.keys().copied()); ids.sort_unstable();
            for &id in &ids { self.queue_hat_threads(id, "event_on_step"); }
            self.ids_scratch = ids;
        }
        self.queue_key_pressed_hats();
        self.step_bc_threads();
        if self.room_state.pending_room_goto.is_none() {
            for ti in 0..self.threads.len() { if self.room_state.pending_room_goto.is_some() { break; } self.step_thread(ti); }
            self.threads.retain(|t| !t.done);
            if self.room_state.pending_room_goto.is_none() && !self.broadcast_queue.is_empty() { self.drain_broadcast_queue(); }
            if self.room_state.pending_room_goto.is_none() { self.flush_deferred_ops(); self.pool.update_hierarchy(); }
        }
        self.flush_pending_room_goto();
        self.surfaces.reset_target(); self.run_draw_gui_pass(); self.surfaces.reset_target();
        self.sync_sprites_mirror(); self.input.end_step();
    }

    pub fn flush_deferred_ops(&mut self) {
        for _ in 0..MAX_DEFERRED_PASSES {
            if self.pool.deferred.is_empty() { break; }
            let ops = std::mem::take(&mut self.pool.deferred);
            for op in ops {
                match op {
                    DeferredOp::Create { id, template_name, x, y } => {
                        let Some(tpl_idx) = self.find_template_idx(&template_name) else { self.pool.pending_init.remove(&id); continue };
                        let tpl = self.templates[tpl_idx].clone();
                        self.pool.insert_reserved(id, &tpl, x, y); self.bind_instance_var_table(id);
                        if let Some(inst) = self.pool.items.get_mut(&id) { inst.create_event_fired = true; }
                        if !self.compiled_hat_indices(tpl_idx, "event_on_create").is_empty() { self.run_lifecycle_hat_now(id, "event_on_create", true); }
                        self.apply_pending_init(id);
                    }
                    DeferredOp::Destroy { id } => {
                        let victims = self.pool.collect_destroy_cascade(id);
                        for &vid in &victims { self.run_lifecycle_hat_now(vid, "event_on_destroy", false); }
                        for &vid in &victims {
                            if self.stage_id == Some(vid) { self.stage_id = None; }
                            self.pool.remove(vid);
                        }
                        if victims.len() <= 8 {
                            self.threads.retain(|t| !victims.contains(&t.instance_id));
                            self.bc_threads.retain(|t| !victims.contains(&t.instance_id));
                        } else {
                            let set: HashSet<u64> = victims.into_iter().collect();
                            self.threads.retain(|t| !set.contains(&t.instance_id));
                            self.bc_threads.retain(|t| !set.contains(&t.instance_id));
                        }
                    }
                }
            }
        }
    }

    fn apply_external_sprite_edits(&mut self) {
        for (sp, base) in self.sprites.iter().zip(self.sprites_baseline.iter()) {
            if sp.instance_id == 0 || sp.instance_id != base.instance_id { continue; }
            let Some(inst) = self.pool.items.get_mut(&sp.instance_id) else { continue };
            if sp.x != base.x { inst.x = sp.x; }
            if sp.y != base.y { inst.y = sp.y; }
            if sp.direction != base.direction { inst.direction = sp.direction; }
            if sp.size != base.size { inst.size_pct = sp.size; }
            if sp.visible != base.visible { inst.visible = sp.visible; }
            if sp.layer_order != base.layer_order { inst.depth = sp.layer_order; }
            if sp.alpha != base.alpha { inst.alpha = sp.alpha.clamp(0.0, 1.0); }
            if sp.scale_x != base.scale_x { inst.scale_x = sp.scale_x; }
            if sp.scale_y != base.scale_y { inst.scale_y = sp.scale_y; }
            if sp.blend_mode != base.blend_mode { inst.blend_mode = sp.blend_mode; }
            if sp.tint != base.tint { inst.tint = sp.tint; }
            if sp.flash_color != base.flash_color { inst.flash_color = sp.flash_color; }
            if sp.flash_amount != base.flash_amount { inst.flash_amount = sp.flash_amount.clamp(0.0, 1.0); }
            if sp.current_costume != base.current_costume { inst.current_costume = sp.current_costume; }
            if sp.rotation_style != base.rotation_style { inst.rotation_style.clone_from(&sp.rotation_style); }
            if sp.hitbox != base.hitbox { inst.hitbox = sp.hitbox.clone(); }
            if sp.variables != base.variables { inst.variables.copy_from(&sp.variables); }
        }
    }

    pub(crate) fn sync_sprites_mirror(&mut self) {
        let mut ids = std::mem::take(&mut self.ids_scratch);
        ids.clear();
        ids.extend(self.pool.items.keys().copied());
        ids.sort_unstable();
        self.sprites.truncate(ids.len());
        self.sprites_baseline.truncate(ids.len());
        for (i, &id) in ids.iter().enumerate() {
            let inst = &self.pool.items[&id];
            if let Some(sp) = self.sprites.get_mut(i) { sp.update_from_instance(inst); } else { self.sprites.push(SpriteState::from_instance(inst)); }
            if let Some(b) = self.sprites_baseline.get_mut(i) { b.update_from_instance(inst); } else { self.sprites_baseline.push(SpriteState::from_instance(inst)); }
        }
        self.ids_scratch = ids;
    }
}
