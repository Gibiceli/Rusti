use crate::audio::AudioEngine;
use crate::audio_track::probe_wav_duration_secs;
use crate::sounds::SoundAsset;
use std::path::{Path, PathBuf};

fn resolve_external_path(project_root: &Path, raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        return p.is_file().then(|| p.to_path_buf());
    }
    for cand in [project_root.join(trimmed), project_root.join("sounds").join(trimmed)] {
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

impl AudioEngine {
    /// Carga dinámicamente un audio externo (ej. desde `mods/`) bajo `key` en modo `stream` o `sfx`.
    pub fn load_external(&mut self, key: &str, raw_path: &str, mode: &str) -> Result<(), String> {
        let trimmed_key = key.trim();
        if trimmed_key.is_empty() {
            return Err("Clave de audio externo vacía".to_string());
        }
        let Some(path) = resolve_external_path(self.project_root(), raw_path) else {
            let msg = format!("Audio externo no encontrado: '{}'", raw_path);
            self.last_error = Some(msg.clone());
            return Err(msg);
        };
        let norm_mode = mode.trim().to_ascii_lowercase();
        let is_stream = !matches!(norm_mode.as_str(), "sfx" | "static" | "estatico" | "estático");
        let dur = if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
            probe_wav_duration_secs(&path)
        } else {
            None
        };
        let lower = trimmed_key.to_ascii_lowercase();
        let asset = SoundAsset {
            key: trimmed_key.to_string(),
            file: path.to_string_lossy().to_string(),
            folder: String::new(),
            volume: 1.0,
            pitch: 1.0,
            looping: false,
            object: None,
            stream: Some(is_stream),
            bpm: 0.0,
            offset_ms: 0.0,
            duration_secs: dur,
        };
        self.registry.insert(lower.clone(), asset);
        self.external_keys.insert(lower);
        #[cfg(feature = "audio")]
        if !is_stream && !self.static_cache.contains_key(&path) {
            self.workers.request_static(path);
        }
        Ok(())
    }

    /// Descarga un audio externo previamente registrado y libera sus recursos asociados.
    pub fn unload_external(&mut self, key: &str) {
        let trimmed = key.trim();
        let lower = trimmed.to_ascii_lowercase();
        self.stop(trimmed);
        if lower != trimmed {
            self.stop(&lower);
        }
        self.external_keys.remove(&lower);
        if let Some(asset) = self.registry.remove(&lower) {
            let p = PathBuf::from(&asset.file);
            let still_used = self.registry.values().any(|a| Path::new(&a.file) == p);
            if !still_used {
                self.invalidate_file(&p);
            }
        }
    }

    /// Limpia todos los audios cargados dinámicamente (invocado desde `RustiEngine::reset()`).
    pub fn clear_external(&mut self) {
        let keys: Vec<String> = self.external_keys.drain().collect();
        for k in keys {
            self.stop(&k);
            if let Some(asset) = self.registry.remove(&k) {
                let p = PathBuf::from(&asset.file);
                let still_used = self.registry.values().any(|a| Path::new(&a.file) == p);
                if !still_used {
                    self.invalidate_file(&p);
                }
            }
        }
    }
}
