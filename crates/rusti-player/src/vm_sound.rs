use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;

impl RustiEngine {
    pub(crate) fn try_exec_sound_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "sound_play" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let _ = self.audio.play(&name);
                true
            }
            "sound_play_music" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let _ = self.audio.play_music(&name);
                true
            }
            "sound_play_loop" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let _ = self.audio.play_loop(&name);
                true
            }
            "sound_play_synced" => {
                let s1 = self.eval_str_input(inst_id, inputs, "SOUND1");
                let s2 = self.eval_str_input(inst_id, inputs, "SOUND2");
                let start_s = self.eval_num_input(inst_id, inputs, "START", 0.0) as f64;
                // Acepta 2 pistas directas o varias separadas por coma/punto y coma (ej. "voices_bf,voices_dad").
                let mut list: Vec<&str> = Vec::with_capacity(4);
                for raw in [s1.as_str(), s2.as_str()] {
                    for part in raw.split(|c| c == ',' || c == ';') {
                        let k = part.trim();
                        if !k.is_empty() && !list.iter().any(|x| x.eq_ignore_ascii_case(k)) {
                            list.push(k);
                        }
                    }
                }
                if !list.is_empty() {
                    let _ = self.audio.play_synced(&list, start_s);
                }
                true
            }
            "sound_stop" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                self.audio.stop(&name);
                true
            }
            "sound_stop_all" => {
                self.audio.stop_all();
                true
            }
            "sound_pause" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                self.audio.pause(&name);
                true
            }
            "sound_resume" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                self.audio.resume(&name);
                true
            }
            "sound_seek" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let secs = self.eval_num_input(inst_id, inputs, "SECONDS", 0.0) as f64;
                self.audio.seek(&name, secs);
                true
            }
            "sound_set_volume" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let pct = self.eval_num_input(inst_id, inputs, "VOLUME", 100.0);
                self.audio.set_volume_pct(&name, pct);
                true
            }
            "sound_set_master_volume" => {
                let pct = self.eval_num_input(inst_id, inputs, "VOLUME", 100.0);
                self.audio.set_master_volume_pct(pct);
                true
            }
            "sound_set_muted" => {
                let raw = self.eval_value_input(inst_id, inputs, "MUTED");
                self.audio.set_muted(crate::draw_2d::parse_bool_flag(&raw, true));
                true
            }
            "sound_fade_volume" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let pct = self.eval_num_input(inst_id, inputs, "VOLUME", 0.0);
                let secs = self.eval_num_input(inst_id, inputs, "DURATION", 1.0) as f64;
                self.audio.fade_volume_pct(&name, pct, secs);
                true
            }
            "sound_set_pitch" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let pitch = self.eval_num_input(inst_id, inputs, "PITCH", 1.0) as f64;
                self.audio.set_pitch(&name, pitch);
                true
            }
            "sound_set_panning" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let pan = self.eval_num_input(inst_id, inputs, "PAN", 0.0) as f64;
                self.audio.set_panning(&name, pan);
                true
            }
            "sound_set_bpm" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let bpm = self.eval_num_input(inst_id, inputs, "BPM", 120.0) as f64;
                let offset_ms = self.eval_num_input(inst_id, inputs, "OFFSET", 0.0) as f64;
                self.audio.set_bpm(&name, bpm, offset_ms);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn try_eval_sound_reporter(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> Option<Value> {
        match opcode {
            "sound_track_position" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                Some(json!(self.audio.track_position(&name)))
            }
            "sound_track_position_ms" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                Some(json!(self.audio.track_position_ms(&name)))
            }
            "sound_track_duration" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                Some(json!(self.audio.track_duration(&name)))
            }
            "sound_track_beat" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                Some(json!(self.audio.track_beat(&name)))
            }
            "sound_track_step" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                Some(json!(self.audio.track_step(&name)))
            }
            "sound_is_playing" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                Some(json!(self.audio.is_playing(&name)))
            }
            "sound_is_ready" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                Some(json!(self.audio.is_ready(&name)))
            }
            "sound_get_master_volume" => Some(json!(self.audio.master_volume() * 100.0)),
            "sound_is_muted" => Some(json!(self.audio.is_muted())),
            _ => None,
        }
    }
}
