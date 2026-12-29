use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[cfg(feature = "audio")]
use kira::{
    sound::{
        static_sound::StaticSoundHandle,
        streaming::StreamingSoundHandle,
        FromFileError, PlaybackState,
    },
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

#[cfg(feature = "audio")]
pub(crate) fn instant_tween() -> Tween {
    Tween { duration: Duration::ZERO, ..Default::default() }
}

#[cfg(feature = "audio")]
pub(crate) fn fade_tween(duration_secs: f64) -> Tween {
    if duration_secs > 1e-6 {
        Tween { duration: Duration::from_secs_f64(duration_secs), ..Default::default() }
    } else {
        instant_tween()
    }
}

#[cfg(feature = "audio")]
pub(crate) enum AudioHandle {
    Static(StaticSoundHandle),
    Streaming(StreamingSoundHandle<FromFileError>),
}

#[cfg(feature = "audio")]
impl AudioHandle {
    pub(crate) fn stop(&mut self, tween: Tween) {
        match self {
            Self::Static(h) => h.stop(tween),
            Self::Streaming(h) => h.stop(tween),
        }
    }
    pub(crate) fn pause(&mut self, tween: Tween) {
        match self {
            Self::Static(h) => h.pause(tween),
            Self::Streaming(h) => h.pause(tween),
        }
    }
    pub(crate) fn resume(&mut self, tween: Tween) {
        match self {
            Self::Static(h) => h.resume(tween),
            Self::Streaming(h) => h.resume(tween),
        }
    }
    pub(crate) fn set_volume(&mut self, volume: f32, duration_secs: f64) {
        let tw = fade_tween(duration_secs);
        let db = amp_to_db(volume);
        match self {
            Self::Static(h) => h.set_volume(db, tw),
            Self::Streaming(h) => h.set_volume(db, tw),
        }
    }
    pub(crate) fn set_pitch(&mut self, rate: f64) {
        let tw = instant_tween();
        match self {
            Self::Static(h) => h.set_playback_rate(rate, tw),
            Self::Streaming(h) => h.set_playback_rate(rate, tw),
        }
    }
    pub(crate) fn set_panning(&mut self, panning: f64) {
        let tw = instant_tween();
        let p = panning.clamp(-1.0, 1.0) as f32;
        match self {
            Self::Static(h) => h.set_panning(p, tw),
            Self::Streaming(h) => h.set_panning(p, tw),
        }
    }
    pub(crate) fn seek_to(&mut self, position: f64) {
        let pos = position.max(0.0);
        match self {
            Self::Static(h) => h.seek_to(pos),
            Self::Streaming(h) => h.seek_to(pos),
        }
    }
    pub(crate) fn state(&self) -> PlaybackState {
        match self {
            Self::Static(h) => h.state(),
            Self::Streaming(h) => h.state(),
        }
    }
    pub(crate) fn position(&self) -> f64 {
        match self {
            Self::Static(h) => h.position(),
            Self::Streaming(h) => h.position(),
        }
    }
    pub(crate) fn pop_error(&mut self) -> Option<String> {
        match self {
            Self::Static(_) => None,
            Self::Streaming(h) => h.pop_error().map(|e| e.to_string()),
        }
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
    pub(crate) panning: f64,
    pub(crate) bpm: f64,
    pub(crate) offset_ms: f64,
    pub(crate) position: f64,
    pub(crate) duration: Option<f64>,
    pub(crate) pending_seek: Option<f64>,
    pub(crate) started_hw: bool,
    pub(crate) ready: bool,
    #[cfg(feature = "audio")]
    pub(crate) handle: Option<AudioHandle>,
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
            panning: 0.0,
            bpm: 0.0,
            offset_ms: 0.0,
            position: 0.0,
            duration,
            pending_seek: None,
            started_hw: false,
            ready: false,
            #[cfg(feature = "audio")]
            handle: None,
        }
    }

    pub(crate) fn stop_handle(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(ref mut h) = self.handle {
            h.stop(instant_tween());
        }
    }

    pub(crate) fn pause_handle(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(ref mut h) = self.handle {
            h.pause(instant_tween());
        }
    }

    pub(crate) fn resume_handle(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(ref mut h) = self.handle {
            h.resume(instant_tween());
        }
    }

    pub(crate) fn set_handle_volume(&mut self, volume: f32, duration_secs: f64) {
        #[cfg(feature = "audio")]
        if let Some(ref mut h) = self.handle {
            h.set_volume(volume, duration_secs);
        }
        #[cfg(not(feature = "audio"))]
        let _ = (volume, duration_secs);
    }

    pub(crate) fn set_handle_pitch(&mut self, rate: f64) {
        #[cfg(feature = "audio")]
        if let Some(ref mut h) = self.handle {
            h.set_pitch(rate);
        }
        #[cfg(not(feature = "audio"))]
        let _ = rate;
    }

    pub(crate) fn set_handle_panning(&mut self, panning: f64) {
        #[cfg(feature = "audio")]
        if let Some(ref mut h) = self.handle {
            h.set_panning(panning);
        }
        #[cfg(not(feature = "audio"))]
        let _ = panning;
    }

    pub(crate) fn seek_handle(&mut self, seconds: f64) {
        #[cfg(feature = "audio")]
        if let Some(ref mut h) = self.handle {
            h.seek_to(seconds);
        }
        #[cfg(not(feature = "audio"))]
        let _ = seconds;
    }

    pub(crate) fn is_handle_playing(&self) -> bool {
        #[cfg(feature = "audio")]
        if let Some(ref h) = self.handle {
            return matches!(h.state(), PlaybackState::Playing | PlaybackState::Resuming | PlaybackState::WaitingToResume);
        }
        true
    }

    pub(crate) fn hw_position(&self) -> Option<f64> {
        #[cfg(feature = "audio")]
        if let Some(ref h) = self.handle {
            let p = h.position();
            if p.is_finite() && p >= 0.0 && self.started_hw {
                return Some(p);
            }
        }
        None
    }

    pub(crate) fn is_hw_live(&self) -> bool {
        #[cfg(feature = "audio")]
        {
            self.handle.as_ref().is_some_and(|h| {
                matches!(h.state(), PlaybackState::Playing | PlaybackState::Resuming | PlaybackState::WaitingToResume)
            })
        }
        #[cfg(not(feature = "audio"))]
        { false }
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
        for ext in ["ogg", "mp3", "wav"] {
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

/// Lee únicamente los headers RIFF/WAVE sin cargar el archivo completo a memoria.
pub(crate) fn probe_wav_duration_secs(path: &Path) -> Option<f64> {
    let mut file = File::open(path).ok()?;
    let mut riff = [0u8; 12];
    file.read_exact(&mut riff).ok()?;
    if &riff[0..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
        return None;
    }
    let mut byte_rate = 0f64;
    let mut hdr = [0u8; 8];
    while file.read_exact(&mut hdr).is_ok() {
        let id = &hdr[0..4];
        let size = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64;
        if id == b"fmt " && size >= 16 {
            let mut fmt_buf = [0u8; 16];
            file.read_exact(&mut fmt_buf).ok()?;
            byte_rate = u32::from_le_bytes([fmt_buf[8], fmt_buf[9], fmt_buf[10], fmt_buf[11]]) as f64;
            let rem = (size - 16) + (size % 2);
            if rem > 0 {
                file.seek(SeekFrom::Current(rem as i64)).ok()?;
            }
        } else if id == b"data" {
            return (byte_rate > 0.0).then_some(size as f64 / byte_rate);
        } else {
            let skip = size + (size % 2);
            file.seek(SeekFrom::Current(skip as i64)).ok()?;
        }
    }
    None
}

pub(crate) fn file_size_bytes(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}
