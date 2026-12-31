//! Global master volume (`0.0..=1.5`) and mute state for `AudioEngine`.
//! Keeps each track's own base volume untouched so changing master or unmuting preserves the mix.

use crate::audio::AudioEngine;

pub(crate) const MAX_MASTER_VOLUME: f32 = 1.5;
pub(crate) const MAX_EFFECTIVE_VOLUME: f32 = 2.0;

#[inline]
pub(crate) fn clamp_master_volume(volume: f32) -> f32 {
    if volume.is_finite() { volume.clamp(0.0, MAX_MASTER_VOLUME) } else { 1.0 }
}

impl AudioEngine {
    /// Returns the effective linear gain after applying `master_volume` and `muted`.
    #[inline]
    pub fn effective_volume(&self, track_volume: f32) -> f32 {
        if self.muted {
            0.0
        } else {
            let base = if track_volume.is_finite() { track_volume.max(0.0) } else { 0.0 };
            (base * clamp_master_volume(self.master_volume)).clamp(0.0, MAX_EFFECTIVE_VOLUME)
        }
    }

    #[inline]
    pub fn master_volume(&self) -> f32 {
        self.master_volume
    }

    #[inline]
    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn set_master_volume(&mut self, volume: f32) {
        self.master_volume = clamp_master_volume(volume);
        self.apply_master_to_live();
    }

    pub fn set_master_volume_pct(&mut self, pct: f32) {
        self.set_master_volume(pct / 100.0);
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.apply_master_to_live();
    }

    pub fn reset_master(&mut self) {
        self.master_volume = 1.0;
        self.muted = false;
        self.apply_master_to_live();
    }

    pub(crate) fn apply_master_to_live(&mut self) {
        let muted = self.muted;
        let master = clamp_master_volume(self.master_volume);
        let eff = |base: f32| {
            if muted { 0.0 } else { (base.max(0.0) * master).clamp(0.0, MAX_EFFECTIVE_VOLUME) }
        };
        for track in self.tracks.values_mut() {
            let rem = if track.fade_duration > track.fade_elapsed {
                track.fade_duration - track.fade_elapsed
            } else {
                0.0
            };
            let target = if rem > 1e-6 { eff(track.fade_target_vol) } else { eff(track.volume) };
            track.set_handle_volume(target, rem);
        }
        #[cfg(feature = "audio")]
        for (_, base_vol, handle) in &mut self.sfx_voices {
            handle.set_volume(eff(*base_vol), 0.0);
        }
    }
}
