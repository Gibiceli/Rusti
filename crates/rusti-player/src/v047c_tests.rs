use crate::draw_2d::{BlendMode, DrawKind};
use crate::draw_part::{compute_sprite_part_uv, compute_surface_part_uv};
use crate::project::parse_blocks;
use crate::renderer_batch::BatchList;
use crate::surfaces::SurfacePassOp;
use crate::{RustiEngine, RustiProject};
use serde_json::json;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn compute_sprite_part_uv_maps_top_left_and_clamps_safely() {
    let uv = compute_sprite_part_uv(10.0, 20.0, 30.0, 40.0, 100.0, 80.0).unwrap();
    assert!((uv[0] - 0.1).abs() < 1e-5);
    assert!((uv[1] - 0.25).abs() < 1e-5);
    assert!((uv[2] - 0.4).abs() < 1e-5);
    assert!((uv[3] - 0.75).abs() < 1e-5);

    let clamped = compute_sprite_part_uv(-10.0, 60.0, 50.0, 50.0, 100.0, 80.0).unwrap();
    assert!((clamped[0] - 0.0).abs() < 1e-5);
    assert!((clamped[1] - 0.75).abs() < 1e-5);
    assert!((clamped[2] - 0.4).abs() < 1e-5);
    assert!((clamped[3] - 1.0).abs() < 1e-5);

    assert!(compute_sprite_part_uv(100.0, 0.0, 10.0, 10.0, 100.0, 80.0).is_none());
    assert!(compute_sprite_part_uv(0.0, 0.0, 0.0, 10.0, 100.0, 80.0).is_none());
    assert!(compute_sprite_part_uv(0.0, 0.0, -5.0, 10.0, 100.0, 80.0).is_none());
    assert!(compute_sprite_part_uv(f32::NAN, 0.0, 10.0, 10.0, 100.0, 80.0).is_none());
}

#[test]
fn compute_surface_part_uv_inverts_fbo_vertical_axis() {
    let top = compute_surface_part_uv(16.0, 0.0, 32.0, 32.0, 128.0, 128.0).unwrap();
    assert!((top[0] - 0.125).abs() < 1e-5);
    assert!((top[1] - 1.0).abs() < 1e-5);
    assert!((top[2] - 0.375).abs() < 1e-5);
    assert!((top[3] - 0.75).abs() < 1e-5);

    let mid = compute_surface_part_uv(0.0, 64.0, 64.0, 32.0, 128.0, 128.0).unwrap();
    assert!((mid[1] - 0.5).abs() < 1e-5);
    assert!((mid[3] - 0.25).abs() < 1e-5);
}

#[test]
fn batch_list_merges_surface_and_surface_part_same_key() {
    let mut list = BatchList::new();
    let q = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    list.push_surface_quad("fx".into(), BlendMode::Normal, q, [1.0; 3], 1.0, [0.0; 3], 0.0);
    list.push_surface_part_quad(
        "fx".into(),
        BlendMode::Normal,
        q,
        [0.0, 1.0, 0.5, 0.5],
        [1.0; 3],
        1.0,
        [0.0; 3],
        0.0,
    );
    assert_eq!(list.draw_calls(), 1);
    assert_eq!(list.vertex_count(), 12);
    assert_eq!(list.triangle_count(), 4);
}

#[test]
fn draw_sprite_part_and_draw_surface_part_execute_in_world_gui_and_fbo() {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("rusti_v047c_test_{}", stamp));
    let obj_dir = root.join("objects").join("Pink");
    fs::create_dir_all(&obj_dir).unwrap();
    fs::write(
        root.join("project.rusti.json"),
        json!({
            "format": "rusti-project",
            "name": "v047c",
            "objectsOrder": ["Pink"],
            "settings": { "stageWidth": 640, "stageHeight": 480, "smoothTextures": false }
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        obj_dir.join("object.json"),
        json!({
            "name": "Pink", "isStage": false, "x": 0.0, "y": 0.0,
            "costumes": [], "sounds": [], "hitbox": { "shape": "none" }, "nodes": []
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        obj_dir.join("blocks.json"),
        json!({
            "h_flag": { "opcode": "event_whenflagclicked", "next": "mk", "parent": null, "inputs": {}, "fields": {}, "topLevel": true, "shadow": false },
            "mk": { "opcode": "surface_create", "next": "tgt", "parent": "h_flag", "inputs": { "NAME": [1, [10, "cut"]], "WIDTH": [1, [4, "200"]], "HEIGHT": [1, [4, "100"]] }, "fields": {}, "topLevel": false, "shadow": false },
            "tgt": { "opcode": "surface_set_target", "next": "sp_fbo", "parent": "mk", "inputs": { "NAME": [1, [10, "cut"]] }, "fields": {}, "topLevel": false, "shadow": false },
            "sp_fbo": { "opcode": "draw_sprite_part", "next": "rst", "parent": "tgt", "inputs": { "SX": [1, [4, "4"]], "SY": [1, [4, "8"]], "SW": [1, [4, "16"]], "SH": [1, [4, "20"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "32"]], "H": [1, [4, "40"]] }, "fields": {}, "topLevel": false, "shadow": false },
            "rst": { "opcode": "surface_reset_target", "next": "sp_w", "parent": "sp_fbo", "inputs": {}, "fields": {}, "topLevel": false, "shadow": false },
            "sp_w": { "opcode": "draw_sprite_part", "next": null, "parent": "rst", "inputs": { "SX": [1, [4, "0"]], "SY": [1, [4, "2"]], "SW": [1, [4, "12"]], "SH": [1, [4, "14"]], "X": [1, [4, "5"]], "Y": [1, [4, "6"]], "W": [1, [4, "24"]], "H": [1, [4, "28"]] }, "fields": {}, "topLevel": false, "shadow": false },
            "h_gui": { "opcode": "event_on_draw_gui", "next": "sf_gui", "parent": null, "inputs": {}, "fields": {}, "topLevel": true, "shadow": false },
            "sf_gui": { "opcode": "draw_surface_part", "next": null, "parent": "h_gui", "inputs": { "NAME": [1, [10, "cut"]], "SX": [1, [4, "10"]], "SY": [1, [4, "20"]], "SW": [1, [4, "100"]], "SH": [1, [4, "50"]], "X": [1, [4, "3"]], "Y": [1, [4, "-4"]], "W": [1, [4, "120"]], "H": [1, [4, "60"]] }, "fields": {}, "topLevel": true, "shadow": false }
        })
        .to_string(),
    )
    .unwrap();

    let proj = RustiProject::load_from_folder(&root).unwrap();
    let _ = parse_blocks(&json!({}));
    let mut eng = RustiEngine::from_project(proj);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    assert!(eng.surfaces.pending_ops().iter().any(|op| matches!(
        op,
        SurfacePassOp::Draw { name, cmd }
            if name == "cut" && matches!(cmd.kind, DrawKind::SpritePart { sx: 4.0, sy: 8.0, sw: 16.0, sh: 20.0, w: 32.0, h: 40.0, .. })
    )));
    assert!(eng.draw_queue.commands().iter().any(|cmd| matches!(
        cmd.kind,
        DrawKind::SpritePart { sx: 0.0, sy: 2.0, sw: 12.0, sh: 14.0, x: 5.0, y: 6.0, .. }
    )));
    assert!(eng.gui_draw_queue.commands().iter().any(|cmd| matches!(
        &cmd.kind,
        DrawKind::SurfacePart { name, sx: 10.0, sy: 20.0, sw: 100.0, sh: 50.0, x: 3.0, y: -4.0, w: 120.0, h: 60.0, surf_w: 200.0, surf_h: 100.0, .. }
            if name == "cut"
    )));

    let _ = fs::remove_dir_all(&root);
}

