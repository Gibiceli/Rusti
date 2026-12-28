use crate::vm_visuals::parse_color_rgb_unit;
use crate::{RustiEngine, RUSTI_VERSION};
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;

fn make_visual_engine(blocks_json: serde_json::Value) -> RustiEngine {
    let mut blocks = HashMap::new();
    for (id, val) in blocks_json.as_object().unwrap() {
        blocks.insert(
            id.clone(),
            crate::project::BlockDef {
                opcode: val["opcode"].as_str().unwrap().to_string(),
                next: val.get("next").and_then(|v| v.as_str()).map(str::to_string),
                parent: val.get("parent").and_then(|v| v.as_str()).map(str::to_string),
                inputs: val.get("inputs").and_then(|v| v.as_object()).map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default(),
                fields: val.get("fields").and_then(|v| v.as_object()).map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default(),
                top_level: val.get("topLevel").and_then(|v| v.as_bool()).unwrap_or(false),
                shadow: false,
                collapsed: false,
            },
        );
    }
    let sprite = crate::project::SpriteDef {
        name: "Hero".into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: crate::HitboxConfig::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(), blocks, nodes: Vec::new(),
    };
    RustiEngine::from_project(crate::RustiProject {
        name: "TestVisuals".into(), root_path: Path::new(".").to_path_buf(),
        settings: crate::project::ProjectSettings::default(), extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(), objects: vec![sprite], tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

#[test]
fn visual_defaults_are_backward_compatible() {
    let eng = make_visual_engine(json!({}));
    let sp = &eng.sprites[0];
    assert_eq!(sp.alpha, 1.0);
    assert_eq!(sp.scale_x, 1.0);
    assert_eq!(sp.scale_y, 1.0);
    assert_eq!(sp.tint, [1.0, 1.0, 1.0]);
    assert_eq!(sp.flash_color, [1.0, 1.0, 1.0]);
    assert_eq!(sp.flash_amount, 0.0);
    assert_eq!(sp.flash_timer, 0.0);
}

#[test]
fn alpha_flash_clamp_negative_scale_flip_and_tint_parsing() {
    let mut eng = make_visual_engine(json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "a1", "topLevel": true },
        "a1": { "opcode": "looks_set_alpha", "parent": "hat", "next": "s1", "inputs": { "ALPHA": [1, [4, "250"]] } },
        "s1": { "opcode": "looks_set_scale_xy", "parent": "a1", "next": "t1", "inputs": { "SCALE_X": [1, [4, "-1.5"]], "SCALE_Y": [1, [4, "-2.0"]] } },
        "t1": { "opcode": "looks_set_tint", "parent": "s1", "next": "f1", "inputs": { "COLOR": [1, [10, "#FF0080"]] } },
        "f1": { "opcode": "looks_set_flash", "parent": "t1", "next": "va", "inputs": { "AMOUNT": [1, [4, "-30"]], "COLOR": [1, [10, "0x00FF00"]] } },
        "va": { "opcode": "data_setvariableto", "parent": "f1", "next": "vx", "fields": { "VARIABLE": ["a", null] }, "inputs": { "VALUE": [2, "ra"] } },
        "ra": { "opcode": "looks_alpha", "parent": "va" },
        "vx": { "opcode": "data_setvariableto", "parent": "va", "next": "vy", "fields": { "VARIABLE": ["sx", null] }, "inputs": { "VALUE": [2, "rx"] } },
        "rx": { "opcode": "looks_scale_x", "parent": "vx" },
        "vy": { "opcode": "data_setvariableto", "parent": "vx", "fields": { "VARIABLE": ["sy", null] }, "inputs": { "VALUE": [2, "ry"] } },
        "ry": { "opcode": "looks_scale_y", "parent": "vy" }
    }));
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let sp = &eng.sprites[0];
    assert_eq!(sp.alpha, 1.0);
    assert_eq!(sp.flash_amount, 0.0);
    assert!((sp.scale_x - (-1.5)).abs() < 1e-4);
    assert!((sp.scale_y - (-2.0)).abs() < 1e-4);
    assert!((sp.tint[0] - 1.0).abs() < 1e-3);
    assert!(sp.tint[1].abs() < 1e-3);
    assert!((sp.tint[2] - (128.0 / 255.0)).abs() < 0.01);
    assert_eq!(sp.variables["a"], json!(100.0));
    assert_eq!(sp.variables["sx"], json!(-1.5));
    assert_eq!(sp.variables["sy"], json!(-2.0));

    let c_hex = parse_color_rgb_unit(&json!("0xFF0080"));
    assert!((c_hex[0] - 1.0).abs() < 1e-3 && c_hex[1].abs() < 1e-3 && (c_hex[2] - 128.0 / 255.0).abs() < 0.01);
    let c_int = parse_color_rgb_unit(&json!(0xFF0080));
    assert_eq!(c_hex, c_int);
}

#[test]
fn clear_tint_trigger_flash_decay_and_reset() {
    let mut eng = make_visual_engine(json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "t1", "topLevel": true },
        "t1": { "opcode": "looks_set_tint", "parent": "hat", "next": "t2", "inputs": { "COLOR": [1, [10, "#112233"]] } },
        "t2": { "opcode": "looks_clear_tint", "parent": "t1", "next": "fl", "inputs": {} },
        "fl": { "opcode": "looks_trigger_flash", "parent": "t2", "inputs": { "DURATION": [1, [4, "0.2"]], "COLOR": [1, [10, "#FFFFFF"]] } }
    }));
    eng.start_green_flag();
    eng.step(0.05);
    assert_eq!(eng.sprites[0].tint, [1.0, 1.0, 1.0]);
    assert!(eng.sprites[0].flash_amount > 0.99, "flash inicia en 1.0 al dispararse");

    eng.step(0.1);
    let mid = eng.sprites[0].flash_amount;
    assert!(mid > 0.4 && mid < 0.6, "flash decae proporcionalmente a dt, got {}", mid);

    eng.step(0.1);
    eng.step(0.05);
    assert_eq!(eng.sprites[0].flash_amount, 0.0);
    assert_eq!(eng.sprites[0].flash_timer, 0.0);

    // reset() restaura todo a los defaults.
    eng.sprites[0].alpha = 0.2;
    eng.sprites[0].scale_x = -3.0;
    eng.sprites[0].tint = [0.2, 0.3, 0.4];
    eng.reset();
    let sp = &eng.sprites[0];
    assert_eq!(sp.alpha, 1.0);
    assert_eq!(sp.scale_x, 1.0);
    assert_eq!(sp.tint, [1.0, 1.0, 1.0]);
    assert_eq!(sp.flash_amount, 0.0);
}

#[test]
fn version_and_catalog_declare_v031_visual_opcodes() {
    assert!(RUSTI_VERSION.starts_with("v0."));
    let raw = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json"),
    ).unwrap();
    let cat: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let blocks = cat["blocks"].as_array().unwrap();
    for op in [
        "looks_set_alpha", "looks_alpha", "looks_set_scale_xy", "looks_scale_x",
        "looks_scale_y", "looks_set_tint", "looks_clear_tint", "looks_set_flash",
        "looks_trigger_flash",
    ] {
        assert!(blocks.iter().any(|b| b["opcode"].as_str() == Some(op)), "falta opcode {}", op);
    }
}

#[test]
fn compute_sprite_quad_matches_stage_scale_and_negative_flip() {
    use crate::vm_visuals::compute_sprite_quad;
    // Sprite 96x96 con pivote centrado en stage 640x360 mostrado en rect 320x180 (base_scale = 0.5).
    let base_scale = 320.0 / 640.0;
    let cx = 870.0 + 160.0;
    let cy = 30.0 + 90.0;
    let q = compute_sprite_quad(96.0, 96.0, 48.0, 48.0, 100.0, 1.0, 1.0, false, cx, cy, 0.0, 1.0, base_scale);
    assert!(((q[1].0 - q[0].0) - 48.0).abs() < 1e-3);
    assert!(((q[2].1 - q[1].1) - 48.0).abs() < 1e-3);
    assert!(((q[0].0 + q[2].0) * 0.5 - cx).abs() < 1e-3);
    assert!(((q[0].1 + q[2].1) * 0.5 - cy).abs() < 1e-3);

    // Flip negativo X/Y conserva el tamaño exacto y espejo alrededor del pivote.
    let qf = compute_sprite_quad(96.0, 96.0, 48.0, 48.0, 100.0, -1.0, -1.0, false, cx, cy, 0.0, 1.0, base_scale);
    assert!(((qf[1].0 - qf[0].0) + 48.0).abs() < 1e-3);
    assert!(((qf[2].1 - qf[1].1) + 48.0).abs() < 1e-3);
    assert!(((qf[0].0 + qf[2].0) * 0.5 - cx).abs() < 1e-3);
    assert!(((qf[0].1 + qf[2].1) * 0.5 - cy).abs() < 1e-3);

    // En player grande (1280x720, base_scale = 2.0), ocupa exactamente 96 * 2 = 192 px.
    let qp = compute_sprite_quad(96.0, 96.0, 48.0, 48.0, 100.0, 1.0, 1.0, false, 640.0, 360.0, 0.0, 1.0, 2.0);
    assert!(((qp[1].0 - qp[0].0) - 192.0).abs() < 1e-3);
    assert!(((qp[2].1 - qp[1].1) - 192.0).abs() < 1e-3);
}

#[cfg(feature = "gui")]
#[test]
fn egui_pos_to_ndc_maps_callback_rect_corners_and_center() {
    use crate::renderer_shaders::egui_pos_to_ndc;
    use eframe::egui::{Pos2, Rect, Vec2};
    // Rect desplazado a la esquina derecha como en viewport.rs.
    let cb = Rect::from_min_size(Pos2::new(870.0, 30.0), Vec2::new(380.0, 213.75));
    let tl = egui_pos_to_ndc(cb.min, cb);
    let br = egui_pos_to_ndc(cb.max, cb);
    let mid = egui_pos_to_ndc(cb.center(), cb);
    assert!((tl[0] - (-1.0)).abs() < 1e-5 && (tl[1] - 1.0).abs() < 1e-5);
    assert!((br[0] - 1.0).abs() < 1e-5 && (br[1] - (-1.0)).abs() < 1e-5);
    assert!(mid[0].abs() < 1e-5 && mid[1].abs() < 1e-5);
}

