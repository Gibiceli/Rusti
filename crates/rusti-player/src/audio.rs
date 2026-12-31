use crate::audio_clock::{beat_from_pos_ms, clamp_bpm, clamp_offset_ms, secs_to_ms, step_from_pos_ms};
use crate::audio_track::{file_size_bytes, probe_wav_duration_secs, resolve_sound_path, TrackState};
use crate::sounds::SoundAsset;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

#[cfg(feature = "audio")]
use crate::audio_async::{AsyncAudioWorkers, PendingStart};
#[cfg(feature = "audio")]
use crate::audio_track::{instant_tween, AudioHandle};
#[cfg(feature = "audio")]
use kira::{
    clock::ClockHandle,
    sound::{static_sound::StaticSoundData, streaming::StreamingSoundData, FromFileError},
    AudioManager, DefaultBackend,
};

const MIN_PITCH: f64 = 0.05;
const MAX_PITCH: f64 = 8.0;
const MAX_VOLUME: f32 = 1.5;
#[cfg(feature = "audio")] const MAX_SFX_VOICES: usize = 32;

/// Motor de audio híbrido (`Static` para SFX de baja latencia + `Streaming` para música)
/// basado en `kira`, con worker único asíncrono, sincronización de pistas por reloj de audio
/// y degradación segura en modo headless (`--no-default-features`).
pub struct AudioEngine {
    project_root: PathBuf,
    pub(crate) registry: HashMap<String, SoundAsset>,
    pub(crate) external_keys: HashSet<String>,
    pub(crate) tracks: HashMap<String, TrackState>,
    pub(crate) master_volume: f32, pub(crate) muted: bool,
    pub(crate) last_error: Option<String>,
    #[cfg(feature = "audio")]
    pub(crate) manager: Option<AudioManager<DefaultBackend>>,
    #[cfg(feature = "audio")]
    pub(crate) sync_clock: Option<ClockHandle>,
    #[cfg(feature = "audio")]
    pub(crate) init_done: bool,
    #[cfg(feature = "audio")]
    pub(crate) static_cache: HashMap<PathBuf, StaticSoundData>,
    #[cfg(feature = "audio")]
    pub(crate) pending: HashMap<String, PendingStart>,
    #[cfg(feature = "audio")]
    pub(crate) ready_streams: HashMap<String, StreamingSoundData<FromFileError>>,
    #[cfg(feature = "audio")]
    pub(crate) sfx_voices: Vec<(String, f32, AudioHandle)>,
    #[cfg(feature = "audio")]
    next_sync_group: u64,
    #[cfg(feature = "audio")]
    pub(crate) workers: AsyncAudioWorkers,
}

impl fmt::Debug for AudioEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AudioEngine")
            .field("project_root", &self.project_root)
            .field("active_tracks", &self.tracks.len())
            .field("has_device", &self.has_audio_device())
            .field("last_error", &self.last_error)
            .finish()
    }
}

impl Clone for AudioEngine {
    fn clone(&self) -> Self {
        let mut copy = Self::new(self.project_root.clone());
        copy.registry = self.registry.clone();
        copy
    }
}

impl Default for AudioEngine {
    fn default() -> Self { Self::new(PathBuf::from(".")) }
}

impl AudioEngine {
    pub fn new(project_root: PathBuf) -> Self {
        Self {
            project_root, registry: HashMap::new(), external_keys: HashSet::new(), tracks: HashMap::new(),
            master_volume: 1.0, muted: false, last_error: None,
            #[cfg(feature = "audio")] manager: None, #[cfg(feature = "audio")] sync_clock: None,
            #[cfg(feature = "audio")] init_done: false, #[cfg(feature = "audio")] static_cache: HashMap::new(),
            #[cfg(feature = "audio")] pending: HashMap::new(), #[cfg(feature = "audio")] ready_streams: HashMap::new(),
            #[cfg(feature = "audio")] sfx_voices: Vec::new(), #[cfg(feature = "audio")] next_sync_group: 1,
            #[cfg(feature = "audio")] workers: AsyncAudioWorkers::new(),
        }
    }

    pub fn project_root(&self) -> &Path { &self.project_root }

    /// Abre el dispositivo de audio en segundo plano sin decodificar archivos todavía.
    pub fn warm_device_only(&mut self) {
        #[cfg(feature = "audio")]
        if !self.init_done { self.workers.start_prewarm_manager(); }
    }

    /// Precalienta el dispositivo y precarga únicamente los SFX cortos (nunca decodifica canciones largas).
    pub fn prewarm(&mut self) {
        self.warm_device_only();
        #[cfg(feature = "audio")]
        {
            let entries: Vec<(SoundAsset, PathBuf)> = self.registry.values()
                .filter(|s| !s.file.is_empty())
                .filter_map(|s| resolve_sound_path(&self.project_root, &s.file).map(|p| (s.clone(), p)))
                .collect();
            for (asset, path) in entries {
                let dur = if asset.is_wav() { probe_wav_duration_secs(&path) } else { asset.duration_secs };
                if !asset.should_stream(file_size_bytes(&path), dur) && !self.static_cache.contains_key(&path) {
                    self.workers.request_static(path);
                }
            }
        }
    }

    pub fn set_registry(&mut self, sounds: &[SoundAsset]) {
        self.registry.clear();
        for s in sounds {
            let k = s.key.trim().to_ascii_lowercase();
            if !k.is_empty() { self.registry.insert(k, s.clone().clamped()); }
        }
    }

    pub fn get_registered(&self, key: &str) -> Option<&SoundAsset> { self.registry.get(&key.trim().to_ascii_lowercase()) }

    /// Actualiza la raíz del proyecto conservando el `AudioManager` y la caché si la carpeta no cambió.
    pub fn set_project_root(&mut self, root: PathBuf) {
        if self.project_root == root { return; }
        self.project_root = root;
        #[cfg(feature = "audio")]
        { self.static_cache.clear(); self.pending.clear(); self.ready_streams.clear(); }
    }

    pub fn invalidate_file(&mut self, path: &Path) {
        #[cfg(feature = "audio")] { self.static_cache.remove(path); self.workers.invalidate_path(path); }
        #[cfg(not(feature = "audio"))] let _ = path;
    }

    pub fn has_audio_device(&self) -> bool {
        #[cfg(feature = "audio")] { self.manager.is_some() }
        #[cfg(not(feature = "audio"))] { false }
    }
    pub fn is_warming_up(&self) -> bool {
        #[cfg(feature = "audio")] { self.workers.manager_warming() }
        #[cfg(not(feature = "audio"))] { false }
    }
    pub fn is_loading(&self, name: &str) -> bool {
        #[cfg(feature = "audio")] { self.pending.contains_key(name.trim()) }
        #[cfg(not(feature = "audio"))] { let _ = name; false }
    }
    pub fn is_ready(&self, name: &str) -> bool { self.tracks.get(name.trim()).is_some_and(|t| t.ready) }
    pub fn last_error(&self) -> Option<&str> { self.last_error.as_deref() }

    pub fn play(&mut self, name: &str) -> Result<(), String> { self.play_internal(name, false, None, None, true) }
    pub fn play_loop(&mut self, name: &str) -> Result<(), String> { self.play_internal(name, true, None, None, false) }
    pub fn play_music(&mut self, name: &str) -> Result<(), String> { self.play_internal(name, false, Some(true), None, false) }

    /// Inicia varias pistas (ej. música instrumental y voces) sincronizadas sobre el mismo reloj de audio.
    pub fn play_synced(&mut self, names: &[&str], start_pos: f64) -> Result<(), String> {
        let valid: Vec<String> = names.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if valid.is_empty() { return Err("Lista de pistas vacía".to_string()); }
        #[cfg(feature = "audio")]
        let group = { let g = self.next_sync_group; self.next_sync_group += 1; Some(g) };
        #[cfg(not(feature = "audio"))]
        let group = None;
        let seek_opt = start_pos.max(0.0);
        for key in &valid {
            self.play_internal(key, false, Some(true), group, false)?;
            if seek_opt > 0.0 {
                self.seek(key, seek_opt);
            }
        }
        #[cfg(feature = "audio")]
        self.poll_async();
        Ok(())
    }

    fn play_internal(&mut self, name: &str, force_loop: bool, force_stream: Option<bool>, sync_group: Option<u64>, allow_overlap: bool) -> Result<(), String> {
        let key = name.trim().to_string();
        if key.is_empty() { return Err("Nombre de sonido vacío".to_string()); }
        let asset = self.registry.get(&key.to_ascii_lowercase()).cloned();
        let (file_ref, vol, pitch, looping, bpm, offset_ms, cached_dur) = match &asset {
            Some(a) => (a.file.clone(), a.volume.clamp(0.0, MAX_VOLUME), a.pitch.clamp(MIN_PITCH, MAX_PITCH), force_loop || a.looping, a.bpm, a.offset_ms, a.duration_secs),
            None => (key.clone(), 1.0, 1.0, force_loop, 0.0, 0.0, None),
        };
        let Some(path) = resolve_sound_path(&self.project_root, &file_ref).or_else(|| resolve_sound_path(&self.project_root, &key)) else {
            let msg = format!("No se encontró el archivo de sonido '{}'", file_ref);
            self.last_error = Some(msg.clone());
            return Err(msg);
        };
        let dur = if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
            probe_wav_duration_secs(&path).or(cached_dur)
        } else { cached_dur };
        let is_streaming = force_stream.unwrap_or_else(|| {
            let sz = file_size_bytes(&path);
            match &asset {
                Some(a) => a.should_stream(sz, dur),
                None => {
                    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                    looping || ext == "ogg" || ext == "mp3" || sz >= crate::sounds::AUTO_STREAM_SIZE_BYTES || dur.is_some_and(|d| d >= crate::sounds::AUTO_STREAM_DURATION_SECS)
                }
            }
        });

        // Permite solapar SFX estáticos (ej. hit-sounds en juegos de ritmo) sin cortar el anterior.
        #[cfg(feature = "audio")]
        if allow_overlap && !is_streaming && !looping && sync_group.is_none() {
            self.pending.remove(&key);
            if let Some(mut old) = self.tracks.remove(&key) {
                if let Some(h) = old.handle.take() {
                    if self.sfx_voices.len() >= MAX_SFX_VOICES {
                        let (_, _, mut victim) = self.sfx_voices.remove(0);
                        victim.stop(instant_tween());
                    }
                    self.sfx_voices.push((key.clone(), old.volume, h));
                }
            }
        } else {
            self.stop(&key);
        }
        #[cfg(not(feature = "audio"))]
        { let _ = allow_overlap; self.stop(&key); }

        let mut state = TrackState::new(looping, dur);
        state.volume = vol; state.fade_start_vol = vol; state.fade_target_vol = vol;
        state.pitch = pitch; state.bpm = bpm; state.offset_ms = offset_ms;
        #[cfg(feature = "audio")]
        {
            self.warm_device_only();
            let job_id = if is_streaming {
                self.workers.request_stream(path.clone())
            } else if !self.static_cache.contains_key(&path) {
                self.workers.request_static(path.clone())
            } else { 0 };
            self.pending.insert(key.clone(), PendingStart { path, job_id, is_streaming, sync_group });
            self.tracks.insert(key, state);
            self.poll_async();
            Ok(())
        }
        #[cfg(not(feature = "audio"))]
        { let _ = (sync_group, is_streaming); state.ready = true; self.tracks.insert(key, state); Ok(()) }
    }

    pub fn stop(&mut self, name: &str) {
        let key = name.trim();
        #[cfg(feature = "audio")]
        {
            self.pending.remove(key);
            self.ready_streams.remove(key);
            self.sfx_voices.retain_mut(|(k, _, h)| {
                if k == key { h.stop(instant_tween()); false } else { true }
            });
        }
        if let Some(mut track) = self.tracks.remove(key) { track.stop_handle(); }
    }

    pub fn stop_all(&mut self) {
        #[cfg(feature = "audio")]
        {
            self.pending.clear();
            self.ready_streams.clear();
            for (_, _, h) in &mut self.sfx_voices { h.stop(instant_tween()); }
            self.sfx_voices.clear();
        }
        for track in self.tracks.values_mut() { track.stop_handle(); }
        self.tracks.clear();
    }

    pub fn pause(&mut self, name: &str) {
        if let Some(t) = self.tracks.get_mut(name.trim()) { if t.playing && !t.paused { t.paused = true; t.pause_handle(); } }
    }
    pub fn resume(&mut self, name: &str) {
        if let Some(t) = self.tracks.get_mut(name.trim()) { if t.playing && t.paused { t.paused = false; t.resume_handle(); } }
    }
    pub fn seek(&mut self, name: &str, seconds: f64) {
        let s = seconds.max(0.0);
        if let Some(t) = self.tracks.get_mut(name.trim()) {
            let clamped = t.duration.filter(|&d| d > 0.0).map_or(s, |d| s.min(d));
            t.position = clamped;
            if t.started_hw { t.seek_handle(clamped); } else { t.pending_seek = Some(clamped); }
        }
    }
    pub fn set_volume(&mut self, name: &str, volume: f32) {
        let v = volume.clamp(0.0, MAX_VOLUME); let eff = self.effective_volume(v);
        if let Some(t) = self.tracks.get_mut(name.trim()) {
            t.volume = v; t.fade_duration = 0.0; t.fade_elapsed = 0.0; t.fade_start_vol = v; t.fade_target_vol = v;
            t.set_handle_volume(eff, 0.0);
        }
    }
    pub fn set_volume_pct(&mut self, name: &str, pct: f32) { self.set_volume(name, pct / 100.0); }
    pub fn fade_volume(&mut self, name: &str, target_volume: f32, seconds: f64) {
        let target = target_volume.clamp(0.0, MAX_VOLUME); let dur = seconds.max(0.0);
        if dur <= 1e-6 { self.set_volume(name, target); return; }
        let eff = self.effective_volume(target);
        if let Some(t) = self.tracks.get_mut(name.trim()) {
            t.fade_start_vol = t.volume; t.fade_target_vol = target; t.fade_duration = dur; t.fade_elapsed = 0.0;
            t.set_handle_volume(eff, dur);
        }
    }
    pub fn fade_volume_pct(&mut self, name: &str, target_pct: f32, seconds: f64) { self.fade_volume(name, target_pct / 100.0, seconds); }
    pub fn set_pitch(&mut self, name: &str, rate: f64) {
        let r = rate.clamp(MIN_PITCH, MAX_PITCH);
        if let Some(t) = self.tracks.get_mut(name.trim()) { t.pitch = r; t.set_handle_pitch(r); }
    }
    pub fn set_panning(&mut self, name: &str, panning: f64) {
        let p = panning.clamp(-1.0, 1.0);
        if let Some(t) = self.tracks.get_mut(name.trim()) { t.panning = p; t.set_handle_panning(p); }
    }
    pub fn set_bpm(&mut self, name: &str, bpm: f64, offset_ms: f64) {
        if let Some(t) = self.tracks.get_mut(name.trim()) { t.bpm = clamp_bpm(bpm); t.offset_ms = clamp_offset_ms(offset_ms); }
    }
    pub fn is_playing(&self, name: &str) -> bool { self.tracks.get(name.trim()).is_some_and(|t| t.playing && !t.paused && t.is_handle_playing()) }
    pub fn track_position(&self, name: &str) -> f64 { self.tracks.get(name.trim()).map_or(0.0, |t| t.hw_position().unwrap_or(t.position)) }
    pub fn track_position_ms(&self, name: &str) -> f64 { secs_to_ms(self.track_position(name)) }
    pub fn track_duration(&self, name: &str) -> f64 { self.tracks.get(name.trim()).and_then(|t| t.duration).unwrap_or(0.0) }
    pub fn track_volume(&self, name: &str) -> f32 { self.tracks.get(name.trim()).map_or(0.0, |t| t.volume) }
    pub fn track_pitch(&self, name: &str) -> f64 { self.tracks.get(name.trim()).map_or(1.0, |t| t.pitch) }
    pub fn track_bpm(&self, name: &str) -> f64 { self.tracks.get(name.trim()).map_or(0.0, |t| t.bpm) }
    pub fn track_beat(&self, name: &str) -> f64 {
        self.tracks.get(name.trim()).map_or(0.0, |t| beat_from_pos_ms(secs_to_ms(t.hw_position().unwrap_or(t.position)), t.bpm, t.offset_ms))
    }
    pub fn track_step(&self, name: &str) -> f64 {
        self.tracks.get(name.trim()).map_or(0.0, |t| step_from_pos_ms(secs_to_ms(t.hw_position().unwrap_or(t.position)), t.bpm, t.offset_ms))
    }

    pub fn step(&mut self, dt: f64) {
        #[cfg(feature = "audio")] self.poll_async();
        let dt = dt.max(0.0);
        for track in self.tracks.values_mut() {
            if track.fade_duration > 0.0 {
                track.fade_elapsed = (track.fade_elapsed + dt).min(track.fade_duration);
                let t = (track.fade_elapsed / track.fade_duration) as f32;
                track.volume = track.fade_start_vol + (track.fade_target_vol - track.fade_start_vol) * t;
                if track.fade_elapsed >= track.fade_duration { track.fade_duration = 0.0; }
            }
            if !track.playing || track.paused { continue; }
            // Mientras haya handle de hardware activo, él es la fuente de verdad sin drift.
            if let Some(hw) = track.hw_position() { track.position = hw; continue; }
            track.position += dt * track.pitch;
            if let Some(dur) = track.duration {
                if dur > 0.0 && track.position >= dur {
                    if track.looping { track.position %= dur; }
                    else { track.position = dur; if !track.is_hw_live() { track.playing = false; } }
                }
            }
        }
    }
}
