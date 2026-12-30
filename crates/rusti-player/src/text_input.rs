use crate::input::InputState;
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Teclas de sistema / función / modificadores que NUNCA se bloquean durante escritura.
pub fn is_system_or_hotkey(norm_key: &str) -> bool {
    matches!(
        norm_key,
        "f1" | "f2" | "f3" | "f4" | "f5" | "f6" | "f7" | "f8" | "f9" | "f10" | "f11" | "f12"
            | "escape" | "enter" | "tab" | "ctrl" | "alt" | "shift"
    )
}

pub(crate) fn parse_yes_no_bool(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => {
            let t = s.trim().to_lowercase();
            !matches!(t.as_str(), "" | "no" | "false" | "0" | "off" | "desactivar")
        }
        Value::Null => false,
        _ => true,
    }
}

fn sanitize_typed(raw: &str, allow_newlines: bool) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    normalized
        .chars()
        .filter(|&c| {
            if c == '\n' {
                allow_newlines
            } else {
                !c.is_control()
            }
        })
        .collect()
}

impl InputState {
    pub fn is_key_blocked(&self, norm_key: &str) -> bool {
        if !self.text_input_active || !self.text_input_block_game_keys {
            return false;
        }
        if is_system_or_hotkey(norm_key) {
            return false;
        }
        // Combinaciones con modificadores (Ctrl+V, Ctrl+C, Ctrl+S, Alt+*) siguen legibles.
        if self.keys_down.contains("ctrl") || self.keys_down.contains("alt") {
            return false;
        }
        true
    }

    pub fn start_text_input(&mut self, initial: &str) {
        self.text_input_active = true;
        self.text_input_block_game_keys = true;
        self.text_input_buffer = initial.to_string();
        self.text_input_submitted = false;
    }

    pub fn stop_text_input(&mut self) {
        self.text_input_active = false;
    }

    pub fn set_text_input(&mut self, text: &str) {
        self.text_input_buffer = text.to_string();
    }

    pub fn set_text_input_block_game_keys(&mut self, block: bool) {
        self.text_input_block_game_keys = block;
    }

    pub fn push_typed_text(&mut self, raw: &str) {
        let clean = sanitize_typed(raw, false);
        if clean.is_empty() {
            return;
        }
        self.typed_chars_frame.push_str(&clean);
        if self.text_input_active {
            self.text_input_buffer.push_str(&clean);
        }
    }

    pub fn push_paste(&mut self, raw: &str, allow_newlines: bool) {
        if !self.text_input_active {
            return;
        }
        let clean = sanitize_typed(raw, allow_newlines);
        if clean.is_empty() {
            return;
        }
        self.typed_chars_frame.push_str(&clean);
        self.text_input_buffer.push_str(&clean);
    }

    pub fn backspace_char(&mut self) {
        if self.text_input_active {
            self.text_input_buffer.pop();
        }
    }

    pub fn backspace_word(&mut self) {
        if !self.text_input_active {
            return;
        }
        while self.text_input_buffer.chars().last().is_some_and(char::is_whitespace) {
            self.text_input_buffer.pop();
        }
        while self.text_input_buffer.chars().last().is_some_and(|c| !c.is_whitespace()) {
            self.text_input_buffer.pop();
        }
    }

    pub fn submit_text_input(&mut self) {
        if self.text_input_active {
            self.text_input_submitted = true;
        }
    }

    pub fn reset_text_input_frame(&mut self) {
        self.typed_chars_frame.clear();
        self.text_input_submitted = false;
    }

    pub fn reset_text_input_all(&mut self) {
        self.text_input_active = false;
        self.text_input_block_game_keys = false;
        self.text_input_buffer.clear();
        self.text_input_submitted = false;
        self.typed_chars_frame.clear();
    }
}

#[cfg(feature = "gui")]
pub fn capture_egui_text_events(i: &eframe::egui::InputState, input: &mut InputState) {
    use eframe::egui::{Event, Key};
    for ev in &i.events {
        match ev {
            Event::Text(s) => input.push_typed_text(s),
            Event::Paste(s) => input.push_paste(s, false),
            Event::Key { key: Key::Backspace, pressed: true, modifiers, .. } => {
                if modifiers.ctrl || modifiers.command {
                    input.backspace_word();
                } else {
                    input.backspace_char();
                }
            }
            Event::Key { key: Key::Enter, pressed: true, repeat: false, .. } => {
                input.submit_text_input();
            }
            Event::Key { key: Key::Escape, pressed: true, repeat: false, .. } => {
                if input.text_input_active {
                    input.stop_text_input();
                }
            }
            _ => {}
        }
    }
}

impl RustiEngine {
    pub(crate) fn try_exec_text_input_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "sensing_text_input_start" => {
                let init = self.eval_str_input(inst_id, inputs, "TEXT");
                self.input.start_text_input(&init);
                true
            }
            "sensing_text_input_stop" => {
                self.input.stop_text_input();
                true
            }
            "sensing_text_input_set_text" => {
                let text = self.eval_str_input(inst_id, inputs, "TEXT");
                self.input.set_text_input(&text);
                true
            }
            "sensing_text_input_set_block_keys" => {
                let val = self.eval_value_input(inst_id, inputs, "MODE");
                self.input.set_text_input_block_game_keys(parse_yes_no_bool(&val));
                true
            }
            _ => false,
        }
    }

    pub(crate) fn try_eval_text_input_reporter(&self, opcode: &str) -> Option<Value> {
        match opcode {
            "sensing_text_input_text" => Some(json!(self.input.text_input_buffer)),
            "sensing_text_input_active" => Some(json!(self.input.text_input_active)),
            "sensing_text_input_submitted" => Some(json!(self.input.text_input_submitted)),
            "sensing_typed_chars" => Some(json!(self.input.typed_chars_frame)),
            _ => None,
        }
    }
}
