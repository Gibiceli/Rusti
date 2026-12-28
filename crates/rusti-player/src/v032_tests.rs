use crate::costume::{rasterize_svg_4x, SVG_MAX_TEXTURE_DIM};
use crate::costume_metrics::{costume_world_metrics, probe_costume_logical_size};
use crate::draw_2d::{build_draw_order, build_world_triangles, BlendMode, DrawItem, DrawKind, CIRCLE_SEGMENTS};
use crate::project::{BlockDef, CostumeRef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::vm::RustiEngine;
use crate::RUSTI_VERSION;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn make_blocks(spec: Value) -> HashMap<String, BlockDef> {
    let mut out = HashMap::new();
    for (id, val) in spec.as_object().unwrap() {
        let inputs = val.get("inputs").and_then(|v| v.as_object())
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        let fields = val.get("fields").and_then(|v| v.as_object())
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        out.insert(
            id.clone(),
            BlockDef {
                opcode: val["opcode"].as_str().unwrap().to_string(),
                next: val.get("next").and_then(|v| v.as_str()).map(str::to_string),
                parent: val.get("parent").and_then(|v| v.as_str()).map(str::to_string),
                inputs, fields,
                top_level: val.get("topLevel").and_then(|v| v.as_bool()).unwrap_or(false),
                shadow: false, collapsed: false,
            },
        );
    }
    out
}

fn make_engine(blocks: Value) -> RustiEngine {
    let sprite = SpriteDef {
        name: "Hero".to_string(), is_stage: false, folder: String::new(),
        spawn_on_start: true, tags: Vec::new(), hitbox: HitboxConfig::default(),
        hitboxes: Vec::new(), x: 0.0, y: 0.0, size: 100.0, direction: 90.0,
        visible: true, layer_order: 5, current_costume: 0,
        rotation_style: "all around".to_string(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(), blocks: make_blocks(blocks), nodes: Vec::new(),
    };
    let proj = RustiProject {
        name: "v032".to_string(), root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(), extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(), objects: vec![sprite], tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    };
    RustiEngine::from_project(proj)
}

#[test]
fn version_and_blend_mode_parse_and_reset() {
    assert!(RUSTI_VERSION.starts_with("v0."), "Unexpected version: {}", RUSTI_VERSION);
    assert_eq!(BlendMode::default(), BlendMode::Normal);
    assert_eq!(BlendMode::parse("normal"), Some(BlendMode::Normal));
    assert_eq!(BlendMode::parse("ADD"), Some(BlendMode::Add));
    assert_eq!(BlendMode::parse("  SubTract "), Some(BlendMode::Subtract));
    assert_eq!(BlendMode::parse("invalid"), None);
    assert_eq!(BlendMode::from_str_lossy("unknown"), BlendMode::Normal);

    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "b1", "topLevel": true },
        "b1": { "opcode": "looks_set_blend_mode", "parent": "hat", "next": "b2", "inputs": { "MODE": [1, [10, "ADD"]] } },
        "b2": { "opcode": "looks_set_smooth_textures", "parent": "b1", "inputs": { "SMOOTH": [1, [10, "no"]] } }
    });
    let mut eng = make_engine(blocks);
    let id = eng.pool.sorted_ids()[0];
    assert_eq!(eng.pool.items[&id].blend_mode, BlendMode::Normal);
    assert!(eng.smooth_textures);

    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert_eq!(eng.pool.items[&id].blend_mode, BlendMode::Add);
    assert_eq!(eng.sprites[0].blend_mode, BlendMode::Add);
    assert!(!eng.smooth_textures);
    assert_eq!(eng.eval_opcode_preview("Hero", "looks_blend_mode", &HashMap::new(), &HashMap::new()).as_deref(), Some("add"));

    eng.reset();
    let id2 = eng.pool.sorted_ids()[0];
    assert_eq!(eng.pool.items[&id2].blend_mode, BlendMode::Normal);
    assert_eq!(eng.sprites[0].blend_mode, BlendMode::Normal);
    assert!(eng.smooth_textures);
}

#[test]
fn draw_queue_lifecycle_inheritance_and_finite_vertices() {
    let blocks = json!({
        "step": { "opcode": "event_on_step", "next": "a1", "topLevel": true },
        "a1": { "opcode": "looks_set_alpha", "parent": "step", "next": "bm", "inputs": { "ALPHA": [1, [4, "50"]] } },
        "bm": { "opcode": "looks_set_blend_mode", "parent": "a1", "next": "dp", "inputs": { "MODE": [1, [10, "subtract"]] } },
        "dp": { "opcode": "instance_set_depth", "parent": "bm", "next": "dr", "inputs": { "DEPTH": [1, [4, "12"]] } },
        "dr": { "opcode": "draw_rect", "parent": "dp", "next": "dl", "inputs": {
            "X": [1, [4, "10"]], "Y": [1, [4, "-5"]], "W": [1, [4, "60"]], "H": [1, [4, "40"]],
            "COLOR": [1, [10, "#FF0000"]], "FILLED": [1, [10, "sí"]]
        }},
        "dl": { "opcode": "draw_line", "parent": "dr", "next": "dc", "inputs": {
            "X1": [1, [4, "0"]], "Y1": [1, [4, "0"]], "X2": [1, [4, "80"]], "Y2": [1, [4, "20"]],
            "THICKNESS": [1, [4, "3"]], "COLOR": [1, [10, "#00FF00"]]
        }},
        "dc": { "opcode": "draw_circle", "parent": "dl", "next": "dt", "inputs": {
            "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "RADIUS": [1, [4, "24"]],
            "COLOR": [1, [10, "#0000FF"]], "FILLED": [1, [10, "no"]]
        }},
        "dt": { "opcode": "draw_triangle", "parent": "dc", "inputs": {
            "X1": [1, [4, "0"]], "Y1": [1, [4, "30"]], "X2": [1, [4, "-30"]], "Y2": [1, [4, "-20"]],
            "X3": [1, [4, "30"]], "Y3": [1, [4, "-20"]], "COLOR": [1, [10, "#FFFFFF"]], "FILLED": [1, [10, "sí"]]
        }}
    });
    let mut eng = make_engine(blocks);
    eng.step(1.0 / 60.0);
    assert_eq!(eng.draw_queue.len(), 4);
    let cmds = eng.draw_queue.commands();
    for cmd in cmds {
        assert_eq!(cmd.depth, 12);
        assert_eq!(cmd.blend_mode, BlendMode::Subtract);
        assert!((cmd.alpha - 0.5).abs() < 1e-4);
        let verts = build_world_triangles(&cmd.kind);
        assert!(verts.len() >= 3 && verts.len() % 3 == 0);
        for v in verts {
            assert!(v[0].is_finite() && v[1].is_finite());
        }
    }
    assert_eq!(cmds[0].color, [1.0, 0.0, 0.0]);
    assert_eq!(cmds[1].color, [0.0, 1.0, 0.0]);
    assert_eq!(cmds[2].color, [0.0, 0.0, 1.0]);
    assert_eq!(build_world_triangles(&cmds[2].kind).len(), CIRCLE_SEGMENTS * 6);
    assert!(matches!(cmds[3].kind, DrawKind::Triangle { filled: true, .. }));

    // Interleaved ordering by depth (sprite behind, primitive at 12, sprite in front).
    let order = build_draw_order([(0usize, 5, 1u64), (1usize, 20, 2u64)].into_iter(), cmds);
    assert_eq!(order[0], DrawItem::Sprite { index: 0 });
    assert_eq!(order[5], DrawItem::Sprite { index: 1 });

    // Next tick clears old commands before running scripts (still 4, not 8).
    eng.step(1.0 / 60.0);
    assert_eq!(eng.draw_queue.len(), 4);
    eng.reset();
    assert!(eng.draw_queue.is_empty());

    // NaN/Inf inputs produce only finite vertices (never panic).
    let bad = DrawKind::Line { x1: f32::NAN, y1: f32::INFINITY, x2: 10.0, y2: -f32::INFINITY, thickness: f32::NAN };
    for v in build_world_triangles(&bad) {
        assert!(v[0].is_finite() && v[1].is_finite());
    }
}

#[test]
fn svg_rasterizes_at_4x_with_1024_cap_and_preserves_logical_metrics() {
    let svg96 = r##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96"><circle cx="48" cy="48" r="40" fill="#5c8d76"/></svg>"##;
    let img96 = rasterize_svg_4x(svg96, SVG_MAX_TEXTURE_DIM).unwrap();
    assert_eq!((img96.width, img96.height), (384, 384));

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let tmp_path = std::env::temp_dir().join(format!("rusti_v032_svg96_{}.svg", stamp));
    std::fs::write(&tmp_path, svg96).unwrap();
    let logical = probe_costume_logical_size(&tmp_path, "svg", 1.0).unwrap();
    let _ = std::fs::remove_file(&tmp_path);
    assert_eq!(logical, (96.0, 96.0));
    let cref = CostumeRef {
        name: "c".to_string(), data_format: "svg".to_string(), file: "c.svg".to_string(),
        full_path: tmp_path, rotation_center_x: 48.0, rotation_center_y: 48.0,
        has_rotation_center: true, bitmap_resolution: 1.0, logical_size: Some(logical),
        nine_slice: None, svg_scale: None,
    };
    let (ww, wh, px, py) = costume_world_metrics(&cref, Some((img96.width as f32, img96.height as f32)));
    assert_eq!((ww, wh, px, py), (96.0, 96.0, 48.0, 48.0));

    let svg_wide = r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="256" viewBox="0 0 512 256"><rect x="0" y="0" width="512" height="256" fill="#ff0000"/></svg>"##;
    let img_wide = rasterize_svg_4x(svg_wide, 1024).unwrap();
    assert_eq!((img_wide.width, img_wide.height), (1024, 512));

    let old_settings: ProjectSettings = serde_json::from_str(r#"{"fpsMode":"delta_time","targetFps":60}"#).unwrap();
    assert!(old_settings.smooth_textures);
    let sharp_settings: ProjectSettings = serde_json::from_str(r#"{"smoothTextures":false}"#).unwrap();
    assert!(!sharp_settings.smooth_textures);
}

#[test]
fn blocks_catalog_contains_all_v032_opcodes() {
    let raw = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json"),
    ).unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    let blocks = cat["blocks"].as_array().unwrap();
    for (opcode, expected_cat) in [
        ("looks_set_blend_mode", "looks"),
        ("looks_blend_mode", "looks"),
        ("looks_set_smooth_textures", "looks"),
        ("draw_rect", "draw"),
        ("draw_line", "draw"),
        ("draw_circle", "draw"),
        ("draw_triangle", "draw"),
    ] {
        let entry = blocks.iter().find(|b| b["opcode"] == opcode)
            .unwrap_or_else(|| panic!("Missing opcode in blocks_catalog.json: {}", opcode));
        assert_eq!(entry["category"], expected_cat);
    }
}

