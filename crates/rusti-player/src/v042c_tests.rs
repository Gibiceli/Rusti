use crate::animation::{AnimFrameRef, AnimLoopMode, AnimationDef};
use crate::project::{CostumeRef, HitboxConfig, RustiProject, SpriteDef};
use crate::vm::RustiEngine;
use crate::vm_visuals::compute_sprite_quad_with_uv;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

fn make_sprite(name: &str, x: f32, y: f32, vars: HashMap<String, Value>, blocks: Value) -> SpriteDef {
    SpriteDef {
        name: name.into(),
        is_stage: false,
        folder: String::new(),
        spawn_on_start: true,
        tags: Vec::new(),
        hitbox: HitboxConfig { shape: "box".into(), width: 32.0, height: 32.0, ..Default::default() },
        hitboxes: Vec::new(),
        x, y, size: 125.0, direction: 45.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(),
        variables: vars,
        costumes: vec![CostumeRef {
            name: "idle_costume".into(), data_format: "svg".into(), file: "costumes/idle.svg".into(),
            full_path: PathBuf::from("idle.svg"), rotation_center_x: 16.0, rotation_center_y: 16.0,
            has_rotation_center: true, bitmap_resolution: 1.0, logical_size: Some((32.0, 32.0)),
            nine_slice: None, svg_scale: None,
        }],
        animations: vec![AnimationDef {
            name: "correr".into(), costume_index: 0, fps: 12.0, loop_mode: AnimLoopMode::Loop,
            frames: vec![AnimFrameRef::Costume(0), AnimFrameRef::Costume(0)],
        }],
        rml_sprite: None, category_defs: Vec::new(), blocks: crate::project::parse_blocks(&blocks),
        nodes: Vec::new(),
    }
}

#[test]
fn blocks_catalog_contains_sensing_object_reporters() {
    let cat: Value = serde_json::from_str(include_str!("../../../assets/blocks_catalog.json")).unwrap();
    let arr = cat["blocks"].as_array().unwrap();
    for opcode in ["sensing_object_attr", "sensing_object_var"] {
        let entry = arr.iter().find(|b| b["opcode"] == opcode).unwrap_or_else(|| panic!("Falta {}", opcode));
        assert_eq!(entry["category"], "sensing");
        assert_eq!(entry["shape"], "reporter");
    }
}

#[test]
fn sensing_object_attr_and_var_by_name_and_id_and_missing_safe_and_bytecode() {
    let observer_blocks = json!({
        "h": { "opcode": "event_whenflagclicked", "next": "s_x", "topLevel": true },
        "s_x": { "opcode": "data_setvariableto", "parent": "h", "next": "s_y", "fields": { "VARIABLE": ["rx", null] }, "inputs": { "VALUE": [2, "r_x"] } },
        "r_x": { "opcode": "sensing_object_attr", "parent": "s_x", "fields": { "ATTR": ["x", null] }, "inputs": { "TARGET": [1, [10, "Enemigo"]] } },
        "s_y": { "opcode": "data_setvariableto", "parent": "s_x", "next": "s_dir", "fields": { "VARIABLE": ["ry", null] }, "inputs": { "VALUE": [2, "r_y"] } },
        "r_y": { "opcode": "sensing_object_attr", "parent": "s_y", "fields": { "ATTR": ["posición y", null] }, "inputs": { "TARGET": [1, [10, "Enemigo"]] } },
        "s_dir": { "opcode": "data_setvariableto", "parent": "s_y", "next": "s_sz", "fields": { "VARIABLE": ["rdir", null] }, "inputs": { "VALUE": [2, "r_dir"] } },
        "r_dir": { "opcode": "sensing_object_attr", "parent": "s_dir", "fields": { "ATTR": ["dirección", null] }, "inputs": { "TARGET": [1, [10, "Enemigo"]] } },
        "s_sz": { "opcode": "data_setvariableto", "parent": "s_dir", "next": "s_cs", "fields": { "VARIABLE": ["rsz", null] }, "inputs": { "VALUE": [2, "r_sz"] } },
        "r_sz": { "opcode": "sensing_object_attr", "parent": "s_sz", "fields": { "ATTR": ["tamaño", null] }, "inputs": { "TARGET": [1, [10, "Enemigo"]] } },
        "s_cs": { "opcode": "data_setvariableto", "parent": "s_sz", "next": "s_an", "fields": { "VARIABLE": ["rcst", null] }, "inputs": { "VALUE": [2, "r_cs"] } },
        "r_cs": { "opcode": "sensing_object_attr", "parent": "s_cs", "fields": { "ATTR": ["disfraz", null] }, "inputs": { "TARGET": [1, [10, "Enemigo"]] } },
        "s_an": { "opcode": "data_setvariableto", "parent": "s_cs", "next": "s_fr", "fields": { "VARIABLE": ["ranim", null] }, "inputs": { "VALUE": [2, "r_an"] } },
        "r_an": { "opcode": "sensing_object_attr", "parent": "s_an", "fields": { "ATTR": ["animación", null] }, "inputs": { "TARGET": [1, [10, "Enemigo"]] } },
        "s_fr": { "opcode": "data_setvariableto", "parent": "s_an", "next": "s_vname", "fields": { "VARIABLE": ["rfr", null] }, "inputs": { "VALUE": [2, "r_fr"] } },
        "r_fr": { "opcode": "sensing_object_attr", "parent": "s_fr", "fields": { "ATTR": ["frame", null] }, "inputs": { "TARGET": [1, [10, "Enemigo"]] } },
        "s_vname": { "opcode": "data_setvariableto", "parent": "s_fr", "next": "s_vid", "fields": { "VARIABLE": ["rhp_name", null] }, "inputs": { "VALUE": [2, "r_vname"] } },
        "r_vname": { "opcode": "sensing_object_var", "parent": "s_vname", "inputs": { "NAME": [1, [10, "hp"]], "TARGET": [1, [10, "Enemigo"]] } },
        "s_vid": { "opcode": "data_setvariableto", "parent": "s_vname", "next": "s_miss_n", "fields": { "VARIABLE": ["rhp_id", null] }, "inputs": { "VALUE": [2, "r_vid"] } },
        "r_vid": { "opcode": "sensing_object_var", "parent": "s_vid", "inputs": { "NAME": [1, [10, "hp"]], "TARGET": [2, "r_last"] } },
        "r_last": { "opcode": "instance_last_created", "parent": "r_vid" },
        "s_miss_n": { "opcode": "data_setvariableto", "parent": "s_vid", "next": "s_miss_s", "fields": { "VARIABLE": ["rmiss_n", null] }, "inputs": { "VALUE": [2, "r_miss_n"] } },
        "r_miss_n": { "opcode": "sensing_object_attr", "parent": "s_miss_n", "fields": { "ATTR": ["x", null] }, "inputs": { "TARGET": [1, [10, "NoExiste"]] } },
        "s_miss_s": { "opcode": "data_setvariableto", "parent": "s_miss_n", "next": "s_miss_v", "fields": { "VARIABLE": ["rmiss_s", null] }, "inputs": { "VALUE": [2, "r_miss_s"] } },
        "r_miss_s": { "opcode": "sensing_object_attr", "parent": "s_miss_s", "fields": { "ATTR": ["animation", null] }, "inputs": { "TARGET": [1, [10, "99999"]] } },
        "s_miss_v": { "opcode": "data_setvariableto", "parent": "s_miss_s", "fields": { "VARIABLE": ["rmiss_v", null] }, "inputs": { "VALUE": [2, "r_miss_v"] } },
        "r_miss_v": { "opcode": "sensing_object_var", "parent": "s_miss_v", "inputs": { "NAME": [1, [10, "nope"]], "TARGET": [1, [10, "Enemigo"]] } }
    });
    let mut enemy_vars = HashMap::new();
    enemy_vars.insert("hp".into(), json!(42));
    let proj = RustiProject {
        name: "SenseTest".into(), root_path: PathBuf::from("."), settings: Default::default(),
        extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(),
        objects: vec![
            make_sprite("Obs", 0.0, 0.0, HashMap::new(), observer_blocks),
            make_sprite("Enemigo", 120.0, -35.0, enemy_vars, json!({})),
        ],
        tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    };
    let mut eng = RustiEngine::from_project(proj);
    // Confirm the script compiles cleanly to bytecode (not ejected to fallback_only).
    assert!(!eng.compiled.templates[0].scripts[0].fallback_only);

    let first_enemy_id = eng.sprites.iter().find(|s| s.name == "Enemigo").unwrap().instance_id;
    let clone_id = eng.instance_create("Enemigo", 300.0, 50.0).unwrap();
    eng.flush_deferred_ops();
    eng.pool.items.get_mut(&first_enemy_id).unwrap().anim.current_anim = Some("correr".into());
    eng.pool.items.get_mut(&first_enemy_id).unwrap().anim.frame_index = 1;
    eng.pool.items.get_mut(&clone_id).unwrap().variables.insert("hp".into(), json!(99));
    eng.pool.last_created_id = clone_id;

    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let obs_id = eng.sprites.iter().find(|s| s.name == "Obs").unwrap().instance_id;
    let obs = &eng.pool.items[&obs_id];
    assert_eq!(obs.variables.get("rx").and_then(Value::as_f64), Some(120.0));
    assert_eq!(obs.variables.get("ry").and_then(Value::as_f64), Some(-35.0));
    assert_eq!(obs.variables.get("rdir").and_then(Value::as_f64), Some(45.0));
    assert_eq!(obs.variables.get("rsz").and_then(Value::as_f64), Some(125.0));
    assert_eq!(obs.variables.get("rcst").and_then(Value::as_str), Some("idle_costume"));
    assert_eq!(obs.variables.get("ranim").and_then(Value::as_str), Some("correr"));
    assert_eq!(obs.variables.get("rfr").and_then(Value::as_u64), Some(1));
    assert_eq!(obs.variables.get("rhp_name").and_then(Value::as_f64), Some(42.0));
    assert_eq!(obs.variables.get("rhp_id").and_then(Value::as_f64), Some(99.0));
    assert_eq!(obs.variables.get("rmiss_n").and_then(Value::as_f64), Some(0.0));
    assert_eq!(obs.variables.get("rmiss_s").and_then(Value::as_str), Some(""));
    assert_eq!(obs.variables.get("rmiss_v").and_then(Value::as_f64), Some(0.0));
}

#[test]
fn compute_sprite_quad_with_uv_applies_pivot_for_atlas_frames() {
    let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    // Center pivot (50, 100) on 100x200 frame with no trim offset -> [-50..50, -100..100]
    let q_center = compute_sprite_quad_with_uv(
        (100.0, 200.0), (100.0, 200.0), (0.0, 0.0), uvs, 50.0, 100.0,
        100.0, 1.0, 1.0, false, 300.0, 400.0, 0.0, 1.0, 1.0,
    );
    assert!((q_center[0].0 - 250.0).abs() < 1e-4 && (q_center[0].1 - 300.0).abs() < 1e-4);
    assert!((q_center[2].0 - 350.0).abs() < 1e-4 && (q_center[2].1 - 500.0).abs() < 1e-4);

    // Bottom-center pivot (50, 200) -> feet pinned exactly at screen_y = 400.0
    let q_feet = compute_sprite_quad_with_uv(
        (100.0, 200.0), (100.0, 200.0), (0.0, 0.0), uvs, 50.0, 200.0,
        100.0, 1.0, 1.0, false, 300.0, 400.0, 0.0, 1.0, 1.0,
    );
    assert!((q_feet[0].1 - 200.0).abs() < 1e-4 && (q_feet[2].1 - 400.0).abs() < 1e-4);

    // Top-left pivot (0, 0) with trim_offset_local (+10, +20) and draw_size (60, 120):
    // Logical center relative to pivot = (50, 100); trimmed center = (60, 80); half=(30, 60) -> X:[30..90], Y:[20..140]
    let q_tl = compute_sprite_quad_with_uv(
        (60.0, 120.0), (100.0, 200.0), (10.0, 20.0), uvs, 0.0, 0.0,
        100.0, 1.0, 1.0, false, 0.0, 0.0, 0.0, 1.0, 1.0,
    );
    assert!((q_tl[0].0 - 30.0).abs() < 1e-4 && (q_tl[0].1 - 20.0).abs() < 1e-4);
    assert!((q_tl[2].0 - 90.0).abs() < 1e-4 && (q_tl[2].1 - 140.0).abs() < 1e-4);
    assert_ne!(q_tl, q_feet);
}

