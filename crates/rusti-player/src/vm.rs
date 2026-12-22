use crate::audio::AudioEngine;
use crate::instances::{DeferredOp, InstancePool, ObjectTemplate};
use crate::project::{RustiProject, TilemapData};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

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
    pub pool: InstancePool,
    pub sprites: Vec<SpriteState>,
    sprites_baseline: Vec<SpriteState>,
    pub tilemaps: Vec<TilemapData>,
    pub active_tilemap: usize,
    pub camera: CameraState,
    pub audio: AudioEngine,
    pub dt: f32,
    pub elapsed: f32,
    pub smooth_fps: f32,
    pub target_fps: u32,
    pub stage_w: f32,
    pub stage_h: f32,
    pub input: InputState,
    pub tick_count: u64,
    pub last_event_return: Value,
    pub lists: HashMap<String, Vec<Value>>,
    pub maps: HashMap<String, HashMap<String, Value>>,
    pub draw_queue: crate::draw_2d::DrawQueue,
    pub gui_draw_queue: crate::draw_2d::DrawQueue,
    pub surfaces: crate::surfaces::SurfaceManager,
    pub smooth_textures: bool,
    pub current_font: String,
    pub(crate) font_cache: HashMap<String, std::sync::Arc<crate::bitmap_font_data::BitmapFont>>,
    pub(crate) in_draw_gui: bool,
    pub(crate) threads: Vec<ThreadState>,
    pub(crate) broadcast_queue: Vec<BroadcastMsg>,
    pub(crate) active_event_payload: Value,
    pub(crate) active_thread_idx: Option<usize>,
    pub(crate) proc_base_depth: usize,
    pub(crate) last_proc_return: Value,
    pub(crate) procedures: Vec<HashMap<String, crate::vm_procedures::ProcDef>>,
    pub(crate) event_depth: u8,
    pub(crate) rng_state: u64,
}

impl RustiEngine {
    pub fn load_from_folder(path: impl AsRef<Path>) -> Result<Self, String> {
        Ok(Self::from_project(RustiProject::load_from_folder(path)?))
    }

    pub fn from_project(project: RustiProject) -> Self {
        let templates: Vec<ObjectTemplate> = project
            .objects
            .iter()
            .enumerate()
            .map(|(i, d)| ObjectTemplate::from_sprite_def(i, d))
            .collect();
        let tilemaps = project.tilemaps.clone();
        let target_fps = project.settings.target_fps.clamp(10, 240);
        let stage_w = project.settings.stage_width.clamp(160, 4096) as f32;
        let stage_h = project.settings.stage_height.clamp(160, 4096) as f32;
        let smooth_textures = project.settings.smooth_textures;
        let root_path = project.root_path.clone();
        let mut audio = AudioEngine::new(root_path);
        audio.set_registry(&project.sounds);
        let mut engine = Self {
            project, templates, pool: InstancePool::new(),
            sprites: Vec::new(), sprites_baseline: Vec::new(),
            tilemaps, active_tilemap: 0, camera: CameraState::default(), audio,
            dt: 1.0 / (target_fps as f32), elapsed: 0.0, smooth_fps: target_fps as f32,
            target_fps, stage_w, stage_h, input: InputState::default(),
            tick_count: 0, last_event_return: Value::Null,
            lists: HashMap::new(), maps: HashMap::new(),
            draw_queue: crate::draw_2d::DrawQueue::new(), gui_draw_queue: crate::draw_2d::DrawQueue::new(),
            surfaces: crate::surfaces::SurfaceManager::new(), smooth_textures,
            current_font: crate::bitmap_font_data::DEFAULT_FONT_NAME.to_string(), font_cache: HashMap::new(), in_draw_gui: false,
            threads: Vec::new(), broadcast_queue: Vec::new(),
            active_event_payload: Value::Null, active_thread_idx: None,
            proc_base_depth: 0, last_proc_return: Value::Null,
            procedures: Vec::new(), event_depth: 0, rng_state: 0x9E37_79B9_7F4A_7C15,
        };
        engine.rebuild_proc_registry();
        engine.spawn_initial_instances();
        engine
    }

    fn spawn_initial_instances(&mut self) {
        self.pool.clear();
        for tpl in &self.templates {
            if tpl.spawn_on_start {
                self.pool.spawn_immediate(tpl, tpl.x, tpl.y);
            }
        }
        self.sync_sprites_mirror();
    }

    pub fn reset(&mut self) {
        self.templates = self
            .project
            .objects
            .iter()
            .enumerate()
            .map(|(i, d)| ObjectTemplate::from_sprite_def(i, d))
            .collect();
        self.tilemaps = self.project.tilemaps.clone();
        self.camera = CameraState::default();
        self.audio.stop_all();
        self.audio.set_registry(&self.project.sounds);
        self.last_event_return = Value::Null; self.elapsed = 0.0; self.tick_count = 0;
        self.lists.clear(); self.maps.clear(); self.draw_queue.clear(); self.gui_draw_queue.clear(); self.surfaces.reset();
        self.current_font = crate::bitmap_font_data::DEFAULT_FONT_NAME.to_string(); self.font_cache.clear();
        self.in_draw_gui = false; self.smooth_textures = self.project.settings.smooth_textures;
        self.threads.clear(); self.broadcast_queue.clear(); self.active_event_payload = Value::Null;
        self.proc_base_depth = 0; self.last_proc_return = Value::Null; self.event_depth = 0;
        self.input.prev_keys_down.clear();
        self.rebuild_proc_registry();
        self.spawn_initial_instances();
    }

    pub fn start_green_flag(&mut self) {
        self.apply_external_sprite_edits();
        self.draw_queue.clear(); self.gui_draw_queue.clear(); self.surfaces.reset(); self.in_draw_gui = false;
        self.threads.clear();
        self.broadcast_queue.clear();
        let ids = self.pool.sorted_ids();
        for id in ids {
            let needs_create = self.pool.items.get(&id).is_some_and(|i| !i.create_event_fired);
            if needs_create {
                if let Some(inst) = self.pool.items.get_mut(&id) {
                    inst.create_event_fired = true;
                }
                self.run_lifecycle_hat_now(id, "event_on_create", true);
            }
        }
        for id in self.pool.sorted_ids() {
            self.queue_hat_threads(id, "event_whenflagclicked");
        }
        self.flush_deferred_ops();
        self.pool.update_hierarchy();
        self.surfaces.reset_target();
        self.run_draw_gui_pass();
        self.surfaces.reset_target();
        self.sync_sprites_mirror();
        self.input.end_step();
    }

    pub(crate) fn find_template_idx(&self, name: &str) -> Option<usize> {
        let target = name.trim();
        self.templates
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(target))
    }

    fn hat_starts(&self, tpl_idx: usize, opcode: &str) -> Vec<String> {
        let Some(tpl) = self.templates.get(tpl_idx) else {
            return Vec::new();
        };
        let mut starts: Vec<(String, Option<String>)> = tpl
            .blocks
            .iter()
            .filter(|(_, b)| b.top_level && b.opcode == opcode)
            .map(|(id, b)| (id.clone(), b.next.clone()))
            .collect();
        starts.sort_by(|a, b| a.0.cmp(&b.0));
        starts.into_iter().filter_map(|(_, next)| next).collect()
    }

    fn queue_hat_threads(&mut self, inst_id: u64, opcode: &str) {
        let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else {
            return;
        };
        for first_block in self.hat_starts(tpl_idx, opcode) {
            self.threads.push(ThreadState {
                instance_id: inst_id,
                stack: Vec::new(),
                current: Some(first_block),
                done: false,
                event_payload: Value::Null,
                event_return: None,
            });
        }
    }

    pub(crate) fn run_lifecycle_hat_now(&mut self, inst_id: u64, opcode: &str, keep_alive: bool) {
        let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else {
            return;
        };
        for first_block in self.hat_starts(tpl_idx, opcode) {
            let ti = self.threads.len();
            self.threads.push(ThreadState {
                instance_id: inst_id,
                stack: Vec::new(),
                current: Some(first_block),
                done: false,
                event_payload: Value::Null,
                event_return: None,
            });
            self.step_thread(ti);
            if !keep_alive && ti < self.threads.len() {
                self.threads[ti].done = true;
            }
        }
        self.threads.retain(|t| !t.done);
    }

    pub fn step(&mut self, raw_dt: f32) {
        self.apply_external_sprite_edits(); self.draw_queue.clear(); self.gui_draw_queue.clear();
        let clamped_dt = raw_dt.clamp(0.0001, 0.1);
        self.dt = clamped_dt;
        self.elapsed += clamped_dt;
        self.audio.step(clamped_dt as f64);
        self.step_visual_timers(clamped_dt);
        self.smooth_fps = self.smooth_fps * 0.85 + (1.0 / clamped_dt) * 0.15;
        self.tick_count += 1;

        for id in self.pool.sorted_ids() {
            self.queue_hat_threads(id, "event_on_step");
        }

        let thread_count = self.threads.len();
        for ti in 0..thread_count {
            self.step_thread(ti);
        }
        self.threads.retain(|t| !t.done);

        self.drain_broadcast_queue();

        self.flush_deferred_ops();
        self.pool.update_hierarchy();
        self.surfaces.reset_target();
        self.run_draw_gui_pass();
        self.surfaces.reset_target();
        self.sync_sprites_mirror();
        self.input.end_step();
    }

    pub fn flush_deferred_ops(&mut self) {
        for _ in 0..MAX_DEFERRED_PASSES {
            if self.pool.deferred.is_empty() {
                break;
            }
            let ops = std::mem::take(&mut self.pool.deferred);
            for op in ops {
                match op {
                    DeferredOp::Create { id, template_name, x, y } => {
                        let Some(tpl_idx) = self.find_template_idx(&template_name) else {
                            continue;
                        };
                        let tpl = self.templates[tpl_idx].clone();
                        self.pool.insert_reserved(id, &tpl, x, y);
                        if let Some(inst) = self.pool.items.get_mut(&id) {
                            inst.create_event_fired = true;
                        }
                        self.run_lifecycle_hat_now(id, "event_on_create", true);
                    }
                    DeferredOp::Destroy { id } => {
                        let victims = self.pool.collect_destroy_cascade(id);
                        for &vid in &victims {
                            self.run_lifecycle_hat_now(vid, "event_on_destroy", false);
                        }
                        for &vid in &victims {
                            self.pool.items.remove(&vid);
                        }
                        self.threads.retain(|t| !victims.contains(&t.instance_id));
                    }
                }
            }
        }
    }

    fn apply_external_sprite_edits(&mut self) {
        for (sp, base) in self.sprites.iter().zip(self.sprites_baseline.iter()) {
            if sp.instance_id == 0 || sp.instance_id != base.instance_id { continue; }
            let Some(inst) = self.pool.items.get_mut(&sp.instance_id) else { continue; };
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
            if sp.rotation_style != base.rotation_style { inst.rotation_style = sp.rotation_style.clone(); }
            if sp.hitbox != base.hitbox { inst.hitbox = sp.hitbox.clone(); }
            if sp.variables != base.variables { inst.variables = sp.variables.clone(); }
        }
    }

    pub(crate) fn sync_sprites_mirror(&mut self) {
        let mirrored: Vec<SpriteState> = self.pool.sorted_ids().into_iter().map(|id| SpriteState::from_instance(&self.pool.items[&id])).collect();
        self.sprites = mirrored.clone();
        self.sprites_baseline = mirrored;
    }
}
