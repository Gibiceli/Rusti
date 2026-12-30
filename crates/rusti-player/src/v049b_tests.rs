use crate::math_easing::{damp_value, ease_value, remap_value, wrap_value};
use crate::project::{self, BlockDef, RustiProject, SpriteDef};
use crate::vm::RustiEngine;
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;

fn mk_engine(blocks_json: serde_json::Value) -> RustiEngine {
    let blocks: HashMap<String, BlockDef> = project::parse_blocks(&blocks_json);
    let sp = SpriteDef {
        name: "Hero".into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: Default::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks, nodes: Vec::new(),
    };
    RustiEngine::from_project(RustiProject {
        name: "V049bTest".into(), root_path: Path::new(".").to_path_buf(),
        settings: Default::default(), extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(),
        objects: vec![sp], tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

#[test]
fn text_input_utf8_paste_backspace_enter_single_frame_and_esc() {
    let mut eng = mk_engine(json!({
        "h": { "opcode": "event_whenflagclicked", "next": "st", "topLevel": true },
        "st": { "opcode": "sensing_text_input_start", "parent": "h", "inputs": { "TEXT": [1, [10, "Hola "]] } },
        "h2": { "opcode": "event_on_step", "next": "s1", "topLevel": true },
        "s1": { "opcode": "data_setvariableto", "parent": "h2", "fields": { "VARIABLE": ["buf", "buf"] }, "inputs": { "VALUE": [2, "r_txt"] } },
        "r_txt": { "opcode": "sensing_text_input_text", "parent": "s1" },
        "s2": { "opcode": "data_setvariableto", "parent": "s1", "fields": { "VARIABLE": ["sub", "sub"] }, "inputs": { "VALUE": [2, "r_sub"] } },
        "r_sub": { "opcode": "sensing_text_input_submitted", "parent": "s2" },
        "s3": { "opcode": "data_setvariableto", "parent": "s2", "fields": { "VARIABLE": ["tc", "tc"] }, "inputs": { "VALUE": [2, "r_tc"] } },
        "r_tc": { "opcode": "sensing_typed_chars", "parent": "s3" }
    }));
    // Wire s1 -> s2 -> s3 cleanly
    eng.project.objects[0].blocks.get_mut("s1").unwrap().next = Some("s2".into());
    eng.project.objects[0].blocks.get_mut("s2").unwrap().next = Some("s3".into());
    eng.reset();
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    // Bytecode v0.3.7 compatibility: NO fallback_only
    for ct in &eng.compiled.templates {
        for sc in &ct.scripts {
            assert!(!sc.fallback_only, "script {} no debe ser fallback_only", sc.hat_id);
        }
    }
    assert!(eng.input.text_input_active);
    assert!(eng.input.text_input_block_game_keys);
    assert_eq!(eng.input.text_input_buffer, "Hola ");

    // UTF-8 accents/ñ + paste with CRLF normalized/stripped
    eng.input.push_typed_text("niño café");
    eng.input.push_paste("!\r\nútil\n2026", false);
    assert_eq!(eng.input.text_input_buffer, "Hola niño café!útil2026");
    assert_eq!(eng.input.typed_chars_frame, "niño café!útil2026");

    // Backspace removes single UTF-8 char
    eng.input.backspace_char();
    assert_eq!(eng.input.text_input_buffer, "Hola niño café!útil202");

    // Ctrl+Backspace removes last word
    eng.input.push_typed_text(" mundo ");
    eng.input.backspace_word();
    assert_eq!(eng.input.text_input_buffer, "Hola niño café!útil202 ");

    // Enter sets submitted for EXACTLY 1 frame
    eng.input.submit_text_input();
    eng.step(1.0 / 60.0);
    assert_eq!(eng.sprites[0].variables["sub"], json!(true));
    assert_eq!(eng.sprites[0].variables["buf"], json!("Hola niño café!útil202 "));
    assert!(!eng.input.text_input_submitted);
    assert!(eng.input.typed_chars_frame.is_empty());

    eng.step(1.0 / 60.0);
    assert_eq!(eng.sprites[0].variables["sub"], json!(false));

    // Stop via stop_text_input (Esc behavior)
    eng.input.stop_text_input();
    assert!(!eng.input.text_input_active);
}

#[test]
fn configurable_game_key_blocking_preserves_f_keys_and_modifier_combos() {
    let mut eng = mk_engine(json!({
        "h": { "opcode": "event_whenflagclicked", "next": "st", "topLevel": true },
        "st": { "opcode": "sensing_text_input_start", "next": "bk", "parent": "h", "inputs": { "TEXT": [1, [10, ""]] } },
        "bk": { "opcode": "sensing_text_input_set_block_keys", "parent": "st", "inputs": { "MODE": [1, [10, "no"]] } }
    }));
    // Step 1: start text input with default blocking enabled (block_game_keys == true)
    eng.input.start_text_input("chat");
    eng.input.set_key("w", true);
    eng.input.set_key("a", true);
    eng.input.set_key("space", true);
    eng.input.set_key("f5", true);
    eng.input.set_key("f11", true);
    eng.input.set_key("escape", true);

    assert!(!eng.input.is_key_down("w"));
    assert!(!eng.input.is_key_down("a"));
    assert!(!eng.input.is_key_down("space"));
    assert!(!eng.input.is_key_just_pressed("w"));
    assert!(eng.input.is_key_down("f5"));
    assert!(eng.input.is_key_down("f11"));
    assert!(eng.input.is_key_down("escape"));

    // Ctrl+V combination stays readable while typing!
    eng.input.set_key("ctrl", true);
    eng.input.set_key("v", true);
    assert!(eng.input.is_key_down("ctrl"));
    assert!(eng.input.is_key_down("v"));
    eng.input.set_key("ctrl", false);
    eng.input.set_key("v", false);

    // Disable blocking via block sensing_text_input_set_block_keys("no")
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert!(eng.input.text_input_active, "escritura sigue activa");
    assert!(!eng.input.text_input_block_game_keys);
    assert!(eng.input.is_key_down("w"));
    assert!(eng.input.is_key_down("space"));
}

#[test]
fn easing_curves_damp_remap_and_wrap_are_finite_and_accurate() {
    let curves = [
        "linear", "quadIn", "quadOut", "quadInOut",
        "cubicIn", "cubicOut", "cubicInOut",
        "sineIn", "sineOut", "sineInOut",
        "expoIn", "expoOut", "backOut", "elasticOut", "bounceOut",
    ];
    for c in curves {
        let y0 = ease_value(c, 0.0);
        let y1 = ease_value(c, 1.0);
        assert!(y0.is_finite() && y0.abs() < 1e-4, "{c}(0) = {y0}");
        assert!(y1.is_finite() && (y1 - 1.0).abs() < 1e-4, "{c}(1) = {y1}");
        for i in 0..=20 {
            let t = -0.25 + (i as f32) * 0.075;
            let y = ease_value(c, t);
            assert!(y.is_finite(), "{c}({t}) produjo no-finito: {y}");
        }
    }

    // Damp is FPS-independent over 1 second total
    let mut a30 = 0.0_f32;
    for _ in 0..30 { a30 = damp_value(a30, 100.0, 4.0, 1.0 / 30.0); }
    let mut a120 = 0.0_f32;
    for _ in 0..120 { a120 = damp_value(a120, 100.0, 4.0, 1.0 / 120.0); }
    assert!((a30 - a120).abs() < 1e-3, "damp 30fps={a30} vs 120fps={a120}");

    // Remap normal and degenerate (in_min == in_max)
    assert!((remap_value(0.5, 0.0, 1.0, 10.0, 30.0) - 20.0).abs() < 1e-5);
    assert!((remap_value(5.0, 2.0, 2.0, 10.0, 30.0) - 10.0).abs() < 1e-5);

    // Wrap handles overflow, negatives, and degenerate range
    assert!((wrap_value(370.0, 0.0, 360.0) - 10.0).abs() < 1e-4);
    assert!((wrap_value(-15.0, 0.0, 360.0) - 345.0).abs() < 1e-4);
    assert!((wrap_value(99.0, 5.0, 5.0) - 5.0).abs() < 1e-5);

    // Also evaluate via VM operators
    let mut eng = mk_engine(json!({
        "h": { "opcode": "event_whenflagclicked", "next": "s1", "topLevel": true },
        "s1": { "opcode": "data_setvariableto", "next": "s2", "parent": "h", "fields": { "VARIABLE": ["e", "e"] }, "inputs": { "VALUE": [2, "op_e"] } },
        "op_e": { "opcode": "operator_ease", "parent": "s1", "inputs": { "CURVE": [1, [10, "quadOut"]], "T": [1, [4, "0.5"]] } },
        "s2": { "opcode": "data_setvariableto", "parent": "s1", "fields": { "VARIABLE": ["w", "w"] }, "inputs": { "VALUE": [2, "op_w"] } },
        "op_w": { "opcode": "operator_wrap", "parent": "s2", "inputs": { "VAL": [1, [4, "370"]], "MIN": [1, [4, "0"]], "MAX": [1, [4, "360"]] } }
    }));
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert!((eng.sprites[0].variables["e"].as_f64().unwrap() - 0.75).abs() < 1e-4);
    assert!((eng.sprites[0].variables["w"].as_f64().unwrap() - 10.0).abs() < 1e-4);
}
