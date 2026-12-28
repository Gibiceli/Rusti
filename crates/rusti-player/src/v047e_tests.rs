use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::{RustiEngine, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn blocks_from_json(raw: Value) -> HashMap<String, BlockDef> {
    let mut out = HashMap::new();
    for (id, v) in raw.as_object().unwrap() {
        out.insert(
            id.clone(),
            BlockDef {
                opcode: v["opcode"].as_str().unwrap().to_string(),
                next: v.get("next").and_then(Value::as_str).map(str::to_string),
                parent: v.get("parent").and_then(Value::as_str).map(str::to_string),
                inputs: v.get("inputs").and_then(Value::as_object).map(|m| m.iter().map(|(k, x)| (k.clone(), x.clone())).collect()).unwrap_or_default(),
                fields: v.get("fields").and_then(Value::as_object).map(|m| m.iter().map(|(k, x)| (k.clone(), x.clone())).collect()).unwrap_or_default(),
                top_level: v.get("topLevel").and_then(Value::as_bool).unwrap_or(false),
                shadow: false,
                collapsed: false,
            },
        );
    }
    out
}

fn sprite_def(name: &str, spawn: bool, blocks: Value) -> SpriteDef {
    SpriteDef {
        name: name.to_string(),
        is_stage: false,
        folder: String::new(),
        spawn_on_start: spawn,
        tags: Vec::new(),
        hitbox: HitboxConfig::default(),
        hitboxes: Vec::new(),
        x: 0.0,
        y: 0.0,
        size: 100.0,
        direction: 90.0,
        visible: true,
        layer_order: 0,
        current_costume: 0,
        rotation_style: "all around".to_string(),
        variables: HashMap::new(),
        costumes: Vec::new(),
        animations: Vec::new(),
        rml_sprite: None,
        category_defs: Vec::new(),
        blocks: blocks_from_json(blocks),
        nodes: Vec::new(),
    }
}

#[test]
fn v047e_deferred_create_applies_pending_vars_and_attrs_after_on_create() {
    assert!(RUSTI_VERSION.starts_with("v0.4.7"));
    let spawner = sprite_def("Spawner", true, json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "c1", "topLevel": true },
        "c1": { "opcode": "instance_create", "parent": "hat", "next": "sv", "inputs": { "OBJECT": [1, [10, "Dummy"]], "X": [1, [4, "10"]], "Y": [1, [4, "20"]] } },
        "last": { "opcode": "instance_last_created", "parent": "sv" },
        "sv": { "opcode": "instance_set_var", "parent": "c1", "next": "sa", "inputs": { "NAME": [1, [10, "role"]], "TARGET": [2, "last"], "VALUE": [1, [10, "fg"]] } },
        "last2": { "opcode": "instance_last_created", "parent": "sa" },
        "sa": { "opcode": "instance_set_attr", "parent": "sv", "inputs": { "ATTR": [1, [10, "depth"]], "TARGET": [2, "last2"], "VALUE": [1, [4, "-45"]] } }
    }));
    let dummy = sprite_def("Dummy", false, json!({
        "hc": { "opcode": "event_on_create", "next": "init", "topLevel": true },
        "init": { "opcode": "data_setvariableto", "parent": "hc", "fields": { "VARIABLE": ["role", null] }, "inputs": { "VALUE": [1, [10, "bg"]] } }
    }));
    let mut eng = RustiEngine::from_project(RustiProject {
        name: "TestV047e".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: vec![spawner, dummy],
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    });
    eng.start_green_flag();
    eng.step(1.0 / 30.0);
    let d = eng.sprites.iter().find(|s| s.name == "Dummy").expect("Dummy spawned");
    assert_eq!(d.variables.get_by_name("role"), Some(&json!("fg")), "pending var must override Create_0 default");
    assert_eq!(d.layer_order, -45);
    assert_eq!(eng.eval_instance_count_any("Dummy"), 1);
    let nth = eng.eval_instance_nth_id("Dummy", 1.0);
    assert_eq!(nth, d.instance_id);
}

#[test]
fn v047e_bytecode_while_break_continue_executes_natively() {
    let hero = sprite_def("Hero", true, json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "aao", "topLevel": true },
        "aao": { "opcode": "control_all_at_once", "parent": "hat", "inputs": { "SUBSTACK": [2, "s0"] } },
        "s0": { "opcode": "data_setvariableto", "parent": "aao", "next": "wh", "fields": { "VARIABLE": ["i", null] }, "inputs": { "VALUE": [1, [4, "0"]] } },
        "wh": { "opcode": "control_while", "parent": "s0", "inputs": { "CONDITION": [2, "lt"], "SUBSTACK": [2, "inc"] } },
        "lt": { "opcode": "operator_lt", "parent": "wh", "inputs": { "OPERAND1": [3, [12, "i"]], "OPERAND2": [1, [4, "10"]] } },
        "inc": { "opcode": "data_changevariableby", "parent": "wh", "next": "iff", "fields": { "VARIABLE": ["i", null] }, "inputs": { "VALUE": [1, [4, "1"]] } },
        "iff": { "opcode": "control_if", "parent": "inc", "inputs": { "CONDITION": [2, "eq"], "SUBSTACK": [2, "brk"] } },
        "eq": { "opcode": "operator_equals", "parent": "iff", "inputs": { "OPERAND1": [3, [12, "i"]], "OPERAND2": [1, [4, "6"]] } },
        "brk": { "opcode": "control_break", "parent": "iff" }
    }));
    let mut eng = RustiEngine::from_project(RustiProject {
        name: "TestBcWhile".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: vec![hero],
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    });
    assert!(!eng.compiled.templates[0].scripts[0].fallback_only, "while+break must compile to native bytecode");
    eng.start_green_flag();
    eng.step(1.0 / 30.0);
    assert_eq!(eng.sprites[0].variables.get_by_name("i"), Some(&json!(6.0)));
}

