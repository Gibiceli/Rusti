use crate::audio_track::{resolve_sound_path, TrackState};
use crate::sounds::SoundAsset;
use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;

#[cfg(feature = "audio")]
use crate::audio_async::{AsyncAudioWorkers, PendingStart};
#[cfg(feature = "audio")]
use kira::{sound::static_sound::StaticSoundData, AudioManager, DefaultBackend};

const MIN_PITCH: f64 = 0.05;
const MAX_PITCH: f64 = 8.0;
const MAX_VOLUME: f32 = 1.5;

/// Motor de audio nativo basado en `kira` con inicialización y decodificación asíncronas
/// (y degradación segura a modo silencioso sin dispositivo o con `--no-default-features`).
pub struct AudioEngine {
    project_root: PathBuf,
    registry: HashMap<String, SoundAsset>,
    tracks: HashMap<String, TrackState>,
    last_error: Option<String>,
    #[cfg(feature = "audio")]
    manager: Option<AudioManager<DefaultBackend>>,
    #[cfg(feature = "audio")]
    init_done: bool,
    #[cfg(feature = "audio")]
    sound_cache: HashMap<PathBuf, StaticSoundData>,
    #[cfg(feature = "audio")]
    pending: HashMap<String, PendingStart>,
    #[cfg(feature = "audio")]
    workers: AsyncAudioWorkers,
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
            project_root,
            registry: HashMap::new(),
            tracks: HashMap::new(),
            last_error: None,
            #[cfg(feature = "audio")]
            manager: None,
            #[cfg(feature = "audio")]
            init_done: false,
            #[cfg(feature = "audio")]
            sound_cache: HashMap::new(),
            #[cfg(feature = "audio")]
            pending: HashMap::new(),
            #[cfg(feature = "audio")]
            workers: AsyncAudioWorkers::new(),
        }
    }

    /// Precalienta el dispositivo de audio y precarga sonidos registrados en segundo plano.
    pub fn prewarm(&mut self) {
        #[cfg(feature = "audio")]
        {
            if !self.init_done {
                self.workers.start_prewarm_manager();
            }
            let files: Vec<String> = self.registry.values().map(|s| s.file.clone()).filter(|f| !f.is_empty()).collect();
            for f in files {
                if let Some(p) = resolve_sound_path(&self.project_root, &f) {
                    if !self.sound_cache.contains_key(&p) {
                        self.workers.request_decode(p);
                    }
                }
            }
        }
    }

    pub fn set_registry(&mut self, sounds: &[SoundAsset]) {
        self.registry.clear();
        for s in sounds {
            let k = s.key.trim().to_ascii_lowercase();
            if !k.is_empty() {
                self.registry.insert(k, s.clone().clamped());
            }
        }
    }

    pub fn get_registered(&self, key: &str) -> Option<&SoundAsset> {
        self.registry.get(&key.trim().to_ascii_lowercase())
    }

    pub fn set_project_root(&mut self, root: PathBuf) {
        self.project_root = root;
        #[cfg(feature = "audio")]
        {
            self.sound_cache.clear();
            self.pending.clear();
        }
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

    pub fn last_error(&self) -> Option<&str> { self.last_error.as_deref() }

    #[cfg(feature = "audio")]
    fn poll_async(&mut self) {
        if let Some(res) = self.workers.poll_manager() {
            self.init_done = true;
            match res {
                Ok(m) => self.manager = Some(m),
                Err(e) => self.last_error = Some(e),
            }
        }
        for (path, res) in self.workers.poll_decoded() {
            match res {
                Ok(data) => { self.sound_cache.insert(path, data); }
                Err(e) => {
                    self.last_error = Some(e);
                    self.pending.retain(|_, p| p.path != path);
                }
            }
        }
        if !self.init_done {
            return;
        }
        let ready_keys: Vec<(String, PathBuf)> = self
            .pending
            .iter()
            .filter(|(_, p)| self.sound_cache.contains_key(&p.path))
            .map(|(k, p)| (k.clone(), p.path.clone()))
            .collect();
        for (key, path) in ready_keys {
            self.pending.remove(&key);
            let Some(data) = self.sound_cache.get(&path).cloned() else { continue };
            let Some(track) = self.tracks.get_mut(&key) else { continue };
            let dur = data.duration().as_secs_f64();
            if dur > 0.0 {
                track.duration = Some(dur);
            }
            if !track.playing {
                continue;
            }
            if let Some(ref mut manager) = self.manager {
                let mut cfg = if track.looping { data.loop_region(0.0..) } else { data };
                if track.position > 0.02 && (track.looping || dur <= 0.0 || track.position < dur) {
                    cfg = cfg.start_position(track.position);
                }
                cfg = cfg.volume(crate::audio_track::amp_to_db(track.volume)).playback_rate(track.pitch);
                match manager.play(cfg) {
                    Ok(mut handle) => {
                        if track.paused {
                            handle.pause(kira::Tween::default());
                        }
                        track.handle = Some(handle);
                    }
                    Err(e) => self.last_error = Some(format!("Audio en modo silencioso: {}", e)),
                }
            }
        }
    }

    pub fn play(&mut self, name: &str) -> Result<(), String> { self.play_internal(name, false) }
    pub fn play_loop(&mut self, name: &str) -> Result<(), String> { self.play_internal(name, true) }

    fn play_internal(&mut self, name: &str, force_loop: bool) -> Result<(), String> {
        let key = name.trim().to_string();
        if key.is_empty() { return Err("Nombre de sonido vacío".to_string()); }
        let asset = self.registry.get(&key.to_ascii_lowercase()).cloned();
        let (file_ref, default_vol, default_pitch, looping) = match asset {
            Some(a) => (a.file, a.volume.clamp(0.0, MAX_VOLUME), a.pitch.clamp(MIN_PITCH, MAX_PITCH), force_loop || a.looping),
            None => (key.clone(), 1.0, 1.0, force_loop),
        };
        let Some(path) = resolve_sound_path(&self.project_root, &file_ref)
            .or_else(|| resolve_sound_path(&self.project_root, &key))
        else {
            let msg = format!("No se encontró el archivo de sonido '{}'", file_ref);
            self.last_error = Some(msg.clone());
            return Err(msg);
        };

        self.stop(&key);
        let mut state = TrackState::new(looping, crate::audio_track::probe_wav_duration_secs(&path));
        state.volume = default_vol;
        state.fade_start_vol = default_vol;
        state.fade_target_vol = default_vol;
        state.pitch = default_pitch;

        #[cfg(feature = "audio")]
        {
            if !self.init_done {
                self.workers.start_prewarm_manager();
            }
            if !self.sound_cache.contains_key(&path) {
                self.workers.request_decode(path.clone());
            }
            self.pending.insert(key.clone(), PendingStart { path });
            self.tracks.insert(key, state);
            self.poll_async();
            Ok(())
        }
        #[cfg(not(feature = "audio"))]
        {
            self.tracks.insert(key, state);
            Ok(())
        }
    }

    pub fn stop(&mut self, name: &str) {
        let key = name.trim();
        #[cfg(feature = "audio")]
        self.pending.remove(key);
        if let Some(mut track) = self.tracks.remove(key) {
            track.stop_handle();
        }
    }

    pub fn stop_all(&mut self) {
        #[cfg(feature = "audio")]
        self.pending.clear();
        for track in self.tracks.values_mut() {
            track.stop_handle();
        }
        self.tracks.clear();
    }

    pub fn pause(&mut self, name: &str) {
        if let Some(track) = self.tracks.get_mut(name.trim()) {
            if track.playing && !track.paused { track.paused = true; track.pause_handle(); }
        }
    }

    pub fn resume(&mut self, name: &str) {
        if let Some(track) = self.tracks.get_mut(name.trim()) {
            if track.playing && track.paused { track.paused = false; track.resume_handle(); }
        }
    }

    pub fn set_volume(&mut self, name: &str, volume: f32) {
        let v = volume.clamp(0.0, MAX_VOLUME);
        if let Some(track) = self.tracks.get_mut(name.trim()) {
            track.volume = v;
            track.fade_duration = 0.0;
            track.fade_elapsed = 0.0;
            track.fade_start_vol = v;
            track.fade_target_vol = v;
            track.set_handle_volume(v, 0.0);
        }
    }

    pub fn set_volume_pct(&mut self, name: &str, pct: f32) { self.set_volume(name, pct / 100.0); }

    pub fn fade_volume(&mut self, name: &str, target_volume: f32, seconds: f64) {
        let target = target_volume.clamp(0.0, MAX_VOLUME);
        let dur = seconds.max(0.0);
        if dur <= 1e-6 { self.set_volume(name, target); return; }
        if let Some(track) = self.tracks.get_mut(name.trim()) {
            track.fade_start_vol = track.volume;
            track.fade_target_vol = target;
            track.fade_duration = dur;
            track.fade_elapsed = 0.0;
            track.set_handle_volume(target, dur);
        }
    }

    pub fn fade_volume_pct(&mut self, name: &str, target_pct: f32, seconds: f64) { self.fade_volume(name, target_pct / 100.0, seconds); }

    pub fn set_pitch(&mut self, name: &str, rate: f64) {
        let r = rate.clamp(MIN_PITCH, MAX_PITCH);
        if let Some(track) = self.tracks.get_mut(name.trim()) {
            track.pitch = r;
            track.set_handle_pitch(r);
        }
    }

    pub fn is_playing(&self, name: &str) -> bool {
        self.tracks.get(name.trim()).is_some_and(|t| t.playing && !t.paused && t.is_handle_playing())
    }

    pub fn track_position(&self, name: &str) -> f64 {
        self.tracks.get(name.trim()).map_or(0.0, |t| t.hw_position().unwrap_or(t.position))
    }

    pub fn track_volume(&self, name: &str) -> f32 { self.tracks.get(name.trim()).map_or(0.0, |t| t.volume) }
    pub fn track_pitch(&self, name: &str) -> f64 { self.tracks.get(name.trim()).map_or(1.0, |t| t.pitch) }

    pub fn step(&mut self, dt: f64) {
        #[cfg(feature = "audio")]
        self.poll_async();
        let dt = dt.max(0.0);
        for track in self.tracks.values_mut() {
            if track.fade_duration > 0.0 {
                track.fade_elapsed = (track.fade_elapsed + dt).min(track.fade_duration);
                let t = (track.fade_elapsed / track.fade_duration) as f32;
                track.volume = track.fade_start_vol + (track.fade_target_vol - track.fade_start_vol) * t;
                if track.fade_elapsed >= track.fade_duration { track.fade_duration = 0.0; }
            }
            if !track.playing || track.paused { continue; }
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
