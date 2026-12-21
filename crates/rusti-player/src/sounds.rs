use serde::{Deserialize, Serialize};

fn default_sound_volume() -> f32 {
    1.0
}

fn default_sound_pitch() -> f64 {
    1.0
}

/// Entrada de audio registrada en `project.rusti.json["sounds"]` (retrocompatible).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundAsset {
    #[serde(alias = "id")]
    pub key: String,
    pub file: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default = "default_sound_volume")]
    pub volume: f32,
    #[serde(default = "default_sound_pitch")]
    pub pitch: f64,
    #[serde(default)]
    pub looping: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
}

impl SoundAsset {
    pub fn clamped(mut self) -> Self {
        self.key = self.key.trim().to_string();
        self.file = self.file.trim().replace('\\', "/");
        self.folder = normalize_sound_folder(&self.folder);
        self.volume = self.volume.clamp(0.0, 1.5);
        self.pitch = self.pitch.clamp(0.25, 3.0);
        self
    }

    pub fn is_wav(&self) -> bool {
        self.file.to_ascii_lowercase().ends_with(".wav")
    }

    pub fn is_ogg(&self) -> bool {
        self.file.to_ascii_lowercase().ends_with(".ogg")
    }
}

pub fn normalize_sound_folder(raw: &str) -> String {
    raw.replace('\\', "/")
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .map(|s| {
            s.chars()
                .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

pub fn sanitize_sound_key(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_us = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_us = false;
        } else if (ch == '_' || ch == '-' || ch == ' ') && !prev_us && !out.is_empty() {
            out.push('_');
            prev_us = true;
        }
    }
    let clean = out.trim_matches('_').to_string();
    if clean.is_empty() {
        "sonido".to_string()
    } else {
        clean
    }
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u')
}

/// Genera un prefijo corto automático desde el nombre del objeto (ej. `"Player"` → `"ply"`).
pub fn suggest_object_prefix(object_name: &str) -> String {
    let letters: Vec<char> = object_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if letters.is_empty() {
        return "snd".to_string();
    }
    if letters.len() <= 3 {
        return letters.into_iter().collect();
    }
    let mut prefix = String::with_capacity(3);
    prefix.push(letters[0]);
    for &ch in &letters[1..] {
        if prefix.len() == 3 {
            break;
        }
        if !is_vowel(ch) {
            prefix.push(ch);
        }
    }
    if prefix.len() < 3 {
        return letters[..3].iter().collect();
    }
    prefix
}

/// Combina prefijo de objeto + nombre base (ej. `("Player", "Salto")` → `"ply_salto"`).
pub fn suggest_sound_key(object_name: &str, name: &str) -> String {
    let base = sanitize_sound_key(name);
    let obj = object_name.trim();
    if obj.is_empty() {
        return base;
    }
    let prefix = suggest_object_prefix(obj);
    let prefixed = format!("{}_", prefix);
    if base.starts_with(&prefixed) {
        base
    } else {
        format!("{}_{}", prefix, base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_object_prefixes_and_keys() {
        assert_eq!(suggest_object_prefix("Player"), "ply");
        assert_eq!(suggest_object_prefix("Enemigo"), "enm");
        assert_eq!(suggest_object_prefix("UI"), "ui");
        assert_eq!(suggest_object_prefix("Audio"), "aud");
        assert_eq!(suggest_sound_key("Player", "Salto"), "ply_salto");
        assert_eq!(suggest_sound_key("Player", "ply_salto"), "ply_salto");
        assert_eq!(normalize_sound_folder("  sfx\\ui/..  "), "sfx/ui");
    }

    #[test]
    fn audio_engine_resolves_registered_key_with_defaults_and_direct_file() {
        use std::f32::consts::TAU;
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("rusti_snd_reg_{}", nanos));
        fs::create_dir_all(root.join("sounds/sfx")).unwrap();

        let write_wav = |path: &std::path::Path| {
            let sr = 44_100u32;
            let n = sr / 4; // 0.25s
            let data_sz = n * 2;
            let mut b = Vec::with_capacity(44 + data_sz as usize);
            b.extend_from_slice(b"RIFF");
            b.extend_from_slice(&(36 + data_sz).to_le_bytes());
            b.extend_from_slice(b"WAVEfmt ");
            b.extend_from_slice(&16u32.to_le_bytes());
            b.extend_from_slice(&1u16.to_le_bytes());
            b.extend_from_slice(&1u16.to_le_bytes());
            b.extend_from_slice(&sr.to_le_bytes());
            b.extend_from_slice(&(sr * 2).to_le_bytes());
            b.extend_from_slice(&2u16.to_le_bytes());
            b.extend_from_slice(&16u16.to_le_bytes());
            b.extend_from_slice(b"data");
            b.extend_from_slice(&data_sz.to_le_bytes());
            for i in 0..n {
                let s = ((TAU * 440.0 * i as f32 / sr as f32).sin() * 8000.0) as i16;
                b.extend_from_slice(&s.to_le_bytes());
            }
            fs::write(path, b).unwrap();
        };

        write_wav(&root.join("sounds/sfx/ply_salto.wav"));
        write_wav(&root.join("sounds/direct.wav"));

        let mut engine = crate::AudioEngine::new(root.clone());
        engine.set_registry(&[SoundAsset {
            key: "ply_salto".into(),
            file: "sfx/ply_salto.wav".into(),
            folder: "sfx".into(),
            volume: 0.6,
            pitch: 1.5,
            looping: true,
            object: Some("Player".into()),
        }]);

        engine.play("ply_salto").unwrap();
        assert!(engine.is_playing("ply_salto"));
        assert!((engine.track_volume("ply_salto") - 0.6).abs() < 1e-4);
        assert!((engine.track_pitch("ply_salto") - 1.5).abs() < 1e-6);
        for _ in 0..35 {
            engine.step(0.01);
        }
        assert!(engine.is_playing("ply_salto"), "registered looping sound stays active");

        // Direct filename still works seamlessly without registry entry.
        engine.play("direct.wav").unwrap();
        assert!(engine.is_playing("direct.wav"));
        assert!((engine.track_volume("direct.wav") - 1.0).abs() < 1e-4);
        assert!((engine.track_pitch("direct.wav") - 1.0).abs() < 1e-6);

        engine.stop_all();
        let _ = fs::remove_dir_all(&root);
    }
}
