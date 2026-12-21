use crate::sound_convert::{import_audio_file, load_wav_waveform, probe_audio_duration, ImportedAudio};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

pub type WaveformEntry = (Option<Vec<f32>>, Option<f64>);

pub struct ImportJobResult {
    pub is_replace: bool,
    pub res: Result<ImportedAudio, String>,
}

/// Trabajadores asíncronos + caché en memoria para `sound_editor.rs`.
#[derive(Default)]
pub struct SoundAsyncWorkers {
    import_rx: Option<Receiver<ImportJobResult>>,
    waveform_rx: Option<(PathBuf, Receiver<WaveformEntry>)>,
    pub waveform_cache: HashMap<PathBuf, WaveformEntry>,
}

impl SoundAsyncWorkers {
    pub fn is_importing(&self) -> bool {
        self.import_rx.is_some()
    }

    pub fn is_loading_waveform(&self, path: &Path) -> bool {
        self.waveform_rx.as_ref().is_some_and(|(p, _)| p == path)
    }

    pub fn start_import(
        &mut self,
        project_root: PathBuf,
        src_path: PathBuf,
        subfolder: String,
        stem: String,
        prefer_ogg: bool,
        is_replace: bool,
    ) {
        let (tx, rx) = mpsc::channel();
        self.import_rx = Some(rx);
        std::thread::spawn(move || {
            let res = import_audio_file(&project_root, &src_path, &subfolder, Some(&stem), prefer_ogg);
            let _ = tx.send(ImportJobResult { is_replace, res });
        });
    }

    pub fn poll_import(&mut self) -> Option<ImportJobResult> {
        let rx = self.import_rx.as_ref()?;
        match rx.try_recv() {
            Ok(out) => {
                self.import_rx = None;
                Some(out)
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.import_rx = None;
                Some(ImportJobResult { is_replace: false, res: Err("Importación cancelada".to_string()) })
            }
            Err(mpsc::TryRecvError::Empty) => None,
        }
    }

    pub fn invalidate_waveform(&mut self, path: &Path) {
        self.waveform_cache.remove(path);
        if self.waveform_rx.as_ref().is_some_and(|(p, _)| p == path) {
            self.waveform_rx = None;
        }
    }

    pub fn clear_cache(&mut self) {
        self.waveform_cache.clear();
        self.waveform_rx = None;
    }

    /// Devuelve la entrada en caché si ya existe; si no, lanza el cálculo en un hilo una sola vez.
    pub fn get_or_spawn_waveform(&mut self, path: &Path, is_wav: bool) -> Option<WaveformEntry> {
        if let Some(hit) = self.waveform_cache.get(path) {
            return Some(hit.clone());
        }
        if let Some((in_flight, rx)) = self.waveform_rx.as_ref() {
            if in_flight == path {
                if let Ok(entry) = rx.try_recv() {
                    let key = in_flight.clone();
                    self.waveform_rx = None;
                    self.waveform_cache.insert(key, entry.clone());
                    return Some(entry);
                }
                return None;
            }
        }
        if !path.is_file() {
            return Some((None, None));
        }
        let target = path.to_path_buf();
        let (tx, rx) = mpsc::channel();
        let worker_path = target.clone();
        std::thread::spawn(move || {
            let entry = if is_wav {
                match load_wav_waveform(&worker_path, 96) {
                    Some((peaks, dur)) => (Some(peaks), Some(dur)),
                    None => (None, probe_audio_duration(&worker_path)),
                }
            } else {
                (None, probe_audio_duration(&worker_path))
            };
            let _ = tx.send(entry);
        });
        self.waveform_rx = Some((target, rx));
        None
    }

    pub fn poll_waveform(&mut self) -> Option<(PathBuf, WaveformEntry)> {
        let (path, rx) = self.waveform_rx.as_ref()?;
        match rx.try_recv() {
            Ok(entry) => {
                let p = path.clone();
                self.waveform_rx = None;
                self.waveform_cache.insert(p.clone(), entry.clone());
                Some((p, entry))
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.waveform_rx = None;
                None
            }
            Err(mpsc::TryRecvError::Empty) => None,
        }
    }
}

