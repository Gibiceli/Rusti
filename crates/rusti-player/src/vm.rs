use crate::physics;
use crate::project::{HitboxConfig, RustiProject, SpriteDef, TilemapData};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

const MAX_OPS_PER_TICK: usize = 2000;

#[derive(Debug, Clone)]
pub struct CameraState {
    pub x: f32,
    pub y: f32,
    pub dir: f32,
    pub scale: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            dir: 0.0,
            scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct InputState {
    pub keys_down: HashSet<String>,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub mouse_down: bool,
}

impl InputState {
    pub fn is_key_pressed(&self, raw_key: &str) -> bool {
        let norm = normalize_key_name(raw_key);
        if norm == "any" {
            return !self.keys_down.is_empty();
        }
        self.keys_down.contains(&norm)
    }

    pub fn set_key(&mut self, raw_key: &str, down: bool) {
        let norm = normalize_key_name(raw_key);
        if down {
            self.keys_down.insert(norm);
        } else {
            self.keys_down.remove(&norm);
        }
    }
}

pub fn normalize_key_name(raw: &str) -> String {
    let k = raw.trim().to_lowercase();
    match k.as_str() {
        "right arrow" | "flecha derecha" | "arrowright" | "right" | "derecha" => {
            "right arrow".to_string()
        }
        "left arrow" | "flecha izquierda" | "arrowleft" | "left" | "izquierda" => {
            "left arrow".to_string()
        }
        "up arrow" | "flecha arriba" | "arrowup" | "up" | "arriba" => "up arrow".to_string(),
        "down arrow" | "flecha abajo" | "arrowdown" | "down" | "abajo" => "down arrow".to_string(),
        "space" | "espacio" | " " => "space".to_string(),
        "any" | "cualquiera" => "any".to_string(),
        "enter" | "return" | "intro" => "enter".to_string(),
        "escape" | "esc" => "escape".to_string(),
        "ctrl" | "control" => "ctrl".to_string(),
        "shift" | "mayus" | "mayús" => "shift".to_string(),
        "alt" | "option" => "alt".to_string(),
        "tab" | "tabulador" => "tab".to_string(),
        "backspace" | "retroceso" => "backspace".to_string(),
        other => other.to_string(),
    }
}

#[derive(Debug, Clone)]
pub struct SpriteState {
    pub name: String,
    pub is_stage: bool,
    pub hitbox: HitboxConfig,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub direction: f32,
    pub visible: bool,
    pub layer_order: i32,
    pub current_costume: usize,
    pub rotation_style: String,
    pub variables: HashMap<String, Value>,
}

impl SpriteState {
    pub fn from_def(def: &SpriteDef) -> Self {
        Self {
            name: def.name.clone(),
            is_stage: def.is_stage,
            hitbox: def.hitbox.clone(),
            x: def.x,
            y: def.y,
            size: def.size,
            direction: def.direction,
            visible: def.visible,
            layer_order: def.layer_order,
            current_costume: def.current_costume,
            rotation_style: def.rotation_style.clone(),
            variables: def.variables.clone(),
        }
    }
}

#[derive(Debug, Clone)]
enum Frame {
    Chain {
        next_block: Option<String>,
    },
    Forever {
        body_start: String,
    },
    Repeat {
        body_start: String,
        remaining: i64,
    },
    RepeatUntil {
        body_start: String,
        condition_block: String,
    },
    Wait {
        remaining: f32,
    },
}

#[derive(Debug, Clone)]
struct ThreadState {
    sprite_idx: usize,
    stack: Vec<Frame>,
    current: Option<String>,
    done: bool,
}

#[derive(Debug, Clone)]
pub struct RustiEngine {
    pub project: RustiProject,
    pub sprites: Vec<SpriteState>,
    pub tilemaps: Vec<TilemapData>,
    pub active_tilemap: usize,
    pub camera: CameraState,
    pub dt: f32,
    pub elapsed: f32,
    pub smooth_fps: f32,
    pub target_fps: u32,
    pub stage_w: f32,
    pub stage_h: f32,
    pub input: InputState,
    pub tick_count: u64,
    threads: Vec<ThreadState>,
    broadcast_queue: Vec<String>,
    rng_state: u64,
}

impl RustiEngine {
    pub fn load_from_folder(path: impl AsRef<Path>) -> Result<Self, String> {
        let project = RustiProject::load_from_folder(path)?;
        Ok(Self::from_project(project))
    }

    pub fn from_project(project: RustiProject) -> Self {
        let sprites = project.objects.iter().map(SpriteState::from_def).collect();
        let tilemaps = project.tilemaps.clone();
        let target_fps = project.settings.target_fps.clamp(10, 240);
        Self {
            project,
            sprites,
            tilemaps,
            active_tilemap: 0,
            camera: CameraState::default(),
            dt: 1.0 / (target_fps as f32),
            elapsed: 0.0,
            smooth_fps: target_fps as f32,
            target_fps,
            stage_w: 480.0,
            stage_h: 360.0,
            input: InputState::default(),
            tick_count: 0,
            threads: Vec::new(),
            broadcast_queue: Vec::new(),
            rng_state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn reset(&mut self) {
        self.sprites = self
            .project
            .objects
            .iter()
            .map(SpriteState::from_def)
            .collect();
        self.tilemaps = self.project.tilemaps.clone();
        self.camera = CameraState::default();
        self.elapsed = 0.0;
        self.tick_count = 0;
        self.threads.clear();
        self.broadcast_queue.clear();
    }

    pub fn start_green_flag(&mut self) {
        self.threads.clear();
        self.broadcast_queue.clear();
        for (idx, def) in self.project.objects.iter().enumerate() {
            let mut starts: Vec<(String, Option<String>)> = def
                .blocks
                .iter()
                .filter(|(_, b)| b.top_level && b.opcode == "event_whenflagclicked")
                .map(|(id, b)| (id.clone(), b.next.clone()))
                .collect();
            starts.sort_by(|a, b| a.0.cmp(&b.0));
            for (_hat_id, next) in starts {
                if let Some(first_block) = next {
                    self.threads.push(ThreadState {
                        sprite_idx: idx,
                        stack: Vec::new(),
                        current: Some(first_block),
                        done: false,
                    });
                }
            }
        }
    }

    pub fn trigger_broadcast(&mut self, msg: &str) {
        let target_msg = msg.trim().to_lowercase();
        for (idx, def) in self.project.objects.iter().enumerate() {
            for b in def.blocks.values() {
                if b.top_level && b.opcode == "event_whenbroadcastreceived" {
                    let bmsg = field_str(&b.fields, "BROADCAST_OPTION")
                        .unwrap_or_default()
                        .trim()
                        .to_lowercase();
                    if bmsg == target_msg {
                        if let Some(next) = &b.next {
                            self.threads.push(ThreadState {
                                sprite_idx: idx,
                                stack: Vec::new(),
                                current: Some(next.clone()),
                                done: false,
                            });
                        }
                    }
                }
            }
        }
    }

    pub fn step(&mut self, raw_dt: f32) {
        let clamped_dt = raw_dt.clamp(0.0001, 0.1);
        self.dt = clamped_dt;
        self.elapsed += clamped_dt;
        let inst_fps = 1.0 / clamped_dt;
        self.smooth_fps = self.smooth_fps * 0.85 + inst_fps * 0.15;
        self.tick_count += 1;

        let thread_count = self.threads.len();
        for ti in 0..thread_count {
            self.step_thread(ti);
        }
        self.threads.retain(|t| !t.done);

        // Dispatch broadcasts queued during this tick
        let pending = std::mem::take(&mut self.broadcast_queue);
        for msg in pending {
            self.trigger_broadcast(&msg);
        }
    }

    fn step_thread(&mut self, ti: usize) {
        let sprite_idx = self.threads[ti].sprite_idx;
        let mut ops = 0usize;

        while ops < MAX_OPS_PER_TICK {
            // Check Wait frame first
            if let Some(Frame::Wait { remaining: rem }) = self.threads[ti].stack.last_mut() {
                *rem -= self.dt;
                if *rem > 0.0 {
                    return; // Still waiting this frame
                }
                self.threads[ti].stack.pop();
                continue;
            }

            let Some(block_id) = self.threads[ti].current.take() else {
                // End of current chain; pop enclosing frame
                match self.threads[ti].stack.pop() {
                    Some(Frame::Chain { next_block }) => {
                        self.threads[ti].current = next_block;
                        continue;
                    }
                    Some(Frame::Forever { body_start }) => {
                        self.threads[ti].stack.push(Frame::Forever {
                            body_start: body_start.clone(),
                        });
                        self.threads[ti].current = Some(body_start);
                        return; // Yield once per loop iteration (frame-based like Scratch/Rusti)
                    }
                    Some(Frame::Repeat {
                        body_start,
                        remaining,
                    }) => {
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
                    Some(Frame::RepeatUntil {
                        body_start,
                        condition_block,
                    }) => {
                        let cond = self.eval_bool_block(sprite_idx, &condition_block);
                        if !cond {
                            self.threads[ti].stack.push(Frame::RepeatUntil {
                                body_start: body_start.clone(),
                                condition_block,
                            });
                            self.threads[ti].current = Some(body_start);
                            return;
                        }
                        continue;
                    }
                    Some(Frame::Wait { remaining: _ }) => continue,
                    None => {
                        self.threads[ti].done = true;
                        return;
                    }
                }
            };

            let Some(block) = self.project.objects[sprite_idx]
                .blocks
                .get(&block_id)
                .cloned()
            else {
                continue;
            };
            ops += 1;

            match block.opcode.as_str() {
                "control_forever" => {
                    if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                        self.threads[ti]
                            .stack
                            .push(Frame::Forever { body_start: body.clone() });
                        self.threads[ti].current = Some(body);
                    }
                }
                "control_repeat" => {
                    let times = self.eval_num_input(sprite_idx, &block.inputs, "TIMES", 0.0).round() as i64;
                    if let Some(next) = block.next {
                        self.threads[ti]
                            .stack
                            .push(Frame::Chain { next_block: Some(next) });
                    }
                    if times > 0 {
                        if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                            self.threads[ti].stack.push(Frame::Repeat {
                                body_start: body.clone(),
                                remaining: times,
                            });
                            self.threads[ti].current = Some(body);
                        }
                    }
                }
                "control_repeat_until" => {
                    if let Some(next) = block.next {
                        self.threads[ti]
                            .stack
                            .push(Frame::Chain { next_block: Some(next) });
                    }
                    let cond_block = input_block_id(&block.inputs, "CONDITION");
                    let cond = cond_block
                        .as_deref()
                        .map(|cid| self.eval_bool_block(sprite_idx, cid))
                        .unwrap_or(true);
                    if !cond {
                        if let (Some(body), Some(cid)) =
                            (input_block_id(&block.inputs, "SUBSTACK"), cond_block)
                        {
                            self.threads[ti].stack.push(Frame::RepeatUntil {
                                body_start: body.clone(),
                                condition_block: cid,
                            });
                            self.threads[ti].current = Some(body);
                        }
                    }
                }
                "control_if" => {
                    let cond = self.eval_bool_input(sprite_idx, &block.inputs, "CONDITION");
                    if cond {
                        if let Some(body) = input_block_id(&block.inputs, "SUBSTACK") {
                            self.threads[ti]
                                .stack
                                .push(Frame::Chain { next_block: block.next });
                            self.threads[ti].current = Some(body);
                        } else {
                            self.threads[ti].current = block.next;
                        }
                    } else {
                        self.threads[ti].current = block.next;
                    }
                }
                "control_if_else" => {
                    let cond = self.eval_bool_input(sprite_idx, &block.inputs, "CONDITION");
                    let chosen = if cond {
                        input_block_id(&block.inputs, "SUBSTACK")
                    } else {
                        input_block_id(&block.inputs, "SUBSTACK2")
                    };
                    if let Some(body) = chosen {
                        self.threads[ti]
                            .stack
                            .push(Frame::Chain { next_block: block.next });
                        self.threads[ti].current = Some(body);
                    } else {
                        self.threads[ti].current = block.next;
                    }
                }
                "control_wait" => {
                    let secs = self
                        .eval_num_input(sprite_idx, &block.inputs, "DURATION", 0.0)
                        .max(0.0);
                    self.threads[ti].current = block.next;
                    if secs > 0.0 {
                        self.threads[ti].stack.push(Frame::Wait { remaining: secs });
                        return;
                    }
                }
                "control_stop" => {
                    let opt = field_str(&block.fields, "STOP_OPTION")
                        .unwrap_or_else(|| "this script".to_string());
                    if opt.contains("all") {
                        for t in &mut self.threads {
                            t.done = true;
                        }
                        return;
                    }
                    self.threads[ti].done = true;
                    return;
                }
                "event_broadcast" | "event_broadcastandwait" => {
                    let msg = self.eval_str_input(sprite_idx, &block.inputs, "BROADCAST_INPUT");
                    if !msg.is_empty() {
                        self.broadcast_queue.push(msg);
                    }
                    self.threads[ti].current = block.next;
                }
                _ => {
                    self.exec_command(sprite_idx, &block.opcode, &block.inputs, &block.fields);
                    self.threads[ti].current = block.next;
                }
            }
        }
    }

    fn exec_command(
        &mut self,
        sprite_idx: usize,
        opcode: &str,
        inputs: &HashMap<String, Value>,
        fields: &HashMap<String, Value>,
    ) {
        match opcode {
            // === Motion ===
            "motion_movesteps" => {
                let steps = self.eval_num_input(sprite_idx, inputs, "STEPS", 0.0);
                let rad = (90.0 - self.sprites[sprite_idx].direction).to_radians();
                self.sprites[sprite_idx].x += rad.cos() * steps;
                self.sprites[sprite_idx].y += rad.sin() * steps;
            }
            "motion_turnright" => {
                let deg = self.eval_num_input(sprite_idx, inputs, "DEGREES", 0.0);
                self.sprites[sprite_idx].direction = wrap_dir(self.sprites[sprite_idx].direction + deg);
            }
            "motion_turnleft" => {
                let deg = self.eval_num_input(sprite_idx, inputs, "DEGREES", 0.0);
                self.sprites[sprite_idx].direction = wrap_dir(self.sprites[sprite_idx].direction - deg);
            }
            "motion_gotoxy" => {
                let x = self.eval_num_input(sprite_idx, inputs, "X", 0.0);
                let y = self.eval_num_input(sprite_idx, inputs, "Y", 0.0);
                self.sprites[sprite_idx].x = x;
                self.sprites[sprite_idx].y = y;
            }
            "motion_changexby" => {
                let dx = self.eval_num_input(sprite_idx, inputs, "DX", 0.0);
                self.sprites[sprite_idx].x += dx;
            }
            "motion_setx" => {
                let x = self.eval_num_input(sprite_idx, inputs, "X", 0.0);
                self.sprites[sprite_idx].x = x;
            }
            "motion_changeyby" => {
                let dy = self.eval_num_input(sprite_idx, inputs, "DY", 0.0);
                self.sprites[sprite_idx].y += dy;
            }
            "motion_sety" => {
                let y = self.eval_num_input(sprite_idx, inputs, "Y", 0.0);
                self.sprites[sprite_idx].y = y;
            }
            "motion_pointindirection" => {
                let dir = self.eval_num_input(sprite_idx, inputs, "DIRECTION", 90.0);
                self.sprites[sprite_idx].direction = wrap_dir(dir);
            }
            "motion_ifonedgebounce" => {
                let sp = &self.sprites[sprite_idx];
                if let Some((nx, ny, ndir)) = physics::bounce_off_edge(
                    sp.x,
                    sp.y,
                    sp.direction,
                    sp.size,
                    &sp.hitbox,
                    self.stage_w,
                    self.stage_h,
                ) {
                    self.sprites[sprite_idx].x = nx;
                    self.sprites[sprite_idx].y = ny;
                    self.sprites[sprite_idx].direction = ndir;
                }
            }

            // === Looks ===
            "looks_show" => self.sprites[sprite_idx].visible = true,
            "looks_hide" => self.sprites[sprite_idx].visible = false,
            "looks_setsizeto" => {
                let s = self.eval_num_input(sprite_idx, inputs, "SIZE", 100.0);
                self.sprites[sprite_idx].size = s.max(1.0);
            }
            "looks_changesizeby" => {
                let ds = self.eval_num_input(sprite_idx, inputs, "CHANGE", 0.0);
                self.sprites[sprite_idx].size = (self.sprites[sprite_idx].size + ds).max(1.0);
            }
            "looks_nextcostume" => {
                let n = self.project.objects[sprite_idx].costumes.len();
                if n > 0 {
                    self.sprites[sprite_idx].current_costume =
                        (self.sprites[sprite_idx].current_costume + 1) % n;
                }
            }
            "looks_switchcostumeto" => {
                let name = self.eval_str_input(sprite_idx, inputs, "COSTUME");
                if let Some(pos) = self.project.objects[sprite_idx]
                    .costumes
                    .iter()
                    .position(|c| c.name.eq_ignore_ascii_case(&name))
                {
                    self.sprites[sprite_idx].current_costume = pos;
                }
            }

            // === Data / Variables ===
            "data_setvariableto" => {
                if let Some(vname) = field_str(fields, "VARIABLE") {
                    let val = self.eval_value_input(sprite_idx, inputs, "VALUE");
                    self.set_variable(sprite_idx, &vname, val);
                }
            }
            "data_changevariableby" => {
                if let Some(vname) = field_str(fields, "VARIABLE") {
                    let delta = self.eval_num_input(sprite_idx, inputs, "VALUE", 0.0);
                    let cur = self.get_variable_num(sprite_idx, &vname);
                    self.set_variable(sprite_idx, &vname, json!(cur + delta));
                }
            }

            // === Camera (pmCamera) ===
            "pmCamera_gotoXY" => {
                self.camera.x = self.eval_num_input(sprite_idx, inputs, "X", 0.0);
                self.camera.y = self.eval_num_input(sprite_idx, inputs, "Y", 0.0);
            }
            "pmCamera_changeXpos" => {
                self.camera.x += self.eval_num_input(sprite_idx, inputs, "X", 0.0);
            }
            "pmCamera_setXpos" => {
                self.camera.x = self.eval_num_input(sprite_idx, inputs, "X", 0.0);
            }
            "pmCamera_changeYpos" => {
                self.camera.y += self.eval_num_input(sprite_idx, inputs, "Y", 0.0);
            }
            "pmCamera_setYpos" => {
                self.camera.y = self.eval_num_input(sprite_idx, inputs, "Y", 0.0);
            }
            "pmCamera_moveSteps" => {
                let steps = self.eval_num_input(sprite_idx, inputs, "STEPS", 0.0);
                let rad = (90.0 - self.camera.dir).to_radians();
                self.camera.x += rad.cos() * steps;
                self.camera.y += rad.sin() * steps;
            }
            "pmCamera_turnRight" => {
                self.camera.dir = wrap_dir(
                    self.camera.dir + self.eval_num_input(sprite_idx, inputs, "DEGREES", 0.0),
                );
            }
            "pmCamera_turnLeft" => {
                self.camera.dir = wrap_dir(
                    self.camera.dir - self.eval_num_input(sprite_idx, inputs, "DEGREES", 0.0),
                );
            }
            "pmCamera_setSize" => {
                let pct = self.eval_num_input(sprite_idx, inputs, "ZOOM", 100.0);
                self.camera.scale = (pct / 100.0).clamp(0.01, 100.0);
            }
            "pmCamera_changeSize" => {
                let dpct = self.eval_num_input(sprite_idx, inputs, "ZOOM", 0.0);
                let cur = self.camera.scale * 100.0;
                self.camera.scale = ((cur + dpct) / 100.0).clamp(0.01, 100.0);
            }
            "pmCamera_pointTowards" => {
                self.camera.dir =
                    wrap_dir(self.eval_num_input(sprite_idx, inputs, "DIRECTION", 0.0));
            }
            "pmCamera_pointTowardsPoint" => {
                let tx = self.eval_num_input(sprite_idx, inputs, "X", 0.0);
                let ty = self.eval_num_input(sprite_idx, inputs, "Y", 0.0);
                let dx = tx - self.camera.x;
                let dy = ty - self.camera.y;
                if dx.abs() > 1e-5 || dy.abs() > 1e-5 {
                    let angle = dy.atan2(dx).to_degrees();
                    self.camera.dir = wrap_dir(90.0 - angle);
                }
            }
            "pmCamera_followTargetSmooth" => {
                let target_name = self.eval_str_input(sprite_idx, inputs, "TARGET");
                let smooth = self
                    .eval_num_input(sprite_idx, inputs, "SMOOTH", 0.15)
                    .clamp(0.01, 1.0);
                let target_pos = if target_name.is_empty()
                    || target_name == "_myself_"
                    || target_name == "este objeto"
                {
                    Some((self.sprites[sprite_idx].x, self.sprites[sprite_idx].y))
                } else {
                    self.sprites
                        .iter()
                        .find(|s| s.name.eq_ignore_ascii_case(&target_name))
                        .map(|s| (s.x, s.y))
                };
                if let Some((tx, ty)) = target_pos {
                    self.camera.x += (tx - self.camera.x) * smooth;
                    self.camera.y += (ty - self.camera.y) * smooth;
                }
            }
            "pmCamera_resetCamera" => {
                self.camera = CameraState::default();
            }

            // === Tilemap (rustiTilemap) ===
            "rustiTilemap_setTile" => {
                let tile_id = self
                    .eval_num_input(sprite_idx, inputs, "TILE", 0.0)
                    .max(0.0) as u32;
                let col = self.eval_num_input(sprite_idx, inputs, "COL", 0.0).floor() as isize;
                let row = self.eval_num_input(sprite_idx, inputs, "ROW", 0.0).floor() as isize;
                let layer = self.eval_str_input(sprite_idx, inputs, "LAYER");
                if let Some(map) = self.tilemaps.get_mut(self.active_tilemap) {
                    map.set_tile(&layer, col, row, tile_id);
                }
            }
            "rustiTilemap_clearTile" => {
                let col = self.eval_num_input(sprite_idx, inputs, "COL", 0.0).floor() as isize;
                let row = self.eval_num_input(sprite_idx, inputs, "ROW", 0.0).floor() as isize;
                let layer = self.eval_str_input(sprite_idx, inputs, "LAYER");
                if let Some(map) = self.tilemaps.get_mut(self.active_tilemap) {
                    map.set_tile(&layer, col, row, 0);
                }
            }
            "rustiTilemap_setLayerVisible" => {
                let layer = self.eval_str_input(sprite_idx, inputs, "LAYER");
                let vis = self.eval_str_input(sprite_idx, inputs, "VIS");
                let visible = vis != "ocultar" && vis != "hide" && vis != "false";
                if let Some(map) = self.tilemaps.get_mut(self.active_tilemap) {
                    if let Some(idx) = map.layer_index(&layer) {
                        map.layers[idx].visible = visible;
                    }
                }
            }

            // === Delta Time (rustiTime) ===
            "rustiTime_setTargetFps" => {
                let fps = self
                    .eval_num_input(sprite_idx, inputs, "FPS", 60.0)
                    .round()
                    .clamp(10.0, 240.0) as u32;
                self.target_fps = fps;
            }
            "rustiTime_moveWithDt" => {
                let speed = self.eval_num_input(sprite_idx, inputs, "PX_SEG", 0.0);
                let dist = speed * self.dt;
                let rad = (90.0 - self.sprites[sprite_idx].direction).to_radians();
                self.sprites[sprite_idx].x += rad.cos() * dist;
                self.sprites[sprite_idx].y += rad.sin() * dist;
            }
            "rustiTime_changeXYWithDt" => {
                let vx = self.eval_num_input(sprite_idx, inputs, "VX", 0.0);
                let vy = self.eval_num_input(sprite_idx, inputs, "VY", 0.0);
                self.sprites[sprite_idx].x += vx * self.dt;
                self.sprites[sprite_idx].y += vy * self.dt;
            }
            "rustiTime_resetElapsed" => {
                self.elapsed = 0.0;
            }
            _ => {}
        }
    }

    fn eval_reporter(&mut self, sprite_idx: usize, block_id: &str) -> Value {
        let Some(block) = self.project.objects[sprite_idx]
            .blocks
            .get(block_id)
            .cloned()
        else {
            return Value::Null;
        };

        // Handle shadow menu blocks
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
            "motion_xposition" => json!(self.sprites[sprite_idx].x),
            "motion_yposition" => json!(self.sprites[sprite_idx].y),
            "motion_direction" => json!(self.sprites[sprite_idx].direction),
            // Looks reporters
            "looks_size" => json!(self.sprites[sprite_idx].size),
            // Variables
            "data_variable" => {
                if let Some(name) = field_str(&block.fields, "VARIABLE") {
                    self.get_variable(sprite_idx, &name)
                } else {
                    json!(0)
                }
            }
            // Sensing
            "sensing_keypressed" => {
                let key = self.eval_str_input(sprite_idx, &block.inputs, "KEY_OPTION");
                json!(self.input.is_key_pressed(&key))
            }
            "sensing_touchingobject" => {
                let target = self.eval_str_input(sprite_idx, &block.inputs, "TOUCHINGOBJECTMENU");
                json!(self.is_touching_object(sprite_idx, &target))
            }
            "sensing_mousex" => json!(self.input.mouse_x),
            "sensing_mousey" => json!(self.input.mouse_y),
            "sensing_mousedown" => json!(self.input.mouse_down),
            "sensing_timer" => json!(self.elapsed),
            // Operators
            "operator_add" => {
                let a = self.eval_num_input(sprite_idx, &block.inputs, "NUM1", 0.0);
                let b = self.eval_num_input(sprite_idx, &block.inputs, "NUM2", 0.0);
                json!(a + b)
            }
            "operator_subtract" => {
                let a = self.eval_num_input(sprite_idx, &block.inputs, "NUM1", 0.0);
                let b = self.eval_num_input(sprite_idx, &block.inputs, "NUM2", 0.0);
                json!(a - b)
            }
            "operator_multiply" => {
                let a = self.eval_num_input(sprite_idx, &block.inputs, "NUM1", 0.0);
                let b = self.eval_num_input(sprite_idx, &block.inputs, "NUM2", 0.0);
                json!(a * b)
            }
            "operator_divide" => {
                let a = self.eval_num_input(sprite_idx, &block.inputs, "NUM1", 0.0);
                let b = self.eval_num_input(sprite_idx, &block.inputs, "NUM2", 1.0);
                if b.abs() < 1e-9 {
                    json!(0.0)
                } else {
                    json!(a / b)
                }
            }
            "operator_mod" => {
                let a = self.eval_num_input(sprite_idx, &block.inputs, "NUM1", 0.0);
                let b = self.eval_num_input(sprite_idx, &block.inputs, "NUM2", 1.0);
                if b.abs() < 1e-9 {
                    json!(0.0)
                } else {
                    json!(a.rem_euclid(b))
                }
            }
            "operator_round" => {
                let a = self.eval_num_input(sprite_idx, &block.inputs, "NUM", 0.0);
                json!(a.round())
            }
            "operator_mathop" => {
                let op = field_str(&block.fields, "OPERATOR").unwrap_or_default();
                let n = self.eval_num_input(sprite_idx, &block.inputs, "NUM", 0.0);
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
                let a = self.eval_value_input(sprite_idx, &block.inputs, "OPERAND1");
                let b = self.eval_value_input(sprite_idx, &block.inputs, "OPERAND2");
                json!(val_equals(&a, &b))
            }
            "operator_lt" => {
                let a = self.eval_num_input(sprite_idx, &block.inputs, "OPERAND1", 0.0);
                let b = self.eval_num_input(sprite_idx, &block.inputs, "OPERAND2", 0.0);
                json!(a < b)
            }
            "operator_gt" => {
                let a = self.eval_num_input(sprite_idx, &block.inputs, "OPERAND1", 0.0);
                let b = self.eval_num_input(sprite_idx, &block.inputs, "OPERAND2", 0.0);
                json!(a > b)
            }
            "operator_and" => {
                let a = self.eval_bool_input(sprite_idx, &block.inputs, "OPERAND1");
                let b = self.eval_bool_input(sprite_idx, &block.inputs, "OPERAND2");
                json!(a && b)
            }
            "operator_or" => {
                let a = self.eval_bool_input(sprite_idx, &block.inputs, "OPERAND1");
                let b = self.eval_bool_input(sprite_idx, &block.inputs, "OPERAND2");
                json!(a || b)
            }
            "operator_not" => {
                let a = self.eval_bool_input(sprite_idx, &block.inputs, "OPERAND");
                json!(!a)
            }
            "operator_join" => {
                let a = self.eval_str_input(sprite_idx, &block.inputs, "STRING1");
                let b = self.eval_str_input(sprite_idx, &block.inputs, "STRING2");
                json!(format!("{}{}", a, b))
            }
            "operator_random" => {
                let lo = self.eval_num_input(sprite_idx, &block.inputs, "FROM", 1.0);
                let hi = self.eval_num_input(sprite_idx, &block.inputs, "TO", 10.0);
                let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                let t = self.next_rand_01();
                if (lo.fract().abs() < 1e-6) && (hi.fract().abs() < 1e-6) {
                    let v = (min_v + t * (max_v - min_v + 1.0)).floor().clamp(min_v, max_v);
                    json!(v)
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
                let col = self.eval_num_input(sprite_idx, &block.inputs, "COL", 0.0).floor() as isize;
                let row = self.eval_num_input(sprite_idx, &block.inputs, "ROW", 0.0).floor() as isize;
                let layer = self.eval_str_input(sprite_idx, &block.inputs, "LAYER");
                let v = self
                    .tilemaps
                    .get(self.active_tilemap)
                    .map(|m| m.get_tile(&layer, col, row))
                    .unwrap_or(0);
                json!(v)
            }
            "rustiTilemap_getTileAtXY" => {
                let x = self.eval_num_input(sprite_idx, &block.inputs, "X", 0.0);
                let y = self.eval_num_input(sprite_idx, &block.inputs, "Y", 0.0);
                let layer = self.eval_str_input(sprite_idx, &block.inputs, "LAYER");
                let v = self
                    .tilemaps
                    .get(self.active_tilemap)
                    .map(|m| {
                        let (c, r) = physics::world_to_tile(x, y, m);
                        m.get_tile(&layer, c, r)
                    })
                    .unwrap_or(0);
                json!(v)
            }
            "rustiTilemap_isTouchingSolid" => {
                let sp = &self.sprites[sprite_idx];
                let hit = self
                    .tilemaps
                    .get(self.active_tilemap)
                    .map(|m| physics::is_hitbox_touching_solid(sp.x, sp.y, sp.size, &sp.hitbox, m))
                    .unwrap_or(false);
                json!(hit)
            }
            "rustiTilemap_isPointSolid" => {
                let x = self.eval_num_input(sprite_idx, &block.inputs, "X", 0.0);
                let y = self.eval_num_input(sprite_idx, &block.inputs, "Y", 0.0);
                let hit = self
                    .tilemaps
                    .get(self.active_tilemap)
                    .map(|m| physics::is_point_solid(x, y, m))
                    .unwrap_or(false);
                json!(hit)
            }
            "rustiTilemap_mapCols" => json!(self
                .tilemaps
                .get(self.active_tilemap)
                .map(|m| m.cols)
                .unwrap_or(0)),
            "rustiTilemap_mapRows" => json!(self
                .tilemaps
                .get(self.active_tilemap)
                .map(|m| m.rows)
                .unwrap_or(0)),
            "rustiTilemap_mapTileSize" => json!(self
                .tilemaps
                .get(self.active_tilemap)
                .map(|m| m.tile_size)
                .unwrap_or(32.0)),
            // Delta time reporters
            "rustiTime_getDeltaTime" => json!(self.dt),
            "rustiTime_getFps" => json!(self.smooth_fps.round()),
            "rustiTime_speedWithDt" => {
                let speed = self.eval_num_input(sprite_idx, &block.inputs, "PX_SEG", 0.0);
                json!(speed * self.dt)
            }
            "rustiTime_getElapsed" => json!(self.elapsed),
            _ => Value::Null,
        }
    }

    fn is_touching_object(&self, sprite_idx: usize, target: &str) -> bool {
        let sp = &self.sprites[sprite_idx];
        if target == "_edge_" || target == "edge" || target == "borde" {
            return physics::is_touching_edge(
                sp.x,
                sp.y,
                sp.size,
                &sp.hitbox,
                self.stage_w,
                self.stage_h,
            );
        }
        let Some(hb_a) = physics::get_hitbox_world(sp.x, sp.y, sp.size, &sp.hitbox) else {
            return false;
        };
        if target == "_mouse_" || target == "mouse" || target == "puntero del ratón" {
            let b = hb_a.bounds;
            return self.input.mouse_x >= b.left
                && self.input.mouse_x <= b.right
                && self.input.mouse_y >= b.bottom
                && self.input.mouse_y <= b.top;
        }
        for (i, other) in self.sprites.iter().enumerate() {
            if i == sprite_idx || other.is_stage || !other.visible {
                continue;
            }
            if other.name.eq_ignore_ascii_case(target) {
                if let Some(hb_b) =
                    physics::get_hitbox_world(other.x, other.y, other.size, &other.hitbox)
                {
                    if physics::hitboxes_intersect(hb_a, hb_b) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn eval_value_input(
        &mut self,
        sprite_idx: usize,
        inputs: &HashMap<String, Value>,
        name: &str,
    ) -> Value {
        let Some(raw) = inputs.get(name) else {
            return Value::Null;
        };
        let Some(arr) = raw.as_array() else {
            return raw.clone();
        };
        if arr.len() < 2 {
            return Value::Null;
        }
        let payload = &arr[1];
        if let Some(block_id) = payload.as_str() {
            return self.eval_reporter(sprite_idx, block_id);
        }
        if let Some(lit_arr) = payload.as_array() {
            if lit_arr.len() >= 2 {
                let kind = lit_arr[0].as_u64().unwrap_or(0);
                // Scratch variable reference: [12, "varName", "varId"]
                if kind == 12 {
                    if let Some(vname) = lit_arr[1].as_str() {
                        return self.get_variable(sprite_idx, vname);
                    }
                }
                return lit_arr[1].clone();
            }
        }
        payload.clone()
    }

    fn eval_num_input(
        &mut self,
        sprite_idx: usize,
        inputs: &HashMap<String, Value>,
        name: &str,
        fallback: f32,
    ) -> f32 {
        let v = self.eval_value_input(sprite_idx, inputs, name);
        val_to_f32(&v, fallback)
    }

    fn eval_str_input(
        &mut self,
        sprite_idx: usize,
        inputs: &HashMap<String, Value>,
        name: &str,
    ) -> String {
        let v = self.eval_value_input(sprite_idx, inputs, name);
        val_to_str(&v)
    }

    fn eval_bool_input(
        &mut self,
        sprite_idx: usize,
        inputs: &HashMap<String, Value>,
        name: &str,
    ) -> bool {
        let v = self.eval_value_input(sprite_idx, inputs, name);
        val_to_bool(&v)
    }

    fn eval_bool_block(&mut self, sprite_idx: usize, block_id: &str) -> bool {
        let v = self.eval_reporter(sprite_idx, block_id);
        val_to_bool(&v)
    }

    fn get_variable(&self, sprite_idx: usize, name: &str) -> Value {
        if let Some(v) = self.sprites[sprite_idx].variables.get(name) {
            return v.clone();
        }
        for sp in &self.sprites {
            if sp.is_stage {
                if let Some(v) = sp.variables.get(name) {
                    return v.clone();
                }
            }
        }
        json!(0)
    }

    fn get_variable_num(&self, sprite_idx: usize, name: &str) -> f32 {
        val_to_f32(&self.get_variable(sprite_idx, name), 0.0)
    }

    fn set_variable(&mut self, sprite_idx: usize, name: &str, value: Value) {
        if self.sprites[sprite_idx].variables.contains_key(name) {
            self.sprites[sprite_idx]
                .variables
                .insert(name.to_string(), value);
            return;
        }
        if let Some(stage_idx) = self.sprites.iter().position(|s| s.is_stage) {
            if self.sprites[stage_idx].variables.contains_key(name) {
                self.sprites[stage_idx]
                    .variables
                    .insert(name.to_string(), value);
                return;
            }
        }
        self.sprites[sprite_idx]
            .variables
            .insert(name.to_string(), value);
    }

    fn next_rand_01(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        ((x >> 40) as f32) / ((1u64 << 24) as f32)
    }

    /// Evalúa un bloque reportero o booleano usando el estado actual del objeto indicado,
    /// sin mutar el estado de la simulación.
    pub fn eval_block_preview(&self, object_name: &str, block_id: &str) -> Option<String> {
        let sprite_idx = self
            .project
            .objects
            .iter()
            .position(|o| o.name.eq_ignore_ascii_case(object_name))?;
        if !self.project.objects[sprite_idx].blocks.contains_key(block_id) {
            return None;
        }
        let mut scratch = self.clone();
        let val = scratch.eval_reporter(sprite_idx, block_id);
        format_preview_value(&val)
    }

    /// Evalúa un reportero o booleano de la paleta (por `opcode` y sus inputs/fields por defecto)
    /// usando el estado actual del objeto indicado.
    pub fn eval_opcode_preview(
        &self,
        object_name: &str,
        opcode: &str,
        inputs: &HashMap<String, Value>,
        fields: &HashMap<String, Value>,
    ) -> Option<String> {
        let sprite_idx = self
            .project
            .objects
            .iter()
            .position(|o| o.name.eq_ignore_ascii_case(object_name))?;
        let mut scratch = self.clone();
        let temp_id = "__rusti_preview_tmp__".to_string();
        scratch.project.objects[sprite_idx].blocks.insert(
            temp_id.clone(),
            crate::project::BlockDef {
                opcode: opcode.to_string(),
                next: None,
                parent: None,
                inputs: inputs.clone(),
                fields: fields.clone(),
                shadow: false,
                top_level: true,
                collapsed: false,
            },
        );
        let val = scratch.eval_reporter(sprite_idx, &temp_id);
        format_preview_value(&val)
    }

    pub fn snapshot_json(&self) -> Value {
        let sprites_json: Vec<Value> = self
            .sprites
            .iter()
            .filter(|s| !s.is_stage)
            .map(|s| {
                json!({
                    "name": s.name,
                    "x": (s.x * 100.0).round() / 100.0,
                    "y": (s.y * 100.0).round() / 100.0,
                    "size": s.size,
                    "direction": (s.direction * 100.0).round() / 100.0,
                    "visible": s.visible,
                    "hitboxShape": s.hitbox.shape,
                    "variables": s.variables
                })
            })
            .collect();
        json!({
            "project": self.project.name,
            "ticks": self.tick_count,
            "elapsed": (self.elapsed * 1000.0).round() / 1000.0,
            "fps": self.smooth_fps.round(),
            "camera": {
                "x": (self.camera.x * 100.0).round() / 100.0,
                "y": (self.camera.y * 100.0).round() / 100.0,
                "dir": self.camera.dir,
                "zoomPercent": (self.camera.scale * 10000.0).round() / 100.0
            },
            "activeThreads": self.threads.len(),
            "sprites": sprites_json
        })
    }
}

fn input_block_id(inputs: &HashMap<String, Value>, name: &str) -> Option<String> {
    let arr = inputs.get(name)?.as_array()?;
    if arr.len() < 2 {
        return None;
    }
    arr[1].as_str().map(|s| s.to_string())
}

fn field_str(fields: &HashMap<String, Value>, name: &str) -> Option<String> {
    let val = fields.get(name)?;
    let v = extract_field_val(val);
    let s = val_to_str(&v);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn extract_field_val(val: &Value) -> Value {
    if let Some(arr) = val.as_array() {
        if let Some(first) = arr.first() {
            return first.clone();
        }
    }
    val.clone()
}

fn val_to_f32(v: &Value, fallback: f32) -> f32 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(fallback as f64) as f32,
        Value::String(s) => {
            if s.trim().is_empty() {
                fallback
            } else {
                s.trim().parse::<f32>().unwrap_or(fallback)
            }
        }
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        _ => fallback,
    }
}

fn val_to_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn val_to_bool(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => {
            let t = s.trim().to_lowercase();
            !t.is_empty() && t != "false" && t != "0"
        }
        Value::Null => false,
        _ => true,
    }
}

fn val_equals(a: &Value, b: &Value) -> bool {
    if let (Ok(na), Ok(nb)) = (val_to_str(a).parse::<f64>(), val_to_str(b).parse::<f64>()) {
        return (na - nb).abs() < 1e-6;
    }
    val_to_str(a).eq_ignore_ascii_case(&val_to_str(b))
}

fn format_preview_value(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::Bool(b) => Some(if *b { "true" } else { "false" }.to_string()),
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                if f.fract().abs() < 1e-4 {
                    Some(format!("{:.0}", f))
                } else {
                    let s = format!("{:.3}", f);
                    Some(s.trim_end_matches('0').trim_end_matches('.').to_string())
                }
            } else {
                Some(n.to_string())
            }
        }
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

fn wrap_dir(mut d: f32) -> f32 {
    while d > 180.0 {
        d -= 360.0;
    }
    while d <= -180.0 {
        d += 360.0;
    }
    d
}

