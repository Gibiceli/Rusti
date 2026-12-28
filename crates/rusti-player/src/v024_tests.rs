use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::{AudioEngine, RustiEngine, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_project_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("rusti_v024_{}_{}", tag, nanos));
    fs::create_dir_all(dir.join("sounds")).unwrap();
    dir
}

/// Generates a valid mono 16-bit PCM WAV file (sine wave) at 44.1 kHz.
fn write_sine_wav(path: &Path, duration_secs: f32, freq_hz: f32) {
    let sample_rate: u32 = 44_100;
    let num_channels: u16 = 1;
    let bits_per_sample: u16 = 16;
    let num_samples = (sample_rate as f32 * duration_secs).round() as u32;
    let byte_rate = sample_rate * (num_channels as u32) * (bits_per_sample as u32 / 8);
    let block_align = num_channels * (bits_per_sample / 8);
    let data_size = num_samples * (block_align as u32);
    let riff_size = 36 + data_size;

    let mut buf = Vec::with_capacity(44 + data_size as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&num_channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits_per_sample.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());

    for i in 0..num_samples {
        let t = i as f32 / sample_rate as f32;
        let sample = (TAU * freq_hz * t).sin() * 0.25;
        let pcm = (sample * i16::MAX as f32).round() as i16;
        buf.extend_from_slice(&pcm.to_le_bytes());
    }
    fs::write(path, buf).unwrap();
}

fn parse_blocks(val: Value) -> HashMap<String, BlockDef> {
    let mut map = HashMap::new();
    for (id, b) in val.as_object().unwrap() {
        map.insert(
            id.clone(),
            BlockDef {
                opcode: b["opcode"].as_str().unwrap().to_string(),
                next: b.get("next").and_then(|v| v.as_str()).map(String::from),
                parent: b.get("parent").and_then(|v| v.as_str()).map(String::from),
                inputs: b
                    .get("inputs")
                    .and_then(|v| v.as_object())
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default(),
                fields: b
                    .get("fields")
                    .and_then(|v| v.as_object())
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default(),
                top_level: b.get("topLevel").and_then(|v| v.as_bool()).unwrap_or(false),
                shadow: false,
                collapsed: false,
            },
        );
    }
    map
}

fn make_engine(root: PathBuf, blocks_json: Value) -> RustiEngine {
    let mut vars = HashMap::new();
    vars.insert("pos".to_string(), json!(0));
    vars.insert("playing".to_string(), json!(false));

    let sprite = SpriteDef {
        name: "AudioHero".to_string(),
        is_stage: false,
        folder: String::new(),
        spawn_on_start: true,
        tags: Vec::new(),
        hitbox: HitboxConfig::default(),
        hitboxes: Vec::new(),
        x: 0.0,
        y: 0.0,
        size: 100.0,
        direction: 90.0,
        visible: true,
        layer_order: 1,
        current_costume: 0,
        rotation_style: "all around".to_string(),
        variables: vars,
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_blocks(blocks_json),
        nodes: Vec::new(),
    };

    RustiEngine::from_project(RustiProject {
        name: "AudioTest".to_string(),
        root_path: root,
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: vec![sprite],
        tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

#[test]
fn version_is_v02x() {
    assert!(RUSTI_VERSION.starts_with("v0."));
}

#[test]
fn audio_engine_wav_lifecycle_volume_fade_pitch_loop_and_position() {
    let dir = temp_project_dir("engine_api");
    write_sine_wav(&dir.join("sounds").join("tone.wav"), 0.5, 440.0);
    write_sine_wav(&dir.join("fallback.wav"), 0.5, 660.0);

    let mut audio = AudioEngine::new(dir.clone());

    // Missing file fails cleanly without panic.
    assert!(audio.play("no_existe.wav").is_err());
    assert!(!audio.is_playing("no_existe.wav"));

    // Play from sounds/ subfolder.
    audio.play("tone.wav").unwrap();
    assert!(audio.is_playing("tone.wav"));
    assert_eq!(audio.track_position("tone.wav"), 0.0);

    // Advance virtual position.
    for _ in 0..6 {
        audio.step(1.0 / 60.0);
    }
    let pos_after = audio.track_position("tone.wav");
    assert!(
        pos_after >= 0.05 && pos_after < 0.5,
        "expected track position to advance within 0.5s, got {}",
        pos_after
    );

    // Pause / resume preserves state cleanly.
    audio.pause("tone.wav");
    assert!(!audio.is_playing("tone.wav"));
    let pos_paused = audio.track_position("tone.wav");
    audio.step(0.1);
    assert!((audio.track_position("tone.wav") - pos_paused).abs() < 0.05);
    audio.resume("tone.wav");

    // Volume and fade ramp.
    audio.set_volume("tone.wav", 0.8);
    assert!((audio.track_volume("tone.wav") - 0.8).abs() < 1e-4);
    audio.fade_volume("tone.wav", 0.2, 0.2);
    audio.step(0.1);
    let mid_vol = audio.track_volume("tone.wav");
    assert!(
        (mid_vol - 0.5).abs() < 0.05,
        "expected mid-fade volume ~0.5, got {}",
        mid_vol
    );
    audio.step(0.15);
    assert!(
        (audio.track_volume("tone.wav") - 0.2).abs() < 1e-3,
        "expected final fade volume 0.2, got {}",
        audio.track_volume("tone.wav")
    );

    // Pitch / playback rate speeds up virtual clock progression.
    audio.play_loop("fallback.wav").unwrap();
    audio.set_pitch("fallback.wav", 2.0);
    assert!((audio.track_pitch("fallback.wav") - 2.0).abs() < 1e-6);
    let start_pos = audio.track_position("fallback.wav");
    audio.step(0.1);
    assert!(
        audio.track_position("fallback.wav") >= start_pos + 0.15,
        "expected pitched loop to advance faster"
    );

    // Stop single track vs stop_all.
    audio.stop("tone.wav");
    assert!(!audio.is_playing("tone.wav"));
    assert_eq!(audio.track_position("tone.wav"), 0.0);

    audio.stop_all();
    assert!(!audio.is_playing("fallback.wav"));
    assert_eq!(audio.track_position("fallback.wav"), 0.0);

    // Loop wraps around duration cleanly.
    audio.play_loop("tone.wav").unwrap();
    for _ in 0..70 {
        audio.step(0.01);
    }
    let wrapped = audio.track_position("tone.wav");
    assert!(wrapped > 0.0 && wrapped < 0.5, "expected wrapped loop position, got {}", wrapped);
    audio.stop_all();

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vm_sound_blocks_and_reset_cleanup() {
    let dir = temp_project_dir("vm_blocks");
    write_sine_wav(&dir.join("sounds").join("music.wav"), 0.5, 523.25);

    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "play", "topLevel": true },
        "play": {
            "opcode": "sound_play_loop", "parent": "hat", "next": "vol",
            "inputs": { "SOUND": [1, [10, "music.wav"]] }
        },
        "vol": {
            "opcode": "sound_set_volume", "parent": "play", "next": "pitch",
            "inputs": { "SOUND": [1, [10, "music.wav"]], "VOLUME": [1, [4, "75"]] }
        },
        "pitch": {
            "opcode": "sound_set_pitch", "parent": "vol", "next": "fade",
            "inputs": { "SOUND": [1, [10, "music.wav"]], "PITCH": [1, [4, "1.5"]] }
        },
        "fade": {
            "opcode": "sound_fade_volume", "parent": "pitch", "next": "set_play",
            "inputs": {
                "SOUND": [1, [10, "music.wav"]],
                "VOLUME": [1, [4, "25"]],
                "DURATION": [1, [4, "0.5"]]
            }
        },
        "set_play": {
            "opcode": "data_setvariableto", "parent": "fade", "next": "loop",
            "fields": { "VARIABLE": ["playing", null] },
            "inputs": { "VALUE": [2, "rep_playing"] }
        },
        "rep_playing": {
            "opcode": "sound_is_playing", "parent": "set_play",
            "inputs": { "SOUND": [1, [10, "music.wav"]] }
        },
        "loop": {
            "opcode": "control_forever", "parent": "set_play",
            "inputs": { "SUBSTACK": [2, "set_pos"] }
        },
        "set_pos": {
            "opcode": "data_setvariableto", "parent": "loop",
            "fields": { "VARIABLE": ["pos", null] },
            "inputs": { "VALUE": [2, "rep_pos"] }
        },
        "rep_pos": {
            "opcode": "sound_track_position", "parent": "set_pos",
            "inputs": { "SOUND": [1, [10, "music.wav"]] }
        }
    });

    let mut eng = make_engine(dir.clone(), blocks);
    eng.start_green_flag();
    for _ in 0..10 {
        eng.step(0.02);
    }

    assert_eq!(eng.sprites[0].variables["playing"], json!(true));
    assert!((eng.audio.track_pitch("music.wav") - 1.5).abs() < 1e-6);
    assert!(
        eng.audio.track_volume("music.wav") < 0.70,
        "expected fade to lower volume from 0.75, got {}",
        eng.audio.track_volume("music.wav")
    );
    let pos = eng.sprites[0].variables["pos"].as_f64().unwrap();
    assert!(pos > 0.05, "expected positive track position from reporter, got {}", pos);

    // Pause and resume via VM command helper directly.
    eng.audio.pause("music.wav");
    assert!(!eng.audio.is_playing("music.wav"));
    eng.audio.resume("music.wav");

    // Reset must stop all active sounds.
    eng.reset();
    assert!(!eng.audio.is_playing("music.wav"));
    assert_eq!(eng.audio.track_position("music.wav"), 0.0);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn blocks_catalog_contains_all_sound_opcodes() {
    let raw = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json"),
    )
    .unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    assert!(cat["categories"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["id"] == "sound"));
    let opcodes: Vec<&str> = cat["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["opcode"].as_str())
        .collect();
    for expected in [
        "sound_play",
        "sound_play_loop",
        "sound_stop",
        "sound_stop_all",
        "sound_pause",
        "sound_resume",
        "sound_set_volume",
        "sound_fade_volume",
        "sound_set_pitch",
        "sound_track_position",
        "sound_is_playing",
    ] {
        assert!(opcodes.contains(&expected), "Missing opcode {} in catalog", expected);
    }
}

