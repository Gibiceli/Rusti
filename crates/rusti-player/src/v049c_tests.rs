use crate::project::{self, RustiProject, SpriteDef};
use crate::vm::RustiEngine;
use serde_json::json;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn mk_engine(root: PathBuf, blocks_json: serde_json::Value) -> RustiEngine {
    let sp = SpriteDef {
        name: "Mod".into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: Default::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: project::parse_blocks(&blocks_json), nodes: Vec::new(),
    };
    RustiEngine::from_project(RustiProject {
        name: "V049cTest".into(), root_path: root, settings: Default::default(),
        extensions: vec!["json_data".into(), "sys_files".into()],
        events: Vec::new(), sounds: Vec::new(), objects: vec![sp],
        tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

fn write_test_wav(path: &std::path::Path) {
    let sr = 22_050u32;
    let n = sr / 2; // 0.5s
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
        let s = ((TAU * 440.0 * i as f32 / sr as f32).sin() * 5000.0) as i16;
        b.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(path, b).unwrap();
}

#[test]
fn json_data_parses_fnf_vslice_and_stage_json_without_fallback_only() {
    let chart = json!({
        "scrollSpeed": { "normal": 2.4 },
        "timeChanges": [{ "t": 0, "bpm": 150 }],
        "notes": { "normal": [{ "t": 1200, "d": 2, "l": 0 }, { "t": 1600, "d": 1, "l": 250 }] }
    }).to_string();
    let stage = json!({
        "props": [{ "assetPath": "bg/sky", "zIndex": 10 }],
        "characters": { "bf": { "zIndex": 300 }, "dad": { "zIndex": 200 } }
    }).to_string();

    let mut eng = mk_engine(PathBuf::from("."), json!({
        "h": { "opcode": "event_whenflagclicked", "next": "p1", "topLevel": true },
        "p1": { "opcode": "json_parse", "next": "p2", "parent": "h", "inputs": { "ID": [1, [10, "chart"]], "TEXT": [1, [10, chart]] } },
        "p2": { "opcode": "json_parse", "next": "g1", "parent": "p1", "inputs": { "ID": [1, [10, "stage"]], "TEXT": [1, [10, stage]] } },
        "g1": { "opcode": "data_setvariableto", "next": "g2", "parent": "p2", "fields": { "VARIABLE": ["t0", "t0"] }, "inputs": { "VALUE": [2, "jg1"] } },
        "jg1": { "opcode": "json_get", "parent": "g1", "inputs": { "ID": [1, [10, "chart"]], "PATH": [1, [10, "notes.normal.0.t"]] } },
        "g2": { "opcode": "data_setvariableto", "next": "g3", "parent": "g1", "fields": { "VARIABLE": ["bpm", "bpm"] }, "inputs": { "VALUE": [2, "jg2"] } },
        "jg2": { "opcode": "json_get", "parent": "g2", "inputs": { "ID": [1, [10, "chart"]], "PATH": [1, [10, "timeChanges.0.bpm"]] } },
        "g3": { "opcode": "data_setvariableto", "next": "g4", "parent": "g2", "fields": { "VARIABLE": ["z", "z"] }, "inputs": { "VALUE": [2, "jg3"] } },
        "jg3": { "opcode": "json_get", "parent": "g3", "inputs": { "ID": [1, [10, "stage"]], "PATH": [1, [10, "props.0.zIndex"]] } },
        "g4": { "opcode": "data_setvariableto", "next": "g5", "parent": "g3", "fields": { "VARIABLE": ["miss", "miss"] }, "inputs": { "VALUE": [2, "jg4"] } },
        "jg4": { "opcode": "json_get", "parent": "g4", "inputs": { "ID": [1, [10, "chart"]], "PATH": [1, [10, "nope.9.x"]] } },
        "g5": { "opcode": "data_setvariableto", "next": "g6", "parent": "g4", "fields": { "VARIABLE": ["nlen", "nlen"] }, "inputs": { "VALUE": [2, "jl"] } },
        "jl": { "opcode": "json_len", "parent": "g5", "inputs": { "ID": [1, [10, "chart"]], "PATH": [1, [10, "notes.normal"]] } },
        "g6": { "opcode": "data_setvariableto", "next": "g7", "parent": "g5", "fields": { "VARIABLE": ["has", "has"] }, "inputs": { "VALUE": [2, "jh"] } },
        "jh": { "opcode": "json_has", "parent": "g6", "inputs": { "ID": [1, [10, "chart"]], "PATH": [1, [10, "scrollSpeed.normal"]] } },
        "g7": { "opcode": "data_setvariableto", "next": "s1", "parent": "g6", "fields": { "VARIABLE": ["ck", "ck"] }, "inputs": { "VALUE": [2, "jk"] } },
        "jk": { "opcode": "json_keys", "parent": "g7", "inputs": { "ID": [1, [10, "stage"]], "PATH": [1, [10, "characters"]], "SEP": [1, [10, "|"]] } },
        "s1": { "opcode": "json_set", "next": "g8", "parent": "g7", "inputs": { "ID": [1, [10, "chart"]], "PATH": [1, [10, "scrollSpeed.normal"]], "VALUE": [1, [10, "3.1"]] } },
        "g8": { "opcode": "data_setvariableto", "parent": "s1", "fields": { "VARIABLE": ["raw", "raw"] }, "inputs": { "VALUE": [2, "js"] } },
        "js": { "opcode": "json_stringify", "parent": "g8", "inputs": { "ID": [1, [10, "chart"]] } }
    }));
    eng.start_green_flag();
    for ct in &eng.compiled.templates {
        for sc in &ct.scripts {
            assert!(!sc.fallback_only, "script no debe ser fallback_only");
        }
    }
    eng.step(1.0 / 60.0);
    assert_eq!(eng.sprites[0].variables["t0"], json!(1200));
    assert_eq!(eng.sprites[0].variables["bpm"], json!(150));
    assert_eq!(eng.sprites[0].variables["z"], json!(10));
    assert_eq!(eng.sprites[0].variables["miss"], json!(""));
    assert_eq!(eng.sprites[0].variables["nlen"], json!(2));
    assert_eq!(eng.sprites[0].variables["has"], json!(true));
    let ck = eng.sprites[0].variables["ck"].as_str().unwrap();
    assert!(ck.contains("bf") && ck.contains("dad") && ck.contains('|'));
    assert!(eng.sprites[0].variables["raw"].as_str().unwrap().contains("3.1"));

    eng.reset();
    assert!(eng.json_docs.is_empty(), "json_docs se limpia en reset()");
}

#[test]
fn external_audio_load_play_bpm_seek_unload_and_reset_cleanup() {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("rusti_ext_audio_{}", nanos));
    fs::create_dir_all(dir.join("mods/song")).unwrap();
    let inst_path = dir.join("mods/song/Inst.wav");
    let sfx_path = dir.join("mods/song/hit.wav");
    write_test_wav(&inst_path);
    write_test_wav(&sfx_path);

    let mut eng = mk_engine(dir.clone(), json!({
        "h": { "opcode": "event_whenflagclicked", "next": "l1", "topLevel": true },
        "l1": { "opcode": "sound_load_external", "next": "l2", "parent": "h", "inputs": {
            "KEY": [1, [10, "ext_inst"]], "PATH": [1, [10, "mods/song/Inst.wav"]], "MODE": [1, [10, "stream"]]
        } },
        "l2": { "opcode": "sound_load_external", "next": "pm", "parent": "l1", "inputs": {
            "KEY": [1, [10, "ext_sfx"]], "PATH": [1, [10, sfx_path.to_string_lossy()]], "MODE": [1, [10, "sfx"]]
        } },
        "pm": { "opcode": "sound_play_music", "next": "bpm", "parent": "l2", "inputs": { "SOUND": [1, [10, "ext_inst"]] } },
        "bpm": { "opcode": "sound_set_bpm", "next": "sk", "parent": "pm", "inputs": {
            "SOUND": [1, [10, "ext_inst"]], "BPM": [1, [4, "120"]], "OFFSET": [1, [4, "0"]]
        } },
        "sk": { "opcode": "sound_seek", "parent": "bpm", "inputs": { "SOUND": [1, [10, "ext_inst"]], "SECONDS": [1, [4, "0.25"]] } }
    }));
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    assert!(eng.audio.get_registered("ext_inst").is_some());
    assert!(eng.audio.get_registered("ext_sfx").is_some());
    assert!(eng.audio.track_position_ms("ext_inst") >= 200.0);
    assert!(eng.audio.track_beat("ext_inst") >= 0.4);
    assert!(eng.audio.track_step("ext_inst") >= 1.5);

    eng.audio.unload_external("ext_sfx");
    assert!(eng.audio.get_registered("ext_sfx").is_none());

    eng.reset();
    assert!(eng.audio.get_registered("ext_inst").is_none(), "reset() limpia audios externos");
    let _ = fs::remove_dir_all(&dir);
}
