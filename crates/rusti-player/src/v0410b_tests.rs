//! Tests for v0.4.10b: AudioEngine master volume/mute and `equal`/`plus`/`minus` key aliases.

use crate::input::normalize_key_name;
use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;

fn make_blocks(raw: Value) -> HashMap<String, BlockDef> {
    raw.as_object()
        .unwrap()
        .iter()
        .map(|(id, v)| {
            (
                id.clone(),
                BlockDef {
                    opcode: v["opcode"].as_str().unwrap().into(),
                    next: v.get("next").and_then(Value::as_str).map(String::from),
                    parent: v.get("parent").and_then(Value::as_str).map(String::from),
                    inputs: v
                        .get("inputs")
                        .and_then(Value::as_object)
                        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                        .unwrap_or_default(),
                    fields: v
                        .get("fields")
                        .and_then(Value::as_object)
                        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                        .unwrap_or_default(),
                    top_level: v.get("topLevel").and_then(Value::as_bool).unwrap_or(false),
                    shadow: false,
                    collapsed: false,
                },
            )
        })
        .collect()
}

fn make_engine(blocks: Value) -> RustiEngine {
    let sp = SpriteDef {
        name: "Ctrl".into(),
        is_stage: false,
        folder: String::new(),
        spawn_on_start: true,
        tags: vec![],
        hitbox: HitboxConfig::default(),
        hitboxes: vec![],
        x: 0.0,
        y: 0.0,
        size: 100.0,
        direction: 90.0,
        visible: true,
        layer_order: 1,
        current_costume: 0,
        rotation_style: "all around".into(),
        variables: HashMap::new(),
        costumes: vec![],
        animations: vec![],
        rml_sprite: None,
        category_defs: vec![],
        blocks: make_blocks(blocks),
        nodes: vec![],
    };
    RustiEngine::from_project(RustiProject {
        name: "V0410bTest".into(),
        root_path: std::env::temp_dir(),
        settings: ProjectSettings::default(),
        extensions: vec![],
        events: vec![],
        sounds: vec![],
        objects: vec![sp],
        tilemaps: vec![],
        rooms_order: vec![],
        initial_room: None,
        rooms: vec![],
    })
}

#[test]
fn master_volume_and_mute_scale_effective_gain_and_reset() {
    let mut eng = make_engine(json!({
        "h": { "opcode": "event_whenflagclicked", "next": "sv", "topLevel": true },
        "sv": { "opcode": "sound_set_master_volume", "next": "rv", "parent": "h", "inputs": { "VOLUME": [1, [4, "40"]] } },
        "rv": { "opcode": "data_setvariableto", "next": "sm", "parent": "sv", "fields": { "VARIABLE": ["mv", "mv"] }, "inputs": { "VALUE": [2, "gv"] } },
        "gv": { "opcode": "sound_get_master_volume", "parent": "rv" },
        "sm": { "opcode": "sound_set_muted", "next": "rm", "parent": "rv", "inputs": { "MUTED": [1, [10, "sí"]] } },
        "rm": { "opcode": "data_setvariableto", "parent": "sm", "fields": { "VARIABLE": ["mm", "mm"] }, "inputs": { "VALUE": [2, "gm"] } },
        "gm": { "opcode": "sound_is_muted", "parent": "rm" }
    }));
    assert!((eng.audio.master_volume() - 1.0).abs() < 1e-5);
    assert!(!eng.audio.is_muted());
    assert!((eng.audio.effective_volume(0.8) - 0.8).abs() < 1e-5);

    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    let id = eng.pool.sorted_ids()[0];
    assert!((eng.get_variable(id, "mv").as_f64().unwrap() - 40.0).abs() < 0.05);
    assert_eq!(eng.get_variable(id, "mm"), json!(true));
    assert!((eng.audio.effective_volume(0.8) - 0.0).abs() < 1e-5);

    eng.audio.set_muted(false);
    assert!((eng.audio.effective_volume(0.8) - 0.32).abs() < 1e-4);

    // Clamping & NaN safety.
    eng.audio.set_master_volume_pct(500.0);
    assert!((eng.audio.master_volume() - 1.5).abs() < 1e-5);
    eng.audio.set_master_volume_pct(-20.0);
    assert!((eng.audio.master_volume() - 0.0).abs() < 1e-5);
    eng.audio.set_master_volume(f32::NAN);
    assert!((eng.audio.master_volume() - 1.0).abs() < 1e-5);

    // Reset restores defaults.
    eng.audio.set_master_volume_pct(25.0);
    eng.audio.set_muted(true);
    eng.reset();
    assert!((eng.audio.master_volume() - 1.0).abs() < 1e-5);
    assert!(!eng.audio.is_muted());
}

#[test]
fn sensing_key_aliases_support_equal_plus_and_minus() {
    assert_eq!(normalize_key_name("+"), "plus");
    assert_eq!(normalize_key_name("más"), "plus");
    assert_eq!(normalize_key_name("-"), "minus");
    assert_eq!(normalize_key_name("guión"), "minus");
    assert_eq!(normalize_key_name("="), "equal");
    assert_eq!(normalize_key_name("equals"), "equal");

    let mut eng = make_engine(json!({}));
    eng.input.set_key("+", true);
    assert!(eng.input.is_key_pressed("plus"));
    assert!(eng.input.is_key_pressed("+"));
    eng.input.set_key("-", true);
    assert!(eng.input.is_key_pressed("minus"));
    assert!(eng.input.is_key_pressed("-"));
    eng.input.set_key("=", true);
    assert!(eng.input.is_key_pressed("equal"));
}
