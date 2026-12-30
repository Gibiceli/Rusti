use crate::bitmap_text::{build_text_quads_with_font_valign, measure_text_with_font};
use crate::bitmap_font_data::default_font;
use crate::bytecode::{script_requires_fallback, ExprOp};
use crate::draw_2d::{build_world_triangles, DrawKind};
use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::text_style::TextVAlign;
use crate::vector_draw::roundrect_triangles;
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn parse_blocks(blocks_json: Value) -> HashMap<String, BlockDef> {
    let mut blocks = HashMap::new();
    for (id, val) in blocks_json.as_object().unwrap() {
        let opcode = val["opcode"].as_str().unwrap().to_string();
        let next = val.get("next").and_then(Value::as_str).map(String::from);
        let parent = val.get("parent").and_then(Value::as_str).map(String::from);
        let inputs = val.get("inputs").and_then(Value::as_object)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        let fields = val.get("fields").and_then(Value::as_object)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        let top_level = val.get("topLevel").and_then(Value::as_bool).unwrap_or(false);
        blocks.insert(id.clone(), BlockDef {
            opcode, next, parent, inputs, fields, top_level, shadow: false, collapsed: false,
        });
    }
    blocks
}

fn make_engine(blocks_json: Value, stage_w: u32, stage_h: u32) -> RustiEngine {
    let sprite = SpriteDef {
        name: "UI".to_string(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: HitboxConfig::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".to_string(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_blocks(blocks_json), nodes: Vec::new(),
    };
    let settings = ProjectSettings { stage_width: stage_w, stage_height: stage_h, ..Default::default() };
    let proj = RustiProject {
        name: "v048_ui".to_string(), root_path: Path::new(".").to_path_buf(), settings,
        extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(), objects: vec![sprite],
        tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    };
    RustiEngine::from_project(proj)
}

#[test]
fn mouse_just_pressed_and_released_only_fire_on_transitions() {
    let blocks = json!({
        "h": { "opcode": "event_on_step", "next": "s1", "topLevel": true },
        "s1": { "opcode": "data_setvariableto", "next": "s2", "parent": "h", "fields": { "VARIABLE": ["jp", "jp"] }, "inputs": { "VALUE": [2, "r1"] } },
        "r1": { "opcode": "sensing_mouse_just_pressed", "parent": "s1" },
        "s2": { "opcode": "data_setvariableto", "parent": "s1", "fields": { "VARIABLE": ["jr", "jr"] }, "inputs": { "VALUE": [2, "r2"] } },
        "r2": { "opcode": "sensing_mouse_just_released", "parent": "s2" }
    });
    let mut eng = make_engine(blocks, 800, 600);
    assert!(!eng.compiled.templates[0].scripts[0].fallback_only);
    let exprs = &eng.compiled.templates[0].scripts[0].exprs;
    assert!(exprs.iter().any(|e| matches!(e, ExprOp::MouseJustPressed)));
    assert!(exprs.iter().any(|e| matches!(e, ExprOp::MouseJustReleased)));

    eng.start_green_flag();
    eng.input.mouse_down = true;
    eng.step(1.0 / 60.0);
    let id = eng.sprites[0].instance_id;
    assert_eq!(eng.pool.items[&id].variables.get("jp").and_then(Value::as_bool), Some(true));
    assert_eq!(eng.pool.items[&id].variables.get("jr").and_then(Value::as_bool), Some(false));

    // Sigue presionado en el frame 2 -> ni pressed ni released
    eng.input.mouse_down = true;
    eng.step(1.0 / 60.0);
    assert_eq!(eng.pool.items[&id].variables.get("jp").and_then(Value::as_bool), Some(false));
    assert_eq!(eng.pool.items[&id].variables.get("jr").and_then(Value::as_bool), Some(false));

    // Se suelta en el frame 3 -> solo released
    eng.input.mouse_down = false;
    eng.step(1.0 / 60.0);
    assert_eq!(eng.pool.items[&id].variables.get("jp").and_then(Value::as_bool), Some(false));
    assert_eq!(eng.pool.items[&id].variables.get("jr").and_then(Value::as_bool), Some(true));

    // Sigue suelto en el frame 4 -> false ambos
    eng.step(1.0 / 60.0);
    assert_eq!(eng.pool.items[&id].variables.get("jr").and_then(Value::as_bool), Some(false));
}

#[test]
fn gui_pointer_ignores_camera_and_point_in_rect_checks_bounds() {
    let blocks = json!({
        "h": { "opcode": "event_on_step", "next": "s1", "topLevel": true },
        "s1": { "opcode": "data_setvariableto", "next": "s2", "parent": "h", "fields": { "VARIABLE": ["gx", "gx"] }, "inputs": { "VALUE": [2, "rx"] } },
        "rx": { "opcode": "sensing_gui_mouse_x", "parent": "s1" },
        "s2": { "opcode": "data_setvariableto", "next": "s3", "parent": "s1", "fields": { "VARIABLE": ["gy", "gy"] }, "inputs": { "VALUE": [2, "ry"] } },
        "ry": { "opcode": "sensing_gui_mouse_y", "parent": "s2" },
        "s3": { "opcode": "data_setvariableto", "next": "s4", "parent": "s2", "fields": { "VARIABLE": ["gw", "gw"] }, "inputs": { "VALUE": [2, "rw"] } },
        "rw": { "opcode": "sensing_gui_width", "parent": "s3" },
        "s4": { "opcode": "data_setvariableto", "next": "s5", "parent": "s3", "fields": { "VARIABLE": ["gh", "gh"] }, "inputs": { "VALUE": [2, "rh"] } },
        "rh": { "opcode": "sensing_gui_height", "parent": "s4" },
        "s5": { "opcode": "data_setvariableto", "next": "s6", "parent": "s4", "fields": { "VARIABLE": ["in_b", "in_b"] }, "inputs": { "VALUE": [2, "ri"] } },
        "ri": { "opcode": "sensing_point_in_rect", "parent": "s5", "inputs": {
            "PX": [1, [4, "50"]], "PY": [1, [4, "20"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "100"]], "H": [1, [4, "40"]]
        } },
        "s6": { "opcode": "data_setvariableto", "parent": "s5", "fields": { "VARIABLE": ["out_b", "out_b"] }, "inputs": { "VALUE": [2, "ro"] } },
        "ro": { "opcode": "sensing_point_in_rect", "parent": "s6", "inputs": {
            "PX": [1, [4, "51"]], "PY": [1, [4, "0"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "100"]], "H": [1, [4, "40"]]
        } }
    });
    let mut eng = make_engine(blocks, 640, 360);
    assert!(!script_requires_fallback(&eng.templates[0].blocks, "h"));
    let exprs = &eng.compiled.templates[0].scripts[0].exprs;
    assert!(exprs.iter().any(|e| matches!(e, ExprOp::GuiMouseX)));
    assert!(exprs.iter().any(|e| matches!(e, ExprOp::GuiMouseY)));
    assert!(exprs.iter().any(|e| matches!(e, ExprOp::GuiWidth)));
    assert!(exprs.iter().any(|e| matches!(e, ExprOp::GuiHeight)));

    eng.camera.x = 500.0;
    eng.camera.y = -320.0;
    eng.camera.scale = 2.0;
    eng.camera.dir = 35.0;
    eng.input.gui_mouse_x = 123.5;
    eng.input.gui_mouse_y = -45.25;
    eng.input.mouse_x = 999.0;
    eng.input.mouse_y = -888.0;
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    let vars = &eng.pool.items[&eng.sprites[0].instance_id].variables;
    assert_eq!(vars.get("gx").and_then(Value::as_f64), Some(123.5));
    assert_eq!(vars.get("gy").and_then(Value::as_f64), Some(-45.25));
    assert_eq!(vars.get("gw").and_then(Value::as_f64), Some(640.0));
    assert_eq!(vars.get("gh").and_then(Value::as_f64), Some(360.0));
    assert_eq!(vars.get("in_b").and_then(Value::as_bool), Some(true));
    assert_eq!(vars.get("out_b").and_then(Value::as_bool), Some(false));
}

#[test]
fn draw_roundrect_clamps_radii_is_finite_and_works_in_world_gui_and_surfaces() {
    let filled = roundrect_triangles(10.0, -5.0, 120.0, 48.0, 9999.0, 4.0, true);
    let outline = roundrect_triangles(10.0, -5.0, 120.0, 48.0, 9999.0, 4.0, false);
    assert!(filled.len() >= 12 && filled.len() % 3 == 0);
    assert!(outline.len() >= 12 && outline.len() % 3 == 0);
    for p in filled.iter().chain(outline.iter()) {
        assert!(p[0].is_finite() && p[1].is_finite());
        assert!((p[0] - 10.0).abs() <= 60.01 && (p[1] + 5.0).abs() <= 24.01);
    }

    let blocks = json!({
        "h": { "opcode": "event_on_step", "next": "d1", "topLevel": true },
        "d1": { "opcode": "draw_roundrect", "next": "sc", "parent": "h", "inputs": {
            "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "120"]], "H": [1, [4, "48"]],
            "RADIUS": [1, [4, "16"]], "THICKNESS": [1, [4, "4"]], "COLOR": [1, [10, "#0FBD8C"]], "FILLED": [1, [10, "no"]]
        } },
        "sc": { "opcode": "surface_create", "next": "st", "parent": "d1", "inputs": {
            "NAME": [1, [10, "ui_surf"]], "W": [1, [4, "200"]], "H": [1, [4, "100"]]
        } },
        "st": { "opcode": "surface_set_target", "next": "ds", "parent": "sc", "inputs": { "NAME": [1, [10, "ui_surf"]] } },
        "ds": { "opcode": "draw_roundrect", "next": "sr", "parent": "st", "inputs": {
            "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "100"]], "H": [1, [4, "40"]],
            "RADIUS": [1, [4, "8"]], "THICKNESS": [1, [4, "2"]], "COLOR": [1, [10, "#FFFFFF"]], "FILLED": [1, [10, "sí"]]
        } },
        "sr": { "opcode": "surface_reset_target", "parent": "ds" },
        "hg": { "opcode": "event_on_draw_gui", "next": "dg", "topLevel": true },
        "dg": { "opcode": "draw_roundrect", "parent": "hg", "inputs": {
            "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "80"]], "H": [1, [4, "32"]],
            "RADIUS": [1, [4, "6"]], "THICKNESS": [1, [4, "2"]], "COLOR": [1, [10, "#FFAA00"]], "FILLED": [1, [10, "sí"]]
        } }
    });
    let mut eng = make_engine(blocks, 640, 360);
    assert!(!eng.compiled.templates[0].scripts[0].fallback_only);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert_eq!(eng.draw_queue.len(), 1);
    assert_eq!(eng.gui_draw_queue.len(), 1);
    assert!(matches!(&eng.draw_queue.commands()[0].kind, DrawKind::Vector(v) if v.len() >= 12));
    assert!(!build_world_triangles(&eng.gui_draw_queue.commands()[0].kind).is_empty());
    assert!(eng.surfaces.pending_ops().iter().any(|op| {
        matches!(op, crate::surfaces::SurfacePassOp::Draw { name, cmd } if name == "ui_surf" && matches!(cmd.kind, DrawKind::Vector(_)))
    }));
}

#[test]
fn text_valign_shadow_and_measure_height_ext() {
    let font = default_font();
    let (_, h_single) = measure_text_with_font(&font, "Hola mundo bonito", 16.0, 0.0);
    let (_, h_wrap) = measure_text_with_font(&font, "Hola mundo bonito", 16.0, 80.0);
    assert!(h_wrap > h_single, "word-wrap debe aumentar la altura: {} vs {}", h_wrap, h_single);

    let q_top = build_text_quads_with_font_valign(&font, "A\nB", 0.0, 0.0, 16.0, crate::bitmap_text::TextAlign::Center, TextVAlign::Top, 0.0);
    let q_mid = build_text_quads_with_font_valign(&font, "A\nB", 0.0, 0.0, 16.0, crate::bitmap_text::TextAlign::Center, TextVAlign::Middle, 0.0);
    let q_bot = build_text_quads_with_font_valign(&font, "A\nB", 0.0, 0.0, 16.0, crate::bitmap_text::TextAlign::Center, TextVAlign::Bottom, 0.0);
    let max_y = |qs: &[crate::bitmap_text::TextQuad]| qs.iter().map(|q| q.pos_rect[3]).fold(f32::NEG_INFINITY, f32::max);
    assert!(max_y(&q_mid) > max_y(&q_top) && max_y(&q_bot) > max_y(&q_mid));

    let blocks = json!({
        "h": { "opcode": "event_on_draw_gui", "next": "v1", "topLevel": true },
        "v1": { "opcode": "looks_set_text_valign", "next": "sh", "parent": "h", "inputs": { "VALIGN": [1, [10, "middle"]] } },
        "sh": { "opcode": "looks_set_text_shadow", "next": "dt", "parent": "v1", "inputs": {
            "DX": [1, [4, "3"]], "DY": [1, [4, "-3"]], "COLOR": [1, [10, "#112233"]], "ALPHA": [1, [4, "50"]]
        } },
        "dt": { "opcode": "draw_text_ext", "next": "mh", "parent": "sh", "inputs": {
            "TEXT": [1, [10, "Hola mundo bonito"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]],
            "SIZE": [1, [4, "16"]], "COLOR": [1, [10, "#FFFFFF"]], "ALIGN": [1, [10, "center"]], "MAX_WIDTH": [1, [4, "80"]]
        } },
        "mh": { "opcode": "data_setvariableto", "parent": "dt", "fields": { "VARIABLE": ["th", "th"] }, "inputs": { "VALUE": [2, "rm"] } },
        "rm": { "opcode": "text_measure_height_ext", "parent": "mh", "inputs": {
            "TEXT": [1, [10, "Hola mundo bonito"]], "MAX_WIDTH": [1, [4, "80"]], "SIZE": [1, [4, "16"]]
        } }
    });
    let mut eng = make_engine(blocks, 640, 360);
    eng.start_green_flag();
    assert_eq!(eng.gui_draw_queue.len(), 2, "sombra + texto principal");
    let c0 = &eng.gui_draw_queue.commands()[0];
    let c1 = &eng.gui_draw_queue.commands()[1];
    assert_eq!(c0.depth, c1.depth);
    match (&c0.kind, &c1.kind) {
        (DrawKind::Text(sh_t), DrawKind::Text(main_t)) => {
            assert_eq!(sh_t.valign, TextVAlign::Middle);
            assert_eq!(main_t.valign, TextVAlign::Middle);
            assert!((sh_t.x - (main_t.x + 3.0)).abs() < 1e-4);
            assert!((sh_t.y - (main_t.y - 3.0)).abs() < 1e-4);
        }
        _ => panic!("esperaba dos comandos DrawKind::Text"),
    }
    let vars = &eng.pool.items[&eng.sprites[0].instance_id].variables;
    let measured = vars.get("th").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    assert!((measured - h_wrap).abs() < 1e-3);
}
