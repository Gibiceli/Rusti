#[cfg(feature = "audio")]
use kira::{
    sound::{static_sound::StaticSoundData, streaming::StreamingSoundData, FromFileError},
    AudioManager, AudioManagerSettings, DefaultBackend,
};
#[cfg(feature = "audio")]
use std::collections::HashSet;
#[cfg(feature = "audio")]
use std::path::{Path, PathBuf};
#[cfg(feature = "audio")]
use std::sync::mpsc::{self, Receiver, Sender};

#[cfg(feature = "audio")]
pub(crate) enum AudioPayload {
    Static(StaticSoundData),
    Stream(StreamingSoundData<FromFileError>),
}

#[cfg(feature = "audio")]
pub(crate) struct LoadResult {
    pub(crate) job_id: u64,
    pub(crate) path: PathBuf,
    pub(crate) res: Result<AudioPayload, String>,
}

#[cfg(feature = "audio")]
enum WorkerJob {
    Static { job_id: u64, path: PathBuf },
    Stream { job_id: u64, path: PathBuf },
}

#[cfg(feature = "audio")]
pub(crate) struct PendingStart {
    pub(crate) path: PathBuf,
    pub(crate) job_id: u64,
    pub(crate) is_streaming: bool,
    pub(crate) sync_group: Option<u64>,
}

#[cfg(feature = "audio")]
pub(crate) struct AsyncAudioWorkers {
    manager_rx: Option<Receiver<Result<AudioManager<DefaultBackend>, String>>>,
    job_tx: Option<Sender<WorkerJob>>,
    result_rx: Receiver<LoadResult>,
    pub(crate) decoding_static: HashSet<PathBuf>,
    next_job_id: u64,
}

#[cfg(feature = "audio")]
impl AsyncAudioWorkers {
    pub(crate) fn new() -> Self {
        let (result_tx, result_rx) = mpsc::channel();
        let (job_tx, job_rx) = mpsc::channel::<WorkerJob>();
        let spawn_ok = std::thread::Builder::new()
            .name("rusti-audio-loader".into())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let out = match job {
                        WorkerJob::Static { job_id, path } => {
                            let res = StaticSoundData::from_file(&path)
                                .map(AudioPayload::Static)
                                .map_err(|e| format!("No se pudo cargar '{}': {}", path.display(), e));
                            LoadResult { job_id, path, res }
                        }
                        WorkerJob::Stream { job_id, path } => {
                            let res = match StreamingSoundData::from_file(&path) {
                                Ok(s) => Ok(AudioPayload::Stream(s)),
                                // Fallback automático para contenedores sin `num_frames` en cabecera.
                                Err(_) => StaticSoundData::from_file(&path)
                                    .map(AudioPayload::Static)
                                    .map_err(|e| format!("No se pudo abrir stream '{}': {}", path.display(), e)),
                            };
                            LoadResult { job_id, path, res }
                        }
                    };
                    if result_tx.send(out).is_err() {
                        break;
                    }
                }
            })
            .is_ok();
        Self {
            manager_rx: None,
            job_tx: spawn_ok.then_some(job_tx),
            result_rx,
            decoding_static: HashSet::new(),
            next_job_id: 1,
        }
    }

    pub(crate) fn start_prewarm_manager(&mut self) {
        if self.manager_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.manager_rx = Some(rx);
        let _ = std::thread::Builder::new().name("rusti-audio-device".into()).spawn(move || {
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

    pub(crate) fn request_static(&mut self, path: PathBuf) -> u64 {
        let job_id = self.next_job_id;
        self.next_job_id += 1;
        if !self.decoding_static.insert(path.clone()) {
            return job_id;
        }
        if let Some(ref tx) = self.job_tx {
            let _ = tx.send(WorkerJob::Static { job_id, path });
        }
        job_id
    }

    pub(crate) fn request_stream(&mut self, path: PathBuf) -> u64 {
        let job_id = self.next_job_id;
        self.next_job_id += 1;
        if let Some(ref tx) = self.job_tx {
            let _ = tx.send(WorkerJob::Stream { job_id, path });
        }
        job_id
    }

    pub(crate) fn invalidate_path(&mut self, path: &Path) {
        self.decoding_static.remove(path);
    }

    pub(crate) fn poll_results(&mut self) -> Vec<LoadResult> {
        let mut ready = Vec::new();
        while let Ok(item) = self.result_rx.try_recv() {
            self.decoding_static.remove(&item.path);
            ready.push(item);
        }
        ready
    }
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
