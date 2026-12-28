use crate::catalog::{BlockCatalog, BlockShape};
use crate::custom_blocks::{self, CustomParam, ParamKind};
use crate::ops;
use crate::reporters;
use egui::{Pos2, Rect, Vec2};
use rusti_player::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use rusti_player::RustiEngine;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[test]
fn create_definition_call_and_param_reporters_with_warp() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks = HashMap::new();
    let params = vec![
        CustomParam { id: "arg_vel".into(), name: "vel".into(), kind: ParamKind::StringNumber },
        CustomParam { id: "arg_ok".into(), name: "en_suelo".into(), kind: ParamKind::Boolean },
    ];
    let def_id = custom_blocks::create_definition_block(&mut blocks, "saltar", &params, true);
    let detected = custom_blocks::extract_custom_blocks(&blocks);
    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].def_block_id, def_id);
    assert_eq!(detected[0].name, "saltar");
    assert!(detected[0].warp);
    assert_eq!(detected[0].params.len(), 2);
    assert_eq!(detected[0].params[0].kind, ParamKind::StringNumber);
    assert_eq!(detected[0].params[1].kind, ParamKind::Boolean);

    let call_id = custom_blocks::instantiate_call_block(&mut blocks, &detected[0]);
    assert_eq!(blocks[&call_id].opcode, "procedures_call");
    assert!(blocks[&call_id].inputs.contains_key("arg_vel"));
    assert!(!blocks[&call_id].inputs.contains_key("arg_ok"));
    assert_eq!(custom_blocks::call_slot_kind(&blocks[&call_id], "arg_vel"), "string");
    assert_eq!(custom_blocks::call_slot_kind(&blocks[&call_id], "arg_ok"), "boolean");

    let r_num = custom_blocks::instantiate_param_reporter(&mut blocks, "vel", ParamKind::StringNumber);
    let r_bool = custom_blocks::instantiate_param_reporter(&mut blocks, "en_suelo", ParamKind::Boolean);
    assert_eq!(blocks[&r_num].opcode, "argument_reporter_string_number");
    assert_eq!(blocks[&r_num].fields["VALUE"][0], "vel");
    assert_eq!(blocks[&r_bool].opcode, "argument_reporter_boolean");
    assert_eq!(blocks[&r_bool].fields["VALUE"][0], "en_suelo");

    let (dw, dh) = reporters::measure_block_header(&def_id, &cat, &blocks, 1.0, 0);
    let (cw, ch) = reporters::measure_block_header(&call_id, &cat, &blocks, 1.0, 0);
    assert!(dw > 180.0 && dh >= 30.0);
    assert!(cw >= 108.0 && ch >= 30.0);
    assert!(ops::verify_links_integrity(&blocks).is_ok());

    // Boolean param only accepts boolean slot, not reporter.
    assert!(reporters::slot_accepts_expr("boolean", BlockShape::Boolean));
    assert!(!reporters::slot_accepts_expr("boolean", BlockShape::Reporter));
    assert!(reporters::slot_accepts_expr("string", BlockShape::Reporter));
    assert!(reporters::slot_accepts_expr("string", BlockShape::Boolean));
}

#[test]
fn rename_and_edit_propagates_to_all_calls_and_preserves_inputs() {
    let mut blocks = HashMap::new();
    let params = vec![
        CustomParam { id: "arg_x".into(), name: "x".into(), kind: ParamKind::StringNumber },
    ];
    let def_id = custom_blocks::create_definition_block(&mut blocks, "mover", &params, false);
    let def = custom_blocks::extract_custom_blocks(&blocks)[0].clone();
    let c1 = custom_blocks::instantiate_call_block(&mut blocks, &def);
    let c2 = custom_blocks::instantiate_call_block(&mut blocks, &def);
    blocks.get_mut(&c1).unwrap().inputs.insert("arg_x".into(), json!([1, [4, "42"]]));
    blocks.get_mut(&c2).unwrap().inputs.insert("arg_x".into(), json!([1, [4, "99"]]));

    let existing = custom_blocks::extract_custom_blocks(&blocks);
    assert!(custom_blocks::validate_custom_block_name("", &existing, None).is_err());
    assert!(custom_blocks::validate_custom_block_name("MOVER", &existing, None).is_err());
    assert!(custom_blocks::validate_custom_block_name("mover", &existing, Some("mover")).is_ok());

    let new_params = vec![
        CustomParam { id: "arg_x".into(), name: "dx".into(), kind: ParamKind::StringNumber },
        CustomParam { id: "arg_fast".into(), name: "rapido".into(), kind: ParamKind::Boolean },
    ];
    assert!(custom_blocks::apply_update_to_blocks(&mut blocks, "mover", "desplazar", &new_params, true));

    let parsed_def = custom_blocks::parse_proc_def_block(&def_id, &blocks[&def_id], &blocks).unwrap();
    assert_eq!(parsed_def.name, "desplazar");
    assert!(parsed_def.warp);
    assert_eq!(parsed_def.params.len(), 2);

    for cid in [&c1, &c2] {
        let pc = custom_blocks::parse_proc_call_block(&blocks[cid]).unwrap();
        assert_eq!(pc.name, "desplazar");
        assert!(pc.warp);
        assert_eq!(pc.params.len(), 2);
    }
    assert_eq!(blocks[&c1].inputs["arg_x"], json!([1, [4, "42"]]));
    assert_eq!(blocks[&c2].inputs["arg_x"], json!([1, [4, "99"]]));
    assert_eq!(custom_blocks::count_calls(&blocks, "desplazar"), 2);
    assert_eq!(custom_blocks::count_calls(&blocks, "mover"), 0);

    let (mut pos, mut z) = (HashMap::new(), Vec::new());
    let removed = custom_blocks::remove_definition_from_blocks(&mut blocks, "desplazar", &mut pos, &mut z);
    assert_eq!(removed, 1);
    assert!(custom_blocks::extract_custom_blocks(&blocks).is_empty());
    assert!(ops::verify_links_integrity(&blocks).is_ok());
}

#[test]
fn ui_generated_blocks_execute_directly_in_rusti_engine() {
    let mut blocks = HashMap::new();
    let params = vec![
        CustomParam { id: "arg_pasos".into(), name: "pasos".into(), kind: ParamKind::StringNumber },
        CustomParam { id: "arg_doble".into(), name: "doble".into(), kind: ParamKind::Boolean },
    ];
    let def_id = custom_blocks::create_definition_block(&mut blocks, "avanzar", &params, true);
    let def = custom_blocks::extract_custom_blocks(&blocks)[0].clone();

    let p_num = custom_blocks::instantiate_param_reporter(&mut blocks, "pasos", ParamKind::StringNumber);
    let p_bool = custom_blocks::instantiate_param_reporter(&mut blocks, "doble", ParamKind::Boolean);

    // Body: repeat (2 if doble else 1) { change x by pasos } — using control_if + motion_changexby
    blocks.insert("if_b".into(), BlockDef {
        opcode: "control_if".into(), parent: Some(def_id.clone()), next: Some("mv1".into()),
        inputs: HashMap::from([("CONDITION".into(), json!([2, p_bool])), ("SUBSTACK".into(), json!([2, "mv2"]))]),
        fields: HashMap::new(), shadow: false, top_level: false, collapsed: false,
    });
    blocks.get_mut(&p_bool).unwrap().parent = Some("if_b".into());
    blocks.get_mut(&p_bool).unwrap().top_level = false;

    blocks.insert("mv2".into(), BlockDef {
        opcode: "motion_changexby".into(), parent: Some("if_b".into()), next: None,
        inputs: HashMap::from([("DX".into(), json!([3, p_num, [4, "0"]]))]),
        fields: HashMap::new(), shadow: false, top_level: false, collapsed: false,
    });
    blocks.get_mut(&p_num).unwrap().parent = Some("mv2".into());
    blocks.get_mut(&p_num).unwrap().top_level = false;

    let p_num2 = custom_blocks::instantiate_param_reporter(&mut blocks, "pasos", ParamKind::StringNumber);
    blocks.insert("mv1".into(), BlockDef {
        opcode: "motion_changexby".into(), parent: Some("if_b".into()), next: None,
        inputs: HashMap::from([("DX".into(), json!([3, p_num2, [4, "0"]]))]),
        fields: HashMap::new(), shadow: false, top_level: false, collapsed: false,
    });
    blocks.get_mut(&p_num2).unwrap().parent = Some("mv1".into());
    blocks.get_mut(&p_num2).unwrap().top_level = false;
    blocks.get_mut(&def_id).unwrap().next = Some("if_b".into());

    // Green flag -> call avanzar(15, true) -> should move x by 30 in a single tick.
    let call_id = custom_blocks::instantiate_call_block(&mut blocks, &def);
    blocks.insert("hat".into(), BlockDef {
        opcode: "event_whenflagclicked".into(), parent: None, next: Some(call_id.clone()),
        inputs: HashMap::new(), fields: HashMap::new(), shadow: false, top_level: true, collapsed: false,
    });
    {
        let call = blocks.get_mut(&call_id).unwrap();
        call.parent = Some("hat".into());
        call.top_level = false;
        call.inputs.insert("arg_pasos".into(), json!([1, [4, "15"]]));
        call.inputs.insert("arg_doble".into(), json!([1, [10, "true"]]));
    }
    assert!(ops::verify_links_integrity(&blocks).is_ok());

    let sprite = SpriteDef {
        name: "Hero".into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: HitboxConfig::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(),
        variables: HashMap::new(), costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(), blocks, nodes: Vec::new(),
    };
    let mut eng = RustiEngine::from_project(RustiProject {
        name: "TestProcUI".into(), root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(), extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(),
        objects: vec![sprite], tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    });
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert!((eng.sprites[0].x - 30.0).abs() < 1e-3, "expected x=30, got {}", eng.sprites[0].x);
}

#[test]
fn callable_expr_drops_into_reporter_slot() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks = HashMap::new();
    let def = custom_blocks::extract_custom_blocks(&HashMap::from([(
        custom_blocks::create_definition_block(&mut HashMap::new(), "calc", &[], false),
        BlockDef {
            opcode: "procedures_definition".into(), parent: None, next: None,
            inputs: HashMap::new(),
            fields: HashMap::from([("PROCCODE".into(), json!(["calc", null]))]),
            shadow: false, top_level: true, collapsed: false,
        },
    )]))[0].clone();
    let call_id = custom_blocks::instantiate_call_block(&mut blocks, &def);
    blocks.insert("setv".into(), BlockDef {
        opcode: "data_setvariableto".into(), parent: None, next: None,
        inputs: HashMap::from([("VALUE".into(), json!([1, [10, "0"]]))]),
        fields: HashMap::from([("VARIABLE".into(), json!(["res", null]))]),
        shadow: false, top_level: true, collapsed: false,
    });
    let target = reporters::SlotDropTarget {
        parent_id: "setv".into(), slot_name: "VALUE".into(),
        rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(40.0, 20.0)),
        is_boolean: false, occupied_id: None,
    };
    let (mut dropped, mut z) = (HashMap::new(), Vec::new());
    reporters::apply_expr_drop(&call_id, &target, &mut blocks, &mut dropped, &mut z, Pos2::ZERO);
    assert_eq!(reporters::connected_expr_id(&blocks["setv"], "VALUE", &cat, &blocks).as_deref(), Some(call_id.as_str()));
    let mut visited = HashSet::new();
    let (ls, _) = crate::layout::layout_stack("setv", Pos2::ZERO, &cat, &blocks, 1.0, &mut visited);
    assert_eq!(ls.len(), 1);
    assert!(ls[0].width > 160.0);
}

#[test]
fn custom_block_color_persists_and_propagates_to_calls() {
    let mut blocks = HashMap::new();
    let def_id = custom_blocks::create_definition_block_colored(&mut blocks, "pintar", &[], true, Some("#00BFA5"));
    let def = custom_blocks::extract_custom_blocks(&blocks)[0].clone();
    assert_eq!(def.color.as_deref(), Some("#00BFA5"));
    let call_id = custom_blocks::instantiate_call_block(&mut blocks, &def);
    assert_eq!(custom_blocks::colors_for_block(&blocks[&def_id]).0, egui::Color32::from_rgb(0, 191, 165));
    assert_eq!(custom_blocks::colors_for_block(&blocks[&call_id]).0, egui::Color32::from_rgb(0, 191, 165));
    assert!(custom_blocks::apply_update_to_blocks_colored(&mut blocks, "pintar", "pintar", &[], true, Some("#8B5CF6")));
    assert_eq!(custom_blocks::colors_for_block(&blocks[&def_id]).0, egui::Color32::from_rgb(139, 92, 246));
    assert_eq!(custom_blocks::colors_for_block(&blocks[&call_id]).0, egui::Color32::from_rgb(139, 92, 246));
}

