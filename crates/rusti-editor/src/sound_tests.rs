use crate::nodes_io;
use crate::sound_convert::{convert_mp3_to_wav, import_audio_file, load_wav_waveform};
use crate::sound_io;
use rusti_player::sounds::{suggest_sound_key, SoundAsset};
use rusti_player::{AudioEngine, NodeKind, RustiProject};
use serde_json::json;
use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("rusti_v024b_{}_{}", tag, nanos));
    fs::create_dir_all(&d).unwrap();
    d
}

fn write_wav(path: &Path, duration_secs: f32) {
    let sr = 22_050u32;
    let n = (sr as f32 * duration_secs).round() as u32;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: sr,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..n {
        let s = (TAU * 440.0 * i as f32 / sr as f32).sin() * 0.4;
        w.write_sample((s * i16::MAX as f32) as i16).unwrap();
    }
    w.finalize().unwrap();
}

/// Builds a minimal valid MPEG-1 Layer III silent frame stream (44.1kHz, 128kbps, stereo).
fn write_minimal_mp3(path: &Path, frame_count: usize) {
    let mut bytes = Vec::with_capacity(417 * frame_count);
    for _ in 0..frame_count {
        let mut frame = vec![0u8; 417];
        // Frame sync (0xFFF) + MPEG1 (11) + Layer III (01) + no CRC (1) => 0xFF 0xFB
        frame[0] = 0xFF;
        frame[1] = 0xFB;
        // Bitrate 128kbps (1001) + 44.1kHz (00) + no pad (0) + private (0) => 0x90
        frame[2] = 0x90;
        // Joint/Stereo (00) + mode ext (00) + flags (0000) => 0x00
        frame[3] = 0x00;
        bytes.extend_from_slice(&frame);
    }
    fs::write(path, bytes).unwrap();
}

#[test]
fn import_copies_locally_survives_source_deletion_and_avoids_overwrite() {
    let root = temp_dir("import_copy");
    let ext_dir = temp_dir("external_src");
    let src_wav = ext_dir.join("Salto.wav");
    write_wav(&src_wav, 0.25);

    let first = import_audio_file(&root, &src_wav, "sfx", Some("ply_salto"), false).unwrap();
    assert_eq!(first.rel_file, "sfx/ply_salto.wav");
    assert!(first.duration_secs.unwrap() > 0.2);

    // Second import with same stem must NOT overwrite the first file.
    let second = import_audio_file(&root, &src_wav, "sfx", Some("ply_salto"), false).unwrap();
    assert_eq!(second.rel_file, "sfx/ply_salto_2.wav");

    // Delete external origin and verify local copy still loads waveform and plays.
    fs::remove_file(&src_wav).unwrap();
    let local_path = root.join("sounds").join(&first.rel_file);
    assert!(local_path.is_file());
    let (peaks, dur) = load_wav_waveform(&local_path, 32).unwrap();
    assert_eq!(peaks.len(), 32);
    assert!(dur > 0.2);
    assert!(peaks.iter().any(|&p| p > 0.5));

    let mut audio = AudioEngine::new(root.clone());
    audio.set_registry(&[SoundAsset {
        key: "ply_salto".into(),
        file: first.rel_file,
        folder: "sfx".into(),
        volume: 0.85,
        pitch: 1.25,
        looping: false,
        object: Some("Player".into()),
        stream: Some(false),
        bpm: 0.0,
        offset_ms: 0.0,
        duration_secs: first.duration_secs,
    }]);
    audio.play("ply_salto").unwrap();
    assert!(audio.is_playing("ply_salto"));
    assert!((audio.track_volume("ply_salto") - 0.85).abs() < 1e-4);
    assert!((audio.track_pitch("ply_salto") - 1.25).abs() < 1e-6);
    audio.stop_all();

    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&ext_dir);
}

#[test]
fn mp3_converts_to_playable_wav_in_pure_rust() {
    let dir = temp_dir("mp3_conv");
    let mp3 = dir.join("tiny.mp3");
    let wav = dir.join("tiny.wav");
    write_minimal_mp3(&mp3, 4);

    let dur = convert_mp3_to_wav(&mp3, &wav).unwrap();
    assert!(dur > 0.01, "expected decoded MP3 duration > 0, got {}", dur);
    assert!(wav.is_file());

    let reader = hound::WavReader::open(&wav).unwrap();
    assert_eq!(reader.spec().sample_rate, 44_100);
    assert!(reader.duration() > 0);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sound_node_prefix_and_rename_propagates_to_all_scripts() {
    let root = temp_dir("rename_prop");
    let obj_dir = root.join("objects/Player");
    fs::create_dir_all(obj_dir.join("scripts")).unwrap();
    fs::write(
        root.join("project.rusti.json"),
        serde_json::to_string_pretty(&json!({
            "format": "rusti-project",
            "name": "SoundRenameTest",
            "objectsOrder": ["Player"],
            "sounds": []
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        obj_dir.join("object.json"),
        serde_json::to_string_pretty(&json!({
            "name": "Player",
            "isStage": false,
            "nodes": [{ "id": "script_main", "kind": "script", "name": "Script", "file": "blocks.json" }]
        }))
        .unwrap(),
    )
    .unwrap();

    // Auto prefix for Player.
    let node = nodes_io::add_node(&root, "Player", NodeKind::Sound).unwrap();
    assert_eq!(node.kind, NodeKind::Sound);
    assert_eq!(node.sound_key(), "ply_sonido");
    assert_eq!(suggest_sound_key("Player", "Salto"), "ply_salto");

    // Put sound blocks referencing "ply_sonido" in both primary and extra script.
    let script_json = serde_json::to_string_pretty(&json!({
        "b1": {
            "opcode": "sound_play",
            "next": "b2",
            "parent": null,
            "inputs": { "SOUND": [1, [10, "ply_sonido"]] },
            "fields": {},
            "topLevel": true
        },
        "b2": {
            "opcode": "sound_set_volume",
            "next": null,
            "parent": "b1",
            "inputs": { "SOUND": [1, [10, "ply_sonido"]], "VOLUME": [1, [4, "80"]] },
            "fields": {},
            "topLevel": false
        }
    }))
    .unwrap();
    fs::write(obj_dir.join("blocks.json"), &script_json).unwrap();
    fs::write(obj_dir.join("scripts/extra.blocks.json"), &script_json).unwrap();

    let proj = RustiProject::load_from_folder(&root).unwrap();
    let updated = SoundAsset {
        key: "ply_brinco".into(),
        file: "sfx/ply_brinco.wav".into(),
        folder: "sfx".into(),
        volume: 0.7,
        pitch: 1.1,
        looping: false,
        object: Some("Player".into()),
        stream: None,
        bpm: 120.0,
        offset_ms: 0.0,
        duration_secs: None,
    };
    let final_key = sound_io::update_sound_asset(&root, "ply_sonido", updated, &proj.objects).unwrap();
    assert_eq!(final_key, "ply_brinco");

    // Verify propagation in both scripts and object.json nodes.
    let main_blk = fs::read_to_string(obj_dir.join("blocks.json")).unwrap();
    let extra_blk = fs::read_to_string(obj_dir.join("scripts/extra.blocks.json")).unwrap();
    let obj_raw = fs::read_to_string(obj_dir.join("object.json")).unwrap();
    let obj_val: serde_json::Value = serde_json::from_str(&obj_raw).unwrap();
    let snd_node = obj_val["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["kind"] == "sound")
        .unwrap();
    assert!(main_blk.contains("ply_brinco") && !main_blk.contains("ply_sonido"));
    assert!(extra_blk.contains("ply_brinco") && !extra_blk.contains("ply_sonido"));
    assert_eq!(snd_node["name"], "ply_brinco");
    assert_eq!(snd_node["file"], "ply_brinco");

    // Verify RustiProject reloads the updated sound asset cleanly.
    let reloaded = RustiProject::load_from_folder(&root).unwrap();
    assert_eq!(reloaded.sounds.len(), 1);
    assert_eq!(reloaded.sounds[0].key, "ply_brinco");
    assert!((reloaded.sounds[0].volume - 0.7).abs() < 1e-4);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn add_sound_node_persists_empty_asset_and_repairs_orphan_node() {
    let root = temp_dir("orphan_repair");
    let ext_dir = temp_dir("orphan_ext");
    let obj_dir = root.join("objects/Dango");
    fs::create_dir_all(&obj_dir).unwrap();
    fs::write(
        root.join("project.rusti.json"),
        serde_json::to_string_pretty(&json!({
            "format": "rusti-project",
            "name": "OrphanTest",
            "objectsOrder": ["Dango"],
            "sounds": []
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        obj_dir.join("object.json"),
        serde_json::to_string_pretty(&json!({
            "name": "Dango",
            "isStage": false,
            "nodes": []
        }))
        .unwrap(),
    )
    .unwrap();

    // (a) Adding a Sound node creates its SoundAsset in project.rusti.json AND RustiProject keeps it even with file="".
    let node = nodes_io::add_node(&root, "Dango", NodeKind::Sound).unwrap();
    assert_eq!(node.sound_key(), "dng_sonido");
    let proj_after_add = RustiProject::load_from_folder(&root).unwrap();
    assert_eq!(proj_after_add.sounds.len(), 1);
    assert_eq!(proj_after_add.sounds[0].key, "dng_sonido");
    assert_eq!(proj_after_add.sounds[0].file, "");

    // (b) Simulate an orphan node whose key is missing from project.rusti.json["sounds"], then import and repair via upsert.
    fs::write(
        root.join("project.rusti.json"),
        serde_json::to_string_pretty(&json!({
            "format": "rusti-project",
            "name": "OrphanTest",
            "objectsOrder": ["Dango"],
            "sounds": []
        }))
        .unwrap(),
    )
    .unwrap();
    let src_wav = ext_dir.join("salto.wav");
    write_wav(&src_wav, 0.2);
    let imp = import_audio_file(&root, &src_wav, "sfx", Some("dng_sonido"), false).unwrap();
    let repaired = SoundAsset {
        key: "dng_sonido".into(),
        file: imp.rel_file.clone(),
        folder: "sfx".into(),
        volume: 1.0,
        pitch: 1.0,
        looping: false,
        object: Some("Dango".into()),
        stream: None,
        bpm: 0.0,
        offset_ms: 0.0,
        duration_secs: imp.duration_secs,
    };
    let final_key = sound_io::upsert_sound_asset(&root, "dng_sonido", repaired, &proj_after_add.objects).unwrap();
    assert_eq!(final_key, "dng_sonido");

    let proj_repaired = RustiProject::load_from_folder(&root).unwrap();
    assert_eq!(proj_repaired.sounds.len(), 1);
    assert_eq!(proj_repaired.sounds[0].file, imp.rel_file);
    assert!(root.join("sounds").join(&imp.rel_file).is_file());

    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&ext_dir);
}

#[test]
fn async_waveform_worker_computes_once_and_hits_cache() {
    let dir = temp_dir("wf_cache");
    let wav = dir.join("tone.wav");
    write_wav(&wav, 0.25);

    let mut workers = crate::sound_async::SoundAsyncWorkers::default();
    assert!(workers.get_or_spawn_waveform(&wav, true).is_none());

    let mut got = None;
    for _ in 0..50 {
        if let Some((_p, entry)) = workers.poll_waveform() {
            got = Some(entry);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let (peaks, dur) = got.expect("waveform worker must finish");
    assert_eq!(peaks.unwrap().len(), 96);
    assert!(dur.unwrap() > 0.2);

    // Second lookup must return immediately from memory cache.
    let cached = workers.get_or_spawn_waveform(&wav, true);
    assert!(cached.is_some());
    assert_eq!(workers.waveform_cache.len(), 1);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn import_mp3_keeps_native_mp3_by_default_without_wav_bloat() {
    let root = temp_dir("mp3_native");
    let ext_dir = temp_dir("mp3_native_ext");
    let src_mp3 = ext_dir.join("song.mp3");
    write_minimal_mp3(&src_mp3, 8);

    let imp = import_audio_file(&root, &src_mp3, "musica", Some("fnf_song"), false).unwrap();
    assert_eq!(imp.rel_file, "musica/fnf_song.mp3", "MP3 must be copied natively for streaming");
    assert!(root.join("sounds").join(&imp.rel_file).is_file());
    assert!(imp.warning.is_none());

    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&ext_dir);
}

