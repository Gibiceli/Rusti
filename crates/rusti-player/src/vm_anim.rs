use crate::animation::{parse_anim_loop_mode, AnimFrameRef, AnimLoopMode, AnimationDef};
use crate::vm::{RustiEngine, ThreadState};
use crate::vm_helpers::field_str;
use serde_json::{json, Value};
use std::collections::HashMap;

fn find_animation_def<'a>(
    templates: &'a [crate::instances::ObjectTemplate],
    tpl_idx: usize,
    name: &str,
) -> Option<&'a AnimationDef> {
    let target = name.trim();
    if target.is_empty() {
        return None;
    }
    templates
        .get(tpl_idx)?
        .animations
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(target))
}

fn apply_category_collision(
    inst: &mut crate::instances::Instance,
    templates: &[crate::instances::ObjectTemplate],
    tpl_idx: usize,
    name: &str,
) {
    let Some(cd) = templates
        .get(tpl_idx)
        .filter(|t| t.uses_rml)
        .and_then(|t| t.category_defs.iter().find(|c| c.name.eq_ignore_ascii_case(name)))
    else {
        return;
    };
    inst.active_pivot = Some(cd.pivot);
    inst.hitbox = cd.hitbox.clone();
    inst.hitbox_enabled = true;
    inst.hitboxes = cd.sensors.clone();
}

fn apply_frame(inst: &mut crate::instances::Instance, anim: &AnimationDef) {
    let Some(frame_ref) = anim.frames.get(inst.anim.frame_index) else {
        inst.anim.active_atlas_frame = None;
        return;
    };
    match frame_ref {
        AnimFrameRef::Atlas(af) => {
            inst.current_costume = anim.costume_index;
            inst.anim.active_atlas_frame = Some(*af);
        }
        AnimFrameRef::Costume(ci) => {
            inst.current_costume = *ci;
            inst.anim.active_atlas_frame = None;
        }
    }
}

fn matching_anim_end_starts(
    templates: &[crate::instances::ObjectTemplate],
    tpl_idx: usize,
    finished_name: &str,
) -> Vec<(String, String)> {
    let mut starts = Vec::new();
    let Some(tpl) = templates.get(tpl_idx) else { return starts };
    let target = finished_name.trim();
    for (bid, b) in &tpl.blocks {
        if !b.top_level || b.opcode != "event_on_anim_end" {
            continue;
        }
        let raw = field_str(&b.fields, "ANIM")
            .or_else(|| field_str(&b.fields, "ANIM_NAME"))
            .or_else(|| b.fields.values().next().map(crate::vm_helpers::extract_field_val).map(|v| crate::vm_helpers::val_to_str(&v)))
            .unwrap_or_default();
        let filter = raw.trim();
        let matches = filter.is_empty()
            || filter.eq_ignore_ascii_case("cualquiera")
            || filter.eq_ignore_ascii_case("any")
            || filter == "*"
            || filter.eq_ignore_ascii_case(target);
        if matches {
            if let Some(next) = &b.next {
                starts.push((bid.clone(), next.clone()));
            }
        }
    }
    starts.sort_by(|a, b| a.0.cmp(&b.0));
    starts
}

impl RustiEngine {
    /// Advances all actively playing animations using Delta Time (`dt`).
    /// Instances with `playing == false` exit on the first branch (~0 cost).
    pub(crate) fn step_animations(&mut self, dt: f32) {
        let mut ended: Vec<(u64, usize, String)> = Vec::new();
        let templates = &self.templates;
        for inst in self.pool.items.values_mut() {
            if !inst.anim.playing || inst.anim.paused {
                continue;
            }
            let Some(anim_name) = inst.anim.current_anim.as_deref() else {
                inst.anim.playing = false;
                continue;
            };
            let Some(anim) = find_animation_def(templates, inst.template_idx, anim_name) else {
                inst.anim.playing = false;
                inst.anim.active_atlas_frame = None;
                continue;
            };
            if anim.frames.len() <= 1 {
                inst.anim.playing = false;
                if anim.frames.is_empty() { inst.anim.active_atlas_frame = None; }
                continue;
            }
            let eff_fps = anim.fps.max(0.001) * inst.anim.speed.max(0.0);
            if eff_fps <= 0.0 {
                continue;
            }
            inst.anim.timer += dt * eff_fps;
            let last = anim.frames.len() - 1;
            let mut changed = false;
            let eff_mode = inst.anim.loop_mode_override.unwrap_or(anim.loop_mode);
            while inst.anim.timer >= 1.0 && inst.anim.playing {
                inst.anim.timer -= 1.0;
                changed = true;
                match eff_mode {
                    AnimLoopMode::Loop => {
                        inst.anim.frame_index = if inst.anim.frame_index >= last { 0 } else { inst.anim.frame_index + 1 };
                    }
                    AnimLoopMode::Once => {
                        if inst.anim.frame_index >= last {
                            inst.anim.frame_index = last;
                            inst.anim.timer = 0.0;
                            inst.anim.playing = false;
                            inst.anim.finished = true;
                            ended.push((inst.id, inst.template_idx, anim.name.clone()));
                            break;
                        } else {
                            inst.anim.frame_index += 1;
                        }
                    }
                    AnimLoopMode::PingPong => {
                        if last == 0 {
                            inst.anim.frame_index = 0;
                        } else if inst.anim.ping_pong_dir >= 0 {
                            if inst.anim.frame_index >= last {
                                inst.anim.ping_pong_dir = -1;
                                inst.anim.frame_index = last - 1;
                            } else {
                                inst.anim.frame_index += 1;
                            }
                        } else if inst.anim.frame_index == 0 {
                            inst.anim.ping_pong_dir = 1;
                            inst.anim.frame_index = 1;
                        } else {
                            inst.anim.frame_index -= 1;
                        }
                    }
                }
            }
            if changed {
                apply_frame(inst, anim);
            }
        }
        for (inst_id, tpl_idx, anim_name) in ended {
            for (_, first_block) in matching_anim_end_starts(&self.templates, tpl_idx, &anim_name) {
                self.threads.push(ThreadState {
                    instance_id: inst_id,
                    stack: Vec::new(),
                    current: Some(first_block),
                    done: false,
                    event_payload: json!(anim_name),
                    event_return: None,
                });
            }
        }
    }

    pub fn anim_play(&mut self, inst_id: u64, name: &str, restart: bool) -> bool {
        let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else { return false };
        let Some(anim) = find_animation_def(&self.templates, tpl_idx, name) else { return false };
        let Some(inst) = self.pool.items.get_mut(&inst_id) else { return false };
        if !restart
            && (inst.anim.playing || anim.frames.len() <= 1)
            && inst.anim.current_anim.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&anim.name))
        {
            return true;
        }
        inst.anim.current_anim = Some(anim.name.clone());
        inst.anim.frame_index = 0;
        inst.anim.timer = 0.0;
        inst.anim.playing = anim.frames.len() > 1;
        inst.anim.paused = false;
        inst.anim.finished = false;
        inst.anim.ping_pong_dir = 1;
        inst.anim.loop_mode_override = None;
        apply_category_collision(inst, &self.templates, tpl_idx, &anim.name);
        apply_frame(inst, anim);
        true
    }

    /// Plays an animation with an explicit per-instance loop mode override.
    /// Idempotent when already playing the same animation in the exact same effective mode.
    pub fn anim_play_mode(&mut self, inst_id: u64, name: &str, mode: AnimLoopMode) -> bool {
        let Some(tpl_idx) = self.pool.items.get(&inst_id).map(|i| i.template_idx) else { return false };
        let Some(anim) = find_animation_def(&self.templates, tpl_idx, name) else { return false };
        let Some(inst) = self.pool.items.get_mut(&inst_id) else { return false };
        let eff_mode = inst.anim.loop_mode_override.unwrap_or(anim.loop_mode);
        if (inst.anim.playing || anim.frames.len() <= 1)
            && eff_mode == mode
            && inst.anim.current_anim.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&anim.name))
        {
            return true;
        }
        inst.anim.current_anim = Some(anim.name.clone());
        inst.anim.frame_index = 0;
        inst.anim.timer = 0.0;
        inst.anim.playing = anim.frames.len() > 1;
        inst.anim.paused = false;
        inst.anim.finished = false;
        inst.anim.ping_pong_dir = 1;
        inst.anim.loop_mode_override = Some(mode);
        apply_category_collision(inst, &self.templates, tpl_idx, &anim.name);
        apply_frame(inst, anim);
        true
    }

    /// Hot-switches the loop mode of the currently active animation for this instance.
    pub fn anim_set_loop_mode(&mut self, inst_id: u64, mode: AnimLoopMode) -> bool {
        let Some(inst) = self.pool.items.get_mut(&inst_id) else { return false };
        inst.anim.loop_mode_override = Some(mode);
        true
    }

    pub(crate) fn try_exec_anim_command(
        &mut self,
        inst_id: u64,
        tpl_idx: usize,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "anim_play" | "anim_play_restart" => {
                let key = if inputs.contains_key("ANIM") { "ANIM" } else { "NAME" };
                let name = self.eval_str_input(inst_id, inputs, key);
                let _ = self.anim_play(inst_id, &name, opcode == "anim_play_restart");
            }
            "anim_play_mode" => {
                let key = if inputs.contains_key("ANIM") { "ANIM" } else { "NAME" };
                let name = self.eval_str_input(inst_id, inputs, key);
                let mode_str = self.eval_str_input(inst_id, inputs, "MODE");
                let mode = parse_anim_loop_mode(&mode_str).unwrap_or(AnimLoopMode::Loop);
                let _ = self.anim_play_mode(inst_id, &name, mode);
            }
            "anim_set_loop_mode" => {
                let mode_str = self.eval_str_input(inst_id, inputs, "MODE");
                let mode = parse_anim_loop_mode(&mode_str).unwrap_or(AnimLoopMode::Loop);
                let _ = self.anim_set_loop_mode(inst_id, mode);
            }
            "anim_stop" => {
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    inst.anim.playing = false;
                    inst.anim.paused = false;
                    inst.anim.finished = false;
                    inst.anim.frame_index = 0;
                    inst.anim.timer = 0.0;
                    inst.anim.ping_pong_dir = 1;
                    inst.anim.active_atlas_frame = None;
                    inst.anim.loop_mode_override = None;
                }
            }
            "anim_pause" => {
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    inst.anim.paused = true;
                }
            }
            "anim_resume" => {
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    inst.anim.paused = false;
                }
            }
            "anim_set_speed" => {
                let spd = self.eval_num_input(inst_id, inputs, "SPEED", 1.0);
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    inst.anim.speed = if spd.is_finite() { spd.max(0.0) } else { 1.0 };
                }
            }
            "anim_set_frame" => {
                let idx = self.eval_num_input(inst_id, inputs, "FRAME", 0.0).max(0.0).floor() as usize;
                let templates = &self.templates;
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    if let Some(anim) = inst.anim.current_anim.as_deref().and_then(|n| find_animation_def(templates, tpl_idx, n)) {
                        if !anim.frames.is_empty() {
                            inst.anim.frame_index = idx.min(anim.frames.len() - 1);
                            inst.anim.timer = 0.0;
                            apply_frame(inst, anim);
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn try_eval_anim_reporter(&self, inst_id: u64, opcode: &str) -> Option<Value> {
        let inst = self.pool.items.get(&inst_id)?;
        match opcode {
            "anim_current_name" => Some(json!(inst.anim.current_anim.clone().unwrap_or_default())),
            "anim_current_frame" => Some(json!(inst.anim.frame_index)),
            "anim_is_finished" => Some(json!(inst.anim.finished)),
            _ => None,
        }
    }
}

