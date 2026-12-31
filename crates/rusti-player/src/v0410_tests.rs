//! Unit tests for Rusti v0.4.10: `debugMode` persistence, new `debug_engine` blocks,
//! collision disabling (`engine_set_collisions_enabled`), telemetry snapshot reporters,
//! and `camera_set_gui_zoom` / `camera_get_gui_zoom` with clamping & GUI vertex scaling.

use crate::draw_2d::{BlendMode, DrawCommand, DrawKind};
use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::renderer_primitives::StageCameraView;
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn make_blocks(raw: Value) -> HashMap<String, BlockDef> {
    let mut map = HashMap::new();
    for (id, v) in raw.as_object().unwrap() {
        map.insert(
            id.clone(),
            BlockDef {
                opcode: v["opcode"].as_str().unwrap().into(),
                next: v.get("next").and_then(Value::as_str).map(String::from),
                parent: v.get("parent").and_then(Value::as_str).map(String::from),
                inputs: v
                    .get("inputs")
                    .and_then(Value::as_object)
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default(),
                fields: v
                    .get("fields")
                    .and_then(Value::as_object)
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default(),
                top_level: v.get("topLevel").and_then(Value::as_bool).unwrap_or(false),
                shadow: false,
                collapsed: false,
            },
        );
    }
    map
}

fn make_sprite(name: &str, x: f32, y: f32, tags: Vec<&str>, hb: HitboxConfig, blocks: Value) -> SpriteDef {
    SpriteDef {
        name: name.into(),
        is_stage: false,
        folder: String::new(),
        spawn_on_start: true,
        tags: tags.into_iter().map(String::from).collect(),
        hitbox: hb,
        hitboxes: Vec::new(),
        x,
        y,
        size: 100.0,
        direction: 90.0,
        visible: true,
        layer_order: 1,
        current_costume: 0,
        rotation_style: "all around".into(),
        variables: HashMap::new(),
        costumes: Vec::new(),
        animations: Vec::new(),
        rml_sprite: None,
        category_defs: Vec::new(),
        blocks: make_blocks(blocks),
        nodes: Vec::new(),
    }
}

fn make_project(settings: ProjectSettings, objects: Vec<SpriteDef>) -> RustiProject {
    RustiProject {
        name: "V0410Test".into(),
        root_path: std::env::temp_dir(),
        settings,
        extensions: vec!["debug_engine".into()],
        events: Vec::new(),
        sounds: Vec::new(),
        objects,
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    }
}

#[test]
fn debug_mode_defaults_false_for_legacy_json_and_persists_true() {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("rusti_v0410_dbg_{}", nanos));
    fs::create_dir_all(&dir).unwrap();

    // Legacy JSON without debugMode defaults to false.
    fs::write(
        dir.join("project.rusti.json"),
        json!({
            "format": "rusti-project", "name": "Old", "objectsOrder": [],
            "settings": { "stageWidth": 1280, "stageHeight": 720, "vsync": false }
        })
        .to_string(),
    )
    .unwrap();
    let p_old = RustiProject::load_from_folder(&dir).unwrap();
    assert!(!p_old.settings.debug_mode);
    let e_old = RustiEngine::from_project(p_old);
    assert!(!e_old.debug_mode);
    assert!(!e_old.debug_keys_enabled);
    assert!(!e_old.vsync_enabled);

    // Explicit debugMode: true and vsync: true load accurately.
    fs::write(
        dir.join("project.rusti.json"),
        json!({
            "format": "rusti-project", "name": "New", "objectsOrder": [],
            "settings": { "stageWidth": 1280, "stageHeight": 720, "vsync": true, "debugMode": true }
        })
        .to_string(),
    )
    .unwrap();
    let p_new = RustiProject::load_from_folder(&dir).unwrap();
    assert!(p_new.settings.debug_mode);
    assert!(p_new.settings.vsync);
    let e_new = RustiEngine::from_project(p_new);
    assert!(e_new.debug_mode);
    assert!(e_new.debug_keys_enabled);
    assert!(e_new.vsync_enabled);
    assert_eq!(crate::RUSTI_VERSION, "v0.4.10");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn debug_engine_new_controls_and_telemetry_reporters_work() {
    let mut eng = RustiEngine::from_project(make_project(ProjectSettings::default(), vec![]));
    let mut inputs = HashMap::new();

    // Safe finite zero defaults in headless mode.
    for op in ["engine_real_fps", "engine_frame_ms", "engine_vm_ms", "engine_render_ms", "engine_draw_calls", "engine_instance_count"] {
        let v = eng.try_eval_extension_reporter(0, op, &inputs).unwrap();
        let n = v.as_f64().unwrap();
        assert!(n.is_finite() && n >= 0.0, "{} devolvió valor inválido: {:?}", op, v);
    }
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_is_vsync", &inputs), Some(json!(false)));
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_is_debug_mode", &inputs), Some(json!(false)));
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_is_perf_hud", &inputs), Some(json!(false)));
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_is_show_hitboxes", &inputs), Some(json!(false)));
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_is_collisions_enabled", &inputs), Some(json!(true)));

    // Toggle VSync, debug keys, perf HUD, hitboxes.
    inputs.insert("ENABLED".into(), json!([1, [10, "sí"]]));
    assert!(eng.try_exec_extension_command(0, "engine_set_vsync", &inputs));
    assert!(eng.vsync_enabled && eng.pending_vsync == Some(true));
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_is_vsync", &inputs), Some(json!(true)));

    assert!(eng.try_exec_extension_command(0, "engine_set_debug_keys", &inputs));
    assert!(eng.debug_keys_enabled);
    assert!(eng.try_exec_extension_command(0, "engine_set_perf_hud", &inputs));
    assert!(eng.perf_hud_visible && eng.pending_perf_hud == Some(true));
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_is_perf_hud", &inputs), Some(json!(true)));
    assert!(eng.try_exec_extension_command(0, "engine_set_show_hitboxes", &inputs));
    assert!(eng.show_hitboxes_runtime && eng.pending_show_hitboxes == Some(true));
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_is_show_hitboxes", &inputs), Some(json!(true)));

    // Live PerfStats snapshot propagates cleanly and sanitizes NaN/negative values.
    let mut perf = crate::perf_stats::PerfStats::new();
    perf.set_frame(1.0 / 120.0, 0.75, 1.5, 42, 7, 140);
    eng.perf_snapshot = perf.snapshot(1.0 / 120.0);
    assert!((eng.try_eval_extension_reporter(0, "engine_real_fps", &HashMap::new()).unwrap().as_f64().unwrap() - 120.0).abs() < 0.1);
    assert!((eng.try_eval_extension_reporter(0, "engine_frame_ms", &HashMap::new()).unwrap().as_f64().unwrap() - (1000.0 / 120.0)).abs() < 0.1);
    assert!((eng.try_eval_extension_reporter(0, "engine_vm_ms", &HashMap::new()).unwrap().as_f64().unwrap() - 0.75).abs() < 0.01);
    assert!((eng.try_eval_extension_reporter(0, "engine_render_ms", &HashMap::new()).unwrap().as_f64().unwrap() - 1.5).abs() < 0.01);
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_draw_calls", &HashMap::new()), Some(json!(7)));
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_instance_count", &HashMap::new()), Some(json!(42)));

    perf.set_frame(f32::NAN, -5.0, f32::INFINITY, 3, 2, 4);
    let snap = perf.snapshot(f32::NAN);
    assert!(snap.fps.is_finite() && snap.frame_ms == 0.0 && snap.vm_ms == 0.0 && snap.render_ms == 0.0);
}

#[test]
fn collisions_disabled_turns_off_overlap_and_move_and_collide() {
    let hb = HitboxConfig { shape: "box".into(), width: 40.0, height: 40.0, ..Default::default() };
    let player = make_sprite(
        "Player", 0.0, 0.0, vec!["player"], hb.clone(),
        json!({
            "h": { "opcode": "event_whenflagclicked", "next": "off", "topLevel": true },
            "off": { "opcode": "engine_set_collisions_enabled", "next": "t1", "parent": "h", "inputs": { "ENABLED": [1, [10, "no"]] } },
            "t1": { "opcode": "data_setvariableto", "next": "t2", "parent": "off", "fields": { "VARIABLE": ["hit_obj", "hit_obj"] }, "inputs": { "VALUE": [2, "so"] } },
            "so": { "opcode": "sensing_touchingobject", "parent": "t1", "inputs": { "TOUCHINGOBJECTMENU": [1, [10, "Wall"]] } },
            "t2": { "opcode": "data_setvariableto", "next": "mv", "parent": "t1", "fields": { "VARIABLE": ["hit_grp", "hit_grp"] }, "inputs": { "VALUE": [2, "sg"] } },
            "sg": { "opcode": "sensing_collision_group", "parent": "t2", "inputs": { "TAG": [1, [10, "solid"]] } },
            "mv": { "opcode": "motion_move_and_collide", "parent": "t2", "inputs": { "DX": [1, [4, "50"]], "DY": [1, [4, "0"]], "TARGET": [1, [10, "solid"]] } }
        }),
    );
    let wall = make_sprite("Wall", 10.0, 0.0, vec!["solid"], hb, json!({}));

    let mut eng = RustiEngine::from_project(make_project(ProjectSettings::default(), vec![player, wall]));
    let pid = eng.pool.sorted_ids()[0];
    // Before green flag collisions are ON -> overlaps Wall.
    assert!(eng.collisions_enabled);
    assert!(eng.is_touching_object_multi(pid, "Wall"));

    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert!(!eng.collisions_enabled);
    assert_eq!(eng.get_variable(pid, "hit_obj"), json!(false));
    assert_eq!(eng.get_variable(pid, "hit_grp"), json!(false));
    assert!((eng.pool.items[&pid].x - 50.0).abs() < 0.01, "move_and_collide debe atravesar sólidos en noclip");
    assert!(!eng.pool.items[&pid].last_move_collided);
    assert!(!eng.is_hitbox_touching_object(pid, "principal", "Wall"));

    // Reset restores collisions back to enabled.
    eng.reset();
    assert!(eng.collisions_enabled);
}

#[test]
fn gui_zoom_clamps_resets_and_transforms_gui_vertices() {
    let hero = make_sprite(
        "Hud", 0.0, 0.0, vec![], HitboxConfig::default(),
        json!({
            "h": { "opcode": "event_whenflagclicked", "next": "z1", "topLevel": true },
            "z1": { "opcode": "camera_set_gui_zoom", "next": "sv", "parent": "h", "inputs": { "ZOOM": [1, [4, "1.5"]] } },
            "sv": { "opcode": "data_setvariableto", "parent": "z1", "fields": { "VARIABLE": ["gz", "gz"] }, "inputs": { "VALUE": [2, "gzr"] } },
            "gzr": { "opcode": "camera_get_gui_zoom", "parent": "sv" }
        }),
    );
    let mut eng = RustiEngine::from_project(make_project(ProjectSettings::default(), vec![hero]));
    assert!((eng.gui_zoom - 1.0).abs() < 1e-5);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    let id = eng.pool.sorted_ids()[0];
    assert!((eng.gui_zoom - 1.5).abs() < 1e-5);
    assert!((eng.get_variable(id, "gz").as_f64().unwrap() - 1.5).abs() < 1e-4);

    // Clamping bounds `[0.1, 8.0]` and NaN safety.
    eng.set_gui_zoom(0.01);
    assert!((eng.gui_zoom - 0.1).abs() < 1e-5);
    eng.set_gui_zoom(99.0);
    assert!((eng.gui_zoom - 8.0).abs() < 1e-5);
    eng.set_gui_zoom(f32::NAN);
    assert!((eng.gui_zoom - 1.0).abs() < 1e-5);

    // Verify GUI vertex projection scales around (0, 0) without extra draw calls.
    eng.set_gui_zoom(2.0);
    let v1 = StageCameraView::neutral_gui_zoomed(640.0, 360.0, 1.0, 1.0);
    let v2 = StageCameraView::neutral_gui_zoomed(640.0, 360.0, 1.0, eng.gui_zoom);
    let p1 = v1.world_to_screen(50.0, 20.0);
    let p2 = v2.world_to_screen(50.0, 20.0);
    assert!((p1.x - 690.0).abs() < 1e-3 && (p1.y - 340.0).abs() < 1e-3);
    assert!((p2.x - 740.0).abs() < 1e-3 && (p2.y - 320.0).abs() < 1e-3);

    let cmd = DrawCommand {
        depth: 0, seq: 1, blend_mode: BlendMode::Normal, color: [1.0, 1.0, 1.0], alpha: 1.0,
        kind: DrawKind::Rect { x: 50.0, y: 20.0, w: 10.0, h: 10.0, filled: true },
    };
    let tris = crate::draw_2d::build_world_triangles(&cmd.kind);
    let mut batch = crate::renderer_batch::BatchList::new();
    let pts: Vec<[f32; 2]> = tris.into_iter().map(|[wx, wy]| { let p = v2.world_to_screen(wx, wy); [p.x, p.y] }).collect();
    batch.push_solid_triangles(BlendMode::Normal, &pts, [1.0, 1.0, 1.0], 1.0);
    assert_eq!(batch.draw_calls(), 1);
    let xs: Vec<f32> = batch.vertices.chunks_exact(crate::renderer_batch::BATCH_VERTEX_FLOATS).map(|v| v[0]).collect();
    let min_x = xs.iter().copied().fold(f32::INFINITY, f32::min);
    let max_x = xs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!((max_x - min_x - 20.0).abs() < 1e-2, "rect 10px con gui_zoom=2.0 debe medir 20px, got {}", max_x - min_x);

    eng.reset();
    assert!((eng.gui_zoom - 1.0).abs() < 1e-5);
}
