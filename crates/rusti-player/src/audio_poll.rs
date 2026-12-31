#[cfg(feature = "audio")]
use crate::audio::AudioEngine;
#[cfg(feature = "audio")]
use crate::audio_async::AudioPayload;
#[cfg(feature = "audio")]
use crate::audio_track::{amp_to_db, instant_tween, AudioHandle};
#[cfg(feature = "audio")]
use kira::{clock::ClockSpeed, sound::PlaybackState, StartTime};
#[cfg(feature = "audio")]
use std::collections::HashMap;
#[cfg(feature = "audio")]
use std::path::PathBuf;

#[cfg(feature = "audio")]
impl AudioEngine {
    pub(crate) fn poll_async(&mut self) {
        if let Some(res) = self.workers.poll_manager() {
            self.init_done = true;
            match res {
                Ok(mut m) => {
                    if let Ok(mut clk) = m.add_clock(ClockSpeed::TicksPerSecond(20.0)) {
                        clk.start();
                        self.sync_clock = Some(clk);
                    }
                    self.manager = Some(m);
                }
                Err(e) => self.last_error = Some(e),
            }
        }
        for item in self.workers.poll_results() {
            match item.res {
                Ok(AudioPayload::Static(data)) => {
                    let match_key = self
                        .pending
                        .iter()
                        .find(|(_, p)| p.job_id == item.job_id)
                        .map(|(k, _)| k.clone());
                    if let Some(k) = match_key {
                        if let Some(p) = self.pending.get_mut(&k) {
                            p.is_streaming = false;
                        }
                    }
                    self.static_cache.insert(item.path, data);
                }
                Ok(AudioPayload::Stream(stream)) => {
                    let match_key = self
                        .pending
                        .iter()
                        .find(|(_, p)| p.job_id == item.job_id)
                        .map(|(k, _)| k.clone());
                    if let Some(k) = match_key {
                        self.ready_streams.insert(k, stream);
                    }
                }
                Err(e) => {
                    self.last_error = Some(e);
                    self.pending
                        .retain(|_, p| p.job_id != item.job_id && p.path != item.path);
                }
            }
        }
        self.sfx_voices.retain(|(_, _, h)| {
            matches!(
                h.state(),
                PlaybackState::Playing
                    | PlaybackState::Resuming
                    | PlaybackState::WaitingToResume
            )
        });
        for (key, track) in &mut self.tracks {
            if let Some(ref mut h) = track.handle {
                if let Some(err) = h.pop_error() {
                    self.last_error = Some(format!("Error streaming '{}': {}", key, err));
                }
            }
        }
        if !self.init_done {
            return;
        }

        let ready_keys: Vec<(String, PathBuf, Option<u64>, bool)> = self
            .pending
            .iter()
            .filter(|(k, p)| {
                if p.is_streaming {
                    self.ready_streams.contains_key(*k)
                } else {
                    self.static_cache.contains_key(&p.path)
                }
            })
            .map(|(k, p)| (k.clone(), p.path.clone(), p.sync_group, p.is_streaming))
            .collect();

        let mut group_times: HashMap<u64, StartTime> = HashMap::new();
        for (key, path, group_opt, is_stream) in ready_keys {
            if let Some(gid) = group_opt {
                // Espera a que todas las pistas del mismo grupo sincronizado estén listas.
                let all_ready = self
                    .pending
                    .iter()
                    .filter(|(_, p)| p.sync_group == Some(gid))
                    .all(|(k, p)| {
                        if p.is_streaming {
                            self.ready_streams.contains_key(k)
                        } else {
                            self.static_cache.contains_key(&p.path)
                        }
                    });
                if !all_ready {
                    continue;
                }
                group_times.entry(gid).or_insert_with(|| {
                    self.sync_clock.as_ref().map_or(StartTime::Immediate, |c| {
                        let mut t = c.time();
                        t.ticks += if t.fraction < 0.5 { 1 } else { 2 };
                        t.fraction = 0.0;
                        StartTime::ClockTime(t)
                    })
                });
            }
            self.pending.remove(&key);
            let start_time = group_opt
                .and_then(|g| group_times.get(&g).copied())
                .unwrap_or(StartTime::Immediate);
            self.launch_ready_track(&key, &path, is_stream, start_time);
        }
    }

    fn launch_ready_track(&mut self, key: &str, path: &PathBuf, is_stream: bool, start_time: StartTime) {
        let (eff_vol, eff_fade) = match self.tracks.get(key) {
            Some(t) => (self.effective_volume(t.volume), self.effective_volume(t.fade_target_vol)),
            None => { self.ready_streams.remove(key); return; }
        };
        let Some(track) = self.tracks.get_mut(key) else {
            self.ready_streams.remove(key);
            return;
        };
        let start_pos = track.pending_seek.take().unwrap_or(0.0);
        let handle_res = if is_stream {
            let Some(data) = self.ready_streams.remove(key) else { return };
            let dur = data.duration().as_secs_f64();
            if dur > 0.0 {
                track.duration = Some(dur);
            }
            if !track.playing {
                return;
            }
            let Some(ref mut manager) = self.manager else {
                track.ready = true;
                return;
            };
            let mut cfg = if track.looping { data.loop_region(0.0..) } else { data };
            if start_pos > 0.001 && (track.looping || dur <= 0.0 || start_pos < dur) {
                cfg = cfg.start_position(start_pos);
            }
            cfg = cfg
                .volume(amp_to_db(eff_vol))
                .playback_rate(track.pitch)
                .panning(track.panning.clamp(-1.0, 1.0) as f32)
                .fade_in_tween(None)
                .start_time(start_time);
            manager.play(cfg).map(AudioHandle::Streaming).map_err(|e| e.to_string())
        } else {
            let Some(data) = self.static_cache.get(path).cloned() else { return };
            let dur = data.duration().as_secs_f64();
            if dur > 0.0 {
                track.duration = Some(dur);
            }
            if !track.playing {
                return;
            }
            let Some(ref mut manager) = self.manager else {
                track.ready = true;
                return;
            };
            let mut cfg = if track.looping { data.loop_region(0.0..) } else { data };
            if start_pos > 0.001 && (track.looping || dur <= 0.0 || start_pos < dur) {
                cfg = cfg.start_position(start_pos);
            }
            cfg = cfg
                .volume(amp_to_db(eff_vol))
                .playback_rate(track.pitch)
                .panning(track.panning.clamp(-1.0, 1.0) as f32)
                .fade_in_tween(None)
                .start_time(start_time);
            manager.play(cfg).map(AudioHandle::Static).map_err(|e| e.to_string())
        };
        match handle_res {
            Ok(mut handle) => {
                // Evita saltos al punto equivocado o picos de volumen tras cargar.
                track.position = start_pos;
                track.started_hw = true;
                track.ready = true;
                if track.fade_duration > track.fade_elapsed {
                    handle.set_volume(eff_fade, track.fade_duration - track.fade_elapsed);
                }
                if track.paused {
                    handle.pause(instant_tween());
                }
                track.handle = Some(handle);
            }
            Err(e) => self.last_error = Some(format!("Audio en modo silencioso: {}", e)),
        }
    }
}
