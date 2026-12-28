use crate::bitmap_font_data::{default_font, DEFAULT_FONT_NAME};
use crate::bitmap_text::{build_text_quads, measure_text, TextAlign};
use crate::draw_2d::{BlendMode, DrawKind};
use crate::project::{parse_blocks, ProjectSettings, RustiProject, SpriteDef};
use crate::surfaces::SurfacePassOp;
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
        name: "TestV035".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: sprites,
        tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

fn assert_quads_valid(quads: &[crate::bitmap_text::TextQuad]) {
    for q in quads {
        for v in q.pos_rect {
            assert!(v.is_finite(), "Non-finite pos coord in {:?}", q);
        }
        assert!(q.pos_rect[2] > q.pos_rect[0], "Inverted X rect in {:?}", q);
        assert!(q.pos_rect[3] > q.pos_rect[1], "Inverted Y rect in {:?}", q);
        for uv in q.uv_rect {
            assert!(uv.is_finite() && (0.0..=1.0).contains(&uv), "Invalid UV in {:?}", q);
        }
        assert!(q.uv_rect[2] > q.uv_rect[0], "Inverted U rect in {:?}", q);
        assert!(q.uv_rect[3] > q.uv_rect[1], "Inverted V rect in {:?}", q);
    }
}

#[test]
fn default_font_covers_ascii_spanish_and_fallback() {
    let font = default_font();
    assert_eq!(font.name, DEFAULT_FONT_NAME);
    assert_eq!(font.rgba.len(), font.atlas_w * font.atlas_h * 4);
    assert!(font.rgba.chunks_exact(4).any(|px| px[3] == 255));

    for code in 32u8..=126 {
        let ch = code as char;
        assert!(font.glyphs.contains_key(&ch), "Missing ASCII glyph {:?}", ch);
    }
    for ch in "áéíóúüñÁÉÍÓÚÜÑ¡¿".chars() {
        assert!(font.glyphs.contains_key(&ch), "Missing Spanish glyph {:?}", ch);
        assert_ne!(font.glyph_uv(ch), font.fallback_uv, "Spanish glyph {:?} used fallback", ch);
    }
    assert_eq!(font.glyph_uv('Ω'), font.fallback_uv);
    assert_eq!(font.glyph_uv('?'), font.fallback_uv);
}

#[test]
fn measure_and_layout_support_spanish_newlines_wrap_and_align() {
    // Simple Spanish text: 13 chars * 16px = 208px wide, 1 line = 16px high.
    let es = "¡Hola, ñandú!";
    let (w_es, h_es) = measure_text(es, 16.0, 0.0);
    assert!((w_es - 13.0 * 16.0).abs() < 1e-3, "w_es={}", w_es);
    assert!((h_es - 16.0).abs() < 1e-3, "h_es={}", h_es);
    let q_es = build_text_quads(es, 0.0, 0.0, 16.0, TextAlign::Left, 0.0);
    assert_eq!(q_es.len(), 12); // Space is skipped as a quad.
    assert_quads_valid(&q_es);

    // Explicit newline: 2 lines -> height = 16 * 1.25 + 16 = 36.
    let (w_nl, h_nl) = measure_text("Hola\nMundo!", 16.0, 0.0);
    assert!((w_nl - 6.0 * 16.0).abs() < 1e-3);
    assert!((h_nl - 36.0).abs() < 1e-3);
    let q_nl = build_text_quads("A\nB", 0.0, 20.0, 16.0, TextAlign::Left, 0.0);
    assert_eq!(q_nl.len(), 2);
    assert_quads_valid(&q_nl);
    assert!(q_nl[1].pos_rect[3] < q_nl[0].pos_rect[3], "Second line must be lower (-Y)");

    // Word wrap with max_width = 6 * 16 = 96px -> "Hola" / "mundo" / "cruel" (3 lines).
    let (w_wrap, h_wrap) = measure_text("Hola mundo cruel", 16.0, 96.0);
    assert!(w_wrap <= 96.0 + 1e-3, "w_wrap={}", w_wrap);
    assert!((h_wrap - (2.0 * 20.0 + 16.0)).abs() < 1e-3, "h_wrap={}", h_wrap);
    let q_wrap = build_text_quads("Hola mundo cruel", 0.0, 0.0, 16.0, TextAlign::Left, 96.0);
    assert_eq!(q_wrap.len(), 14);
    assert_quads_valid(&q_wrap);

    // Alignment Left / Center / Right for "Hola" (width = 64px at anchor x=100).
    let ql = build_text_quads("Hola", 100.0, 0.0, 16.0, TextAlign::Left, 0.0);
    let qc = build_text_quads("Hola", 100.0, 0.0, 16.0, TextAlign::Center, 0.0);
    let qr = build_text_quads("Hola", 100.0, 0.0, 16.0, TextAlign::Right, 0.0);
    assert_quads_valid(&ql);
    assert_quads_valid(&qc);
    assert_quads_valid(&qr);
    assert!((ql[0].pos_rect[0] - 100.0).abs() < 1e-3);
    assert!((qc[0].pos_rect[0] - 68.0).abs() < 1e-3);
    assert!((qr[0].pos_rect[0] - 36.0).abs() < 1e-3);
    assert!((qr.last().unwrap().pos_rect[2] - 100.0).abs() < 1e-3);

    // Empty string returns zero dimensions and no quads.
    assert_eq!(measure_text("", 16.0, 0.0), (0.0, 0.0));
    assert!(build_text_quads("", 0.0, 0.0, 16.0, TextAlign::Center, 0.0).is_empty());
}

#[test]
fn vm_routes_text_to_world_gui_and_surface_and_resets_font() {
    let blocks = json!({
        "step_hat": { "opcode": "event_on_step", "next": "set_font", "topLevel": true },
        "set_font": {
            "opcode": "looks_set_font", "parent": "step_hat", "next": "dep",
            "inputs": { "FONT": [1, [10, "no_existe"]] }
        },
        "dep": { "opcode": "instance_set_depth", "parent": "set_font", "next": "alp", "inputs": { "DEPTH": [1, [4, "5"]] } },
        "alp": { "opcode": "looks_set_alpha", "parent": "dep", "next": "bm", "inputs": { "ALPHA": [1, [4, "80"]] } },
        "bm": { "opcode": "looks_set_blend_mode", "parent": "alp", "next": "tw", "inputs": { "MODE": [1, [10, "add"]] } },
        "tw": {
            "opcode": "data_setvariableto", "parent": "bm", "next": "th",
            "fields": { "VARIABLE": ["w", null] },
            "inputs": { "VALUE": [2, "rep_w"] }
        },
        "rep_w": {
            "opcode": "text_measure_width", "parent": "tw",
            "inputs": { "TEXT": [1, [10, "Hola"]], "SIZE": [1, [4, "16"]] }
        },
        "th": {
            "opcode": "data_setvariableto", "parent": "tw", "next": "dw",
            "fields": { "VARIABLE": ["h", null] },
            "inputs": { "VALUE": [2, "rep_h"] }
        },
        "rep_h": {
            "opcode": "text_measure_height", "parent": "th",
            "inputs": { "TEXT": [1, [10, "Hola\nRusti"]], "SIZE": [1, [4, "16"]] }
        },
        "dw": {
            "opcode": "draw_text", "parent": "th", "next": "mk",
            "inputs": {
                "TEXT": [1, [10, "Mundo"]], "X": [1, [4, "10"]], "Y": [1, [4, "20"]],
                "SIZE": [1, [4, "16"]], "COLOR": [1, [10, "#FF0000"]]
            }
        },
        "mk": {
            "opcode": "surface_create", "parent": "dw", "next": "tgt",
            "inputs": { "NAME": [1, [10, "hud"]], "WIDTH": [1, [4, "128"]], "HEIGHT": [1, [4, "64"]] }
        },
        "tgt": { "opcode": "surface_set_target", "parent": "mk", "next": "ds", "inputs": { "NAME": [1, [10, "hud"]] } },
        "ds": {
            "opcode": "draw_text_ext", "parent": "tgt", "next": "rst",
            "inputs": {
                "TEXT": [1, [10, "EN FBO"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]],
                "SIZE": [1, [4, "8"]], "COLOR": [1, [10, "#00FF00"]],
                "ALIGN": [1, [10, "center"]], "MAX_WIDTH": [1, [4, "64"]]
            }
        },
        "rst": { "opcode": "surface_reset_target", "parent": "ds" },
        "gui_hat": { "opcode": "event_on_draw_gui", "next": "dg", "topLevel": true },
        "dg": {
            "opcode": "draw_text_ext", "parent": "gui_hat",
            "inputs": {
                "TEXT": [1, [10, "GUI"]], "X": [1, [4, "-50"]], "Y": [1, [4, "100"]],
                "SIZE": [1, [4, "16"]], "COLOR": [1, [10, "#FFFFFF"]],
                "ALIGN": [1, [10, "right"]], "MAX_WIDTH": [1, [4, "0"]]
            }
        }
    });

    let mut eng = make_engine(vec![make_sprite("Ui", blocks)]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    // Missing custom font falls back safely to "default".
    assert_eq!(eng.current_font, DEFAULT_FONT_NAME);

    // Measure reporters.
    let id = eng.pool.sorted_ids()[0];
    assert_eq!(eng.pool.items[&id].variables["w"], json!(64.0));
    assert_eq!(eng.pool.items[&id].variables["h"], json!(36.0));

    // World queue has draw_text with depth/blend/alpha/color preserved.
    assert_eq!(eng.draw_queue.len(), 1);
    let w_cmd = &eng.draw_queue.commands()[0];
    assert_eq!(w_cmd.depth, 5);
    assert_eq!(w_cmd.blend_mode, BlendMode::Add);
    assert!((w_cmd.alpha - 0.8).abs() < 1e-4);
    assert!((w_cmd.color[0] - 1.0).abs() < 1e-3 && w_cmd.color[1].abs() < 1e-3);
    assert!(matches!(&w_cmd.kind, DrawKind::Text(t) if t.text == "Mundo" && t.align == TextAlign::Left));

    // GUI queue has draw_text_ext routed cleanly.
    assert_eq!(eng.gui_draw_queue.len(), 1);
    assert!(matches!(
        &eng.gui_draw_queue.commands()[0].kind,
        DrawKind::Text(t) if t.text == "GUI" && t.align == TextAlign::Right && t.x == -50.0 && t.y == 100.0
    ));

    // Surface received DrawText while active_target was set.
    let ops = eng.surfaces.pending_ops();
    assert!(ops.iter().any(|op| matches!(
        op,
        SurfacePassOp::Draw { name, cmd }
            if name == "hud"
                && matches!(&cmd.kind, DrawKind::Text(t) if t.text == "EN FBO" && t.align == TextAlign::Center && t.max_width == 64.0)
    )), "ops={:?}", ops);

    // reset() restores current_font to "default".
    eng.current_font = "custom_tmp".to_string();
    eng.reset();
    assert_eq!(eng.current_font, DEFAULT_FONT_NAME);
}

#[test]
fn catalog_and_version_include_v035_opcodes() {
    assert!(RUSTI_VERSION.starts_with("v0."), "Unexpected version: {}", RUSTI_VERSION);
    let raw = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json"),
    )
    .unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    let blocks = cat["blocks"].as_array().unwrap();
    for op in [
        "draw_text",
        "draw_text_ext",
        "looks_set_font",
        "text_measure_width",
        "text_measure_height",
    ] {
        let found = blocks.iter().find(|b| b["opcode"] == op);
        assert!(found.is_some(), "Missing opcode '{}' in blocks_catalog.json", op);
        assert_eq!(found.unwrap()["category"], "draw");
    }
}

