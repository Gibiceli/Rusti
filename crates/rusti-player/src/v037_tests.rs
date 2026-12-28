use crate::bytecode::{ExprOp, Op, VarStore};
use crate::draw_2d::BlendMode;
use crate::project::{parse_blocks, ProjectSettings, RustiProject, SpriteDef};
use crate::renderer_batch::{BatchList, BatchTextureKey};
use crate::vm::RustiEngine;
use crate::vm_visuals::{compute_sprite_quad, compute_sprite_quad_fast};
use crate::{HitboxConfig, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn make_sprite(name: &str, is_stage: bool, vars: HashMap<String, Value>, blocks: Value) -> SpriteDef {
    SpriteDef {
        name: name.to_string(),
        is_stage,
        folder: String::new(),
        spawn_on_start: true,
        tags: Vec::new(),
        hitbox: if is_stage {
            HitboxConfig::default()
        } else {
            HitboxConfig { shape: "circle".to_string(), radius: 10.0, ..Default::default() }
        },
        hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true,
        layer_order: if is_stage { 0 } else { 1 },
        current_costume: 0,
        rotation_style: "all around".to_string(),
        variables: vars,
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_blocks(&blocks),
        nodes: Vec::new(),
    }
}

fn make_engine(objects: Vec<SpriteDef>) -> RustiEngine {
    RustiEngine::from_project(RustiProject {
        name: "v037".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(), objects, tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

#[test]
fn bouncing_ball_compiles_to_hot_bytecode_without_fallbacks() {
    assert!(RUSTI_VERSION.starts_with("v0."));
    let stage = make_sprite("Stage", true, HashMap::from([("score".into(), json!(0))]), json!({}));
    let spark = make_sprite("Spark", false, HashMap::new(), json!({}));
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "lp", "topLevel": true },
        "lp": { "opcode": "control_forever", "parent": "hat", "inputs": { "SUBSTACK": [2, "mx"] } },
        "mx": { "opcode": "motion_changexby", "parent": "lp", "next": "my", "inputs": { "DX": [1, [12, "vx"]] } },
        "my": { "opcode": "motion_changeyby", "parent": "mx", "next": "bn", "inputs": { "DY": [1, [12, "vy"]] } },
        "bn": { "opcode": "motion_ifonedgebounce", "parent": "my", "next": "sv" },
        "sv": { "opcode": "data_changevariableby", "parent": "bn", "next": "sp", "fields": { "VARIABLE": ["score"] }, "inputs": { "VALUE": [1, [4, "1"]] } },
        "sp": { "opcode": "control_if", "parent": "sv", "inputs": { "CONDITION": [2, "gt"], "SUBSTACK": [2, "cr"] } },
        "gt": { "opcode": "operator_gt", "parent": "sp", "inputs": { "OPERAND1": [1, [12, "score"]], "OPERAND2": [1, [4, "100"]] } },
        "cr": { "opcode": "instance_create", "parent": "sp", "inputs": { "OBJECT": [1, [10, "Spark"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]] } }
    });
    let ball = make_sprite("Ball", false, HashMap::from([("vx".into(), json!(4)), ("vy".into(), json!(3))]), blocks);
    let mut eng = make_engine(vec![stage, spark, ball]);
    eng.start_green_flag();

    let script = &eng.compiled_program().templates[2].scripts[0];
    assert!(!script.fallback_only);
    assert!(script.ops.iter().all(|op| !matches!(op, Op::FallbackBlock { .. })));
    assert!(script.ops.iter().any(|op| matches!(op, Op::ChangeX(_))));
    assert!(script.ops.iter().any(|op| matches!(op, Op::ChangeY(_))));
    assert!(script.ops.iter().any(|op| matches!(op, Op::IfOnEdgeBounce)));
    assert!(script.ops.iter().any(|op| matches!(op, Op::ChangeGlobalVar(_, _))));
    assert!(script.ops.iter().any(|op| matches!(op, Op::CreateInstanceIdx { tpl_idx: 1, .. })));
    assert!(script.exprs.iter().any(|e| matches!(e, ExprOp::GetLocalVar(_))));
    assert!(script.exprs.iter().any(|e| matches!(e, ExprOp::GetGlobalVar(_))));

    eng.step(1.0 / 60.0);
    assert!((eng.sprites[2].x - 4.0).abs() < 1e-4);
    assert!((eng.sprites[2].y - 3.0).abs() < 1e-4);
    assert_eq!(eng.pool.items[&1].variables.get_by_name("score"), Some(&json!(1.0)));
}

#[test]
fn varstore_is_single_source_of_truth_with_dynamic_slots_and_fallback() {
    let mut store = VarStore::new();
    let slot = store.set_by_name("hp", json!(100));
    assert_eq!(store.get_slot(slot), Some(&json!(100)));
    assert_eq!(store.get_by_name("hp"), Some(&json!(100)));
    store.set_slot(slot, json!(75));
    assert_eq!(store.get_by_name("hp"), Some(&json!(75)));
    let dyn_slot = store.set_by_name("runtime_flag", json!(true));
    assert_eq!(store.get_slot(dyn_slot), Some(&json!(true)));
    assert_eq!(store.iter().count(), 2);

    // Bytecode writes -> read by name; external set_by_name -> bytecode reads updated slot.
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "s1", "topLevel": true },
        "s1": { "opcode": "data_setvariableto", "parent": "hat", "next": "lp", "fields": { "VARIABLE": ["acc"] }, "inputs": { "VALUE": [1, [4, "10"]] } },
        "lp": { "opcode": "control_forever", "parent": "s1", "inputs": { "SUBSTACK": [2, "c1"] } },
        "c1": { "opcode": "data_changevariableby", "parent": "lp", "fields": { "VARIABLE": ["acc"] }, "inputs": { "VALUE": [1, [12, "ext"]] } }
    });
    let sp = make_sprite("Hero", false, HashMap::from([("acc".into(), json!(0)), ("ext".into(), json!(5))]), blocks);
    let mut eng = make_engine(vec![sp]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert_eq!(eng.pool.items[&1].variables.get_by_name("acc"), Some(&json!(15.0)));

    eng.pool.items.get_mut(&1).unwrap().variables.set_by_name("ext", json!(20));
    eng.step(1.0 / 60.0);
    assert_eq!(eng.pool.items[&1].variables.get_by_name("acc"), Some(&json!(35.0)));

    // Fallback script (procedures_call) writes to the very same VarStore.
    let fb_blocks = json!({
        "def": { "opcode": "procedures_definition", "next": "body", "topLevel": true, "inputs": { "custom_block": [1, "proto"] } },
        "proto": { "opcode": "procedures_prototype", "parent": "def", "shadow": true, "fields": { "PROCCODE": ["bump"], "ARGUMENTIDS": ["[]"], "ARGUMENTNAMES": ["[]"], "WARP": ["false"] } },
        "body": { "opcode": "data_changevariableby", "parent": "def", "fields": { "VARIABLE": ["acc"] }, "inputs": { "VALUE": [1, [4, "7"]] } },
        "hat": { "opcode": "event_whenflagclicked", "next": "call", "topLevel": true },
        "call": { "opcode": "procedures_call", "parent": "hat", "fields": { "PROCCODE": ["bump"] }, "inputs": {} }
    });
    let mut eng_fb = make_engine(vec![make_sprite("Fb", false, HashMap::from([("acc".into(), json!(3))]), fb_blocks)]);
    eng_fb.start_green_flag();
    assert!(eng_fb.compiled_program().templates[0].scripts[0].fallback_only);
    eng_fb.step(1.0 / 60.0);
    assert_eq!(eng_fb.pool.items[&1].variables.get_by_name("acc"), Some(&json!(10.0)));
}

#[test]
fn control_flow_wait_wait_until_repeat_if_else_warp_watchdog_and_recompile() {
    // 1. Wait + WaitUntil + Repeat (including 0) + If/Else.
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "r0", "topLevel": true },
        "r0": { "opcode": "control_repeat", "parent": "hat", "next": "r3", "inputs": { "TIMES": [1, [4, "0"]], "SUBSTACK": [2, "bad"] } },
        "bad": { "opcode": "data_setvariableto", "parent": "r0", "fields": { "VARIABLE": ["zero_ran"] }, "inputs": { "VALUE": [1, [4, "1"]] } },
        "r3": { "opcode": "control_repeat", "parent": "r0", "next": "ie", "inputs": { "TIMES": [1, [4, "3"]], "SUBSTACK": [2, "inc"] } },
        "inc": { "opcode": "data_changevariableby", "parent": "r3", "fields": { "VARIABLE": ["cnt"] }, "inputs": { "VALUE": [1, [4, "2"]] } },
        "ie": { "opcode": "control_if_else", "parent": "r3", "next": "wt", "inputs": { "CONDITION": [2, "eq"], "SUBSTACK": [2, "yes"], "SUBSTACK2": [2, "no"] } },
        "eq": { "opcode": "operator_equals", "parent": "ie", "inputs": { "OPERAND1": [1, [12, "cnt"]], "OPERAND2": [1, [4, "6"]] } },
        "yes": { "opcode": "data_setvariableto", "parent": "ie", "fields": { "VARIABLE": ["branch"] }, "inputs": { "VALUE": [1, [10, "then"]] } },
        "no": { "opcode": "data_setvariableto", "parent": "ie", "fields": { "VARIABLE": ["branch"] }, "inputs": { "VALUE": [1, [10, "else"]] } },
        "wt": { "opcode": "control_wait", "parent": "ie", "next": "wu", "inputs": { "DURATION": [1, [4, "0.1"]] } },
        "wu": { "opcode": "control_wait_until", "parent": "wt", "next": "done", "inputs": { "CONDITION": [2, "gt"] } },
        "gt": { "opcode": "operator_gt", "parent": "wu", "inputs": { "OPERAND1": [1, [12, "go"]], "OPERAND2": [1, [4, "0"]] } },
        "done": { "opcode": "data_setvariableto", "parent": "wu", "fields": { "VARIABLE": ["finished"] }, "inputs": { "VALUE": [1, [4, "1"]] } }
    });
    let vars = HashMap::from([("cnt".into(), json!(0)), ("go".into(), json!(0)), ("finished".into(), json!(0)), ("zero_ran".into(), json!(0))]);
    let mut eng = make_engine(vec![make_sprite("Ctrl", false, vars, blocks)]);
    eng.start_green_flag();
    for _ in 0..3 { eng.step(0.05); }
    assert_eq!(eng.pool.items[&1].variables.get_by_name("zero_ran"), Some(&json!(0)));
    assert_eq!(eng.pool.items[&1].variables.get_by_name("cnt"), Some(&json!(6.0)));
    assert_eq!(eng.pool.items[&1].variables.get_by_name("branch"), Some(&json!("then")));
    assert_eq!(eng.pool.items[&1].variables.get_by_name("finished"), Some(&json!(0)));

    // Wait still pending after 0.06s (< 0.1s).
    eng.step(0.06);
    assert_eq!(eng.pool.items[&1].variables.get_by_name("finished"), Some(&json!(0)));
    // Wait finishes after +0.05s (total 0.11s >= 0.1s), then WaitUntil holds pc while go == 0.
    eng.step(0.05);
    assert_eq!(eng.pool.items[&1].variables.get_by_name("finished"), Some(&json!(0)));
    eng.pool.items.get_mut(&1).unwrap().variables.set_by_name("go", json!(1));
    eng.step(0.016);
    assert_eq!(eng.pool.items[&1].variables.get_by_name("finished"), Some(&json!(1.0)));

    // 2. todo de una vez (warp) completes repeat(10) in 1 tick; forever inside warp stops via watchdog!
    let warp_blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "w", "topLevel": true },
        "w": { "opcode": "control_all_at_once", "parent": "hat", "next": "after", "inputs": { "SUBSTACK": [2, "rp"] } },
        "rp": { "opcode": "control_repeat", "parent": "w", "inputs": { "TIMES": [1, [4, "10"]], "SUBSTACK": [2, "inc"] } },
        "inc": { "opcode": "data_changevariableby", "parent": "rp", "fields": { "VARIABLE": ["n"] }, "inputs": { "VALUE": [1, [4, "1"]] } },
        "after": { "opcode": "data_setvariableto", "parent": "w", "fields": { "VARIABLE": ["ok"] }, "inputs": { "VALUE": [1, [4, "1"]] } }
    });
    let mut eng_w = make_engine(vec![make_sprite("W", false, HashMap::from([("n".into(), json!(0)), ("ok".into(), json!(0))]), warp_blocks)]);
    eng_w.start_green_flag();
    eng_w.step(1.0 / 60.0);
    assert_eq!(eng_w.pool.items[&1].variables.get_by_name("n"), Some(&json!(10.0)));
    assert_eq!(eng_w.pool.items[&1].variables.get_by_name("ok"), Some(&json!(1.0)));

    let hang_blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "w", "topLevel": true },
        "w": { "opcode": "control_all_at_once", "parent": "hat", "inputs": { "SUBSTACK": [2, "inf"] } },
        "inf": { "opcode": "control_forever", "parent": "w", "inputs": { "SUBSTACK": [2, "inc"] } },
        "inc": { "opcode": "data_changevariableby", "parent": "inf", "fields": { "VARIABLE": ["ticks"] }, "inputs": { "VALUE": [1, [4, "1"]] } }
    });
    let mut eng_h = make_engine(vec![make_sprite("Hang", false, HashMap::from([("ticks".into(), json!(0))]), hang_blocks)]);
    eng_h.start_green_flag();
    eng_h.step(1.0 / 60.0);
    let count = eng_h.pool.items[&1].variables.get_by_name("ticks").and_then(Value::as_f64).unwrap_or(0.0);
    assert!(count > 100.0 && count <= 100_000.0, "Watchdog must terminate warp forever safely, got {}", count);

    // 3. Recompilation after editing script invalidates stale bytecode.
    let gen_before = eng_w.compiled_program().generation;
    eng_w.project.objects[0].blocks.get_mut("inc").unwrap().inputs.insert("VALUE".into(), json!([1, [4, "5"]]));
    eng_w.reset();
    eng_w.start_green_flag();
    assert!(eng_w.compiled_program().generation > gen_before);
    eng_w.step(1.0 / 60.0);
    assert_eq!(eng_w.pool.items[&1].variables.get_by_name("n"), Some(&json!(50.0)));
}

#[test]
fn stress_1000_instances_10_ticks_in_bytecode() {
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "lp", "topLevel": true },
        "lp": { "opcode": "control_forever", "parent": "hat", "inputs": { "SUBSTACK": [2, "cx"] } },
        "cx": { "opcode": "motion_changexby", "parent": "lp", "next": "cy", "inputs": { "DX": [1, [12, "vx"]] } },
        "cy": { "opcode": "motion_changeyby", "parent": "cx", "next": "bn", "inputs": { "DY": [1, [12, "vy"]] } },
        "bn": { "opcode": "motion_ifonedgebounce", "parent": "cy", "next": "sc" },
        "sc": { "opcode": "data_changevariableby", "parent": "bn", "fields": { "VARIABLE": ["steps"] }, "inputs": { "VALUE": [1, [4, "1"]] } }
    });
    let tpl_def = make_sprite("Dot", false, HashMap::from([("vx".into(), json!(3)), ("vy".into(), json!(2)), ("steps".into(), json!(0))]), blocks);
    let mut eng = make_engine(vec![tpl_def]);
    let tpl = eng.templates[0].clone();
    for i in 1..1000usize {
        let x = ((i % 40) as f32 - 20.0) * 6.0;
        let y = ((i / 40) as f32 - 12.0) * 6.0;
        eng.pool.spawn_immediate(&tpl, x, y);
    }
    eng.start_green_flag();
    assert_eq!(eng.pool.items.len(), 1000);
    for _ in 0..10 { eng.step(1.0 / 60.0); }
    for inst in eng.pool.items.values() {
        assert!(inst.x.is_finite() && inst.y.is_finite());
        assert_eq!(inst.variables.get_by_name("steps"), Some(&json!(10.0)));
    }
}

#[test]
fn batch_clear_preserves_capacity_and_aligned_fast_path_matches_general() {
    let mut batch = BatchList::new();
    for i in 0..100usize {
        let q = [(i as f32, 0.0, 0.0, 0.0), (i as f32 + 5.0, 0.0, 1.0, 0.0), (i as f32 + 5.0, 5.0, 1.0, 1.0), (i as f32, 5.0, 0.0, 1.0)];
        batch.push_quad(BatchTextureKey::Sprite(0, 0), BlendMode::Normal, q, [1.0; 3], 1.0, [0.0; 3], 0.0);
    }
    let (vc, bc) = (batch.vertices.capacity(), batch.batches.capacity());
    assert!(vc >= 600 * 12 && bc >= 1);
    batch.clear();
    assert!(batch.is_empty());
    assert_eq!(batch.vertices.capacity(), vc);
    assert_eq!(batch.batches.capacity(), bc);

    let general = compute_sprite_quad(64.0, 48.0, 16.0, 20.0, 125.0, -1.5, 0.75, true, 120.0, 80.0, 0.0, 1.2, 2.0);
    let fast = compute_sprite_quad_fast(64.0, 48.0, 16.0, 20.0, 125.0, -1.5, 0.75, true, 120.0, 80.0, 0.0, 1.2, 2.0);
    let to_6 = |q: [(f32, f32, f32, f32); 4]| [q[0], q[1], q[2], q[0], q[2], q[3]];
    for (a, b) in to_6(general).iter().zip(to_6(fast).iter()) {
        assert!((a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5);
        assert!((a.2 - b.2).abs() < 1e-5 && (a.3 - b.3).abs() < 1e-5);
    }
}

#[test]
fn project_settings_vsync_defaults_false_and_deserializes_true() {
    let old: ProjectSettings = serde_json::from_str(r#"{"fpsMode":"delta_time","targetFps":60}"#).unwrap();
    assert!(!old.vsync);
    let on: ProjectSettings = serde_json::from_str(r#"{"vsync":true}"#).unwrap();
    assert!(on.vsync);
    assert!(!ProjectSettings::default().vsync);
}

#[test]
fn reset_and_restart_preserve_costume_metrics_and_keep_emitting_batches() {
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "mx", "topLevel": true },
        "mx": { "opcode": "motion_changexby", "parent": "hat", "inputs": { "DX": [1, [4, "5"]] } }
    });
    let mut sp = make_sprite("Ball", false, HashMap::new(), blocks);
    sp.costumes.push(crate::project::CostumeRef {
        name: "c0".to_string(),
        data_format: "png".to_string(),
        file: "c0.png".to_string(),
        full_path: Path::new("c0.png").to_path_buf(),
        rotation_center_x: 16.0,
        rotation_center_y: 16.0,
        has_rotation_center: true,
        bitmap_resolution: 1.0,
        logical_size: Some((32.0, 32.0)),
        nine_slice: None, svg_scale: None,
    });
    let mut eng = make_engine(vec![sp]);
    eng.set_costume_texture_metrics(0, 0, 32, 32);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let emit = |engine: &RustiEngine| {
        let mut batch = BatchList::new();
        for inst in engine.pool.items.values() {
            if let Some(m) = engine.costume_metrics.get(inst.template_idx).and_then(|v| v.get(inst.current_costume)) {
                batch.push_costumed_instance_quad(inst, m, inst.x, inst.y, 0.0, false, 1.0, 1.0);
            }
        }
        batch
    };

    let before = emit(&eng);
    assert!(before.draw_calls() > 0 && before.triangle_count() > 0);
    assert!(before.vertices.iter().all(|v| v.is_finite()));

    // Reinicio sin volver a llamar a set_costume_texture_metrics (simula Reiniciar (R) o Play/Stop).
    eng.reset();
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert!(eng.costume_metrics[0][0].has_texture);
    let after = emit(&eng);
    assert!(after.draw_calls() > 0 && after.triangle_count() > 0);
    assert_eq!(after.triangle_count(), before.triangle_count());
    assert!(after.vertices.iter().all(|v| v.is_finite()));
}

