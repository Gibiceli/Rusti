use std::path::{Path, PathBuf};

#[cfg(feature = "audio")]
use kira::{
    sound::{static_sound::StaticSoundHandle, PlaybackState},
    Decibels, Tween,
};
#[cfg(feature = "audio")]
use std::time::Duration;

#[cfg(feature = "audio")]
pub(crate) fn amp_to_db(amp: f32) -> Decibels {
    if amp <= 0.001 {
        Decibels::SILENCE
    } else {
        Decibels((20.0 * amp.log10()).clamp(-60.0, 24.0))
    }
}

pub(crate) struct TrackState {
    pub(crate) playing: bool,
    pub(crate) paused: bool,
    pub(crate) looping: bool,
    pub(crate) volume: f32,
    pub(crate) fade_start_vol: f32,
    pub(crate) fade_target_vol: f32,
    pub(crate) fade_duration: f64,
    pub(crate) fade_elapsed: f64,
    pub(crate) pitch: f64,
    pub(crate) position: f64,
    pub(crate) duration: Option<f64>,
    #[cfg(feature = "audio")]
    pub(crate) handle: Option<StaticSoundHandle>,
}

impl TrackState {
    pub(crate) fn new(looping: bool, duration: Option<f64>) -> Self {
        Self {
            playing: true,
            paused: false,
            looping,
            volume: 1.0,
            fade_start_vol: 1.0,
            fade_target_vol: 1.0,
            fade_duration: 0.0,
            fade_elapsed: 0.0,
            pitch: 1.0,
            position: 0.0,
            duration,
            #[cfg(feature = "audio")]
            handle: None,
        }
    }

    pub(crate) fn stop_handle(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(ref mut handle) = self.handle {
            handle.stop(Tween::default());
        }
    }

    pub(crate) fn pause_handle(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(ref mut handle) = self.handle {
            handle.pause(Tween::default());
        }
    }

    pub(crate) fn resume_handle(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(ref mut handle) = self.handle {
            handle.resume(Tween::default());
        }
    }

    pub(crate) fn set_handle_volume(&mut self, volume: f32, duration_secs: f64) {
        #[cfg(feature = "audio")]
        if let Some(ref mut handle) = self.handle {
            let tween = if duration_secs > 1e-6 {
                Tween {
                    duration: Duration::from_secs_f64(duration_secs),
                    ..Default::default()
                }
            } else {
                Tween::default()
            };
            handle.set_volume(amp_to_db(volume), tween);
        }
        #[cfg(not(feature = "audio"))]
        let _ = (volume, duration_secs);
    }

    pub(crate) fn set_handle_pitch(&mut self, rate: f64) {
        #[cfg(feature = "audio")]
        if let Some(ref mut handle) = self.handle {
            handle.set_playback_rate(rate, Tween::default());
        }
        #[cfg(not(feature = "audio"))]
        let _ = rate;
    }

    pub(crate) fn is_handle_playing(&self) -> bool {
        #[cfg(feature = "audio")]
        if let Some(ref handle) = self.handle {
            return handle.state() == PlaybackState::Playing;
        }
        true
    }

    pub(crate) fn hw_position(&self) -> Option<f64> {
        #[cfg(feature = "audio")]
        if let Some(ref handle) = self.handle {
            let hw = handle.position();
            if hw > 0.0 {
                return Some(hw);
            }
        }
        None
    }

    pub(crate) fn is_hw_live(&self) -> bool {
        #[cfg(feature = "audio")]
        {
            self.handle
                .as_ref()
                .is_some_and(|h| h.state() == PlaybackState::Playing)
        }
        #[cfg(not(feature = "audio"))]
        {
            false
        }
    }
}

pub(crate) fn resolve_sound_path(project_root: &Path, name: &str) -> Option<PathBuf> {
    let key = name.trim();
    if key.is_empty() {
        return None;
    }
    for cand in [project_root.join("sounds").join(key), project_root.join(key)] {
        if cand.is_file() {
            return Some(cand);
        }
    }
    if Path::new(key).extension().is_none() {
        for ext in ["wav", "ogg"] {
            let with_ext = format!("{}.{}", key, ext);
            for base in [project_root.join("sounds"), project_root.to_path_buf()] {
                let cand = base.join(&with_ext);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

pub(crate) fn probe_wav_duration_secs(path: &Path) -> Option<f64> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let byte_rate = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]) as f64;
    if byte_rate <= 0.0 {
        return None;
    }
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
        if id == b"data" {
            return Some((size as f64) / byte_rate);
        }
        pos += 8 + size + (size % 2);
    }
    None
}

