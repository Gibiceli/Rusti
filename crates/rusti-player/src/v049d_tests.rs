use crate::draw_2d::DrawKind;
use crate::project::{self, RustiProject, SpriteDef};
use crate::renderer_batch::{BatchList, BatchTextureKey};
use crate::rml::{parse_rml, serialize_rml};
use crate::rml_bridge::build_from_rml;
use crate::rooms::{RoomDef, RoomLayer, RoomLayerKind};
use crate::vm::RustiEngine;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn write_solid_png(path: &std::path::Path, w: u32, h: u32, rgba: [u8; 4]) {
    let buf = vec![rgba[0], rgba[1], rgba[2], rgba[3]].repeat((w * h) as usize);
    image::save_buffer(path, &buf, w, h, image::ColorType::Rgba8).unwrap();
}

fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("rusti_v049d_{}_{}", tag, n));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn rml_frame_rect_trim_rotated_roundtrip_and_legacy_retrocompat() {
    let old_rml = "rml 1\nsettings {\n    smooth = true\n}\ncategory \"idle\" {\n    fps = 12\n    frame \"frames/a.png\"\n}\n";
    let parsed_old = parse_rml(old_rml).unwrap();
    assert_eq!(parsed_old.categories[0].frames, vec!["frames/a.png"]);
    assert!(parsed_old.categories[0].frame_rect(0).is_none());

    let packed_rml = r#"rml 1
settings {
    smooth = false
    svg_scale = auto
    nine_slice = none
}
category "walk" {
    fps = 24
    loop = loop
    pivot = auto
    hitbox = none
    frame "frames/atlas.png" rect 0 0 64 48 trim -4 -8 72 64 rotated
    frame "frames/atlas.png" rect 66 0 64 48
}
"#;
    let p = parse_rml(packed_rml).unwrap();
    let af0 = p.categories[0].frame_rect(0).unwrap();
    assert_eq!((af0.x, af0.y, af0.w, af0.h, af0.frame_x, af0.frame_y, af0.frame_w, af0.frame_h, af0.rotated),
        (0, 0, 64, 48, -4, -8, Some(72), Some(64), true));
    let p2 = parse_rml(&serialize_rml(&p)).unwrap();
    assert_eq!(p, p2);

    // rml_bridge deduplicates frames sharing atlas.png to 1 single CostumeRef (1 Draw Call!)
    let dir = tmp_dir("bridge");
    let loaded = build_from_rml(&dir, &p);
    assert_eq!(loaded.costumes.len(), 1);
    assert_eq!(loaded.animations[0].frames.len(), 2);
    assert!(matches!(loaded.animations[0].frames[0], crate::animation::AnimFrameRef::Atlas(_)));
    assert_eq!(loaded.category_defs[0].pivot, (36.0, 32.0));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn atlas_xml_runtime_sparrow_rotated_rml_pivot_flip_part_depth_and_unload() {
    let dir = tmp_dir("atlas_rt");
    fs::create_dir_all(dir.join("mods/hero/frames")).unwrap();
    write_solid_png(&dir.join("mods/bf.png"), 128, 64, [255, 64, 64, 255]);
    fs::write(dir.join("mods/bf.xml"), r#"<?xml version="1.0" encoding="utf-8"?>
<TextureAtlas imagePath="bf.png">
  <SubTexture name="idle0000" x="0" y="0" width="32" height="48" frameX="-4" frameY="-2" frameWidth="40" frameHeight="52" rotated="true" />
  <SubTexture name="idle0001" x="34" y="0" width="32" height="48" />
  <SubTexture name="sing0000" x="68" y="0" width="32" height="48" />
</TextureAtlas>"#).unwrap();

    write_solid_png(&dir.join("mods/hero/frames/sheet.png"), 64, 32, [64, 200, 255, 255]);
    fs::write(dir.join("mods/hero/sprite.rml"), r#"rml 1
settings {
    smooth = true
}
category "run" {
    fps = 12
    pivot = 16, 32
    frame "frames/sheet.png" rect 0 0 32 32
    frame "frames/sheet.png" rect 32 0 32 32
}
"#).unwrap();

    let sp = SpriteDef {
        name: "Draw".into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: Default::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 5,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: project::parse_blocks(&json!({
            "h": { "opcode": "event_whenflagclicked", "next": "l1", "topLevel": true },
            "l1": { "opcode": "atlas_load", "next": "l2", "parent": "h", "inputs": {
                "KEY": [1, [10, "bf"]], "PNG_PATH": [1, [10, "mods/bf.png"]], "XML_PATH": [1, [10, "mods/bf.xml"]]
            } },
            "l2": { "opcode": "atlas_load_rml", "next": "d1", "parent": "l1", "inputs": {
                "KEY": [1, [10, "rml_hero"]], "RML_PATH": [1, [10, "mods/hero/sprite.rml"]]
            } },
            "d1": { "opcode": "atlas_draw", "next": "d2", "parent": "l2", "inputs": {
                "KEY": [1, [10, "bf"]], "PREFIX": [1, [10, "idle"]], "FRAME": [1, [4, "0"]],
                "X": [1, [4, "10"]], "Y": [1, [4, "0"]], "SX": [1, [4, "-1"]], "SY": [1, [4, "1"]],
                "ROT": [1, [4, "0"]], "PX": [1, [4, "0.5"]], "PY": [1, [4, "1"]], "ALPHA": [1, [4, "100"]]
            } },
            "d2": { "opcode": "atlas_draw_part", "next": "v1", "parent": "d1", "inputs": {
                "KEY": [1, [10, "rml_hero"]], "PREFIX": [1, [10, "run"]], "FRAME": [1, [4, "1"]],
                "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "32"]], "H": [1, [4, "32"]],
                "TOP_PCT": [1, [4, "25"]], "BOT_PCT": [1, [4, "75"]], "ALPHA": [1, [4, "80"]]
            } },
            "v1": { "opcode": "data_setvariableto", "next": "v2", "parent": "d2", "fields": { "VARIABLE": ["names", "names"] }, "inputs": { "VALUE": [2, "rn"] } },
            "rn": { "opcode": "atlas_anim_names", "parent": "v1", "inputs": { "KEY": [1, [10, "bf"]], "SEP": [1, [10, ","]] } },
            "v2": { "opcode": "data_setvariableto", "next": "v3", "parent": "v1", "fields": { "VARIABLE": ["fc", "fc"] }, "inputs": { "VALUE": [2, "rfc"] } },
            "rfc": { "opcode": "atlas_frame_count", "parent": "v2", "inputs": { "KEY": [1, [10, "bf"]], "PREFIX": [1, [10, "idle"]] } },
            "v3": { "opcode": "data_setvariableto", "parent": "v2", "fields": { "VARIABLE": ["ok", "ok"] }, "inputs": { "VALUE": [2, "rok"] } },
            "rok": { "opcode": "atlas_is_loaded", "parent": "v3", "inputs": { "KEY": [1, [10, "rml_hero"]] } }
        })), nodes: Vec::new(),
    };
    let room = RoomDef {
        name: "Stage1".into(), width: 640, height: 360, background_color: None, clamp_camera: false,
        layers: vec![
            RoomLayer { name: "Bg".into(), depth: -10, visible: true, kind: RoomLayerKind::Background { color: Some([10, 10, 20, 255]), image: None, parallax_x: 1.0, parallax_y: 1.0, tile_x: false, tile_y: false, offset_x: 0.0, offset_y: 0.0 } },
            RoomLayer { name: "Inst".into(), depth: 0, visible: true, kind: RoomLayerKind::Instances { items: vec![crate::rooms::RoomInstanceDef { object: "Draw".into(), x: 0.0, y: 0.0, scale_x: None, scale_y: None, rotation: None, visible: None }] } },
        ],
    };
    let mut eng = RustiEngine::from_project(RustiProject {
        name: "V049dTest".into(), root_path: dir.clone(), settings: Default::default(),
        extensions: vec!["atlas_xml".into()], events: Vec::new(), sounds: Vec::new(),
        objects: vec![sp], tilemaps: Vec::new(), rooms_order: vec!["Stage1".into()],
        initial_room: Some("Stage1".into()), rooms: vec![room],
    });
    eng.start_green_flag();
    for ct in &eng.compiled.templates { for sc in &ct.scripts { assert!(!sc.fallback_only); } }
    eng.step(1.0 / 60.0);

    assert_eq!(eng.sprites[0].variables["names"], json!("idle,sing"));
    assert_eq!(eng.sprites[0].variables["fc"], json!(2));
    assert_eq!(eng.sprites[0].variables["ok"], json!(true));
    assert_eq!(eng.draw_queue.len(), 2);
    assert!(matches!(eng.draw_queue.commands()[0].kind, DrawKind::ExternalAtlasQuad { .. }));

    // Verify flip SX < 0 reverses horizontal UVs/corners properly around pivot (0.5, 1.0)
    let (_, q_pos) = eng.atlases.build_draw_quad("bf", "idle", 0, 10.0, 0.0, 1.0, 1.0, 0.0, 0.5, 1.0).unwrap();
    let (_, q_neg) = eng.atlases.build_draw_quad("bf", "idle", 0, 10.0, 0.0, -1.0, 1.0, 0.0, 0.5, 1.0).unwrap();
    assert!((q_pos[0].0 - 10.0) * (q_neg[0].0 - 10.0) < 0.0, "SX < 0 debe invertir X respecto al pivote");

    // Verify BatchTextureKey::ExternalAtlas batching in World & Room order
    let mut batch = BatchList::new();
    let q = q_pos;
    batch.push_quad(BatchTextureKey::ExternalAtlas("bf".into()), crate::draw_2d::BlendMode::Normal, q, [1.0; 3], 1.0, [0.0; 3], 0.0);
    batch.push_quad(BatchTextureKey::ExternalAtlas("bf".into()), crate::draw_2d::BlendMode::Normal, q, [1.0; 3], 1.0, [0.0; 3], 0.0);
    assert_eq!(batch.draw_calls(), 1, "2 frames del mismo atlas = 1 solo Draw Call");

    let room_order = crate::room_render::build_room_draw_order(&eng.project.rooms[0], &eng.pool.items, eng.draw_queue.commands());
    assert!(room_order.len() >= 3);

    // Unload frees image & queues GL deletion
    eng.atlases.unload("bf");
    assert!(!eng.atlases.is_loaded("bf"));
    assert!(!eng.atlases.take_pending_gl_free().is_empty());
    eng.reset();
    assert!(!eng.atlases.is_loaded("rml_hero"));
    let _ = fs::remove_dir_all(&dir);
}
