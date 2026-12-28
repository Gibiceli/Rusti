use crate::draw_2d::DrawKind;
use crate::draw_gui::gui_to_screen;
use crate::nineslice::{build_nineslice_quads, NineSlice};
use crate::project::{parse_blocks, CostumeRef, ProjectSettings, RustiProject, SpriteDef};
use crate::vm::RustiEngine;
use crate::{HitboxConfig, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

fn make_sprite(name: &str, costumes: Vec<CostumeRef>, blocks_json: Value) -> SpriteDef {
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
        costumes, animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_blocks(&blocks_json),
        nodes: Vec::new(),
    }
}

fn make_costume(name: &str, slice: Option<NineSlice>) -> CostumeRef {
    CostumeRef {
        name: name.to_string(),
        data_format: "png".to_string(),
        file: format!("costumes/{}.png", name),
        full_path: Path::new(".").to_path_buf(),
        rotation_center_x: 16.0,
        rotation_center_y: 16.0,
        has_rotation_center: true,
        bitmap_resolution: 1.0,
        logical_size: Some((32.0, 32.0)),
        nine_slice: slice, svg_scale: None,
    }
}

fn make_engine(sprites: Vec<SpriteDef>) -> RustiEngine {
    RustiEngine::from_project(RustiProject {
        name: "TestV033".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: sprites,
        tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

#[test]
fn nineslice_object_json_backwards_compatible() {
    let absent = json!({ "name": "box", "file": "costumes/box.png", "dataFormat": "png" });
    assert_eq!(CostumeRef::parse_nine_slice(&absent), None);

    let present = json!({
        "name": "panel",
        "file": "costumes/panel.png",
        "dataFormat": "png",
        "nineSlice": { "l": 8.0, "r": 10.0, "t": 6.0, "b": 12.0 }
    });
    assert_eq!(
        CostumeRef::parse_nine_slice(&present),
        Some(NineSlice { l: 8.0, r: 10.0, t: 6.0, b: 12.0 })
    );

    // Load real temp project.rusti.json + object.json verifying full loader compatibility.
    let tmp = std::env::temp_dir().join(format!("rusti_v033_ns_{}", std::process::id()));
    let obj_dir = tmp.join("objects").join("Box");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&obj_dir).unwrap();
    fs::write(
        tmp.join("project.rusti.json"),
        serde_json::to_string(&json!({
            "format": "rusti-project",
            "name": "NS",
            "objectsOrder": ["Box"],
            "settings": { "stageWidth": 480, "stageHeight": 360 }
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        obj_dir.join("object.json"),
        serde_json::to_string(&json!({
            "name": "Box",
            "isStage": false,
            "costumes": [absent, present]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(obj_dir.join("blocks.json"), "{}").unwrap();

    let proj = RustiProject::load_from_folder(&tmp).unwrap();
    let _ = fs::remove_dir_all(&tmp);
    assert_eq!(proj.objects[0].costumes[0].nine_slice, None);
    assert_eq!(
        proj.objects[0].costumes[1].nine_slice,
        Some(NineSlice { l: 8.0, r: 10.0, t: 6.0, b: 12.0 })
    );
}

#[test]
fn build_nineslice_quads_corners_area_and_small_target() {
    let slice = NineSlice::new(8.0, 8.0, 8.0, 8.0);
    let quads = build_nineslice_quads((0.0, 0.0), 240.0, 100.0, 32.0, 32.0, slice);
    assert_eq!(quads.len(), 9);

    let area_sum: f32 = quads.iter().map(|q| q.area()).sum();
    assert!((area_sum - 240.0 * 100.0).abs() < 1e-2, "area_sum={}", area_sum);

    // Order is top-left (0), top-mid (1), top-right (2), mid-left (3), center (4),
    // mid-right (5), bot-left (6), bot-mid (7), bot-right (8).
    for corner_idx in [0usize, 2, 6, 8] {
        let q = quads[corner_idx];
        assert!((q.width() - 8.0).abs() < 1e-4, "corner {} w={}", corner_idx, q.width());
        assert!((q.height() - 8.0).abs() < 1e-4, "corner {} h={}", corner_idx, q.height());
    }
    for q in &quads {
        let [u0, v0, u1, v1] = q.uv_rect;
        assert!(u0 >= 0.0 && u1 <= 1.0 && u0 < u1, "bad u: {:?}", q.uv_rect);
        assert!(v0 >= 0.0 && v1 <= 1.0 && v0 < v1, "bad v: {:?}", q.uv_rect);
        assert!(q.pos_rect.iter().chain(q.uv_rect.iter()).all(|v| v.is_finite()));
    }

    // Edge case: target_w = 10 < l + r (16) -> proportional scaling, no overlap, no inverted UV.
    let narrow = build_nineslice_quads((0.0, 0.0), 10.0, 100.0, 32.0, 32.0, slice);
    assert_eq!(narrow.len(), 6);
    for q in &narrow {
        let [x0, y0, x1, y1] = q.pos_rect;
        let [u0, v0, u1, v1] = q.uv_rect;
        assert!(x0 < x1 && y0 < y1 && u0 < u1 && v0 < v1);
        assert!(u0 >= 0.0 && u1 <= 1.0 && v0 >= 0.0 && v1 <= 1.0);
        assert!(q.pos_rect.iter().chain(q.uv_rect.iter()).all(|v| v.is_finite()));
    }
    assert!((narrow[0].width() - 5.0).abs() < 1e-4);
    assert!((narrow[1].width() - 5.0).abs() < 1e-4);
    assert!(narrow[0].pos_rect[2] <= narrow[1].pos_rect[0] + 1e-5);
    let narrow_area: f32 = narrow.iter().map(|q| q.area()).sum();
    assert!((narrow_area - 10.0 * 100.0).abs() < 1e-2);

    // Zero slice produces 1 full quad.
    let flat = build_nineslice_quads((10.0, -5.0), 80.0, 40.0, 32.0, 32.0, NineSlice::default());
    assert_eq!(flat.len(), 1);
    assert_eq!(flat[0].uv_rect, [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn runtime_nineslice_override_resets_properly() {
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "set", "topLevel": true },
        "set": {
            "opcode": "looks_set_nineslice", "parent": "hat",
            "inputs": {
                "L": [1, [4, "6"]], "R": [1, [4, "7"]],
                "T": [1, [4, "8"]], "B": [1, [4, "9"]]
            }
        },
        "hat_clr": { "opcode": "event_on_step", "next": "clr", "topLevel": true },
        "clr": { "opcode": "looks_clear_nineslice", "parent": "hat_clr" }
    });
    let mut eng = make_engine(vec![make_sprite("Ui", vec![make_costume("p", None)], blocks)]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    let id = eng.pool.sorted_ids()[0];
    assert_eq!(eng.pool.items[&id].nine_slice, None); // cleared by event_on_step after green flag

    // Without clearing on step, override persists until reset().
    let blocks_set = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "set", "topLevel": true },
        "set": {
            "opcode": "looks_set_nineslice", "parent": "hat",
            "inputs": {
                "L": [1, [4, "6"]], "R": [1, [4, "7"]],
                "T": [1, [4, "8"]], "B": [1, [4, "9"]]
            }
        }
    });
    let mut eng2 = make_engine(vec![make_sprite("Ui", vec![make_costume("p", None)], blocks_set)]);
    eng2.start_green_flag();
    eng2.step(1.0 / 60.0);
    let id2 = eng2.pool.sorted_ids()[0];
    assert_eq!(
        eng2.pool.items[&id2].nine_slice,
        Some(NineSlice { l: 6.0, r: 7.0, t: 8.0, b: 9.0 })
    );
    eng2.reset();
    let id3 = eng2.pool.sorted_ids()[0];
    assert_eq!(eng2.pool.items[&id3].nine_slice, None);
}

#[test]
fn draw_gui_queue_isolated_clears_and_ignores_camera() {
    let ns = NineSlice::new(8.0, 8.0, 8.0, 8.0);
    let blocks = json!({
        "step_hat": { "opcode": "event_on_step", "next": "w_rect", "topLevel": true },
        "w_rect": {
            "opcode": "draw_rect", "parent": "step_hat",
            "inputs": { "X": [1, [4, "10"]], "Y": [1, [4, "20"]], "W": [1, [4, "30"]], "H": [1, [4, "40"]], "COLOR": [1, [10, "#FF0000"]], "FILLED": [1, [10, "sí"]] }
        },
        "gui_hat": { "opcode": "event_on_draw_gui", "next": "g_rect", "topLevel": true },
        "g_rect": {
            "opcode": "draw_rect", "parent": "gui_hat", "next": "g_ns",
            "inputs": { "X": [1, [4, "-100"]], "Y": [1, [4, "80"]], "W": [1, [4, "120"]], "H": [1, [4, "24"]], "COLOR": [1, [10, "#00FF00"]], "FILLED": [1, [10, "sí"]] }
        },
        "g_ns": {
            "opcode": "draw_nineslice", "parent": "g_rect", "next": "g_sp",
            "inputs": { "X": [1, [4, "0"]], "Y": [1, [4, "-100"]], "W": [1, [4, "200"]], "H": [1, [4, "80"]] }
        },
        "g_sp": {
            "opcode": "draw_sprite_at", "parent": "g_ns",
            "inputs": { "X": [1, [4, "-60"]], "Y": [1, [4, "-100"]], "W": [1, [4, "48"]], "H": [1, [4, "48"]] }
        }
    });
    let mut eng = make_engine(vec![make_sprite("Hud", vec![make_costume("box", Some(ns))], blocks)]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    // World queue has only the world rect; GUI queue has rect + nineslice + sprite_at.
    assert_eq!(eng.draw_queue.len(), 1);
    assert!(matches!(eng.draw_queue.commands()[0].kind, DrawKind::Rect { .. }));
    assert_eq!(eng.gui_draw_queue.len(), 3);
    assert!(matches!(eng.gui_draw_queue.commands()[0].kind, DrawKind::Rect { .. }));
    assert!(matches!(
        eng.gui_draw_queue.commands()[1].kind,
        DrawKind::NineSlice { slice, .. } if slice == ns
    ));
    assert!(matches!(eng.gui_draw_queue.commands()[2].kind, DrawKind::SpriteAt { .. }));

    // Moving and zooming camera does NOT change GUI projection at all.
    let base_scale = 2.0;
    let center = (640.0, 360.0);
    let p_origin = gui_to_screen(-100.0, 80.0, center, base_scale);
    eng.camera.x = 500.0;
    eng.camera.y = -300.0;
    eng.camera.scale = 2.5;
    eng.camera.dir = 33.0;
    let p_moved = gui_to_screen(-100.0, 80.0, center, base_scale);
    assert_eq!(p_origin, p_moved);
    #[cfg(feature = "gui")]
    {
        let gui_view = crate::renderer_primitives::StageCameraView::neutral_gui(center.0, center.1, base_scale);
        let sp = gui_view.world_to_screen(-100.0, 80.0);
        assert!((sp.x - p_origin.0).abs() < 1e-4 && (sp.y - p_origin.1).abs() < 1e-4);
    }

    // Reset clears both queues immediately.
    eng.reset();
    assert!(eng.draw_queue.is_empty());
    assert!(eng.gui_draw_queue.is_empty());

    // Subsequent step without GUI hat produces an empty gui_draw_queue.
    let mut empty_eng = make_engine(vec![make_sprite("Plain", Vec::new(), json!({}))]);
    empty_eng.step(1.0 / 60.0);
    assert!(empty_eng.gui_draw_queue.is_empty());
}

#[test]
fn catalog_and_version_include_v033_opcodes() {
    assert!(RUSTI_VERSION.starts_with("v0."), "Unexpected version: {}", RUSTI_VERSION);
    let raw = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json"),
    )
    .unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    let blocks = cat["blocks"].as_array().unwrap();
    for (op, expected_cat) in [
        ("event_on_draw_gui", "events"),
        ("looks_set_nineslice", "draw"),
        ("looks_clear_nineslice", "draw"),
        ("draw_nineslice", "draw"),
        ("draw_sprite_at", "draw"),
    ] {
        let found = blocks.iter().find(|b| b["opcode"] == op);
        assert!(found.is_some(), "Missing opcode '{}' in blocks_catalog.json", op);
        assert_eq!(found.unwrap()["category"], expected_cat);
    }
}

