use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::{RustiEngine, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn make_engine(blocks_json: Value) -> RustiEngine {
    let blocks = blocks_json
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, val)| {
            let map_obj = |k: &str| {
                val.get(k)
                    .and_then(|v| v.as_object())
                    .map(|m| m.iter().map(|(a, b)| (a.clone(), b.clone())).collect())
                    .unwrap_or_default()
            };
            let def = BlockDef {
                opcode: val["opcode"].as_str().unwrap().to_string(),
                next: val.get("next").and_then(|v| v.as_str()).map(str::to_string),
                parent: val.get("parent").and_then(|v| v.as_str()).map(str::to_string),
                inputs: map_obj("inputs"),
                fields: map_obj("fields"),
                top_level: val.get("topLevel").and_then(|v| v.as_bool()).unwrap_or(false),
                shadow: false,
                collapsed: false,
            };
            (id.clone(), def)
        })
        .collect();

    let sprite = SpriteDef {
        name: "Hero".to_string(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: HitboxConfig::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".to_string(),
        variables: HashMap::new(), costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(), blocks, nodes: Vec::new(),
    };
    RustiEngine::from_project(RustiProject {
        name: "TestV026".to_string(), root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(), extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(),
        objects: vec![sprite], tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

fn run_once(blocks: Value) -> RustiEngine {
    let mut eng = make_engine(blocks);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    eng
}

#[test]
fn version_is_v02() {
    assert!(RUSTI_VERSION.starts_with("v0."));
}

#[test]
fn definition_does_not_auto_execute_on_green_flag() {
    let eng = run_once(json!({
        "def": { "opcode": "procedures_definition", "topLevel": true, "next": "s1", "fields": { "PROCCODE": ["no_auto"] } },
        "s1": { "opcode": "data_setvariableto", "parent": "def", "fields": { "VARIABLE": ["ran"] }, "inputs": { "VALUE": [1, [10, "si"]] } }
    }));
    assert!(!eng.sprites[0].variables.contains_key("ran"));
}

#[test]
fn single_and_multi_param_calls_with_types_and_prototype() {
    let eng = run_once(json!({
        "def1": { "opcode": "procedures_definition", "topLevel": true, "next": "d1_set", "fields": { "PROCCODE": ["duplicar"], "ARGUMENTNAMES": [["n"]], "ARGUMENTIDS": [["arg_n"]] } },
        "d1_set": { "opcode": "data_setvariableto", "parent": "def1", "fields": { "VARIABLE": ["doble"] }, "inputs": { "VALUE": [3, "d1_mul", [4, "0"]] } },
        "d1_mul": { "opcode": "operator_multiply", "parent": "d1_set", "inputs": { "NUM1": [3, "d1_arg", [4, "0"]], "NUM2": [1, [4, "2"]] } },
        "d1_arg": { "opcode": "argument_reporter_string_number", "parent": "d1_mul", "fields": { "VALUE": ["n"] } },

        "def2": { "opcode": "procedures_definition", "topLevel": true, "next": "d2_if", "inputs": { "custom_block": [1, "proto2"] } },
        "proto2": { "opcode": "procedures_prototype", "parent": "def2", "fields": { "PROCCODE": ["aplicar %s %n %b"], "ARGUMENTNAMES": [["msg", "pts", "activo"]], "ARGUMENTIDS": [["a_msg", "a_pts", "a_act"]] } },
        "d2_if": { "opcode": "control_if", "parent": "def2", "inputs": { "CONDITION": [2, "d2_b"], "SUBSTACK": [2, "d2_setm"] } },
        "d2_b": { "opcode": "argument_reporter_boolean", "parent": "d2_if", "fields": { "VALUE": ["activo"] } },
        "d2_setm": { "opcode": "data_setvariableto", "parent": "d2_if", "next": "d2_setp", "fields": { "VARIABLE": ["saludo"] }, "inputs": { "VALUE": [3, "d2_msg", [10, ""]] } },
        "d2_msg": { "opcode": "argument_reporter_string_number", "parent": "d2_setm", "fields": { "VALUE": ["msg"] } },
        "d2_setp": { "opcode": "data_setvariableto", "parent": "d2_setm", "fields": { "VARIABLE": ["puntos"] }, "inputs": { "VALUE": [3, "d2_pts", [4, "0"]] } },
        "d2_pts": { "opcode": "argument_reporter_string_number", "parent": "d2_setp", "fields": { "VALUE": ["a_pts"] } },

        "hat": { "opcode": "event_whenflagclicked", "topLevel": true, "next": "c1" },
        "c1": { "opcode": "procedures_call", "parent": "hat", "next": "c2", "fields": { "PROCCODE": ["duplicar"] }, "inputs": { "arg_n": [1, [4, "7"]] } },
        "c2": { "opcode": "procedures_call", "parent": "c1", "fields": { "PROCCODE": ["aplicar %s %n %b"] }, "inputs": { "a_msg": [1, [10, "Hola"]], "a_pts": [1, [4, "25"]], "a_act": [1, [10, "true"]] } }
    }));
    let vars = &eng.sprites[0].variables;
    assert_eq!(vars["doble"], json!(14.0));
    assert_eq!(vars["saludo"], json!("Hola"));
    assert_eq!(vars["puntos"], json!("25"));
}

#[test]
fn local_scope_isolation_between_parent_child_and_globals() {
    let eng = run_once(json!({
        "def_child": { "opcode": "procedures_definition", "topLevel": true, "next": "ch_save", "fields": { "PROCCODE": ["hijo"], "ARGUMENTNAMES": [["x"]] } },
        "ch_save": { "opcode": "data_setvariableto", "parent": "def_child", "next": "ch_ret", "fields": { "VARIABLE": ["hijo_vio"] }, "inputs": { "VALUE": [3, "ch_x", [4, "0"]] } },
        "ch_x": { "opcode": "argument_reporter_string_number", "parent": "ch_save", "fields": { "VALUE": ["x"] } },
        "ch_ret": { "opcode": "procedures_return", "parent": "ch_save", "inputs": { "VALUE": [1, [4, "99"]] } },

        "def_parent": { "opcode": "procedures_definition", "topLevel": true, "next": "p_before", "fields": { "PROCCODE": ["padre"], "ARGUMENTNAMES": [["x"]] } },
        "p_before": { "opcode": "data_setvariableto", "parent": "def_parent", "next": "p_call", "fields": { "VARIABLE": ["antes"] }, "inputs": { "VALUE": [3, "p_x1", [4, "0"]] } },
        "p_x1": { "opcode": "argument_reporter_string_number", "parent": "p_before", "fields": { "VALUE": ["x"] } },
        "p_call": { "opcode": "procedures_call", "parent": "p_before", "next": "p_after", "fields": { "PROCCODE": ["hijo"] }, "inputs": { "x": [1, [4, "123"]] } },
        "p_after": { "opcode": "data_setvariableto", "parent": "p_call", "fields": { "VARIABLE": ["despues"] }, "inputs": { "VALUE": [3, "p_x2", [4, "0"]] } },
        "p_x2": { "opcode": "argument_reporter_string_number", "parent": "p_after", "fields": { "VALUE": ["x"] } },

        "hat": { "opcode": "event_whenflagclicked", "topLevel": true, "next": "g_set" },
        "g_set": { "opcode": "data_setvariableto", "parent": "hat", "next": "g_call", "fields": { "VARIABLE": ["x"] }, "inputs": { "VALUE": [1, [4, "999"]] } },
        "g_call": { "opcode": "procedures_call", "parent": "g_set", "next": "g_end", "fields": { "PROCCODE": ["padre"] }, "inputs": { "x": [1, [4, "10"]] } },
        "g_end": { "opcode": "data_setvariableto", "parent": "g_call", "fields": { "VARIABLE": ["padre_termino"] }, "inputs": { "VALUE": [1, [10, "ok"]] } }
    }));
    let vars = &eng.sprites[0].variables;
    assert_eq!(vars["antes"], json!("10"));
    assert_eq!(vars["hijo_vio"], json!("123"));
    assert_eq!(vars["despues"], json!("10"));
    assert_eq!(vars["x"], json!("999"));
    assert_eq!(vars["padre_termino"], json!("ok"));
}

#[test]
fn recursive_factorial_returns_120() {
    let eng = run_once(json!({
        "def": { "opcode": "procedures_definition", "topLevel": true, "next": "if_base", "fields": { "PROCCODE": ["factorial"], "ARGUMENTNAMES": [["n"]] } },
        "if_base": { "opcode": "control_if", "parent": "def", "next": "ret_rec", "inputs": { "CONDITION": [2, "cond"], "SUBSTACK": [2, "ret_1"] } },
        "cond": { "opcode": "operator_lte", "parent": "if_base", "inputs": { "OPERAND1": [3, "arg_c", [4, "0"]], "OPERAND2": [1, [4, "1"]] } },
        "arg_c": { "opcode": "argument_reporter_string_number", "parent": "cond", "fields": { "VALUE": ["n"] } },
        "ret_1": { "opcode": "procedures_return", "parent": "if_base", "inputs": { "VALUE": [1, [4, "1"]] } },
        "ret_rec": { "opcode": "procedures_return", "parent": "if_base", "inputs": { "VALUE": [3, "mul", [4, "0"]] } },
        "mul": { "opcode": "operator_multiply", "parent": "ret_rec", "inputs": { "NUM1": [3, "arg_m", [4, "0"]], "NUM2": [3, "rec_call", [4, "1"]] } },
        "arg_m": { "opcode": "argument_reporter_string_number", "parent": "mul", "fields": { "VALUE": ["n"] } },
        "rec_call": { "opcode": "procedures_call", "parent": "mul", "fields": { "PROCCODE": ["factorial"] }, "inputs": { "n": [3, "sub", [4, "0"]] } },
        "sub": { "opcode": "operator_subtract", "parent": "rec_call", "inputs": { "NUM1": [3, "arg_s", [4, "0"]], "NUM2": [1, [4, "1"]] } },
        "arg_s": { "opcode": "argument_reporter_string_number", "parent": "sub", "fields": { "VALUE": ["n"] } },

        "hat": { "opcode": "event_whenflagclicked", "topLevel": true, "next": "set_res" },
        "set_res": { "opcode": "data_setvariableto", "parent": "hat", "fields": { "VARIABLE": ["res"] }, "inputs": { "VALUE": [3, "call5", [4, "0"]] } },
        "call5": { "opcode": "procedures_call", "parent": "set_res", "fields": { "PROCCODE": ["factorial"] }, "inputs": { "n": [1, [4, "5"]] } }
    }));
    assert_eq!(eng.sprites[0].variables["res"], json!(120.0));
}

#[test]
fn infinite_recursion_stops_cleanly_at_safety_cap() {
    let eng = run_once(json!({
        "def_stack": { "opcode": "procedures_definition", "topLevel": true, "next": "inc", "fields": { "PROCCODE": ["boom_stack"] } },
        "inc": { "opcode": "data_changevariableby", "parent": "def_stack", "next": "self_s", "fields": { "VARIABLE": ["depth"] }, "inputs": { "VALUE": [1, [4, "1"]] } },
        "self_s": { "opcode": "procedures_call", "parent": "inc", "fields": { "PROCCODE": ["boom_stack"] } },

        "def_rep": { "opcode": "procedures_definition", "topLevel": true, "next": "ret_r", "fields": { "PROCCODE": ["boom_rep"] } },
        "ret_r": { "opcode": "procedures_return", "parent": "def_rep", "inputs": { "VALUE": [3, "self_r", [4, "0"]] } },
        "self_r": { "opcode": "procedures_call", "parent": "ret_r", "fields": { "PROCCODE": ["boom_rep"] } },

        "hat": { "opcode": "event_whenflagclicked", "topLevel": true, "next": "c_stack" },
        "c_stack": { "opcode": "procedures_call", "parent": "hat", "next": "c_rep", "fields": { "PROCCODE": ["boom_stack"] } },
        "c_rep": { "opcode": "data_setvariableto", "parent": "c_stack", "fields": { "VARIABLE": ["rep_val"] }, "inputs": { "VALUE": [3, "call_r", [4, "0"]] } },
        "call_r": { "opcode": "procedures_call", "parent": "c_rep", "fields": { "PROCCODE": ["boom_rep"] } }
    }));
    assert_eq!(eng.sprites[0].variables["depth"], json!(128.0));
    assert_eq!(eng.sprites[0].variables["rep_val"], Value::Null);
}

#[test]
fn warp_procedure_runs_loop_in_single_tick() {
    let eng = run_once(json!({
        "def": { "opcode": "procedures_definition", "topLevel": true, "next": "rep", "fields": { "PROCCODE": ["rafaga"], "WARP": [true] } },
        "rep": { "opcode": "control_repeat", "parent": "def", "inputs": { "TIMES": [1, [4, "50"]], "SUBSTACK": [2, "inc"] } },
        "inc": { "opcode": "data_changevariableby", "parent": "rep", "fields": { "VARIABLE": ["suma"] }, "inputs": { "VALUE": [1, [4, "1"]] } },
        "hat": { "opcode": "event_whenflagclicked", "topLevel": true, "next": "call" },
        "call": { "opcode": "procedures_call", "parent": "hat", "next": "after", "fields": { "PROCCODE": ["rafaga"] } },
        "after": { "opcode": "data_setvariableto", "parent": "call", "fields": { "VARIABLE": ["listo"] }, "inputs": { "VALUE": [1, [10, "ok"]] } }
    }));
    assert_eq!(eng.sprites[0].variables["suma"], json!(50.0));
    assert_eq!(eng.sprites[0].variables["listo"], json!("ok"));
}

#[test]
fn argument_reporters_outside_procedure_are_safe() {
    let eng = run_once(json!({
        "hat": { "opcode": "event_whenflagclicked", "topLevel": true, "next": "s1" },
        "s1": { "opcode": "data_setvariableto", "parent": "hat", "next": "s2", "fields": { "VARIABLE": ["txt"] }, "inputs": { "VALUE": [3, "a_str", [10, "fallback"]] } },
        "a_str": { "opcode": "argument_reporter_string_number", "parent": "s1", "fields": { "VALUE": ["x"] } },
        "s2": { "opcode": "data_setvariableto", "parent": "s1", "fields": { "VARIABLE": ["flg"] }, "inputs": { "VALUE": [2, "a_bool"] } },
        "a_bool": { "opcode": "argument_reporter_boolean", "parent": "s2", "fields": { "VALUE": ["ok"] } }
    }));
    assert_eq!(eng.sprites[0].variables["txt"], json!(""));
    assert_eq!(eng.sprites[0].variables["flg"], json!(false));
}

#[test]
fn break_inside_procedure_does_not_exit_caller_loop() {
    let eng = run_once(json!({
        "def": { "opcode": "procedures_definition", "topLevel": true, "next": "brk", "fields": { "PROCCODE": ["try_break"] } },
        "brk": { "opcode": "control_break", "parent": "def" },
        "hat": { "opcode": "event_whenflagclicked", "topLevel": true, "next": "aao" },
        "aao": { "opcode": "control_all_at_once", "parent": "hat", "inputs": { "SUBSTACK": [2, "rep"] } },
        "rep": { "opcode": "control_repeat", "parent": "aao", "inputs": { "TIMES": [1, [4, "3"]], "SUBSTACK": [2, "call"] } },
        "call": { "opcode": "procedures_call", "parent": "rep", "next": "inc", "fields": { "PROCCODE": ["try_break"] } },
        "inc": { "opcode": "data_changevariableby", "parent": "call", "fields": { "VARIABLE": ["iters"] }, "inputs": { "VALUE": [1, [4, "1"]] } }
    }));
    assert_eq!(eng.sprites[0].variables["iters"], json!(3.0));
}

#[test]
fn blocks_catalog_declares_myblocks_category_and_opcodes() {
    let catalog: Value = serde_json::from_str(include_str!("../../../assets/blocks_catalog.json")).unwrap();
    let cat = catalog["categories"].as_array().unwrap().iter().find(|c| c["id"] == "myblocks").expect("missing myblocks");
    assert_eq!(cat["name"], "Mis Bloques");
    assert_eq!(cat["color"], "#FF6680");
    assert_eq!(cat["colorSecondary"], "#CC4C63");

    let blocks = catalog["blocks"].as_array().unwrap();
    for op in ["procedures_definition", "procedures_call", "procedures_return", "argument_reporter_string_number", "argument_reporter_boolean"] {
        let found = blocks.iter().find(|b| b["opcode"] == op).unwrap_or_else(|| panic!("missing {}", op));
        assert_eq!(found["category"], "myblocks");
    }
}
