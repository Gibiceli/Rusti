use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn make_engine(vars: HashMap<String, Value>, blocks_json: Value) -> RustiEngine {
    let mut blocks = HashMap::new();
    for (id, val) in blocks_json.as_object().unwrap() {
        let opcode = val["opcode"].as_str().unwrap().to_string();
        let next = val.get("next").and_then(|v| v.as_str()).map(String::from);
        let parent = val.get("parent").and_then(|v| v.as_str()).map(String::from);
        let inputs = val
            .get("inputs")
            .and_then(|v| v.as_object())
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        let fields = val
            .get("fields")
            .and_then(|v| v.as_object())
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        let top_level = val.get("topLevel").and_then(|v| v.as_bool()).unwrap_or(false);
        blocks.insert(
            id.clone(),
            BlockDef {
                opcode,
                next,
                parent,
                inputs,
                fields,
                top_level,
                shadow: false,
                collapsed: false,
            },
        );
    }

    let sprite = SpriteDef {
        name: "Tester".to_string(),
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
        variables: vars,
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks,
        nodes: Vec::new(),
    };

    RustiEngine::from_project(RustiProject {
        name: "TestV022b".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: vec![sprite],
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    })
}

#[test]
fn if_else_if_else_picks_first_middle_and_else_branches() {
    let run_case = |x_val: f32| -> String {
        let vars = HashMap::from([("x".into(), json!(x_val)), ("res".into(), json!(""))]);
        let blocks = json!({
            "hat": { "opcode": "event_whenflagclicked", "next": "ie", "topLevel": true },
            "ie": {
                "opcode": "control_if_else_if", "parent": "hat",
                "inputs": {
                    "CONDITION": [2, "c0"], "SUBSTACK": [2, "s0"],
                    "CONDITION_1": [2, "c1"], "SUBSTACK_1": [2, "s1"],
                    "CONDITION_2": [2, "c2"], "SUBSTACK_2": [2, "s2"],
                    "SUBSTACK_ELSE": [2, "se"]
                }
            },
            "c0": { "opcode": "operator_equals", "parent": "ie", "inputs": { "OPERAND1": [3, [12, "x"]], "OPERAND2": [1, [4, "1"]] } },
            "c1": { "opcode": "operator_equals", "parent": "ie", "inputs": { "OPERAND1": [3, [12, "x"]], "OPERAND2": [1, [4, "2"]] } },
            "c2": { "opcode": "operator_equals", "parent": "ie", "inputs": { "OPERAND1": [3, [12, "x"]], "OPERAND2": [1, [4, "3"]] } },
            "s0": { "opcode": "data_setvariableto", "parent": "ie", "fields": { "VARIABLE": ["res", null] }, "inputs": { "VALUE": [1, [10, "first"]] } },
            "s1": { "opcode": "data_setvariableto", "parent": "ie", "fields": { "VARIABLE": ["res", null] }, "inputs": { "VALUE": [1, [10, "second"]] } },
            "s2": { "opcode": "data_setvariableto", "parent": "ie", "fields": { "VARIABLE": ["res", null] }, "inputs": { "VALUE": [1, [10, "third"]] } },
            "se": { "opcode": "data_setvariableto", "parent": "ie", "fields": { "VARIABLE": ["res", null] }, "inputs": { "VALUE": [1, [10, "else"]] } }
        });
        let mut eng = make_engine(vars, blocks);
        eng.start_green_flag();
        eng.step(1.0 / 60.0);
        eng.sprites[0].variables["res"].as_str().unwrap().to_string()
    };
    assert_eq!(run_case(1.0), "first");
    assert_eq!(run_case(2.0), "second");
    assert_eq!(run_case(3.0), "third");
    assert_eq!(run_case(9.0), "else");
}

#[test]
fn switch_matches_case_default_and_respects_break_without_fallthrough() {
    let run_switch = |val: &str| -> (String, f32) {
        let vars = HashMap::from([("v".into(), json!(val)), ("out".into(), json!("")), ("after".into(), json!(0))]);
        let blocks = json!({
            "hat": { "opcode": "event_whenflagclicked", "next": "sw", "topLevel": true },
            "sw": {
                "opcode": "control_switch", "parent": "hat", "next": "fin",
                "inputs": {
                    "VALUE": [3, [12, "v"]],
                    "CASE_1": [1, [10, "a"]], "SUBSTACK_1": [2, "c1_a"],
                    "CASE_2": [1, [10, "b"]], "SUBSTACK_2": [2, "c2"],
                    "SUBSTACK_DEFAULT": [2, "def"]
                }
            },
            "c1_a": { "opcode": "data_setvariableto", "parent": "sw", "next": "c1_brk", "fields": { "VARIABLE": ["out", null] }, "inputs": { "VALUE": [1, [10, "case_a"]] } },
            "c1_brk": { "opcode": "control_break", "parent": "c1_a", "next": "c1_skip" },
            "c1_skip": { "opcode": "data_setvariableto", "parent": "c1_brk", "fields": { "VARIABLE": ["out", null] }, "inputs": { "VALUE": [1, [10, "should_not_run"]] } },
            "c2": { "opcode": "data_setvariableto", "parent": "sw", "fields": { "VARIABLE": ["out", null] }, "inputs": { "VALUE": [1, [10, "case_b"]] } },
            "def": { "opcode": "data_setvariableto", "parent": "sw", "fields": { "VARIABLE": ["out", null] }, "inputs": { "VALUE": [1, [10, "default"]] } },
            "fin": { "opcode": "data_setvariableto", "parent": "sw", "fields": { "VARIABLE": ["after", null] }, "inputs": { "VALUE": [1, [4, "1"]] } }
        });
        let mut eng = make_engine(vars, blocks);
        eng.start_green_flag();
        for _ in 0..4 { eng.step(1.0 / 60.0); }
        (
            eng.sprites[0].variables["out"].as_str().unwrap().to_string(),
            crate::vm_helpers::val_to_f32(&eng.sprites[0].variables["after"], 0.0),
        )
    };
    assert_eq!(run_switch("a"), ("case_a".to_string(), 1.0));
    assert_eq!(run_switch("b"), ("case_b".to_string(), 1.0));
    assert_eq!(run_switch("z"), ("default".to_string(), 1.0));
}

#[test]
fn for_loop_positive_negative_and_nested_local_scope() {
    // Variable externa `i` = 999 no debe ser pisada por for externo `i` ni por for interno `i`.
    let vars = HashMap::from([
        ("i".into(), json!(999)),
        ("sum_outer".into(), json!(0)),
        ("sum_inner".into(), json!(0)),
        ("sum_neg".into(), json!(0)),
    ]);
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "aao", "topLevel": true },
        "aao": { "opcode": "control_all_at_once", "parent": "hat", "inputs": { "SUBSTACK": [2, "f_out"] } },
        "f_out": {
            "opcode": "control_for", "parent": "aao", "next": "f_neg",
            "inputs": { "VAR": [1, [10, "i"]], "FROM": [1, [4, "1"]], "TO": [1, [4, "3"]], "SUBSTACK": [2, "f_in"] }
        },
        "f_in": {
            "opcode": "control_for", "parent": "f_out", "next": "add_out",
            "inputs": { "VAR": [1, [10, "i"]], "FROM": [1, [4, "10"]], "TO": [1, [4, "11"]], "SUBSTACK": [2, "add_in"] }
        },
        "add_in": {
            "opcode": "data_changevariableby", "parent": "f_in",
            "fields": { "VARIABLE": ["sum_inner", null] },
            "inputs": { "VALUE": [3, [12, "i"]] }
        },
        "add_out": {
            "opcode": "data_changevariableby", "parent": "f_in",
            "fields": { "VARIABLE": ["sum_outer", null] },
            "inputs": { "VALUE": [3, [12, "i"]] }
        },
        "f_neg": {
            "opcode": "control_for", "parent": "f_out",
            "inputs": { "VAR": [1, [10, "k"]], "FROM": [1, [4, "3"]], "TO": [1, [4, "1"]], "SUBSTACK": [2, "add_neg"] }
        },
        "add_neg": {
            "opcode": "data_changevariableby", "parent": "f_neg",
            "fields": { "VARIABLE": ["sum_neg", null] },
            "inputs": { "VALUE": [3, [12, "k"]] }
        }
    });
    let mut eng = make_engine(vars, blocks);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let v = &eng.sprites[0].variables;
    assert_eq!(v["i"].as_f64().unwrap(), 999.0, "external i must remain untouched");
    assert_eq!(v["sum_outer"].as_f64().unwrap(), 6.0, "1 + 2 + 3 = 6");
    assert_eq!(v["sum_inner"].as_f64().unwrap(), 63.0, "3 * (10 + 11) = 63");
    assert_eq!(v["sum_neg"].as_f64().unwrap(), 6.0, "3 + 2 + 1 = 6");
}

#[test]
fn break_and_continue_affect_only_innermost_loop_in_for_and_while() {
    let vars = HashMap::from([
        ("outer_count".into(), json!(0)),
        ("inner_sum".into(), json!(0)),
        ("while_sum".into(), json!(0)),
        ("w".into(), json!(0)),
    ]);
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "aao", "topLevel": true },
        "aao": { "opcode": "control_all_at_once", "parent": "hat", "inputs": { "SUBSTACK": [2, "fo"] } },
        "fo": {
            "opcode": "control_for", "parent": "aao", "next": "wh",
            "inputs": { "VAR": [1, [10, "o"]], "FROM": [1, [4, "1"]], "TO": [1, [4, "3"]], "SUBSTACK": [2, "inc_o"] }
        },
        "inc_o": { "opcode": "data_changevariableby", "parent": "fo", "next": "fi", "fields": { "VARIABLE": ["outer_count", null] }, "inputs": { "VALUE": [1, [4, "1"]] } },
        "fi": {
            "opcode": "control_for", "parent": "inc_o",
            "inputs": { "VAR": [1, [10, "j"]], "FROM": [1, [4, "1"]], "TO": [1, [4, "5"]], "SUBSTACK": [2, "if_cont"] }
        },
        "if_cont": { "opcode": "control_if", "parent": "fi", "next": "if_brk", "inputs": { "CONDITION": [2, "c_eq2"], "SUBSTACK": [2, "do_cont"] } },
        "c_eq2": { "opcode": "operator_equals", "parent": "if_cont", "inputs": { "OPERAND1": [3, [12, "j"]], "OPERAND2": [1, [4, "2"]] } },
        "do_cont": { "opcode": "control_continue", "parent": "if_cont" },
        "if_brk": { "opcode": "control_if", "parent": "if_cont", "next": "add_j", "inputs": { "CONDITION": [2, "c_eq4"], "SUBSTACK": [2, "do_brk"] } },
        "c_eq4": { "opcode": "operator_equals", "parent": "if_brk", "inputs": { "OPERAND1": [3, [12, "j"]], "OPERAND2": [1, [4, "4"]] } },
        "do_brk": { "opcode": "control_break", "parent": "if_brk" },
        "add_j": { "opcode": "data_changevariableby", "parent": "if_brk", "fields": { "VARIABLE": ["inner_sum", null] }, "inputs": { "VALUE": [3, [12, "j"]] } },
        // while loop: w = 1..5, skip 3 (continue), stop at 5 (break) -> adds 1 + 2 + 4 = 7
        "wh": { "opcode": "control_while", "parent": "fo", "inputs": { "CONDITION": [2, "wc"], "SUBSTACK": [2, "w_inc"] } },
        "wc": { "opcode": "operator_lt", "parent": "wh", "inputs": { "OPERAND1": [3, [12, "w"]], "OPERAND2": [1, [4, "10"]] } },
        "w_inc": { "opcode": "data_changevariableby", "parent": "wh", "next": "w_if_c", "fields": { "VARIABLE": ["w", null] }, "inputs": { "VALUE": [1, [4, "1"]] } },
        "w_if_c": { "opcode": "control_if", "parent": "w_inc", "next": "w_if_b", "inputs": { "CONDITION": [2, "w_eq3"], "SUBSTACK": [2, "w_cont"] } },
        "w_eq3": { "opcode": "operator_equals", "parent": "w_if_c", "inputs": { "OPERAND1": [3, [12, "w"]], "OPERAND2": [1, [4, "3"]] } },
        "w_cont": { "opcode": "control_continue", "parent": "w_if_c" },
        "w_if_b": { "opcode": "control_if", "parent": "w_if_c", "next": "w_add", "inputs": { "CONDITION": [2, "w_eq5"], "SUBSTACK": [2, "w_brk"] } },
        "w_eq5": { "opcode": "operator_equals", "parent": "w_if_b", "inputs": { "OPERAND1": [3, [12, "w"]], "OPERAND2": [1, [4, "5"]] } },
        "w_brk": { "opcode": "control_break", "parent": "w_if_b" },
        "w_add": { "opcode": "data_changevariableby", "parent": "w_if_b", "fields": { "VARIABLE": ["while_sum", null] }, "inputs": { "VALUE": [3, [12, "w"]] } }
    });
    let mut eng = make_engine(vars, blocks);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    let v = &eng.sprites[0].variables;
    assert_eq!(v["outer_count"].as_f64().unwrap(), 3.0);
    assert_eq!(v["inner_sum"].as_f64().unwrap(), 12.0, "3 * (1 + 3) = 12");
    assert_eq!(v["while_sum"].as_f64().unwrap(), 7.0, "1 + 2 + 4 = 7");
    assert_eq!(v["w"].as_f64().unwrap(), 5.0);
}

#[test]
fn while_repeat_until_wait_until_and_all_at_once_safety_cap() {
    let vars = HashMap::from([
        ("a".into(), json!(0)),
        ("b".into(), json!(0)),
        ("ready".into(), json!(0)),
        ("after_wait".into(), json!(0)),
        ("fast".into(), json!(0)),
        ("guard".into(), json!(0)),
    ]);
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "wh", "topLevel": true },
        "wh": { "opcode": "control_while", "parent": "hat", "next": "ru", "inputs": { "CONDITION": [2, "ac"], "SUBSTACK": [2, "ai"] } },
        "ac": { "opcode": "operator_lt", "parent": "wh", "inputs": { "OPERAND1": [3, [12, "a"]], "OPERAND2": [1, [4, "3"]] } },
        "ai": { "opcode": "data_changevariableby", "parent": "wh", "fields": { "VARIABLE": ["a", null] }, "inputs": { "VALUE": [1, [4, "1"]] } },

        "ru": { "opcode": "control_repeat_until", "parent": "wh", "next": "wu", "inputs": { "CONDITION": [2, "bc"], "SUBSTACK": [2, "bi"] } },
        "bc": { "opcode": "operator_gte", "parent": "ru", "inputs": { "OPERAND1": [3, [12, "b"]], "OPERAND2": [1, [4, "3"]] } },
        "bi": { "opcode": "data_changevariableby", "parent": "ru", "fields": { "VARIABLE": ["b", null] }, "inputs": { "VALUE": [1, [4, "1"]] } },

        "wu": { "opcode": "control_wait_until", "parent": "ru", "next": "aw", "inputs": { "CONDITION": [2, "wc"] } },
        "wc": { "opcode": "operator_equals", "parent": "wu", "inputs": { "OPERAND1": [3, [12, "ready"]], "OPERAND2": [1, [4, "1"]] } },
        "aw": { "opcode": "data_setvariableto", "parent": "wu", "fields": { "VARIABLE": ["after_wait", null] }, "inputs": { "VALUE": [1, [4, "1"]] } },

        "hat_fast": { "opcode": "event_whenflagclicked", "next": "aao", "topLevel": true },
        "aao": { "opcode": "control_all_at_once", "parent": "hat_fast", "inputs": { "SUBSTACK": [2, "rep"] } },
        "rep": { "opcode": "control_repeat", "parent": "aao", "inputs": { "TIMES": [1, [4, "50"]], "SUBSTACK": [2, "fi"] } },
        "fi": { "opcode": "data_changevariableby", "parent": "rep", "fields": { "VARIABLE": ["fast", null] }, "inputs": { "VALUE": [1, [4, "1"]] } },

        "hat_inf": { "opcode": "event_whenflagclicked", "next": "aao_inf", "topLevel": true },
        "aao_inf": { "opcode": "control_all_at_once", "parent": "hat_inf", "inputs": { "SUBSTACK": [2, "w_inf"] } },
        "w_inf": { "opcode": "control_while", "parent": "aao_inf", "inputs": { "CONDITION": [1, [10, "true"]], "SUBSTACK": [2, "g_inc"] } },
        "g_inc": { "opcode": "data_changevariableby", "parent": "w_inf", "fields": { "VARIABLE": ["guard", null] }, "inputs": { "VALUE": [1, [4, "1"]] } }
    });
    let mut eng = make_engine(vars, blocks);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    // En 1 solo tick: todo_de_una_vez terminó las 50 iteraciones, y el bucle infinito se detuvo en el tope seguro.
    assert_eq!(eng.sprites[0].variables["fast"].as_f64().unwrap(), 50.0);
    let g = eng.sprites[0].variables["guard"].as_f64().unwrap();
    assert!(g >= 1.0 && g <= 10_005.0, "infinite loop must be capped cleanly, got {}", g);
    assert_eq!(crate::vm_helpers::val_to_f32(&eng.sprites[0].variables["after_wait"], -1.0), 0.0);

    // Avanzar varios ticks para completar `mientras` y `repetir hasta que`.
    for _ in 0..8 { eng.step(1.0 / 60.0); }
    assert_eq!(eng.sprites[0].variables["a"].as_f64().unwrap(), 3.0);
    assert_eq!(eng.sprites[0].variables["b"].as_f64().unwrap(), 3.0);
    assert_eq!(crate::vm_helpers::val_to_f32(&eng.sprites[0].variables["after_wait"], -1.0), 0.0, "still waiting");

    // Cambiar condición y avanzar 1 tick: wait_until desbloquea.
    eng.sprites[0].variables.insert("ready".into(), json!(1));
    eng.step(1.0 / 60.0);
    assert_eq!(crate::vm_helpers::val_to_f32(&eng.sprites[0].variables["after_wait"], -1.0), 1.0);
}

