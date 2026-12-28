use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn make_engine() -> RustiEngine {
    let sprite = SpriteDef {
        name: "Test".to_string(),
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
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: HashMap::new(),
        nodes: Vec::new(),
    };
    let proj = RustiProject {
        name: "v022a".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: vec![sprite],
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    };
    let mut eng = RustiEngine::from_project(proj);
    eng.start_green_flag();
    eng
}

fn eval_op(eng: &mut RustiEngine, opcode: &str, inputs: HashMap<String, Value>) -> Value {
    let tpl_idx = 0usize;
    let inst_id = eng.pool.sorted_ids()[0];
    let id = "__tmp_test__".to_string();
    eng.templates[tpl_idx].blocks.insert(
        id.clone(),
        BlockDef {
            opcode: opcode.to_string(),
            next: None,
            parent: None,
            inputs,
            fields: HashMap::new(),
            shadow: false,
            top_level: true,
            collapsed: false,
        },
    );
    eng.eval_reporter(inst_id, &id)
}

fn num_in(v: &str) -> Value { json!([1, [4, v]]) }
fn str_in(v: &str) -> Value { json!([1, [10, v]]) }
fn approx(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps, "expected {a} ≈ {b} (eps {eps})");
}

#[test]
fn comparators_pow_atan2_and_sign() {
    let mut eng = make_engine();
    assert_eq!(eval_op(&mut eng, "operator_neq", HashMap::from([("OPERAND1".into(), str_in("5")), ("OPERAND2".into(), str_in("6"))])), json!(true));
    assert_eq!(eval_op(&mut eng, "operator_neq", HashMap::from([("OPERAND1".into(), str_in("hola")), ("OPERAND2".into(), str_in("HOLA"))])), json!(false));
    assert_eq!(eval_op(&mut eng, "operator_lte", HashMap::from([("OPERAND1".into(), num_in("5")), ("OPERAND2".into(), num_in("5"))])), json!(true));
    assert_eq!(eval_op(&mut eng, "operator_lte", HashMap::from([("OPERAND1".into(), num_in("6")), ("OPERAND2".into(), num_in("5"))])), json!(false));
    assert_eq!(eval_op(&mut eng, "operator_gte", HashMap::from([("OPERAND1".into(), num_in("5")), ("OPERAND2".into(), num_in("5"))])), json!(true));
    assert_eq!(eval_op(&mut eng, "operator_gte", HashMap::from([("OPERAND1".into(), num_in("4")), ("OPERAND2".into(), num_in("5"))])), json!(false));

    approx(eval_op(&mut eng, "operator_pow", HashMap::from([("NUM1".into(), num_in("2")), ("NUM2".into(), num_in("10"))])).as_f64().unwrap(), 1024.0, 1e-3);
    approx(eval_op(&mut eng, "operator_atan2", HashMap::from([("Y".into(), num_in("1")), ("X".into(), num_in("1"))])).as_f64().unwrap(), 45.0, 1e-3);
    approx(eval_op(&mut eng, "operator_atan2", HashMap::from([("Y".into(), num_in("1")), ("X".into(), num_in("0"))])).as_f64().unwrap(), 90.0, 1e-3);

    assert_eq!(eval_op(&mut eng, "operator_sign", HashMap::from([("NUM".into(), num_in("-9.5"))])), json!(-1));
    assert_eq!(eval_op(&mut eng, "operator_sign", HashMap::from([("NUM".into(), num_in("0"))])), json!(0));
    assert_eq!(eval_op(&mut eng, "operator_sign", HashMap::from([("NUM".into(), num_in("42"))])), json!(1));
}

#[test]
fn gamemaker_2d_math_functions_are_consistent() {
    let mut eng = make_engine();
    approx(eval_op(&mut eng, "operator_lerp", HashMap::from([("A".into(), num_in("10")), ("B".into(), num_in("30")), ("T".into(), num_in("0.25"))])).as_f64().unwrap(), 15.0, 1e-4);
    approx(eval_op(&mut eng, "operator_clamp", HashMap::from([("VAL".into(), num_in("25")), ("MIN".into(), num_in("0")), ("MAX".into(), num_in("10"))])).as_f64().unwrap(), 10.0, 1e-4);
    approx(eval_op(&mut eng, "operator_clamp", HashMap::from([("VAL".into(), num_in("-3")), ("MIN".into(), num_in("10")), ("MAX".into(), num_in("0"))])).as_f64().unwrap(), 0.0, 1e-4);

    let dist = eval_op(&mut eng, "operator_point_distance", HashMap::from([
        ("X1".into(), num_in("0")), ("Y1".into(), num_in("0")),
        ("X2".into(), num_in("3")), ("Y2".into(), num_in("4")),
    ])).as_f64().unwrap();
    approx(dist, 5.0, 1e-4);

    let dir = eval_op(&mut eng, "operator_point_direction", HashMap::from([
        ("X1".into(), num_in("0")), ("Y1".into(), num_in("0")),
        ("X2".into(), num_in("0")), ("Y2".into(), num_in("-10")),
    ])).as_f64().unwrap();
    approx(dir, 270.0, 1e-3);

    let dx = eval_op(&mut eng, "operator_lengthdir_x", HashMap::from([("LEN".into(), num_in("10")), ("DIR".into(), num_in("60"))])).as_f64().unwrap();
    let dy = eval_op(&mut eng, "operator_lengthdir_y", HashMap::from([("LEN".into(), num_in("10")), ("DIR".into(), num_in("60"))])).as_f64().unwrap();
    approx(dx, 5.0, 1e-3);
    approx(dy, 8.66025, 1e-3);
}

#[test]
fn merge_color_ternary_choose_and_random_range() {
    let mut eng = make_engine();
    assert_eq!(eval_op(&mut eng, "operator_merge_color", HashMap::from([("COLOR1".into(), str_in("#FF0000")), ("COLOR2".into(), str_in("#0000FF")), ("T".into(), num_in("0.5"))])), json!("#800080"));
    assert_eq!(eval_op(&mut eng, "operator_merge_color", HashMap::from([("COLOR1".into(), str_in("#102030")), ("COLOR2".into(), str_in("#FFFFFF")), ("T".into(), num_in("0"))])), json!("#102030"));
    assert_eq!(eval_op(&mut eng, "operator_merge_color", HashMap::from([("COLOR1".into(), str_in("#102030")), ("COLOR2".into(), str_in("#FFFFFF")), ("T".into(), num_in("2.0"))])), json!("#FFFFFF"));

    assert_eq!(eval_op(&mut eng, "operator_ternary", HashMap::from([("CONDITION".into(), json!([1, [10, "true"]])), ("THEN".into(), str_in("A")), ("ELSE".into(), str_in("B"))])), json!("A"));
    assert_eq!(eval_op(&mut eng, "operator_ternary", HashMap::from([("CONDITION".into(), json!([1, [10, "false"]])), ("THEN".into(), str_in("A")), ("ELSE".into(), str_in("B"))])), json!("B"));

    let mut seen_non_int = false;
    for _ in 0..20 {
        let v = eval_op(&mut eng, "operator_random_range", HashMap::from([("MIN".into(), num_in("1.5")), ("MAX".into(), num_in("3.5"))])).as_f64().unwrap();
        assert!((1.5..=3.5).contains(&v), "out of range: {v}");
        if v.fract().abs() > 1e-4 { seen_non_int = true; }
    }
    assert!(seen_non_int, "random_range should produce floating point values");

    let choices = ["rojo", "verde", "azul"];
    let mut picked = std::collections::HashSet::new();
    for _ in 0..40 {
        let v = eval_op(&mut eng, "operator_choose", HashMap::from([
            ("ITEM1".into(), str_in("rojo")),
            ("ITEM2".into(), str_in("verde")),
            ("ITEM3".into(), str_in("azul")),
        ]));
        let s = v.as_str().unwrap();
        assert!(choices.contains(&s));
        picked.insert(s.to_string());
    }
    assert!(picked.len() >= 2, "choose should pick across options, got {:?}", picked);
}

#[test]
fn text_operators_utf8_and_extensible_join() {
    let mut eng = make_engine();
    assert_eq!(eval_op(&mut eng, "operator_length", HashMap::from([("STRING".into(), str_in("áéí🚀o"))])), json!(5));
    assert_eq!(eval_op(&mut eng, "operator_letter_of", HashMap::from([("LETTER".into(), num_in("4")), ("STRING".into(), str_in("áéí🚀o"))])), json!("🚀"));
    assert_eq!(eval_op(&mut eng, "operator_letter_of", HashMap::from([("LETTER".into(), num_in("0")), ("STRING".into(), str_in("hola"))])), json!(""));
    assert_eq!(eval_op(&mut eng, "operator_letter_of", HashMap::from([("LETTER".into(), num_in("99")), ("STRING".into(), str_in("hola"))])), json!(""));

    assert_eq!(eval_op(&mut eng, "operator_contains", HashMap::from([("STRING1".into(), str_in("¡Hola Café!")), ("STRING2".into(), str_in("café"))])), json!(true));
    assert_eq!(eval_op(&mut eng, "operator_newline", HashMap::new()), json!("\n"));

    assert_eq!(eval_op(&mut eng, "operator_substring", HashMap::from([("STRING".into(), str_in("áéí🚀mundo")), ("START".into(), num_in("2")), ("END".into(), num_in("4"))])), json!("éí🚀"));
    assert_eq!(eval_op(&mut eng, "operator_substring", HashMap::from([("STRING".into(), str_in("hola")), ("START".into(), num_in("4")), ("END".into(), num_in("2"))])), json!(""));
    assert_eq!(eval_op(&mut eng, "operator_substring", HashMap::from([("STRING".into(), str_in("hola")), ("START".into(), num_in("0")), ("END".into(), num_in("2"))])), json!("ho"));

    assert_eq!(eval_op(&mut eng, "operator_starts_with", HashMap::from([("STRING".into(), str_in("Árbol verde")), ("PREFIX".into(), str_in("árbol"))])), json!(true));
    assert_eq!(eval_op(&mut eng, "operator_ends_with", HashMap::from([("STRING".into(), str_in("Juego 🚀")), ("SUFFIX".into(), str_in("🚀"))])), json!(true));
    assert_eq!(eval_op(&mut eng, "operator_replace_all", HashMap::from([("SEARCH".into(), str_in("a")), ("REPLACE".into(), str_in("o")), ("STRING".into(), str_in("manzana"))])), json!("monzono"));
    assert_eq!(eval_op(&mut eng, "operator_replace_all", HashMap::from([("SEARCH".into(), str_in("")), ("REPLACE".into(), str_in("X")), ("STRING".into(), str_in("abc"))])), json!("abc"));

    assert_eq!(eval_op(&mut eng, "operator_join", HashMap::from([("STRING1".into(), str_in("hola ")), ("STRING2".into(), str_in("mundo"))])), json!("hola mundo"));
    assert_eq!(eval_op(&mut eng, "operator_join", HashMap::from([
        ("STRING1".into(), str_in("a")),
        ("STRING2".into(), str_in("-")),
        ("STRING3".into(), str_in("é")),
        ("STRING4".into(), str_in("🚀")),
    ])), json!("a-é🚀"));
}

