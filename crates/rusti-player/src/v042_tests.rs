use crate::animation::{AnimFrameRef, AnimLoopMode, AnimationDef};
use crate::costume_metrics::CostumeMetrics;
use crate::project::{BlockDef, CostumeRef, HitboxConfig, RustiProject, SpriteDef};
use crate::svg_dynamic::{select_svg_bucket, DynamicSvgCache};
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn sample_svg() -> String {
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><circle cx="32" cy="32" r="28" fill="#3b82f6"/></svg>"##.to_string()
}

fn make_blocks(v: Value) -> HashMap<String, BlockDef> {
    crate::project::parse_blocks(&v)
}

fn make_anim_engine(blocks: Value) -> RustiEngine {
    let sprite = SpriteDef {
        name: "Actor".into(),
        is_stage: false,
        folder: String::new(),
        spawn_on_start: true,
        tags: Vec::new(),
        hitbox: HitboxConfig { shape: "box".into(), width: 64.0, height: 64.0, ..Default::default() },
        hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(),
        variables: HashMap::new(),
        costumes: vec![
            CostumeRef {
                name: "f0".into(), data_format: "svg".into(), file: "costumes/f0.svg".into(),
                full_path: PathBuf::from("f0.svg"), rotation_center_x: 32.0, rotation_center_y: 32.0,
                has_rotation_center: true, bitmap_resolution: 1.0, logical_size: Some((64.0, 64.0)),
                nine_slice: None, svg_scale: None,
            },
            CostumeRef {
                name: "f1".into(), data_format: "svg".into(), file: "costumes/f1.svg".into(),
                full_path: PathBuf::from("f1.svg"), rotation_center_x: 32.0, rotation_center_y: 32.0,
                has_rotation_center: true, bitmap_resolution: 1.0, logical_size: Some((64.0, 64.0)),
                nine_slice: None, svg_scale: Some(2),
            },
            CostumeRef {
                name: "f2".into(), data_format: "svg".into(), file: "costumes/f2.svg".into(),
                full_path: PathBuf::from("f2.svg"), rotation_center_x: 32.0, rotation_center_y: 32.0,
                has_rotation_center: true, bitmap_resolution: 1.0, logical_size: Some((64.0, 64.0)),
                nine_slice: None, svg_scale: None,
            },
        ],
        animations: vec![AnimationDef {
            name: "walk".into(),
            costume_index: 0,
            fps: 10.0,
            loop_mode: AnimLoopMode::Loop,
            frames: vec![AnimFrameRef::Costume(0), AnimFrameRef::Costume(1), AnimFrameRef::Costume(2)],
        }],
        blocks: make_blocks(blocks),
        nodes: Vec::new(),
    };
    let proj = RustiProject {
        name: "AnimTest".into(),
        root_path: PathBuf::from("."),
        settings: Default::default(),
        events: Vec::new(),
        sounds: Vec::new(),
        objects: vec![sprite],
        tilemaps: Vec::new(),
    };
    RustiEngine::from_project(proj)
}

#[test]
fn svg_dynamic_buckets_budget_monotonicity_override_and_logical_metrics() {
    assert_eq!(select_svg_bucket(64.0), 256);
    assert_eq!(select_svg_bucket(256.0), 256);
    assert_eq!(select_svg_bucket(300.0), 512);
    assert_eq!(select_svg_bucket(700.0), 1024);
    assert_eq!(select_svg_bucket(1500.0), 2048);
    assert_eq!(select_svg_bucket(5000.0), 2048);

    let mut cache = DynamicSvgCache::new();
    cache.register_svg_text((0, 0), sample_svg(), (64.0, 64.0), 256, None);
    cache.register_svg_text((0, 1), sample_svg(), (64.0, 64.0), 256, None);
    cache.register_svg_text((0, 2), sample_svg(), (64.0, 64.0), 128, Some(2));

    let mut demand = HashMap::new();
    demand.insert((0, 0), 700.0);
    demand.insert((0, 1), 1500.0);
    demand.insert((0, 2), 5000.0); // Manual override Some(2) must NEVER auto-upgrade.

    // Per-frame budget = 1 (largest bucket gap wins first: (0,1) -> 2048).
    let up1 = cache.upgrade_one(&demand).expect("first upgrade");
    assert_eq!((up1.0, up1.1), ((0, 1), 2048));
    assert_eq!((up1.2.width, up1.2.height), (2048, 2048));
    assert_eq!(cache.current_bucket((0, 0)), Some(256));
    assert_eq!(cache.current_bucket((0, 2)), Some(256));

    // Next call upgrades (0,0) -> 1024.
    let up2 = cache.upgrade_one(&demand).expect("second upgrade");
    assert_eq!((up2.0, up2.1), ((0, 0), 1024));
    assert_eq!((up2.2.width, up2.2.height), (1024, 1024));

    // Fixed override (0,2) never triggers an upgrade.
    assert!(cache.upgrade_one(&demand).is_none());

    // Anti-thrashing: shrinking demand never downgrades.
    demand.insert((0, 0), 64.0);
    demand.insert((0, 1), 64.0);
    assert!(cache.upgrade_one(&demand).is_none());
    assert_eq!(cache.current_bucket((0, 0)), Some(1024));
    assert_eq!(cache.current_bucket((0, 1)), Some(2048));

    // World metrics and hitboxes stay 1:1 regardless of texture bucket size.
    let mut eng = make_anim_engine(json!({}));
    eng.set_costume_texture_metrics(0, 0, 256, 256);
    let m_lo: CostumeMetrics = eng.costume_metrics[0][0];
    eng.set_costume_texture_metrics(0, 0, 2048, 2048);
    let m_hi: CostumeMetrics = eng.costume_metrics[0][0];
    assert_eq!((m_lo.world_w, m_lo.world_h, m_lo.pivot_x, m_lo.pivot_y), (64.0, 64.0, 32.0, 32.0));
    assert_eq!((m_hi.world_w, m_hi.world_h, m_hi.pivot_x, m_hi.pivot_y), (64.0, 64.0, 32.0, 32.0));
    assert_eq!((m_hi.tex_w, m_hi.tex_h), (2048.0, 2048.0));
    assert_eq!((eng.sprites[0].hitbox.width, eng.sprites[0].hitbox.height), (64.0, 64.0));
}

#[test]
fn anim_play_mode_and_set_loop_mode_and_catalog() {
    let cat: Value = serde_json::from_str(include_str!("../../../assets/blocks_catalog.json")).unwrap();
    let arr = cat["blocks"].as_array().unwrap();
    for opcode in ["anim_play_mode", "anim_set_loop_mode"] {
        let entry = arr.iter().find(|b| b["opcode"] == opcode).unwrap_or_else(|| panic!("Falta {}", opcode));
        assert_eq!(entry["category"], "looks");
    }

    let blocks = json!({
        "hat_gf": { "opcode": "event_whenflagclicked", "next": "play_once", "topLevel": true },
        "play_once": {
            "opcode": "anim_play_mode", "parent": "hat_gf",
            "inputs": { "ANIM": [1, [10, "walk"]], "MODE": [1, [10, "una vez"]] }
        },
        "hat_end": {
            "opcode": "event_on_anim_end", "next": "inc_end", "topLevel": true,
            "fields": { "ANIM": ["cualquiera", null] }
        },
        "inc_end": {
            "opcode": "data_changevariableby", "parent": "hat_end",
            "fields": { "VARIABLE": ["ended", null] }, "inputs": { "VALUE": [1, [4, "1"]] }
        }
    });
    let mut eng = make_anim_engine(blocks);
    eng.start_green_flag();
    let id = eng.sprites[0].instance_id;

    // 1. Once triggers event_on_anim_end after 3 frames at 10 fps (0.3 s).
    for _ in 0..4 { eng.step(0.1); }
    assert!(eng.pool.items[&id].anim.finished);
    assert_eq!(eng.sprites[0].variables.get("ended").and_then(Value::as_f64).unwrap_or(0.0), 1.0);

    // 2. Idempotency: calling anim_play_mode with same anim & mode preserves frame & timer.
    assert!(eng.anim_play_mode(id, "walk", AnimLoopMode::Loop));
    eng.step(0.1);
    eng.step(0.05);
    let (fi_before, tm_before) = (eng.pool.items[&id].anim.frame_index, eng.pool.items[&id].anim.timer);
    assert_eq!(fi_before, 1);
    assert!(eng.anim_play_mode(id, "walk", AnimLoopMode::Loop));
    assert_eq!(eng.pool.items[&id].anim.frame_index, fi_before);
    assert!((eng.pool.items[&id].anim.timer - tm_before).abs() < 1e-4);

    // 3. Loop continues without firing event_on_anim_end.
    for _ in 0..10 { eng.step(0.1); }
    assert!(eng.pool.items[&id].anim.playing && !eng.pool.items[&id].anim.finished);
    assert_eq!(eng.sprites[0].variables.get("ended").and_then(Value::as_f64).unwrap_or(0.0), 1.0);

    // 4. Switching mode on the same anim restarts to frame 0; ping-pong bounces back.
    assert!(eng.anim_play_mode(id, "walk", AnimLoopMode::PingPong));
    assert_eq!(eng.pool.items[&id].anim.frame_index, 0);
    eng.step(0.1); assert_eq!(eng.pool.items[&id].anim.frame_index, 1);
    eng.step(0.1); assert_eq!(eng.pool.items[&id].anim.frame_index, 2);
    eng.step(0.1); assert_eq!((eng.pool.items[&id].anim.frame_index, eng.pool.items[&id].anim.ping_pong_dir), (1, -1));

    // 5. Hot-switch from Once to Loop via anim_set_loop_mode prevents ending.
    let hot_blocks = json!({
        "hat_gf": { "opcode": "event_whenflagclicked", "next": "p1", "topLevel": true },
        "p1": { "opcode": "anim_play_mode", "parent": "hat_gf", "next": "p2", "inputs": { "ANIM": [1, [10, "walk"]], "MODE": [1, [10, "una vez"]] } },
        "p2": { "opcode": "anim_set_loop_mode", "parent": "p1", "inputs": { "MODE": [1, [10, "bucle"]] } }
    });
    let mut eng2 = make_anim_engine(hot_blocks);
    eng2.start_green_flag();
    for _ in 0..10 { eng2.step(0.1); }
    let id2 = eng2.sprites[0].instance_id;
    assert!(eng2.pool.items[&id2].anim.playing && !eng2.pool.items[&id2].anim.finished);
}

#[test]
fn demo_fnf_xml_end_to_end_once_and_loop_toggle() {
    let demo_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo_fnf_xml");
    assert!(demo_dir.join("project.rusti.json").is_file(), "Falta examples/demo_fnf_xml");
    let xml_raw = std::fs::read_to_string(demo_dir.join("objects/Personaje/costumes/personaje.xml")).unwrap();
    let parsed = crate::atlas_xml::parse_sparrow_xml(&xml_raw).unwrap();
    assert_eq!(parsed.subtextures.len(), 16);

    let mut eng = RustiEngine::load_from_folder(&demo_dir).unwrap();
    assert_eq!(eng.templates[0].animations.len(), 5);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    let id = eng.sprites[0].instance_id;
    assert_eq!(eng.pool.items[&id].anim.current_anim.as_deref(), Some("idle"));

    // Press "up" in default modo_bucle=0 (Once) -> switches to "up" then returns to "idle".
    eng.input.set_key("up", true);
    eng.step(1.0 / 60.0);
    eng.input.set_key("up", false);
    assert_eq!(eng.pool.items[&id].anim.current_anim.as_deref(), Some("up"));
    for _ in 0..30 { eng.step(1.0 / 60.0); }
    assert_eq!(eng.pool.items[&id].anim.current_anim.as_deref(), Some("idle"));

    // Press "l" to toggle modo_bucle -> 1, then press "right" -> stays in loop permanently.
    eng.input.set_key("l", true);
    eng.step(1.0 / 60.0);
    eng.input.set_key("l", false);
    eng.step(1.0 / 60.0);
    eng.input.set_key("right", true);
    eng.step(1.0 / 60.0);
    eng.input.set_key("right", false);
    assert_eq!(eng.pool.items[&id].anim.current_anim.as_deref(), Some("right"));
    for _ in 0..60 { eng.step(1.0 / 60.0); }
    assert_eq!(eng.pool.items[&id].anim.current_anim.as_deref(), Some("right"));
    assert!(eng.pool.items[&id].anim.playing && !eng.pool.items[&id].anim.finished);
}

