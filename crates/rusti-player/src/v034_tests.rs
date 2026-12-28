use crate::draw_2d::{BlendMode, DrawKind};
use crate::project::{parse_blocks, ProjectSettings, RustiProject, SpriteDef};
use crate::surfaces::{SurfacePassOp, MAX_SURFACES, MAX_SURFACE_DIM};
use crate::vm::RustiEngine;
use crate::{HitboxConfig, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

fn make_sprite(name: &str, blocks_json: Value) -> SpriteDef {
    SpriteDef {
        name: name.to_string(),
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
        variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_blocks(&blocks_json),
        nodes: Vec::new(),
    }
}

fn make_engine(sprites: Vec<SpriteDef>) -> RustiEngine {
    RustiEngine::from_project(RustiProject {
        name: "TestV034".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: sprites,
        tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

#[test]
fn surface_create_clamp_limit_free_and_reset() {
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "mk1", "topLevel": true },
        "mk1": {
            "opcode": "surface_create", "parent": "hat", "next": "mk_bad",
            "inputs": { "NAME": [1, [10, "arena"]], "WIDTH": [1, [4, "320"]], "HEIGHT": [1, [4, "180"]] }
        },
        "mk_bad": {
            "opcode": "surface_create", "parent": "mk1", "next": "set_ex",
            "inputs": { "NAME": [1, [10, "clamped"]], "WIDTH": [1, [4, "0"]], "HEIGHT": [1, [4, "9999"]] }
        },
        "set_ex": {
            "opcode": "data_setvariableto", "parent": "mk_bad", "next": "set_w",
            "fields": { "VARIABLE": ["ex", null] },
            "inputs": { "VALUE": [2, "rep_ex"] }
        },
        "rep_ex": {
            "opcode": "surface_exists", "parent": "set_ex",
            "inputs": { "NAME": [1, [10, "arena"]] }
        },
        "set_w": {
            "opcode": "data_setvariableto", "parent": "set_ex", "next": "set_h",
            "fields": { "VARIABLE": ["cw", null] },
            "inputs": { "VALUE": [2, "rep_w"] }
        },
        "rep_w": {
            "opcode": "surface_width", "parent": "set_w",
            "inputs": { "NAME": [1, [10, "clamped"]] }
        },
        "set_h": {
            "opcode": "data_setvariableto", "parent": "set_w", "next": "set_miss",
            "fields": { "VARIABLE": ["ch", null] },
            "inputs": { "VALUE": [2, "rep_h"] }
        },
        "rep_h": {
            "opcode": "surface_height", "parent": "set_h",
            "inputs": { "NAME": [1, [10, "clamped"]] }
        },
        "set_miss": {
            "opcode": "data_setvariableto", "parent": "set_h",
            "fields": { "VARIABLE": ["miss", null] },
            "inputs": { "VALUE": [2, "rep_miss"] }
        },
        "rep_miss": {
            "opcode": "surface_exists", "parent": "set_miss",
            "inputs": { "NAME": [1, [10, "nope"]] }
        }
    });
    let mut eng = make_engine(vec![make_sprite("Mgr", blocks)]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let id = eng.pool.sorted_ids()[0];
    assert_eq!(eng.pool.items[&id].variables["ex"], json!(true));
    assert_eq!(eng.pool.items[&id].variables["cw"], json!(1));
    assert_eq!(eng.pool.items[&id].variables["ch"], json!(MAX_SURFACE_DIM));
    assert_eq!(eng.pool.items[&id].variables["miss"], json!(false));
    assert_eq!(eng.surfaces.size("arena"), Some((320, 180)));
    assert_eq!(eng.surfaces.size("clamped"), Some((1, MAX_SURFACE_DIM)));

    // Free removes surface and queues Free op.
    assert!(eng.surfaces.free("arena"));
    assert!(!eng.surfaces.exists("arena"));
    assert!(!eng.surfaces.free("arena"));
    assert!(eng.surfaces.pending_ops().iter().any(|op| matches!(op, SurfacePassOp::Free { name } if name == "arena")));

    // Cap simultaneous surfaces at MAX_SURFACES.
    for i in 0..(MAX_SURFACES + 5) {
        let _ = eng.surfaces.create(&format!("s_{}", i), 64.0, 64.0);
    }
    assert_eq!(eng.surfaces.len(), MAX_SURFACES);

    // reset() wipes all surfaces, active_target, and marks pending_clear_all for GL cache cleanup.
    assert!(eng.surfaces.set_target("clamped"));
    eng.reset();
    assert!(eng.surfaces.is_empty());
    assert_eq!(eng.surfaces.active_target, None);
    assert!(eng.surfaces.pending_clear_all());
    assert!(eng.surfaces.pending_ops().is_empty());
}

#[test]
fn target_routing_isolates_world_and_gui_queues_and_auto_resets() {
    let blocks = json!({
        "step_hat": { "opcode": "event_on_step", "next": "mk", "topLevel": true },
        "mk": {
            "opcode": "surface_create", "parent": "step_hat", "next": "clr",
            "inputs": { "NAME": [1, [10, "fx"]], "WIDTH": [1, [4, "200"]], "HEIGHT": [1, [4, "120"]] }
        },
        "clr": {
            "opcode": "surface_clear", "parent": "mk", "next": "tgt",
            "inputs": { "NAME": [1, [10, "fx"]], "COLOR": [1, [10, "#FF8000"]], "ALPHA": [1, [4, "50"]] }
        },
        "tgt": {
            "opcode": "surface_set_target", "parent": "clr", "next": "r_in",
            "inputs": { "NAME": [1, [10, "fx"]] }
        },
        "r_in": {
            "opcode": "draw_rect", "parent": "tgt", "next": "c_in",
            "inputs": { "X": [1, [4, "10"]], "Y": [1, [4, "-5"]], "W": [1, [4, "40"]], "H": [1, [4, "20"]], "COLOR": [1, [10, "#00FF00"]], "FILLED": [1, [10, "sí"]] }
        },
        "c_in": {
            "opcode": "draw_circle", "parent": "r_in", "next": "rst",
            "inputs": { "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "RADIUS": [1, [4, "15"]], "COLOR": [1, [10, "#0000FF"]], "FILLED": [1, [10, "sí"]] }
        },
        "rst": { "opcode": "surface_reset_target", "parent": "c_in", "next": "w_rect" },
        "w_rect": {
            "opcode": "draw_rect", "parent": "rst", "next": "leak_tgt",
            "inputs": { "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "10"]], "H": [1, [4, "10"]], "COLOR": [1, [10, "#FFFFFF"]], "FILLED": [1, [10, "sí"]] }
        },
        // Intentionally leave target active at end of event_on_step to verify auto-reset!
        "leak_tgt": {
            "opcode": "surface_set_target", "parent": "w_rect",
            "inputs": { "NAME": [1, [10, "fx"]] }
        }
    });
    let mut eng = make_engine(vec![make_sprite("Canvas", blocks)]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    // World queue only has w_rect; GUI queue is empty.
    assert_eq!(eng.draw_queue.len(), 1);
    assert!(eng.gui_draw_queue.is_empty());

    // Target was auto-reset to None at the end of the tick even though leak_tgt didn't call reset!
    assert_eq!(eng.surfaces.active_target, None);

    // Surface ops contain CreateOrResize, Clear (orange 50% alpha), Draw(Rect), Draw(Circle).
    let ops = eng.surfaces.pending_ops();
    assert_eq!(ops.len(), 4, "ops={:?}", ops);
    assert!(matches!(&ops[0], SurfacePassOp::CreateOrResize { name, width: 200, height: 120 } if name == "fx"));
    match &ops[1] {
        SurfacePassOp::Clear { name, rgba } => {
            assert_eq!(name, "fx");
            assert!((rgba[0] - 1.0).abs() < 1e-3);
            assert!((rgba[1] - 128.0 / 255.0).abs() < 1e-2);
            assert!(rgba[2].abs() < 1e-3);
            assert!((rgba[3] - 0.5).abs() < 1e-3);
        }
        other => panic!("Expected Clear op, got {:?}", other),
    }
    assert!(matches!(&ops[2], SurfacePassOp::Draw { name, cmd } if name == "fx" && matches!(cmd.kind, DrawKind::Rect { .. })));
    assert!(matches!(&ops[3], SurfacePassOp::Draw { name, cmd } if name == "fx" && matches!(cmd.kind, DrawKind::Circle { .. })));
}

#[test]
fn surface_draw_respects_world_and_gui_queues_and_visual_props() {
    let blocks = json!({
        "step_hat": { "opcode": "event_on_step", "next": "mk", "topLevel": true },
        "mk": {
            "opcode": "surface_create", "parent": "step_hat", "next": "dep",
            "inputs": { "NAME": [1, [10, "trail"]], "WIDTH": [1, [4, "128"]], "HEIGHT": [1, [4, "64"]] }
        },
        "dep": { "opcode": "instance_set_depth", "parent": "mk", "next": "alp", "inputs": { "DEPTH": [1, [4, "7"]] } },
        "alp": { "opcode": "looks_set_alpha", "parent": "dep", "next": "bm", "inputs": { "ALPHA": [1, [4, "60"]] } },
        "bm": { "opcode": "looks_set_blend_mode", "parent": "alp", "next": "sc", "inputs": { "MODE": [1, [10, "add"]] } },
        "sc": { "opcode": "looks_set_scale_xy", "parent": "bm", "next": "tnt", "inputs": { "SCALE_X": [1, [4, "2"]], "SCALE_Y": [1, [4, "-1"]] } },
        "tnt": { "opcode": "looks_set_tint", "parent": "sc", "next": "fl", "inputs": { "COLOR": [1, [10, "#FF0000"]] } },
        "fl": { "opcode": "looks_set_flash", "parent": "tnt", "next": "dw", "inputs": { "AMOUNT": [1, [4, "25"]], "COLOR": [1, [10, "#FFFFFF"]] } },
        "dw": {
            "opcode": "surface_draw", "parent": "fl",
            "inputs": { "NAME": [1, [10, "trail"]], "X": [1, [4, "30"]], "Y": [1, [4, "-20"]] }
        },
        "gui_hat": { "opcode": "event_on_draw_gui", "next": "dg", "topLevel": true },
        "dg": {
            "opcode": "surface_draw", "parent": "gui_hat",
            "inputs": { "NAME": [1, [10, "trail"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]] }
        }
    });
    let mut eng = make_engine(vec![make_sprite("Fx", blocks)]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    assert_eq!(eng.draw_queue.len(), 1);
    let w_cmd = &eng.draw_queue.commands()[0];
    assert_eq!(w_cmd.depth, 7);
    assert_eq!(w_cmd.blend_mode, BlendMode::Add);
    assert!((w_cmd.alpha - 0.6).abs() < 1e-4);
    match &w_cmd.kind {
        DrawKind::Surface { name, x, y, width, height, scale_x, scale_y, tint, flash_color, flash_amount } => {
            assert_eq!(name, "trail");
            assert_eq!((*x, *y, *width, *height), (30.0, -20.0, 128.0, 64.0));
            assert_eq!((*scale_x, *scale_y), (2.0, -1.0));
            assert!((tint[0] - 1.0).abs() < 1e-3 && tint[1].abs() < 1e-3 && tint[2].abs() < 1e-3);
            assert!((flash_color[0] - 1.0).abs() < 1e-3 && (*flash_amount - 0.25).abs() < 1e-3);
        }
        other => panic!("Expected Surface draw in world queue, got {:?}", other),
    }

    assert_eq!(eng.gui_draw_queue.len(), 1);
    assert!(matches!(
        &eng.gui_draw_queue.commands()[0].kind,
        DrawKind::Surface { name, x, y, .. } if name == "trail" && *x == 0.0 && *y == 0.0
    ));
}

#[test]
fn catalog_and_version_include_v034_opcodes() {
    assert!(RUSTI_VERSION.starts_with("v0."), "Unexpected version: {}", RUSTI_VERSION);
    let raw = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json"),
    )
    .unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    let blocks = cat["blocks"].as_array().unwrap();
    for op in [
        "surface_create",
        "surface_set_target",
        "surface_reset_target",
        "surface_clear",
        "surface_draw",
        "surface_free",
        "surface_exists",
        "surface_width",
        "surface_height",
    ] {
        let found = blocks.iter().find(|b| b["opcode"] == op);
        assert!(found.is_some(), "Missing opcode '{}' in blocks_catalog.json", op);
        assert_eq!(found.unwrap()["category"], "draw");
    }
}

