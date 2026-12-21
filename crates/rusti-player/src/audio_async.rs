#[cfg(feature = "audio")]
use kira::{sound::static_sound::StaticSoundData, AudioManager, AudioManagerSettings, DefaultBackend};
#[cfg(feature = "audio")]
use std::collections::HashSet;
#[cfg(feature = "audio")]
use std::path::PathBuf;
#[cfg(feature = "audio")]
use std::sync::mpsc::{self, Receiver};

#[cfg(feature = "audio")]
pub(crate) struct AsyncAudioWorkers {
    manager_rx: Option<Receiver<Result<AudioManager<DefaultBackend>, String>>>,
    decode_tx: mpsc::Sender<(PathBuf, Result<StaticSoundData, String>)>,
    decode_rx: Receiver<(PathBuf, Result<StaticSoundData, String>)>,
    pub(crate) decoding: HashSet<PathBuf>,
}

#[cfg(feature = "audio")]
impl AsyncAudioWorkers {
    pub(crate) fn new() -> Self {
        let (decode_tx, decode_rx) = mpsc::channel();
        Self { manager_rx: None, decode_tx, decode_rx, decoding: HashSet::new() }
    }

    pub(crate) fn start_prewarm_manager(&mut self) {
        if self.manager_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.manager_rx = Some(rx);
        std::thread::spawn(move || {
            let res = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
                .map_err(|e| format!("Audio en modo silencioso: {}", e));
            let _ = tx.send(res);
        });
    }

    pub(crate) fn poll_manager(&mut self) -> Option<Result<AudioManager<DefaultBackend>, String>> {
        let rx = self.manager_rx.as_ref()?;
        match rx.try_recv() {
            Ok(res) => {
                self.manager_rx = None;
                Some(res)
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.manager_rx = None;
                Some(Err("Audio en modo silencioso: hilo cerrado".to_string()))
            }
            Err(mpsc::TryRecvError::Empty) => None,
        }
    }

    pub(crate) fn manager_warming(&self) -> bool {
        self.manager_rx.is_some()
    }

    pub(crate) fn request_decode(&mut self, path: PathBuf) {
        if !self.decoding.insert(path.clone()) {
            return;
        }
        let tx = self.decode_tx.clone();
        std::thread::spawn(move || {
            let res = StaticSoundData::from_file(&path)
                .map_err(|e| format!("No se pudo cargar '{}': {}", path.display(), e));
            let _ = tx.send((path, res));
        });
    }

    pub(crate) fn poll_decoded(&mut self) -> Vec<(PathBuf, Result<StaticSoundData, String>)> {
        let mut ready = Vec::new();
        while let Ok((path, res)) = self.decode_rx.try_recv() {
            self.decoding.remove(&path);
            ready.push((path, res));
        }
        ready
    }
}

#[cfg(feature = "audio")]
pub(crate) struct PendingStart {
    pub(crate) path: PathBuf,
}

#[cfg(test)]
mod tests {
    use crate::AudioEngine;
    use std::f32::consts::TAU;
    use std::fs;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[test]
    fn async_prewarm_and_non_blocking_play_complete_cleanly() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("rusti_async_audio_{}", nanos));
        fs::create_dir_all(dir.join("sounds")).unwrap();
        let wav = dir.join("sounds/beep.wav");
        let sr = 22_050u32;
        let n = sr / 5;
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
            let s = ((TAU * 440.0 * i as f32 / sr as f32).sin() * 4000.0) as i16;
            b.extend_from_slice(&s.to_le_bytes());
        }
        fs::write(&wav, b).unwrap();

        let mut audio = AudioEngine::new(dir.clone());
        audio.prewarm();
        audio.play("beep.wav").unwrap();
        assert!(audio.is_playing("beep.wav"));

        for _ in 0..40 {
            audio.step(0.01);
            if !audio.is_loading("beep.wav") && !audio.is_warming_up() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        audio.stop_all();
        assert!(!audio.is_playing("beep.wav"));
        let _ = fs::remove_dir_all(&dir);
    }
}

