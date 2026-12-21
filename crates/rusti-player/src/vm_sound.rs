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
            "sound_play_loop" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let _ = self.audio.play_loop(&name);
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
            "sound_set_volume" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                let pct = self.eval_num_input(inst_id, inputs, "VOLUME", 100.0);
                self.audio.set_volume_pct(&name, pct);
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
            "sound_is_playing" => {
                let name = self.eval_str_input(inst_id, inputs, "SOUND");
                Some(json!(self.audio.is_playing(&name)))
            }
            _ => None,
        }
    }
}

