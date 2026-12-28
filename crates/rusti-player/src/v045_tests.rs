//! Tests for v0.4.5 multi-scene `Rooms`, 4 depth-interleaved layers, zero-VM `Assets`, and `room_*` blocks.

use crate::project::{parse_blocks, CostumeRef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef, TileLayer, TilePaletteEntry, TilemapData};
use crate::renderer_batch::BatchList;
use crate::room_render::{build_room_draw_order, push_room_layer_to_batch, RoomDrawItem, RoomView};
use crate::rooms::{load_rooms_from_folder, save_room_to_folder, RoomAssetStamp, RoomDef, RoomInstanceDef, RoomLayer, RoomLayerKind};
use crate::vm::RustiEngine;
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;

fn make_sprite(name: &str, is_stage: bool, vars: HashMap<String, serde_json::Value>, blocks_json: serde_json::Value) -> SpriteDef {
    SpriteDef {
        name: name.to_string(), is_stage, folder: String::new(), spawn_on_start: true, tags: Vec::new(),
        hitbox: HitboxConfig::default(), hitboxes: Vec::new(), x: 0.0, y: 0.0, size: 100.0,
        direction: 90.0, visible: true, layer_order: 0, current_costume: 0,
        rotation_style: "all around".to_string(), variables: vars,
        costumes: vec![CostumeRef {
            name: "idle".to_string(), data_format: "png".to_string(), file: "idle.png".to_string(),
            full_path: PathBuf::from("idle.png"), rotation_center_x: 16.0, rotation_center_y: 16.0,
            has_rotation_center: true, bitmap_resolution: 1.0, logical_size: Some((32.0, 32.0)),
            nine_slice: None, svg_scale: None,
        }],
        animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_blocks(&blocks_json), nodes: Vec::new(),
    }
}

fn make_tilemap(name: &str) -> TilemapData {
    TilemapData {
        name: name.to_string(),
        tile_size: 32.0,
        cols: 4,
        rows: 4,
        palette: vec![
            TilePaletteEntry { id: 0, name: "air".into(), color: None, solid: false },
            TilePaletteEntry { id: 1, name: "wall".into(), color: Some("#4a5d54".into()), solid: true },
        ],
        layers: vec![TileLayer { id: "solid".into(), name: "Solid".into(), visible: true, solid: true, data: vec![1; 16], transforms: Vec::new() }],
        tileset: None, solid_tiles: Vec::new(),
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("rusti_v045_{tag}_{nanos}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn room_json_round_trip_four_layers_and_order() {
    let root = temp_dir("roundtrip");
    let room_a = RoomDef {
        name: "sala_a".into(), width: 640, height: 480, background_color: Some([12, 24, 36, 255]), clamp_camera: false,
        layers: vec![
            RoomLayer {
                name: "Fondo".into(), depth: -10, visible: true,
                kind: RoomLayerKind::Background {
                    color: Some([12, 24, 36, 255]), image: Some("sky".into()),
                    parallax_x: 0.5, parallax_y: 0.25, tile_x: true, tile_y: false, offset_x: 4.0, offset_y: -2.0,
                },
            },
            RoomLayer { name: "Mapa".into(), depth: -5, visible: true, kind: RoomLayerKind::Tilemap { tilemap: "nivel1".into(), offset_x: 0.0, offset_y: 0.0 } },
            RoomLayer {
                name: "Decor".into(), depth: -2, visible: true,
                kind: RoomLayerKind::Assets {
                    items: vec![RoomAssetStamp {
                        object: "Prop".into(), category: Some("idle".into()), frame: Some(0),
                        x: 10.0, y: 20.0, scale_x: 1.5, scale_y: 1.0, rotation: 15.0, alpha: 0.8, flip_x: true, flip_y: false,
                    }],
                },
            },
            RoomLayer {
                name: "Actores".into(), depth: 0, visible: true,
                kind: RoomLayerKind::Instances {
                    items: vec![RoomInstanceDef {
                        object: "Player".into(), x: 0.0, y: 0.0,
                        scale_x: Some(2.0), scale_y: None, rotation: Some(90.0), visible: Some(true),
                    }],
                },
            },
        ],
    };
    let room_b = RoomDef { name: "sala_b".into(), width: 800, height: 600, background_color: None, clamp_camera: false, layers: Vec::new() };
    save_room_to_folder(&root, &room_b).unwrap();
    save_room_to_folder(&root, &room_a).unwrap();

    let loaded = load_rooms_from_folder(&root, &["sala_b".into(), "sala_a".into()]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].name, "sala_b");
    assert_eq!(loaded[1], room_a);
}

#[test]
fn assets_layer_emits_50_quads_with_zero_instances_and_depth_order() {
    let stamps: Vec<RoomAssetStamp> = (0..50)
        .map(|i| RoomAssetStamp {
            object: "Prop".into(),
            category: None,
            frame: Some(0),
            x: (i as f32) * 8.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation: 0.0,
            alpha: 1.0,
            flip_x: false,
            flip_y: false,
        })
        .collect();

    let room = RoomDef {
        name: "decor_room".into(),
        width: 640,
        height: 480,
        background_color: None,
        clamp_camera: false,
        layers: vec![
            RoomLayer {
                name: "Bg".into(),
                depth: -20,
                visible: true,
                kind: RoomLayerKind::Background {
                    color: Some([20, 30, 40, 255]), image: None,
                    parallax_x: 1.0, parallax_y: 1.0, tile_x: false, tile_y: false, offset_x: 0.0, offset_y: 0.0,
                },
            },
            RoomLayer { name: "Decor50".into(), depth: -5, visible: true, kind: RoomLayerKind::Assets { items: stamps } },
            RoomLayer {
                name: "Actor".into(),
                depth: 0,
                visible: true,
                kind: RoomLayerKind::Instances {
                    items: vec![RoomInstanceDef {
                        object: "Player".into(), x: 0.0, y: 0.0, scale_x: None, scale_y: None, rotation: None, visible: None,
                    }],
                },
            },
            RoomLayer {
                name: "FrontDecor".into(),
                depth: 10,
                visible: true,
                kind: RoomLayerKind::Assets {
                    items: vec![RoomAssetStamp {
                        object: "Prop".into(), category: None, frame: Some(0), x: 0.0, y: 0.0,
                        scale_x: 1.0, scale_y: 1.0, rotation: 0.0, alpha: 1.0, flip_x: false, flip_y: false,
                    }],
                },
            },
        ],
    };

    let proj = RustiProject {
        name: "AssetsTest".into(),
        root_path: PathBuf::from("."),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: vec![make_sprite("Prop", false, HashMap::new(), json!({})), make_sprite("Player", false, HashMap::new(), json!({}))],
        tilemaps: Vec::new(),
        rooms_order: vec!["decor_room".into()],
        initial_room: Some("decor_room".into()),
        rooms: vec![room.clone()],
    };
    let eng = RustiEngine::from_project(proj);
    // Zero instances created for the 51 decorative stamps!
    assert_eq!(eng.pool.items.len(), 1);
    let inst = eng.pool.items.values().next().unwrap();
    assert_eq!(inst.template_name, "Player");
    assert_eq!(inst.depth, 0);

    let order = build_room_draw_order(&room, &eng.pool.items, &[]);
    assert_eq!(order.len(), 4);
    assert_eq!(order[0].3, RoomDrawItem::RoomLayer(0)); // Bg (-20)
    assert_eq!(order[1].3, RoomDrawItem::RoomLayer(1)); // Decor50 (-5)
    assert_eq!(order[2].3, RoomDrawItem::Instance(inst.id)); // Player (0)
    assert_eq!(order[3].3, RoomDrawItem::RoomLayer(3)); // FrontDecor (10)

    let mut batch = BatchList::new();
    let view = RoomView { cam_x: 0.0, cam_y: 0.0, cam_dir_deg: 0.0, cam_scale: 1.0, center_x: 320.0, center_y: 240.0, base_scale: 1.0 };
    let emitted = push_room_layer_to_batch(&mut batch, &room.layers[1], (room.width as f32, room.height as f32), (640.0, 480.0), &eng.templates, &eng.tilemaps, &eng.costume_metrics, None, view);
    assert_eq!(emitted, 50);
    assert_eq!(batch.triangle_count(), 100); // 50 quads * 2 triangles
    assert_eq!(batch.draw_calls(), 1); // all share same texture key -> 1 draw call!
}

#[test]
fn bytecode_room_goto_restart_missing_and_global_preservation() {
    let mut stage_vars = HashMap::new();
    stage_vars.insert("score".into(), json!(42));
    stage_vars.insert("entered_s2".into(), json!(0));
    stage_vars.insert("seen_room".into(), json!(""));
    stage_vars.insert("seen_w".into(), json!(0));
    stage_vars.insert("seen_h".into(), json!(0));

    let stage = make_sprite("Stage", true, stage_vars, json!({}));
    let door = make_sprite("Door", false, HashMap::new(), json!({
        "h": { "opcode": "event_whenflagclicked", "next": "g", "topLevel": true },
        "g": { "opcode": "room_goto", "parent": "h", "inputs": { "ROOM": [1, [10, "sala_2"]] } }
    }));
    let spawn2 = make_sprite("Spawn2", false, HashMap::new(), json!({
        "c": { "opcode": "event_on_create", "next": "s1", "topLevel": true },
        "s1": { "opcode": "data_setvariableto", "parent": "c", "next": "s2", "fields": { "VARIABLE": ["entered_s2", "v1"] }, "inputs": { "VALUE": [1, [4, "1"]] } },
        "s2": { "opcode": "data_setvariableto", "parent": "s1", "next": "s3", "fields": { "VARIABLE": ["seen_room", "v2"] }, "inputs": { "VALUE": [3, "r_cur", [10, ""]] } },
        "s3": { "opcode": "data_setvariableto", "parent": "s2", "next": "s4", "fields": { "VARIABLE": ["seen_w", "v3"] }, "inputs": { "VALUE": [3, "r_w", [4, "0"]] } },
        "s4": { "opcode": "data_setvariableto", "parent": "s3", "fields": { "VARIABLE": ["seen_h", "v4"] }, "inputs": { "VALUE": [3, "r_h", [4, "0"]] } },
        "r_cur": { "opcode": "room_current", "parent": "s2" },
        "r_w": { "opcode": "room_width", "parent": "s3" },
        "r_h": { "opcode": "room_height", "parent": "s4" }
    }));

    let r1 = RoomDef {
        name: "sala_1".into(),
        width: 640,
        height: 480,
        background_color: None,
        clamp_camera: false,
        layers: vec![
            RoomLayer { name: "M1".into(), depth: -1, visible: true, kind: RoomLayerKind::Tilemap { tilemap: "tm1".into(), offset_x: 0.0, offset_y: 0.0 } },
            RoomLayer { name: "Inst".into(), depth: 0, visible: true, kind: RoomLayerKind::Instances { items: vec![RoomInstanceDef { object: "Door".into(), x: 10.0, y: 20.0, scale_x: None, scale_y: None, rotation: None, visible: None }] } },
        ],
    };
    let r2 = RoomDef {
        name: "sala_2".into(),
        width: 800,
        height: 600,
        background_color: None,
        clamp_camera: false,
        layers: vec![
            RoomLayer { name: "M2".into(), depth: -1, visible: true, kind: RoomLayerKind::Tilemap { tilemap: "tm2".into(), offset_x: 0.0, offset_y: 0.0 } },
            RoomLayer { name: "Inst".into(), depth: 0, visible: true, kind: RoomLayerKind::Instances { items: vec![RoomInstanceDef { object: "Spawn2".into(), x: 50.0, y: 60.0, scale_x: None, scale_y: None, rotation: None, visible: None }] } },
        ],
    };

    let proj = RustiProject {
        name: "RoomFlow".into(),
        root_path: PathBuf::from("."),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: vec![stage, door, spawn2],
        tilemaps: vec![make_tilemap("tm1"), make_tilemap("tm2")],
        rooms_order: vec!["sala_1".into(), "sala_2".into()],
        initial_room: Some("sala_1".into()),
        rooms: vec![r1, r2],
    };
    let mut eng = RustiEngine::from_project(proj);
    // Door script must compile cleanly to bytecode v0.3.7 (no fallback_only).
    assert!(!eng.compiled_program().templates[1].scripts[0].fallback_only);
    // Spawn2 on_create script must also compile cleanly to bytecode v0.3.7.
    assert!(!eng.compiled_program().templates[2].scripts[0].fallback_only);

    assert_eq!(eng.active_room_name(), Some("sala_1"));
    assert_eq!(eng.room_width(), 640.0);
    assert_eq!(eng.room_height(), 480.0);
    assert_eq!(eng.active_tilemap, 0);

    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    assert_eq!(eng.active_room_name(), Some("sala_2"));
    assert_eq!(eng.room_width(), 800.0);
    assert_eq!(eng.room_height(), 600.0);
    assert_eq!(eng.active_tilemap, 1);
    assert_eq!(eng.pool.count_by_template("Door"), 0);
    assert_eq!(eng.pool.count_by_template("Spawn2"), 1);

    let stage_id = eng.stage_id.unwrap();
    assert_eq!(eng.pool.items[&stage_id].variables.get("score"), Some(&json!(42)));
    assert_eq!(eng.pool.items[&stage_id].variables.get("entered_s2"), Some(&json!(1.0)));
    assert_eq!(eng.pool.items[&stage_id].variables.get("seen_room"), Some(&json!("sala_2")));
    assert_eq!(eng.pool.items[&stage_id].variables.get("seen_w"), Some(&json!(800.0)));
    assert_eq!(eng.pool.items[&stage_id].variables.get("seen_h"), Some(&json!(600.0)));

    // Safe ignore for missing room.
    eng.goto_room("no_existe");
    eng.step(1.0 / 60.0);
    assert_eq!(eng.active_room_name(), Some("sala_2"));

    // Restart room recreates Spawn2 at its room definition position and keeps globals.
    let spawn2_id = eng.pool.items.values().find(|i| i.template_name == "Spawn2").unwrap().id;
    eng.pool.items.get_mut(&spawn2_id).unwrap().x = 999.0;
    eng.pool.items.get_mut(&eng.stage_id.unwrap()).unwrap().variables.set_by_name("entered_s2", json!(0));
    eng.restart_room();
    eng.step(1.0 / 60.0);
    let restarted = eng.pool.items.values().find(|i| i.template_name == "Spawn2").unwrap();
    assert_eq!(restarted.x, 50.0);
    assert_eq!(restarted.y, 60.0);
    assert_eq!(eng.pool.items[&eng.stage_id.unwrap()].variables.get("entered_s2"), Some(&json!(1.0)));
    assert_eq!(eng.pool.items[&eng.stage_id.unwrap()].variables.get("score"), Some(&json!(42)));
}

#[test]
fn projects_without_rooms_remain_retrocompatible() {
    let root = temp_dir("legacy");
    std::fs::create_dir_all(root.join("objects/Hero")).unwrap();
    std::fs::write(root.join("project.rusti.json"), r#"{"name":"Legacy","objectsOrder":["Hero"],"settings":{"stageWidth":480,"stageHeight":360}}"#).unwrap();
    std::fs::write(root.join("objects/Hero/object.json"), r#"{"name":"Hero","x":12,"y":34}"#).unwrap();
    std::fs::write(root.join("objects/Hero/blocks.json"), "{}").unwrap();

    let eng = RustiEngine::load_from_folder(&root).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(eng.active_room_name(), None);
    assert_eq!(eng.room_width(), 480.0);
    assert_eq!(eng.room_height(), 360.0);
    assert_eq!(eng.pool.count_by_template("Hero"), 1);
}
