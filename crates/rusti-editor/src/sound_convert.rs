use rusti_player::sounds::{normalize_sound_folder, sanitize_sound_key};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(test)]
use symphonia::core::audio::{conv::IntoSample, Audio, AudioBuffer, GenericAudioBufferRef, sample::Sample};
use symphonia::core::codecs::CodecParameters;
use symphonia::core::formats::TrackType;
use symphonia::core::io::MediaSourceStream;

#[derive(Debug, Clone)]
pub struct ImportedAudio {
    /// Ruta relativa dentro de `<proyecto>/sounds/` (ej. `sfx/ply_salto.wav`).
    pub rel_file: String,
    pub duration_secs: Option<f64>,
    pub warning: Option<String>,
}

pub fn is_ffmpeg_available() -> bool {
    Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success())
}

pub fn unique_audio_filename(dir: &Path, stem: &str, ext: &str) -> String {
    let base = sanitize_sound_key(stem);
    let cand = format!("{}.{}", base, ext);
    if !dir.join(&cand).exists() {
        return cand;
    }
    let mut i = 2usize;
    loop {
        let next = format!("{}_{}.{}", base, i, ext);
        if !dir.join(&next).exists() {
            return next;
        }
        i += 1;
    }
}

/// Copia o convierte un audio (`.wav`, `.ogg`, `.mp3`) dentro de `<proyecto>/sounds/<subfolder>/`
/// sin sobrescribir archivos existentes ni depender de la ruta externa original.
pub fn import_audio_file(
    project_root: &Path,
    src_path: &Path,
    subfolder: &str,
    preferred_stem: Option<&str>,
    prefer_ogg_for_mp3: bool,
) -> Result<ImportedAudio, String> {
    if !src_path.is_file() {
        return Err(format!("No existe el archivo '{}'", src_path.display()));
    }
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "wav" | "ogg" | "mp3") {
        return Err(format!("Formato '.{}' no soportado (usa .wav, .ogg o .mp3)", ext));
    }

    let folder = normalize_sound_folder(subfolder);
    let sounds_root = project_root.join("sounds");
    let target_dir = if folder.is_empty() { sounds_root.clone() } else { sounds_root.join(&folder) };
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Error creando '{}': {}", target_dir.display(), e))?;

    let stem = preferred_stem
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| src_path.file_stem().and_then(|s| s.to_str()).map(str::to_string))
        .unwrap_or_else(|| "sonido".to_string());

    let (final_name, dur, warning) = if ext == "mp3" && prefer_ogg_for_mp3 {
        if is_ffmpeg_available() {
            let fname = unique_audio_filename(&target_dir, &stem, "ogg");
            let dst = target_dir.join(&fname);
            convert_mp3_to_ogg_ffmpeg(src_path, &dst)?;
            let d = probe_audio_duration(&dst);
            (fname, d, None)
        } else {
            let fname = unique_audio_filename(&target_dir, &stem, "mp3");
            let dst = target_dir.join(&fname);
            fs::copy(src_path, &dst)
                .map_err(|e| format!("Error copiando audio a '{}': {}", dst.display(), e))?;
            (
                fname,
                probe_audio_duration(&dst),
                Some("ffmpeg no está en PATH; se copió .mp3 nativo (streaming directo)".to_string()),
            )
        }
    } else {
        let fname = unique_audio_filename(&target_dir, &stem, &ext);
        let dst = target_dir.join(&fname);
        fs::copy(src_path, &dst)
            .map_err(|e| format!("Error copiando audio a '{}': {}", dst.display(), e))?;
        (fname, probe_audio_duration(&dst), None)
    };

    let rel_file = if folder.is_empty() { final_name } else { format!("{}/{}", folder, final_name) };
    Ok(ImportedAudio { rel_file, duration_secs: dur, warning })
}

fn convert_mp3_to_ogg_ffmpeg(src: &Path, dst: &Path) -> Result<(), String> {
    let out = Command::new("ffmpeg")
        .args(["-y", "-i"])
        .arg(src)
        .args(["-c:a", "libvorbis", "-q:a", "5"])
        .arg(dst)
        .output()
        .map_err(|e| format!("Error ejecutando ffmpeg: {}", e))?;
    if !out.status.success() {
        return Err(format!("ffmpeg falló: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

/// Decodifica un audio con `symphonia` (Rust puro) y guarda PCM 16-bit en `.wav` usando `hound`.
#[cfg(test)]
pub fn convert_mp3_to_wav(src: &Path, dst: &Path) -> Result<f64, String> {
    let (samples, channels, sample_rate) = decode_to_i16_interleaved(src)?;
    if sample_rate == 0 || channels == 0 {
        return Err("Audio MP3 inválido (sample rate o canales = 0)".to_string());
    }
    let spec = hound::WavSpec {
        channels: channels as u16,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(dst, spec)
        .map_err(|e| format!("Error creando WAV '{}': {}", dst.display(), e))?;
    for s in &samples {
        writer.write_sample(*s).map_err(|e| format!("Error escribiendo WAV: {}", e))?;
    }
    writer.finalize().map_err(|e| format!("Error cerrando WAV: {}", e))?;
    let total_frames = samples.len() / channels;
    Ok(total_frames as f64 / sample_rate as f64)
}

#[cfg(test)]
fn decode_to_i16_interleaved(src: &Path) -> Result<(Vec<i16>, usize, u32), String> {
    let file = File::open(src).map_err(|e| format!("No se pudo abrir '{}': {}", src.display(), e))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(&Default::default(), mss, Default::default(), Default::default())
        .map_err(|e| format!("No se pudo reconocer el formato de '{}': {}", src.display(), e))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "El archivo no contiene pista de audio".to_string())?;
    let track_id = track.id;
    let params = match track.codec_params.as_ref() {
        Some(CodecParameters::Audio(p)) => p,
        _ => return Err("Parámetros de audio ausentes".to_string()),
    };
    let sample_rate = params.sample_rate.ok_or_else(|| "Sample rate desconocido".to_string())?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &Default::default())
        .map_err(|e| format!("Error inicializando decodificador: {}", e))?;

    let mut out_samples: Vec<i16> = Vec::new();
    let mut channels = 0usize;
    loop {
        match format.next_packet() {
            Ok(Some(packet)) => {
                if packet.track_id != track_id {
                    continue;
                }
                let buf = match decoder.decode(&packet) {
                    Ok(b) => b,
                    Err(e) => return Err(format!("Error decodificando MP3: {}", e)),
                };
                let (mut chunk, ch) = buffer_ref_to_i16(&buf);
                if channels == 0 {
                    channels = ch;
                }
                out_samples.append(&mut chunk);
            }
            Ok(None) => break,
            Err(e) => return Err(format!("Error leyendo paquete de audio: {}", e)),
        }
    }
    Ok((out_samples, channels.max(1), sample_rate))
}

#[cfg(test)]
fn buffer_ref_to_i16(buf: &GenericAudioBufferRef) -> (Vec<i16>, usize) {
    match buf {
        GenericAudioBufferRef::U8(b) => buffer_to_i16(b),
        GenericAudioBufferRef::U16(b) => buffer_to_i16(b),
        GenericAudioBufferRef::U24(b) => buffer_to_i16(b),
        GenericAudioBufferRef::U32(b) => buffer_to_i16(b),
        GenericAudioBufferRef::S8(b) => buffer_to_i16(b),
        GenericAudioBufferRef::S16(b) => buffer_to_i16(b),
        GenericAudioBufferRef::S24(b) => buffer_to_i16(b),
        GenericAudioBufferRef::S32(b) => buffer_to_i16(b),
        GenericAudioBufferRef::F32(b) => buffer_to_i16(b),
        GenericAudioBufferRef::F64(b) => buffer_to_i16(b),
    }
}

#[cfg(test)]
fn buffer_to_i16<S: Sample>(buf: &AudioBuffer<S>) -> (Vec<i16>, usize)
where
    f32: symphonia::core::audio::conv::FromSample<S>,
{
    let n_planes = buf.num_planes();
    let n_frames = buf.frames();
    let channels = n_planes.min(2).max(1);
    let mut out = Vec::with_capacity(n_frames * channels);
    if channels == 1 {
        if let Some(p0) = buf.plane(0) {
            for &s in p0 {
                let f: f32 = s.into_sample();
                out.push((f.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16);
            }
        }
    } else if let (Some(p0), Some(p1)) = (buf.plane(0), buf.plane(1)) {
        for (&l, &r) in p0.iter().zip(p1.iter()) {
            let lf: f32 = l.into_sample();
            let rf: f32 = r.into_sample();
            out.push((lf.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16);
            out.push((rf.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16);
        }
    }
    (out, channels)
}

pub fn probe_audio_duration(path: &Path) -> Option<f64> {
    if let Ok(reader) = hound::WavReader::open(path) {
        let spec = reader.spec();
        if spec.sample_rate > 0 && spec.channels > 0 {
            let frames = reader.duration();
            return Some(frames as f64 / spec.sample_rate as f64);
        }
    }
    let file = File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let format = symphonia::default::get_probe()
        .probe(&Default::default(), mss, Default::default(), Default::default())
        .ok()?;
    let track = format.default_track(TrackType::Audio)?;
    let frames = track.num_frames? as f64;
    if let Some(CodecParameters::Audio(p)) = track.codec_params.as_ref() {
        let sr = p.sample_rate? as f64;
        if sr > 0.0 {
            return Some(frames / sr);
        }
    }
    None
}

/// Extrae una envolvente de picos normalizada (`0.0..=1.0`) en streaming (sin cargar todo el WAV en RAM).
pub fn load_wav_waveform(path: &Path, bins: usize) -> Option<(Vec<f32>, f64)> {
    let mut reader = hound::WavReader::open(path).ok()?;
    let spec = reader.spec();
    if spec.sample_rate == 0 || spec.channels == 0 || bins == 0 {
        return None;
    }
    let ch = spec.channels as usize;
    let total_frames = reader.duration() as usize;
    let dur = total_frames as f64 / spec.sample_rate as f64;
    if total_frames == 0 {
        return Some((vec![0.0; bins], dur));
    }
    let mut peaks = vec![0.0_f32; bins];
    macro_rules! scan {
        ($iter:expr, $norm:expr) => {{
            for (idx, sample) in $iter.enumerate() {
                if let Ok(raw) = sample {
                    let frame = idx / ch;
                    if frame >= total_frames { break; }
                    let bin = ((frame as u64 * bins as u64) / total_frames as u64) as usize;
                    let amp = ($norm(raw)).abs();
                    if amp > peaks[bin] { peaks[bin] = amp; }
                }
            }
        }};
    }
    match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, _) => scan!(reader.samples::<f32>(), |s: f32| s),
        (hound::SampleFormat::Int, 16) => scan!(reader.samples::<i16>(), |s: i16| s as f32 / i16::MAX as f32),
        (hound::SampleFormat::Int, 32) => scan!(reader.samples::<i32>(), |s: i32| s as f32 / i32::MAX as f32),
        (hound::SampleFormat::Int, 8) => scan!(reader.samples::<i8>(), |s: i8| s as f32 / i8::MAX as f32),
        (hound::SampleFormat::Int, 24) => scan!(reader.samples::<i32>(), |s: i32| s as f32 / 8_388_607.0),
        _ => return None,
    }
    let max_p = peaks.iter().copied().fold(0.0_f32, f32::max).max(0.001);
    for p in &mut peaks {
        *p = (*p / max_p).clamp(0.0, 1.0);
    }
    Some((peaks, dur))
}

pub fn sound_full_path(project_root: &Path, rel_file: &str) -> PathBuf {
    project_root.join("sounds").join(rel_file.replace('\\', "/"))
}

