//! Tests for v0.4.10c: `BlendMode::Multiply`/`Screen` and `sprite_fx` shader state/batching.

use crate::costume_metrics::CostumeMetrics;
use crate::draw_2d::BlendMode;
use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::renderer_batch::{BatchList, BatchTextureKey};
use crate::sprite_fx::{pack_sprite_fx_draw, parse_mask_mode, parse_wiggle_mode, quad_uv_bounds, SpriteFxMode};
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;

fn make_blocks(raw: Value) -> HashMap<String, BlockDef> {
    raw.as_object().unwrap().iter().map(|(id, v)| (id.clone(), BlockDef {
        opcode: v["opcode"].as_str().unwrap().into(),
        next: v.get("next").and_then(Value::as_str).map(String::from),
        parent: v.get("parent").and_then(Value::as_str).map(String::from),
        inputs: v.get("inputs").and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default(),
        fields: v.get("fields").and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default(),
        top_level: v.get("topLevel").and_then(Value::as_bool).unwrap_or(false),
        shadow: false, collapsed: false,
    })).collect()
}

fn make_sprite(name: &str, blocks: Value) -> SpriteDef {
    SpriteDef {
        name: name.into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: vec![], hitbox: HitboxConfig::default(), hitboxes: vec![],
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(),
        costumes: vec![], animations: vec![], rml_sprite: None, category_defs: vec![],
        blocks: make_blocks(blocks), nodes: vec![],
    }
}

fn make_engine(objs: Vec<SpriteDef>) -> RustiEngine {
    RustiEngine::from_project(RustiProject {
        name: "V0410c".into(), root_path: std::env::temp_dir(), settings: ProjectSettings::default(),
        extensions: vec!["sprite_fx".into()], events: vec![], sounds: vec![], objects: objs,
        tilemaps: vec![], rooms_order: vec![], initial_room: None, rooms: vec![],
    })
}

#[test]
fn blend_mode_multiply_and_screen_parse_and_roundtrip() {
    assert_eq!(BlendMode::parse("multiply"), Some(BlendMode::Multiply));
    assert_eq!(BlendMode::parse("multiplicar"), Some(BlendMode::Multiply));
    assert_eq!(BlendMode::parse("SCREEN"), Some(BlendMode::Screen));
    assert_eq!(BlendMode::parse("trama"), Some(BlendMode::Screen));
    assert_eq!(BlendMode::Multiply.as_str(), "multiply");
    assert_eq!(BlendMode::Screen.as_str(), "screen");
    assert_eq!(parse_wiggle_mode("flag"), 4);
    assert_eq!(parse_mask_mode("angle"), 4);
}

#[test]
fn sprite_fx_rim_light_preserves_adjust_color_and_clears() {
    let sp = make_sprite("Hero", json!({
        "h": { "opcode": "event_whenflagclicked", "next": "ac", "topLevel": true },
        "ac": { "opcode": "fx_set_adjust_color", "next": "rl", "parent": "h", "inputs": { "BRIGHTNESS": [1, [4, "12"]], "HUE": [1, [4, "-15"]], "CONTRAST": [1, [4, "25"]], "SATURATION": [1, [4, "10"]] } },
        "rl": { "opcode": "fx_set_rim_light", "next": "q", "parent": "ac", "inputs": { "COLOR": [1, [9, "#ff8000"]], "ANGLE": [1, [4, "135"]], "DISTANCE": [1, [4, "8"]], "STRENGTH": [1, [4, "0.9"]], "THRESHOLD": [1, [4, "0.2"]] } },
        "q": { "opcode": "data_setvariableto", "parent": "rl", "fields": { "VARIABLE": ["has", "has"] }, "inputs": { "VALUE": [2, "hq"] } },
        "hq": { "opcode": "fx_has_effect", "parent": "q" }
    }));
    let mut eng = make_engine(vec![sp]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    let id = eng.pool.sorted_ids()[0];
    assert_eq!(eng.get_variable(id, "has"), json!(true));
    let fx = eng.pool.items[&id].fx.as_ref().unwrap();
    match &fx.mode {
        SpriteFxMode::RimLight { angle_deg, distance, strength, threshold, brightness, hue, contrast, saturation, .. } => {
            assert!((*angle_deg - 135.0).abs() < 1e-3 && (*distance - 8.0).abs() < 1e-3);
            assert!((*strength - 0.9).abs() < 1e-3 && (*threshold - 0.2).abs() < 1e-3);
            assert!((*brightness - 12.0).abs() < 1e-3 && (*hue + 15.0).abs() < 1e-3);
            assert!((*contrast - 25.0).abs() < 1e-3 && (*saturation - 10.0).abs() < 1e-3);
        }
        other => panic!("Esperado RimLight, obtenido {:?}", other),
    }
    let packed = pack_sprite_fx_draw(fx, [0.25, 0.5, 0.75, 1.0]);
    assert_eq!(packed.mode_id, 2);
    assert_eq!(packed.frame_bounds, [0.25, 0.5, 0.75, 1.0]);

    assert!(eng.try_exec_extension_command(id, "fx_clear", &HashMap::new()));
    assert!(eng.pool.items[&id].fx.is_none());
}

#[test]
fn sprite_fx_isolates_fx_batch_without_breaking_normal_batching() {
    let mut eng = make_engine(vec![make_sprite("A", json!({})), make_sprite("B", json!({})), make_sprite("C", json!({}))]);
    let ids = eng.pool.sorted_ids();
    // Give only middle sprite B an outline shader.
    eng.try_exec_extension_command(ids[1], "fx_set_outline", &HashMap::from([("COLOR".into(), json!([1, [9, "#00ff00"]])), ("SIZE".into(), json!([1, [4, "3"]]))]));
    let metrics = CostumeMetrics { tex_w: 64.0, tex_h: 64.0, world_w: 64.0, world_h: 64.0, pivot_x: 32.0, pivot_y: 32.0, has_texture: true, has_nine_slice: false };
    let mut batch = BatchList::new();
    // Force same texture key on two normal sprites + one fx sprite in between.
    batch.push_quad(BatchTextureKey::Sprite(0, 0), BlendMode::Normal, [(0.0, 0.0, 0.0, 0.0), (10.0, 0.0, 1.0, 0.0), (10.0, 10.0, 1.0, 1.0), (0.0, 10.0, 0.0, 1.0)], [1.0; 3], 1.0, [0.0; 3], 0.0);
    batch.push_quad(BatchTextureKey::Sprite(0, 0), BlendMode::Normal, [(20.0, 0.0, 0.0, 0.0), (30.0, 0.0, 1.0, 0.0), (30.0, 10.0, 1.0, 1.0), (20.0, 10.0, 0.0, 1.0)], [1.0; 3], 1.0, [0.0; 3], 0.0);
    assert_eq!(batch.draw_calls(), 1, "sprites normales contiguos deben ir en 1 Draw Call");
    assert!(batch.push_costumed_instance_quad(&eng.pool.items[&ids[1]], &metrics, 50.0, 50.0, 0.0, false, 1.0, 1.0));
    assert_eq!(batch.draw_calls(), 2);
    assert_eq!(batch.batches[1].fx_idx, Some(0));
    assert_eq!(batch.fx_items.len(), 1);

    let quad = [(0.0, 0.0, 0.2, 0.3), (1.0, 0.0, 0.6, 0.3), (1.0, 1.0, 0.6, 0.9), (0.0, 1.0, 0.2, 0.9)];
    assert_eq!(quad_uv_bounds(&quad), [0.2, 0.3, 0.6, 0.9]);
}
