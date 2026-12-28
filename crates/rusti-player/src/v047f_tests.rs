use crate::bytecode::{ExprOp, Op};
use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::{RustiEngine, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn mk_blocks(raw: Value) -> HashMap<String, BlockDef> {
    raw.as_object().unwrap().iter().map(|(id, v)| {
        (id.clone(), BlockDef {
            opcode: v["opcode"].as_str().unwrap().to_string(),
            next: v.get("next").and_then(Value::as_str).map(str::to_string),
            parent: v.get("parent").and_then(Value::as_str).map(str::to_string),
            inputs: v.get("inputs").and_then(Value::as_object).map(|m| m.iter().map(|(k, x)| (k.clone(), x.clone())).collect()).unwrap_or_default(),
            fields: v.get("fields").and_then(Value::as_object).map(|m| m.iter().map(|(k, x)| (k.clone(), x.clone())).collect()).unwrap_or_default(),
            top_level: v.get("topLevel").and_then(Value::as_bool).unwrap_or(false),
            shadow: false,
            collapsed: false,
        })
    }).collect()
}

fn mk_sprite(name: &str, spawn: bool, blocks: Value) -> SpriteDef {
    SpriteDef {
        name: name.to_string(), is_stage: false, folder: String::new(), spawn_on_start: spawn,
        tags: Vec::new(), hitbox: HitboxConfig::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 0,
        current_costume: 0, rotation_style: "all around".to_string(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: mk_blocks(blocks), nodes: Vec::new(),
    }
}

#[test]
fn v047f_template_index_and_fast_bytecode_ops() {
    assert!(RUSTI_VERSION.starts_with("v0.4.7"));
    let enemy = mk_sprite("Enemy", true, json!({
        "hc": { "opcode": "event_on_create", "next": "sv", "topLevel": true },
        "sv": { "opcode": "data_setvariableto", "parent": "hc", "fields": { "VARIABLE": ["hp", null] }, "inputs": { "VALUE": [1, [4, "42"]] } }
    }));
    let hero = mk_sprite("Hero", true, json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "ms", "topLevel": true },
        "ms": { "opcode": "map_set", "parent": "hat", "next": "sv", "inputs": { "MAP": [1, [10, "m"]], "KEY": [1, [10, "k"]], "VALUE": [2, "jn"] } },
        "jn": { "opcode": "operator_join", "parent": "ms", "inputs": { "STRING1": [1, [10, "hp="]], "STRING2": [2, "ov"] } },
        "ov": { "opcode": "sensing_object_var", "parent": "jn", "inputs": { "NAME": [1, [10, "hp"]], "TARGET": [1, [10, "Enemy"]] } },
        "sv": { "opcode": "instance_set_var", "parent": "ms", "next": "rs", "inputs": { "NAME": [1, [10, "hp"]], "TARGET": [1, [10, "Enemy"]], "VALUE": [1, [4, "99"]] } },
        "rs": { "opcode": "data_setvariableto", "parent": "sv", "next": "ch", "fields": { "VARIABLE": ["tag", null] }, "inputs": { "VALUE": [2, "mg"] } },
        "mg": { "opcode": "map_get", "parent": "rs", "inputs": { "MAP": [1, [10, "m"]], "KEY": [1, [10, "k"]] } },
        "ch": { "opcode": "control_if", "parent": "rs", "inputs": { "CONDITION": [2, "ge"], "SUBSTACK": [2, "ln"] } },
        "ge": { "opcode": "operator_gte", "parent": "ch", "inputs": { "OPERAND1": [2, "ov2"], "OPERAND2": [1, [4, "99"]] } },
        "ov2": { "opcode": "sensing_object_var", "parent": "ge", "inputs": { "NAME": [1, [10, "hp"]], "TARGET": [1, [10, "Enemy"]] } },
        "ln": { "opcode": "data_setvariableto", "parent": "ch", "fields": { "VARIABLE": ["ok", null] }, "inputs": { "VALUE": [2, "lt1"] } },
        "lt1": { "opcode": "operator_letter_of", "parent": "ln", "inputs": { "STRING": [2, "mg2"], "LETTER": [1, [4, "4"]] } },
        "mg2": { "opcode": "map_get", "parent": "lt1", "inputs": { "MAP": [1, [10, "m"]], "KEY": [1, [10, "k"]] } }
    }));
    let mut eng = RustiEngine::from_project(RustiProject {
        name: "TestV047f".to_string(), root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(), extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(),
        objects: vec![enemy, hero], tilemaps: Vec::new(), rooms_order: Vec::new(),
        initial_room: None, rooms: Vec::new(),
    });
    let hs = &eng.compiled.templates[1].scripts[0];
    assert!(hs.ops.iter().all(|o| !matches!(o, Op::FallbackBlock { .. })), "map_set & instance_set_var must be native ops");
    assert!(hs.exprs.iter().all(|e| !matches!(e, ExprOp::FallbackBlock(_))), "join/object_var/map_get/gte/letter_of must be native exprs");
    assert_eq!(eng.find_template_idx("enemy"), Some(0));
    eng.start_green_flag();
    eng.step(1.0 / 30.0);
    assert_eq!(eng.sprites[1].variables.get_by_name("tag"), Some(&json!("hp=42")));
    assert_eq!(eng.sprites[0].variables.get_by_name("hp"), Some(&json!(99.0)));
    assert_eq!(eng.sprites[1].variables.get_by_name("ok"), Some(&json!("4")));
    let eid = eng.sprites[0].instance_id;
    assert_eq!(eng.pool.live_ids_by_template(0), &[eid]);
    assert!(eng.pool.remove(eid).is_some());
    assert!(eng.pool.live_ids_by_template(0).is_empty());
}

