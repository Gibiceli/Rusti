//! Regression tests for v0.4.5b deep audit (`xhigh`).

use crate::costume::rasterize_svg;
use crate::project::{parse_blocks, CostumeRef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef, TileLayer, TilePaletteEntry, TilemapData};
use crate::renderer_batch::{BatchList, BatchTextureKey};
use crate::rml::{parse_rml, serialize_rml, RmlCategory, RmlHitbox, RmlPivot, RmlSensor, RmlSensorShape, RmlSprite};
use crate::rml_bridge::build_from_rml;
use crate::room_render::{push_room_layer_to_batch, RoomView};
use crate::rooms::{RoomDef, RoomInstanceDef, RoomLayer, RoomLayerKind};
use crate::vm::RustiEngine;
use rusti_core::svg_doc::{PathCmd, Rgba8, SvgDocument, SvgShapeKind, SvgStyle};
use rusti_core::svg_ops::{add_layer, add_shape, rotate_shape, scale_shape, translate_shape};
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;

fn mk_sprite(name: &str, is_stage: bool, vars: HashMap<String, serde_json::Value>, blocks: serde_json::Value) -> SpriteDef {
    SpriteDef {
        name: name.into(), is_stage, folder: String::new(), spawn_on_start: true, tags: Vec::new(),
        hitbox: HitboxConfig { shape: "box".into(), width: 16.0, height: 16.0, radius: 8.0, offset_x: 0.0, offset_y: 0.0, is_trigger: false, debug_visible: false },
        hitboxes: Vec::new(), x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 0,
        current_costume: 0, rotation_style: "all around".into(), variables: vars,
        costumes: vec![CostumeRef {
            name: "idle".into(), data_format: "png".into(), file: "idle.png".into(),
            full_path: PathBuf::from("idle.png"), rotation_center_x: 8.0, rotation_center_y: 8.0,
            has_rotation_center: true, bitmap_resolution: 1.0, logical_size: Some((16.0, 16.0)),
            nine_slice: None, svg_scale: None,
        }],
        animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_blocks(&blocks), nodes: Vec::new(),
    }
}

fn mk_tilemap(name: &str, data: Vec<u32>) -> TilemapData {
    TilemapData {
        name: name.into(), tile_size: 32.0, cols: 2, rows: 2,
        palette: vec![
            TilePaletteEntry { id: 0, name: "air".into(), color: None, solid: false },
            TilePaletteEntry { id: 1, name: "wall".into(), color: Some("#4a5d54".into()), solid: true },
        ],
        layers: vec![TileLayer { id: "solid".into(), name: "Solid".into(), visible: true, solid: true, data, transforms: Vec::new() }],
        tileset: None, solid_tiles: Vec::new(),
    }
}

#[test]
fn svg_doc_cross_check_rasterizes_via_rusti_player_pipeline() {
    // Workspace uses pure-Rust `costume_svg.rs` (no `resvg`/`usvg` dependency).
    let mut doc = SvgDocument::new(96.0, 96.0);
    let _ = add_shape(&mut doc, 0, "Caja", SvgStyle { fill: Some(Rgba8::new(230, 80, 90, 255)), stroke: Some(Rgba8::WHITE), stroke_width: 2.0, opacity: 0.9 }, SvgShapeKind::Rect { x: 8.0, y: 10.0, w: 40.0, h: 36.0, rx: 6.0 });
    let _ = translate_shape(&mut doc, 0, 0, 4.0, 2.0);
    let _ = rotate_shape(&mut doc, 0, 0, 10.0);
    let _ = scale_shape(&mut doc, 0, 0, 1.1, 1.0);
    let l2 = add_layer(&mut doc, "Detalles");
    let _ = add_shape(&mut doc, l2, "Circulo", SvgStyle { fill: Some(Rgba8::new(40, 190, 150, 220)), stroke: None, stroke_width: 1.0, opacity: 1.0 }, SvgShapeKind::Ellipse { cx: 64.0, cy: 64.0, rx: 20.0, ry: 16.0 });
    let _ = add_shape(&mut doc, l2, "Linea", SvgStyle { fill: None, stroke: Some(Rgba8::new(255, 220, 40, 255)), stroke_width: 3.0, opacity: 1.0 }, SvgShapeKind::Line { x1: 6.0, y1: 80.0, x2: 88.0, y2: 12.0 });
    let _ = add_shape(&mut doc, l2, "Curva", SvgStyle { fill: Some(Rgba8::new(100, 140, 255, 180)), stroke: None, stroke_width: 1.0, opacity: 1.0 }, SvgShapeKind::Path {
        commands: vec![PathCmd::MoveTo(10.0, 60.0), PathCmd::QuadTo(30.0, 20.0, 50.0, 60.0), PathCmd::CubicTo(60.0, 80.0, 70.0, 40.0, 80.0, 70.0), PathCmd::Close],
    });
    let svg = doc.to_svg_string();
    let img = rasterize_svg(&svg, 128).expect("rasterize_svg failed on rusti_core SvgDocument");
    assert_eq!((img.width, img.height), (128, 128));
    assert_eq!(img.rgba.len(), 128 * 128 * 4);
    let opaque = img.rgba.chunks_exact(4).filter(|px| px[3] > 180).count();
    assert!(opaque > 1000, "expected substantial opaque pixels, got {opaque}");
}

#[test]
fn monotonic_ids_clean_bytecode_stop_and_sprites_mirror_on_room_load() {
    let mut gvars = HashMap::new();
    gvars.insert("score".into(), json!(0));
    let stage = mk_sprite("Stage", true, gvars, json!({}));
    let door = mk_sprite("Door", false, HashMap::new(), json!({
        "h": { "opcode": "event_whenflagclicked", "next": "g1", "topLevel": true },
        "g1": { "opcode": "room_goto", "parent": "h", "next": "g2", "inputs": { "ROOM": [1, [10, "sala_2"]] } },
        "g2": { "opcode": "room_goto", "parent": "g1", "next": "sc", "inputs": { "ROOM": [1, [10, "sala_3"]] } },
        "sc": { "opcode": "data_changevariableby", "parent": "g2", "fields": { "VARIABLE": ["score", "v"] }, "inputs": { "VALUE": [1, [4, "999"]] } }
    }));
    let npc = mk_sprite("Npc", false, HashMap::new(), json!({}));
    let rooms = vec![
        RoomDef { name: "sala_1".into(), width: 480, height: 360, background_color: None, clamp_camera: false, layers: vec![
            RoomLayer { name: "T".into(), depth: -1, visible: true, kind: RoomLayerKind::Tilemap { tilemap: "tm1".into(), offset_x: 0.0, offset_y: 0.0 } },
            RoomLayer { name: "I".into(), depth: 0, visible: true, kind: RoomLayerKind::Instances { items: vec![
                RoomInstanceDef { object: "Door".into(), x: 0.0, y: 0.0, scale_x: Some(f32::NAN), scale_y: Some(2.0), rotation: Some(45.0), visible: Some(false) },
            ] } },
        ] },
        RoomDef { name: "sala_2".into(), width: 480, height: 360, background_color: None, clamp_camera: false, layers: vec![
            RoomLayer { name: "I".into(), depth: 0, visible: true, kind: RoomLayerKind::Instances { items: vec![
                RoomInstanceDef { object: "Npc".into(), x: 10.0, y: 20.0, scale_x: None, scale_y: None, rotation: None, visible: None },
            ] } },
        ] },
        RoomDef { name: "sala_3".into(), width: 480, height: 360, background_color: None, clamp_camera: false, layers: Vec::new() },
    ];
    let proj = RustiProject {
        name: "Flow".into(), root_path: PathBuf::from("."), settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(), objects: vec![stage, door, npc],
        tilemaps: vec![mk_tilemap("tm1", vec![1, 1, 1, 1])],
        rooms_order: vec!["sala_1".into(), "sala_2".into(), "sala_3".into()],
        initial_room: Some("sala_1".into()), rooms,
    };
    let mut eng = RustiEngine::from_project(proj);
    // Fresh room-based engine MUST populate sprites mirror immediately (before start_green_flag).
    assert_eq!(eng.sprites.len(), 2);
    let door_inst = eng.pool.items.values().find(|i| i.template_name == "Door").unwrap();
    let old_door_id = door_inst.id;
    assert_eq!(door_inst.scale_x, 1.0); // NaN ignored
    assert_eq!(door_inst.scale_y, 2.0);
    assert_eq!(door_inst.direction, 45.0);
    assert!(!door_inst.visible);
    assert!(eng.active_primary_tilemap_index().is_some());

    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    // First valid `room_goto` wins and stops trailing ops (`sala_3` + `score += 999` never run!).
    assert_eq!(eng.active_room_name(), Some("sala_2"));
    assert_eq!(eng.pool.items[&eng.stage_id.unwrap()].variables.get("score"), Some(&json!(0)));
    // Room 2 has NO tilemap layer -> no phantom collision from Room 1!
    assert_eq!(eng.active_primary_tilemap_index(), None);
    assert!(eng.active_room_tilemaps().is_empty());
    // Monotonic instance IDs never collide with Room 1's IDs.
    let npc_id = eng.pool.items.values().find(|i| i.template_name == "Npc").unwrap().id;
    assert!(npc_id > old_door_id);
    eng.restart_room();
    eng.step(1.0 / 60.0);
    let npc_id2 = eng.pool.items.values().find(|i| i.template_name == "Npc").unwrap().id;
    assert!(npc_id2 > npc_id);
    // Full reset resets IDs cleanly back to 1.
    eng.reset();
    assert_eq!(eng.stage_id, Some(1));
}

#[test]
fn room_tilemap_offset_collision_and_background_batch_tiling_cap() {
    let tm = mk_tilemap("offset_tm", vec![1, 0, 0, 0]); // only cell (0,0) solid at world (-16, 16)
    let room = RoomDef { name: "off".into(), width: 4096, height: 4096, background_color: None, clamp_camera: false, layers: vec![
        RoomLayer { name: "Bg".into(), depth: -10, visible: true, kind: RoomLayerKind::Background {
            color: None, image: Some("tiny.png".into()), parallax_x: 0.25, parallax_y: 0.5,
            tile_x: true, tile_y: true, offset_x: 0.0, offset_y: 0.0,
        } },
        RoomLayer { name: "Map".into(), depth: -5, visible: true, kind: RoomLayerKind::Tilemap { tilemap: "offset_tm".into(), offset_x: 100.0, offset_y: -50.0 } },
    ] };
    let proj = RustiProject {
        name: "Off".into(), root_path: PathBuf::from("."), settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(), objects: Vec::new(), tilemaps: vec![tm],
        rooms_order: vec!["off".into()], initial_room: Some("off".into()), rooms: vec![room.clone()],
    };
    let eng = RustiEngine::from_project(proj);
    // Shifted solid tile center is (-16 + 100, 16 - 50) = (84, -34).
    assert!(eng.any_active_tilemap(|m, ox, oy| crate::physics::is_point_solid(84.0 - ox, -34.0 - oy, m)));
    assert!(!eng.any_active_tilemap(|m, ox, oy| crate::physics::is_point_solid(-16.0 - ox, 16.0 - oy, m)));

    // Tiny 1x1 background across 4096x4096 room + huge camera offset stays safely bounded.
    let mut bg_sizes = HashMap::new();
    bg_sizes.insert("tiny.png".to_string(), (1.0, 1.0));
    let mut batch = BatchList::new();
    let view = RoomView { cam_x: 10_000.0, cam_y: -5_000.0, cam_dir_deg: 0.0, cam_scale: 1.0, center_x: 320.0, center_y: 240.0, base_scale: 1.0 };
    let emitted = push_room_layer_to_batch(&mut batch, &room.layers[0], (room.width as f32, room.height as f32), (640.0, 480.0), &eng.templates, &eng.tilemaps, &eng.costume_metrics, Some(&bg_sizes), view);
    assert!(emitted > 0 && emitted <= 4096);
    assert_eq!(batch.batches[0].key, BatchTextureKey::Background("tiny.png".into()));
}

#[cfg(feature = "gui")]
#[test]
fn room_bg_cache_rejects_traversal_and_absolute_paths() {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("rusti_bg_safe_{nanos}"));
    std::fs::create_dir_all(root.join("bg")).unwrap();
    std::fs::write(root.join("bg/sky.png"), b"x").unwrap();
    assert!(crate::room_bg_gl::resolve_safe_project_image(&root, "bg/sky.png").is_some());
    assert!(crate::room_bg_gl::resolve_safe_project_image(&root, "../secret.png").is_none());
    assert!(crate::room_bg_gl::resolve_safe_project_image(&root, "bg/../../secret.png").is_none());
    let abs = root.join("bg/sky.png").to_string_lossy().to_string();
    assert!(crate::room_bg_gl::resolve_safe_project_image(&root, &abs).is_none());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn rml_edge_cases_spaces_empty_category_bad_fps_quotes_and_flip_pivot() {
    let doc = RmlSprite {
        version: 1, settings: Default::default(),
        categories: vec![
            RmlCategory { name: "vacia".into(), frames: Vec::new(), ..Default::default() },
            RmlCategory {
                name: "espada".into(), fps: 12.0, pivot: RmlPivot::Fixed(10.0, 20.0),
                hitbox: RmlHitbox::Rect { w: 40.0, h: 60.0, ox: 2.0, oy: -4.0, trigger: false, debug: false },
                sensors: vec![RmlSensor { name: "hoja \"roja\"".into(), shape: RmlSensorShape::Rect { w: 12.0, h: 8.0, ox: 5.0, oy: 0.0 }, enabled: true, trigger: true }],
                frames: vec!["frames/mi sprite con espacios.png".into()],
                ..Default::default()
            },
        ],
    };
    let text = serialize_rml(&doc);
    let parsed = parse_rml(&text).unwrap();
    assert_eq!(parsed, doc);
    assert!(parse_rml("rml 1\ncategory \"a\" {\n fps = 0\n}\n").is_err());
    assert!(parse_rml("rml 1\ncategory \"a\" {\n fps = -5\n}\n").is_err());
    assert!(parse_rml("rml 1\ncategory \"a\" {\n fps = NaN\n}\n").is_err());

    let loaded = build_from_rml(std::path::Path::new("."), &parsed);
    assert_eq!(loaded.category_defs[1].pivot, (10.0, 20.0));
    assert_eq!(loaded.category_defs[1].hitbox.width, 40.0);
    // Horizontal flip (`scale_x = -1.0`) mirrors around `active_pivot` without NaN/inversion bugs.
    let q = crate::vm_visuals::compute_sprite_quad_fast(32.0, 40.0, 10.0, 20.0, 100.0, -1.0, 1.0, false, 100.0, 100.0, 0.0, 1.0, 1.0);
    assert!((q[0].0 - 110.0).abs() < 1e-4 && (q[1].0 - 78.0).abs() < 1e-4);
}

#[test]
fn viewport_and_gui_stay_invariant_across_different_room_sizes() {
    let settings = ProjectSettings { stage_width: 640, stage_height: 480, ..Default::default() };
    let r_small = RoomDef { name: "sala_a".into(), width: 640, height: 480, background_color: None, clamp_camera: false, layers: Vec::new() };
    let r_big = RoomDef { name: "sala_b".into(), width: 1600, height: 900, background_color: None, clamp_camera: false, layers: Vec::new() };
    let proj = RustiProject {
        name: "VpInv".into(), root_path: PathBuf::from("."), settings,
        extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(), objects: Vec::new(), tilemaps: Vec::new(),
        rooms_order: vec!["sala_a".into(), "sala_b".into()],
        initial_room: Some("sala_a".into()), rooms: vec![r_small, r_big],
    };
    let mut eng = RustiEngine::from_project(proj);
    assert_eq!((eng.stage_w, eng.stage_h), (640.0, 480.0));
    assert_eq!((eng.room_width(), eng.room_height()), (640.0, 480.0));
    let gui_a = crate::draw_gui::gui_to_screen(-300.0, 200.0, (400.0, 300.0), 800.0 / eng.stage_w);

    // Move camera far away before switching room -> transition must reset camera to (0, 0).
    eng.camera.x = 555.0;
    eng.camera.y = -222.0;
    eng.goto_room("sala_b");
    eng.step(1.0 / 60.0);

    assert_eq!(eng.active_room_name(), Some("sala_b"));
    assert_eq!((eng.stage_w, eng.stage_h), (640.0, 480.0));
    assert_eq!((eng.room_width(), eng.room_height()), (1600.0, 900.0));
    assert_eq!((eng.camera.x, eng.camera.y), (0.0, 0.0));
    let gui_b = crate::draw_gui::gui_to_screen(-300.0, 200.0, (400.0, 300.0), 800.0 / eng.stage_w);
    assert_eq!(gui_a, gui_b);
}

#[test]
fn clamp_camera_keeps_viewport_inside_room_bounds() {
    let settings = ProjectSettings { stage_width: 640, stage_height: 480, ..Default::default() };
    let r = RoomDef { name: "wide".into(), width: 1280, height: 480, background_color: None, clamp_camera: true, layers: Vec::new() };
    let proj = RustiProject {
        name: "Clamp".into(), root_path: PathBuf::from("."), settings,
        extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(), objects: Vec::new(), tilemaps: Vec::new(),
        rooms_order: vec!["wide".into()], initial_room: Some("wide".into()), rooms: vec![r],
    };
    let mut eng = RustiEngine::from_project(proj);
    eng.camera.x = 999.0;
    eng.camera.y = 250.0;
    eng.step(1.0 / 60.0);
    assert!((eng.camera.x - 320.0).abs() < 1e-3);
    assert!((eng.camera.y - 0.0).abs() < 1e-3);

    eng.camera.x = -999.0;
    eng.camera.y = -250.0;
    eng.step(1.0 / 60.0);
    assert!((eng.camera.x - (-320.0)).abs() < 1e-3);
    assert!((eng.camera.y - 0.0).abs() < 1e-3);

    // Zoom 2x halves visible area (320x240), widening safe range to +-480 x +-120.
    eng.camera.scale = 2.0;
    eng.camera.x = 999.0;
    eng.camera.y = 999.0;
    eng.step(1.0 / 60.0);
    assert!((eng.camera.x - 480.0).abs() < 1e-3);
    assert!((eng.camera.y - 120.0).abs() < 1e-3);
}

