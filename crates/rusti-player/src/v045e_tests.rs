//! Tests for v0.4.5e runtime antialiasing blocks (`looks_set_antialiasing` / `looks_get_antialiasing`).

use crate::bytecode::{ExprOp, Op};
use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::rml::{RmlSmooth, RmlSprite};
use crate::vm::RustiEngine;
use crate::vm_visuals::{effective_sprite_smooth, parse_antialiasing_flag};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

fn parse_blocks_map(val: Value) -> HashMap<String, BlockDef> {
    crate::project::parse_blocks(&val)
}

fn make_engine(smooth_init: bool, blocks: HashMap<String, BlockDef>, rml_smooth: Option<RmlSmooth>) -> RustiEngine {
    let mut rml_sprite = None;
    if let Some(sm) = rml_smooth {
        let mut r = RmlSprite::empty();
        r.settings.smooth = sm;
        rml_sprite = Some(r);
    }
    let obj = SpriteDef {
        name: "Hero".into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: HitboxConfig::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite, category_defs: Vec::new(),
        blocks, nodes: Vec::new(),
    };
    RustiEngine::from_project(RustiProject {
        name: "AA".into(), root_path: PathBuf::from("."),
        settings: ProjectSettings { smooth_textures: smooth_init, ..Default::default() },
        extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(), objects: vec![obj], tilemaps: Vec::new(),
        rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

#[test]
fn antialiasing_blocks_exist_in_catalog() {
    let raw = include_str!("../../../assets/blocks_catalog.json");
    let json: Value = serde_json::from_str(raw).expect("valid blocks_catalog.json");
    let blocks = json["blocks"].as_array().expect("blocks array");
    let find = |op: &str| blocks.iter().find(|b| b["opcode"].as_str() == Some(op));
    let set_b = find("looks_set_antialiasing").expect("looks_set_antialiasing missing");
    assert_eq!(set_b["category"], "looks");
    assert_eq!(set_b["inputs"][0]["name"], "MODE");
    let get_b = find("looks_get_antialiasing").expect("looks_get_antialiasing missing");
    assert_eq!(get_b["category"], "looks");
    assert_eq!(get_b["shape"], "boolean");
}

#[test]
fn antialiasing_flag_parsing_and_rml_override() {
    for v in [json!(true), json!(1), json!("on"), json!("activado"), json!("TRUE"), json!("sí")] {
        assert!(parse_antialiasing_flag(&v, false), "expected true for {v}");
    }
    for v in [json!(false), json!(0), json!("off"), json!("desactivado"), json!("FALSE"), json!("no")] {
        assert!(!parse_antialiasing_flag(&v, true), "expected false for {v}");
    }
    assert!(parse_antialiasing_flag(&json!("desconocido"), true));
    assert!(!parse_antialiasing_flag(&json!("desconocido"), false));

    let eng_auto = make_engine(false, HashMap::new(), Some(RmlSmooth::Auto));
    assert!(!effective_sprite_smooth(&eng_auto.project, 0, false));
    assert!(effective_sprite_smooth(&eng_auto.project, 0, true));

    let eng_px = make_engine(true, HashMap::new(), Some(RmlSmooth::False));
    assert!(!effective_sprite_smooth(&eng_px.project, 0, true));

    let eng_sm = make_engine(false, HashMap::new(), Some(RmlSmooth::True));
    assert!(effective_sprite_smooth(&eng_sm.project, 0, false));
}

#[test]
fn antialiasing_bytecode_and_interpreter_round_trip_and_reset() {
    // Bytecode fast-path: set off, read reporter into var, then set on.
    let blocks = parse_blocks_map(json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "s1", "topLevel": true },
        "s1": { "opcode": "looks_set_antialiasing", "parent": "hat", "next": "v1", "inputs": { "MODE": [1, [10, "desactivado"]] } },
        "v1": { "opcode": "data_setvariableto", "parent": "s1", "next": "s2", "fields": { "VARIABLE": ["aa_after_off", null] }, "inputs": { "VALUE": [3, "g1", [10, ""]] } },
        "g1": { "opcode": "looks_get_antialiasing", "parent": "v1" },
        "s2": { "opcode": "looks_set_antialiasing", "parent": "v1", "inputs": { "MODE": [1, [10, "activado"]] } }
    }));
    let mut eng = make_engine(true, blocks, None);
    assert!(eng.smooth_textures_runtime && eng.smooth_textures);

    let sc = &eng.compiled_program().templates[0].scripts[0];
    assert!(!sc.fallback_only, "antialiasing blocks must stay on bytecode fast-path");
    assert!(sc.ops.iter().any(|op| matches!(op, Op::SetAntialiasing(_))));
    assert!(sc.exprs.iter().any(|e| matches!(e, ExprOp::GetAntialiasing)));

    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    let inst_id = eng.pool.sorted_ids()[0];
    assert_eq!(eng.pool.items[&inst_id].variables.get("aa_after_off"), Some(&json!(false)));
    assert!(eng.smooth_textures_runtime);

    // Interpreter fallback path (forced via control_for wrapper) + reset restoration.
    let interp_blocks = parse_blocks_map(json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "loop", "topLevel": true },
        "loop": { "opcode": "control_for", "parent": "hat", "inputs": { "VAR": [1, [10, "i"]], "FROM": [1, [4, "1"]], "TO": [1, [4, "1"]], "SUBSTACK": [2, "s1"] } },
        "s1": { "opcode": "looks_set_antialiasing", "parent": "loop", "next": "v1", "inputs": { "MODE": [1, [10, "off"]] } },
        "v1": { "opcode": "data_setvariableto", "parent": "s1", "fields": { "VARIABLE": ["aa_interp", null] }, "inputs": { "VALUE": [3, "g1", [10, ""]] } },
        "g1": { "opcode": "looks_get_antialiasing", "parent": "v1" }
    }));
    let mut eng2 = make_engine(true, interp_blocks, None);
    assert!(eng2.compiled_program().templates[0].scripts[0].fallback_only);
    eng2.start_green_flag();
    eng2.step(1.0 / 60.0);
    let id2 = eng2.pool.sorted_ids()[0];
    assert_eq!(eng2.pool.items[&id2].variables.get("aa_interp"), Some(&json!(false)));
    assert!(!eng2.smooth_textures_runtime);

    eng2.reset();
    assert!(eng2.smooth_textures_runtime && eng2.smooth_textures);

    // Initial false setting restored on reset after runtime toggle.
    let mut eng3 = make_engine(false, HashMap::new(), None);
    assert!(!eng3.smooth_textures_runtime);
    eng3.set_smooth_textures(true);
    assert!(eng3.smooth_textures_runtime && eng3.smooth_textures);
    eng3.reset();
    assert!(!eng3.smooth_textures_runtime && !eng3.smooth_textures);
}

