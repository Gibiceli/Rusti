use std::collections::HashSet;

#[derive(Debug, Clone, Default)]
pub struct InputState {
    pub keys_down: HashSet<String>,
    pub prev_keys_down: HashSet<String>,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub gui_mouse_x: f32,
    pub gui_mouse_y: f32,
    pub mouse_down: bool,
    pub mouse_down_prev: bool,
    pub text_input_active: bool,
    pub text_input_block_game_keys: bool,
    pub text_input_buffer: String,
    pub text_input_submitted: bool,
    pub typed_chars_frame: String,
}

impl InputState {
    pub fn is_key_down(&self, raw_key: &str) -> bool {
        self.is_key_pressed(raw_key)
    }

    pub fn is_key_pressed(&self, raw_key: &str) -> bool {
        let norm = normalize_key_name(raw_key);
        if norm == "any" {
            return self.keys_down.iter().any(|k| !self.is_key_blocked(k));
        }
        if self.is_key_blocked(&norm) { return false; }
        self.keys_down.contains(&norm)
    }

    pub fn is_key_just_pressed(&self, raw_key: &str) -> bool {
        let norm = normalize_key_name(raw_key);
        if norm == "any" {
            return self.keys_down.iter().any(|k| !self.is_key_blocked(k) && !self.prev_keys_down.contains(k));
        }
        if self.is_key_blocked(&norm) { return false; }
        self.keys_down.contains(&norm) && !self.prev_keys_down.contains(&norm)
    }

    pub fn is_key_just_released(&self, raw_key: &str) -> bool {
        let norm = normalize_key_name(raw_key);
        if norm == "any" {
            return self.prev_keys_down.iter().any(|k| !self.is_key_blocked(k) && !self.keys_down.contains(k));
        }
        if self.is_key_blocked(&norm) { return false; }
        !self.keys_down.contains(&norm) && self.prev_keys_down.contains(&norm)
    }

    pub fn set_key(&mut self, raw_key: &str, down: bool) {
        let norm = normalize_key_name(raw_key);
        if down {
            self.keys_down.insert(norm);
        } else {
            self.keys_down.remove(&norm);
        }
    }

    #[inline]
    pub fn is_mouse_just_pressed(&self) -> bool {
        self.mouse_down && !self.mouse_down_prev
    }

    #[inline]
    pub fn is_mouse_just_released(&self) -> bool {
        !self.mouse_down && self.mouse_down_prev
    }

    /// Snapshot current pressed keys and mouse button as previous-tick state at the end of a step.
    pub fn end_step(&mut self) {
        self.prev_keys_down.clone_from(&self.keys_down);
        self.mouse_down_prev = self.mouse_down;
        self.reset_text_input_frame();
    }

    pub fn clear(&mut self) {
        self.keys_down.clear();
        self.prev_keys_down.clear();
        self.mouse_down = false;
        self.mouse_down_prev = false;
        self.reset_text_input_all();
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
        "equal" | "equals" | "=" | "igual" => "equal".to_string(),
        "plus" | "+" | "mas" | "más" => "plus".to_string(),
        "minus" | "-" | "menos" | "guion" | "guión" => "minus".to_string(),
        other => other.to_string(),
    }
}

