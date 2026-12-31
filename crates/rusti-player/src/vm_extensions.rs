//! Runtime VM dispatch for core extensions: `sys_files`, `debug_engine`, and `loading_screen`.

use crate::sys_dialog::{current_os_name, read_text_file_safe, write_text_file_atomic};
use crate::vm::RustiEngine;
use crate::vm_helpers::val_to_bool;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

impl RustiEngine {
    pub(crate) fn try_exec_extension_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            // === sys_files ===
            "sys_open_file_dialog" => {
                let title = self.eval_str_input(inst_id, inputs, "TITLE");
                let exts = self.eval_str_input(inst_id, inputs, "EXTENSIONS");
                let raw_mult = self.eval_value_input(inst_id, inputs, "MULTIPLE");
                let multiple = matches!(
                    raw_mult.as_str().map(|s| s.trim().to_ascii_lowercase()).as_deref(),
                    Some("si" | "sí" | "varios" | "multiple" | "true" | "1")
                ) || val_to_bool(&raw_mult);
                self.sys_dialog.open_files(&title, &exts, multiple);
            }
            "sys_open_folder_dialog" => {
                let title = self.eval_str_input(inst_id, inputs, "TITLE");
                self.sys_dialog.open_folder(&title);
            }
            "sys_save_file_dialog" => {
                let title = self.eval_str_input(inst_id, inputs, "TITLE");
                let def_name = self.eval_str_input(inst_id, inputs, "DEFAULT_NAME");
                let exts = self.eval_str_input(inst_id, inputs, "EXTENSIONS");
                self.sys_dialog.save_file(&title, &def_name, &exts);
            }
            "sys_write_text_file" => {
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                let content = self.eval_str_input(inst_id, inputs, "CONTENT");
                let _ = write_text_file_atomic(&path, &content);
            }
            "sound_load_external" => {
                let key = self.eval_str_input(inst_id, inputs, "KEY");
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                let mode = self.eval_str_input(inst_id, inputs, "MODE");
                let _ = self.audio.load_external(&key, &path, &mode);
            }
            "sound_unload_external" => {
                let key = self.eval_str_input(inst_id, inputs, "KEY");
                self.audio.unload_external(&key);
            }

            // === debug_engine ===
            "engine_set_fps" => {
                let fps = self.eval_num_input(inst_id, inputs, "FPS", 60.0).round();
                let target = if fps <= 0.0 { 0 } else { (fps as u32).clamp(10, 240) };
                self.target_fps = target;
                self.pending_fps_cap = Some(target);
            }
            "engine_set_fullscreen" => {
                let raw = self.eval_value_input(inst_id, inputs, "ENABLED");
                let on = crate::vm_visuals::parse_antialiasing_flag(&raw, !self.fullscreen_runtime);
                self.fullscreen_runtime = on;
                self.pending_fullscreen = Some(on);
            }
            "engine_set_render_scale" => {
                let val = self.eval_num_input(inst_id, inputs, "SCALE", 1.0);
                // Accepts either 0.25..=1.0 OR percentage 25..=100 for ergonomics.
                let s = if val > 1.01 { val / 100.0 } else { val };
                self.render_scale = if s.is_finite() { s.clamp(0.25, 1.0) } else { 1.0 };
            }
            "engine_set_aa_strength" => {
                let val = self.eval_num_input(inst_id, inputs, "STRENGTH", 100.0);
                let s = if val > 1.01 { val / 100.0 } else { val };
                let clamped = if s.is_finite() { s.clamp(0.0, 1.0) } else { 1.0 };
                self.antialiasing_strength = clamped;
                // Keep texture filtering immediately responsive even when `render_scale == 1.0`.
                self.smooth_textures_runtime = clamped > 0.01;
            }
            "engine_set_pixel_perfect" => {
                let raw = self.eval_value_input(inst_id, inputs, "ENABLED");
                let pixel_perfect = crate::vm_visuals::parse_antialiasing_flag(&raw, !self.smooth_textures_runtime);
                self.smooth_textures_runtime = !pixel_perfect;
                if pixel_perfect {
                    self.antialiasing_strength = 0.0;
                } else if self.antialiasing_strength <= 0.01 {
                    self.antialiasing_strength = 1.0;
                }
            }
            "engine_set_vsync" => {
                let raw = self.eval_value_input(inst_id, inputs, "ENABLED");
                let on = crate::vm_visuals::parse_antialiasing_flag(&raw, false);
                self.vsync_enabled = on;
                self.pending_vsync = Some(on);
            }
            "engine_set_time_scale" => {
                let sc = self.eval_num_input(inst_id, inputs, "SCALE", 1.0);
                self.time_scale = if sc.is_finite() { sc.clamp(0.0, 8.0) } else { 1.0 };
            }
            "engine_toggle_perf_hud" | "engine_set_perf_hud" => {
                let raw = self.eval_value_input(inst_id, inputs, "ENABLED");
                let on = crate::vm_visuals::parse_antialiasing_flag(&raw, true);
                self.perf_hud_visible = on;
                self.pending_perf_hud = Some(on);
            }
            "engine_set_debug_keys" => {
                let raw = self.eval_value_input(inst_id, inputs, "ENABLED");
                self.debug_keys_enabled = crate::vm_visuals::parse_antialiasing_flag(&raw, false);
            }
            "engine_set_show_hitboxes" => {
                let raw = self.eval_value_input(inst_id, inputs, "ENABLED");
                let on = crate::vm_visuals::parse_antialiasing_flag(&raw, true);
                self.show_hitboxes_runtime = on;
                self.pending_show_hitboxes = Some(on);
            }
            "engine_set_collisions_enabled" => {
                let raw = self.eval_value_input(inst_id, inputs, "ENABLED");
                self.collisions_enabled = crate::vm_visuals::parse_antialiasing_flag(&raw, true);
            }

            // === loading_screen ===
            "loading_reset" => self.loading_screen.reset(),
            "loading_add_room" => {
                let name = self.eval_str_input(inst_id, inputs, "ROOM");
                if let Some(ri) = self.find_room_idx(&name) {
                    let room = self.project.rooms[ri].clone();
                    self.loading_screen.add_room_costumes(&room, &self.project.objects, &self.template_idx_map);
                }
            }
            "loading_add_file" => {
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                self.loading_screen.add_file(&path);
            }
            "loading_add_custom" => {
                let label = self.eval_str_input(inst_id, inputs, "LABEL");
                self.loading_screen.add_custom(&label);
            }
            "loading_complete_custom" => {
                let label = self.eval_str_input(inst_id, inputs, "LABEL");
                self.loading_screen.complete_custom(&label);
            }
            "loading_start" => self.loading_screen.start(),
            "loading_show" => {
                let title = self.eval_str_input(inst_id, inputs, "TITLE");
                let subtitle = self.eval_str_input(inst_id, inputs, "SUBTITLE");
                self.loading_screen.show(&title, &subtitle);
            }
            "loading_set_progress" => {
                let pct = self.eval_num_input(inst_id, inputs, "PERCENT", 0.0);
                let label = self.eval_str_input(inst_id, inputs, "LABEL");
                self.loading_screen.set_progress(pct, &label);
            }
            "loading_set_style" => {
                let bg = self.eval_str_input(inst_id, inputs, "BG_COLOR");
                let bar = self.eval_str_input(inst_id, inputs, "BAR_COLOR");
                self.loading_screen.set_style(&bg, &bar);
            }
            "loading_hide" => self.loading_screen.hide(),
            "loading_preload_room" => {
                let name = self.eval_str_input(inst_id, inputs, "ROOM");
                if let Some(ri) = self.find_room_idx(&name) {
                    let room = self.project.rooms[ri].clone();
                    self.loading_screen.reset();
                    self.loading_screen.add_room_costumes(&room, &self.project.objects, &self.template_idx_map);
                    self.loading_screen.start();
                    self.goto_room(&name);
                }
            }
            _ => return self.try_exec_json_command(inst_id, opcode, inputs) || self.try_exec_atlas_command(inst_id, opcode, inputs) || self.try_exec_sprite_fx_command(inst_id, opcode, inputs) || self.try_exec_screen_fx_command(inst_id, opcode, inputs) || self.try_exec_lighting_command(inst_id, opcode, inputs),
        }
        true
    }

    pub(crate) fn try_eval_extension_reporter(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> Option<Value> {
        match opcode {
            // === sys_files ===
            "sys_file_dialog_ready" => Some(json!(self.sys_dialog.ready)),
            "sys_file_dialog_count" => Some(json!(self.sys_dialog.paths.len())),
            "sys_file_dialog_path" => {
                let idx = self.eval_num_input(inst_id, inputs, "INDEX", 1.0).round() as isize;
                let path = if idx >= 1 {
                    self.sys_dialog.paths.get((idx - 1) as usize).cloned().unwrap_or_default()
                } else {
                    String::new()
                };
                Some(json!(path))
            }
            "sys_read_text_file" => {
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                Some(json!(read_text_file_safe(&path)))
            }
            "sys_file_exists" => {
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                let trimmed = path.trim();
                Some(json!(!trimmed.is_empty() && Path::new(trimmed).exists()))
            }

            // === debug_engine ===
            "engine_get_fps" => Some(json!(self.smooth_fps.round())),
            "engine_is_fullscreen" => Some(json!(self.fullscreen_runtime)),
            "engine_get_render_scale" => Some(json!(self.render_scale)),
            "engine_is_pixel_perfect" => Some(json!(!self.smooth_textures_runtime)),
            "engine_is_vsync" => Some(json!(self.vsync_enabled)),
            "engine_is_debug_mode" => Some(json!(self.debug_mode)),
            "engine_is_perf_hud" => Some(json!(self.perf_hud_visible)),
            "engine_is_show_hitboxes" => Some(json!(self.show_hitboxes_runtime)),
            "engine_is_collisions_enabled" => Some(json!(self.collisions_enabled)),
            "engine_real_fps" => Some(json!(if self.perf_snapshot.fps.is_finite() && self.perf_snapshot.fps >= 0.0 { self.perf_snapshot.fps } else { 0.0 })),
            "engine_frame_ms" => Some(json!(if self.perf_snapshot.frame_ms.is_finite() && self.perf_snapshot.frame_ms >= 0.0 { self.perf_snapshot.frame_ms } else { 0.0 })),
            "engine_vm_ms" => Some(json!(if self.perf_snapshot.vm_ms.is_finite() && self.perf_snapshot.vm_ms >= 0.0 { self.perf_snapshot.vm_ms } else { 0.0 })),
            "engine_render_ms" => Some(json!(if self.perf_snapshot.render_ms.is_finite() && self.perf_snapshot.render_ms >= 0.0 { self.perf_snapshot.render_ms } else { 0.0 })),
            "engine_draw_calls" => Some(json!(self.perf_snapshot.draw_calls)),
            "engine_instance_count" => Some(json!(if self.perf_snapshot.instances > 0 { self.perf_snapshot.instances } else { self.pool.items.len() })),
            "engine_os_name" => Some(json!(current_os_name())),

            // === loading_screen ===
            "loading_is_active" => Some(json!(self.loading_screen.active)),
            "loading_is_done" => Some(json!(self.loading_screen.is_done())),
            "loading_progress" => Some(json!(self.loading_screen.progress.round())),
            "loading_current_item" => Some(json!(self.loading_screen.current_item.clone())),
            "loading_loaded_count" => Some(json!(self.loading_screen.loaded_count)),
            "loading_total_count" => Some(json!(self.loading_screen.total_count)),
            "loading_file_content" => {
                let path = self.eval_str_input(inst_id, inputs, "PATH");
                Some(json!(self.loading_screen.file_content(&path)))
            }
            _ => return self.try_eval_json_reporter(inst_id, opcode, inputs).or_else(|| self.try_eval_atlas_reporter(inst_id, opcode, inputs)).or_else(|| self.try_eval_sprite_fx_reporter(inst_id, opcode)).or_else(|| self.try_eval_screen_fx_reporter(opcode)).or_else(|| self.try_eval_lighting_reporter(opcode)),
        }
    }
}

