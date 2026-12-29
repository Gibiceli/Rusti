//! Pruebas unitarias de v0.4.7k: motor híbrido Static+Streaming, MP3 nativo,
//! lectura header-only de WAV, sincronización de pistas y bloques de ritmo/BPM.

use crate::audio_track::probe_wav_duration_secs;
use crate::project::{ProjectSettings, RustiProject};
use crate::sounds::SoundAsset;
use crate::{AudioEngine, RustiEngine, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("rusti_v047k_{}_{}", tag, nanos));
    fs::create_dir_all(d.join("sounds")).unwrap();
    d
}

fn write_wav_with_junk(path: &Path, duration_secs: f32) {
    let sr = 22_050u32;
    let n = (sr as f32 * duration_secs).round() as u32;
    let data_sz = n * 2;
    let junk = b"RUSTI"; // odd-sized chunk to test RIFF padding byte skip!
    let riff_sz = 4 + (8 + 16) + (8 + junk.len() + 1) + (8 + data_sz as usize);
    let mut b = Vec::with_capacity(8 + riff_sz);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(riff_sz as u32).to_le_bytes());
    b.extend_from_slice(b"WAVE");
    b.extend_from_slice(b"fmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&sr.to_le_bytes());
    b.extend_from_slice(&(sr * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"JUNK");
    b.extend_from_slice(&(junk.len() as u32).to_le_bytes());
    b.extend_from_slice(junk);
    b.push(0); // pad to even length
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_sz.to_le_bytes());
    for i in 0..n {
        let s = ((TAU * 440.0 * i as f32 / sr as f32).sin() * 4000.0) as i16;
        b.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(path, b).unwrap();
}

#[test]
fn version_is_v047k_and_sound_asset_is_retrocompatible() {
    assert!(RUSTI_VERSION.starts_with("v0.4.7"));

    // Legacy JSON sin stream/bpm/offset_ms/duration_secs deserializa limpiamente.
    let legacy = serde_json::from_value::<SoundAsset>(json!({
        "key": "tema",
        "file": "musica/tema.ogg",
        "folder": "musica"
    }))
    .unwrap()
    .clamped();
    assert_eq!(legacy.stream, None);
    assert_eq!(legacy.bpm, 0.0);
    assert_eq!(legacy.offset_ms, 0.0);
    assert_eq!(legacy.duration_secs, None);
    assert!(legacy.should_stream(1024, Some(3.0)), ".ogg en carpeta musica usa streaming");

    let mut sfx = SoundAsset::new_empty("hit".into(), "sfx".into(), None);
    sfx.file = "sfx/hit.wav".into();
    assert!(!sfx.should_stream(40_000, Some(0.2)), "WAV corto usa RAM estática");
    assert!(sfx.should_stream(2_000_000, Some(0.2)), "WAV >= 1 MB pasa a streaming automático");
    assert!(sfx.should_stream(10_000, Some(12.0)), "WAV >= 8 s pasa a streaming automático");

    sfx.stream = Some(false);
    assert!(!sfx.should_stream(5_000_000, Some(30.0)), "override explícito estático respetado");
    sfx.stream = Some(true);
    assert!(sfx.should_stream(100, Some(0.1)), "override explícito streaming respetado");

    let mut mp3 = SoundAsset::new_empty("bgm".into(), "".into(), None);
    mp3.file = "bgm.mp3".into();
    assert!(mp3.is_mp3());
    assert!(mp3.should_stream(500, None), ".mp3 usa streaming por defecto");
}

#[test]
fn header_only_wav_duration_handles_odd_riff_chunks() {
    let dir = temp_dir("wav_hdr");
    let wav = dir.join("sounds/test.wav");
    write_wav_with_junk(&wav, 0.75);
    let dur = probe_wav_duration_secs(&wav).expect("WAV duration");
    assert!((dur - 0.75).abs() < 0.01, "expected ~0.75s, got {}", dur);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rhythm_blocks_dispatch_synced_seek_bpm_beat_step_and_duration() {
    let dir = temp_dir("rhythm_vm");
    write_wav_with_junk(&dir.join("sounds/inst.wav"), 2.0);
    write_wav_with_junk(&dir.join("sounds/voices.wav"), 2.0);

    let mut inst_asset = SoundAsset::new_empty("inst".into(), "musica".into(), None);
    inst_asset.file = "inst.wav".into();
    inst_asset.bpm = 120.0;
    inst_asset.offset_ms = 250.0;
    inst_asset.duration_secs = Some(2.0);

    let mut voices_asset = SoundAsset::new_empty("voices".into(), "musica".into(), None);
    voices_asset.file = "voices.wav".into();
    voices_asset.duration_secs = Some(2.0);

    let mut eng = RustiEngine::from_project(RustiProject {
        name: "RhythmTest".into(),
        root_path: dir.clone(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(),
        events: Vec::new(),
        sounds: vec![inst_asset, voices_asset],
        objects: Vec::new(),
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    });

    let mut inputs = HashMap::new();
    inputs.insert("SOUND1".into(), json!([1, [10, "inst"]]));
    inputs.insert("SOUND2".into(), json!([1, [10, "voices"]]));
    inputs.insert("START".into(), json!([1, [4, "0.5"]]));
    assert!(eng.try_exec_sound_command(0, "sound_play_synced", &inputs));
    assert!(eng.audio.is_playing("inst"));
    assert!(eng.audio.is_playing("voices"));
    assert!((eng.audio.track_position("inst") - 0.5).abs() < 0.05);
    assert!((eng.audio.track_position("voices") - 0.5).abs() < 0.05);

    inputs.clear();
    inputs.insert("SOUND".into(), json!([1, [10, "inst"]]));
    inputs.insert("SECONDS".into(), json!([1, [4, "1.25"]]));
    assert!(eng.try_exec_sound_command(0, "sound_seek", &inputs));
    let pos_ms = eng.try_eval_sound_reporter(0, "sound_track_position_ms", &inputs).unwrap().as_f64().unwrap();
    assert!((pos_ms - 1250.0).abs() < 20.0, "expected ~1250ms, got {}", pos_ms);

    let dur_s = eng.try_eval_sound_reporter(0, "sound_track_duration", &inputs).unwrap().as_f64().unwrap();
    assert!((dur_s - 2.0).abs() < 0.02);

    // 1250ms - 250ms offset = 1000ms at 120 BPM => 2.0 beats / 8.0 steps.
    let beat = eng.try_eval_sound_reporter(0, "sound_track_beat", &inputs).unwrap().as_f64().unwrap();
    let step = eng.try_eval_sound_reporter(0, "sound_track_step", &inputs).unwrap().as_f64().unwrap();
    assert!((beat - 2.0).abs() < 0.08, "expected beat ~2.0, got {}", beat);
    assert!((step - 8.0).abs() < 0.3, "expected step ~8.0, got {}", step);

    inputs.insert("BPM".into(), json!([1, [4, "180"]]));
    inputs.insert("OFFSET".into(), json!([1, [4, "0"]]));
    assert!(eng.try_exec_sound_command(0, "sound_set_bpm", &inputs));
    assert!((eng.audio.track_bpm("inst") - 180.0).abs() < 1e-6);

    inputs.insert("PAN".into(), json!([1, [4, "-0.75"]]));
    assert!(eng.try_exec_sound_command(0, "sound_set_panning", &inputs));
    let _ = eng.try_eval_sound_reporter(0, "sound_is_ready", &inputs).unwrap();

    // Preservar proyecto y raíz idéntica no limpia caché ni cierra AudioEngine.
    let mut audio = AudioEngine::new(dir.clone());
    audio.set_project_root(dir.clone());
    assert_eq!(audio.project_root(), dir.as_path());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn blocks_catalog_contains_new_rhythm_sound_opcodes() {
    let raw = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json"),
    )
    .unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    let opcodes: Vec<&str> = cat["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["opcode"].as_str())
        .collect();
    for expected in [
        "sound_play_music",
        "sound_play_synced",
        "sound_seek",
        "sound_set_panning",
        "sound_set_bpm",
        "sound_track_position_ms",
        "sound_track_duration",
        "sound_track_beat",
        "sound_track_step",
        "sound_is_ready",
    ] {
        assert!(opcodes.contains(&expected), "Missing opcode {} in catalog", expected);
    }
}
