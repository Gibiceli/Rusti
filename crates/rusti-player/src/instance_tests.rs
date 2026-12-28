use crate::project::{self, BlockDef, HitboxConfig, RustiProject, SpriteDef};
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn parse_blocks_json(val: Value) -> HashMap<String, BlockDef> {
    project::parse_blocks(&val)
}

fn make_sprite(
    name: &str,
    is_stage: bool,
    spawn_on_start: bool,
    hitbox: HitboxConfig,
    layer_order: i32,
    variables: HashMap<String, Value>,
    blocks: Value,
) -> SpriteDef {
    SpriteDef {
        name: name.to_string(),
        is_stage,
        folder: String::new(),
        spawn_on_start,
        tags: Vec::new(),
        hitbox,
        hitboxes: Vec::new(),
        x: 0.0,
        y: 0.0,
        size: 100.0,
        direction: 90.0,
        visible: true,
        layer_order,
        current_costume: 0,
        rotation_style: "all around".to_string(),
        variables,
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_blocks_json(blocks),
        nodes: Vec::new(),
    }
}

fn make_project(objects: Vec<SpriteDef>) -> RustiProject {
    RustiProject {
        name: "InstanceTest".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: project::ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects,
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    }
}

#[test]
fn spawn_on_start_false_lifecycle_and_isolated_variables() {
    let mut stage_vars = HashMap::new();
    stage_vars.insert("created_count".to_string(), json!(0));
    stage_vars.insert("destroyed_count".to_string(), json!(0));

    let mut enemy_vars = HashMap::new();
    enemy_vars.insert("hp".to_string(), json!(10));

    let enemy_blocks = json!({
        "c_hat": { "opcode": "event_on_create", "next": "c_inc", "topLevel": true },
        "c_inc": {
            "opcode": "data_changevariableby", "parent": "c_hat", "next": "c_hp",
            "fields": { "VARIABLE": ["created_count", "created_count"] },
            "inputs": { "VALUE": [1, [4, "1"]] }
        },
        "c_hp": {
            "opcode": "data_changevariableby", "parent": "c_inc",
            "fields": { "VARIABLE": ["hp", "hp"] },
            "inputs": { "VALUE": [1, [4, "5"]] }
        },
        "d_hat": { "opcode": "event_on_destroy", "next": "d_inc", "topLevel": true },
        "d_inc": {
            "opcode": "data_changevariableby", "parent": "d_hat",
            "fields": { "VARIABLE": ["destroyed_count", "destroyed_count"] },
            "inputs": { "VALUE": [1, [4, "1"]] }
        }
    });

    let stage = make_sprite("Stage", true, true, HitboxConfig::default(), 0, stage_vars, json!({}));
    let enemy = make_sprite("Enemy", false, false, HitboxConfig::default(), 1, enemy_vars, enemy_blocks);

    let mut eng = RustiEngine::from_project(make_project(vec![stage, enemy]));
    eng.start_green_flag();

    // Template with spawnOnStart: false does not exist initially.
    assert_eq!(eng.instance_count("Enemy"), 0);
    assert_eq!(eng.sprites.iter().filter(|s| !s.is_stage).count(), 0);

    // Deferred create: not present until end of tick.
    let id1 = eng.instance_create("Enemy", 10.0, 20.0).unwrap();
    assert!(!eng.instance_exists(id1));
    assert_eq!(eng.instance_count("Enemy"), 0);

    eng.step(1.0 / 60.0);
    assert!(eng.instance_exists(id1));
    assert_eq!(eng.instance_count("Enemy"), 1);
    assert_eq!(eng.get_instance(id1).unwrap().x, 10.0);
    assert_eq!(eng.get_instance(id1).unwrap().y, 20.0);
    assert_eq!(eng.get_instance(id1).unwrap().variables["hp"].as_f64(), Some(15.0));

    let id2 = eng.instance_create("Enemy", 50.0, 60.0).unwrap();
    eng.step(1.0 / 60.0);
    assert_eq!(eng.instance_count("Enemy"), 2);
    assert_eq!(eng.last_created_instance_id(), id2);

    // Variables are strictly isolated per instance.
    eng.get_instance_mut(id1).unwrap().variables.insert("hp".to_string(), json!(99));
    assert_eq!(eng.get_instance(id1).unwrap().variables["hp"].as_f64(), Some(99.0));
    assert_eq!(eng.get_instance(id2).unwrap().variables["hp"].as_f64(), Some(15.0));

    let stage_inst = eng.pool.items.values().find(|i| i.is_stage).unwrap();
    assert_eq!(stage_inst.variables["created_count"].as_f64(), Some(2.0));
    assert_eq!(stage_inst.variables["destroyed_count"].as_f64(), Some(0.0));

    // Deferred destroy executes event_on_destroy and removes after tick.
    eng.instance_destroy(id1);
    assert!(eng.instance_exists(id1));
    eng.step(1.0 / 60.0);
    assert!(!eng.instance_exists(id1));
    assert!(eng.instance_exists(id2));
    assert_eq!(eng.instance_count("Enemy"), 1);

    let stage_inst = eng.pool.items.values().find(|i| i.is_stage).unwrap();
    assert_eq!(stage_inst.variables["destroyed_count"].as_f64(), Some(1.0));
}

#[test]
fn hierarchy_three_levels_cycle_prevention_and_cascade_destroy() {
    let part = make_sprite("Part", false, false, HitboxConfig::default(), 1, HashMap::new(), json!({}));
    let mut eng = RustiEngine::from_project(make_project(vec![part]));
    eng.start_green_flag();

    let a = eng.instance_create("Part", 0.0, 0.0).unwrap();
    let b = eng.instance_create("Part", 0.0, 0.0).unwrap();
    let c = eng.instance_create("Part", 0.0, 0.0).unwrap();
    eng.step(1.0 / 60.0);

    assert!(eng.instance_set_parent(b, a, (10.0, 0.0), false, true));
    assert!(eng.instance_set_parent(c, b, (0.0, 20.0), false, true));

    // Cycle prevention: self and ancestor links are rejected.
    assert!(!eng.instance_set_parent(a, a, (0.0, 0.0), false, true));
    assert!(!eng.instance_set_parent(a, c, (0.0, 0.0), false, true));
    assert!(!eng.instance_set_parent(b, c, (0.0, 0.0), false, true));

    // Moving A updates B and C via BFS levels.
    eng.get_instance_mut(a).unwrap().x = 100.0;
    eng.get_instance_mut(a).unwrap().y = 50.0;
    eng.step(1.0 / 60.0);

    let ib = eng.get_instance(b).unwrap();
    let ic = eng.get_instance(c).unwrap();
    assert!((ib.x - 110.0).abs() < 1e-4 && (ib.y - 50.0).abs() < 1e-4);
    assert!((ic.x - 110.0).abs() < 1e-4 && (ic.y - 70.0).abs() < 1e-4);

    // Rotation inheritance across 3 levels.
    assert!(eng.instance_set_parent(b, a, (10.0, 0.0), true, true));
    assert!(eng.instance_set_parent(c, b, (10.0, 0.0), true, true));
    eng.get_instance_mut(a).unwrap().direction = 180.0; // Facing down (-Y)
    eng.step(1.0 / 60.0);
    let ib = eng.get_instance(b).unwrap();
    let ic = eng.get_instance(c).unwrap();
    assert!((ib.x - 100.0).abs() < 1e-3 && (ib.y - 40.0).abs() < 1e-3);
    assert!((ic.x - 100.0).abs() < 1e-3 && (ic.y - 30.0).abs() < 1e-3);
    assert!((ic.direction - 180.0).abs() < 1e-3);

    // Cascade destroy: destroying A also destroys B and C.
    eng.instance_destroy(a);
    eng.step(1.0 / 60.0);
    assert!(!eng.instance_exists(a));
    assert!(!eng.instance_exists(b));
    assert!(!eng.instance_exists(c));
    assert_eq!(eng.instance_count("Part"), 0);
}

#[test]
fn destroy_without_cascade_unlinks_child() {
    let part = make_sprite("Part", false, false, HitboxConfig::default(), 1, HashMap::new(), json!({}));
    let mut eng = RustiEngine::from_project(make_project(vec![part]));
    eng.start_green_flag();

    let parent = eng.instance_create("Part", 10.0, 10.0).unwrap();
    let child = eng.instance_create("Part", 0.0, 0.0).unwrap();
    eng.step(1.0 / 60.0);

    assert!(eng.instance_set_parent(child, parent, (5.0, 0.0), false, false));
    eng.instance_destroy(parent);
    eng.step(1.0 / 60.0);

    assert!(!eng.instance_exists(parent));
    assert!(eng.instance_exists(child));
    assert_eq!(eng.get_instance(child).unwrap().parent_id, None);
}

#[test]
fn vm_blocks_tags_depth_step_and_touching_same_template() {
    let box_hb = HitboxConfig { shape: "box".to_string(), width: 20.0, height: 20.0, ..Default::default() };
    let mut vars = HashMap::new();
    vars.insert("my_id".to_string(), json!(0));
    vars.insert("has_tag".to_string(), json!(false));
    vars.insert("touching".to_string(), json!(false));
    vars.insert("cnt".to_string(), json!(0));
    vars.insert("exists_self".to_string(), json!(false));
    vars.insert("steps".to_string(), json!(0));

    let blocks = json!({
        "hat": { "opcode": "event_on_create", "next": "add_t", "topLevel": true },
        "add_t": { "opcode": "instance_add_tag", "parent": "hat", "next": "set_d", "inputs": { "TAG": [1, [10, "enemy"]] } },
        "set_d": { "opcode": "instance_set_depth", "parent": "add_t", "next": "set_id", "inputs": { "DEPTH": [1, [4, "7"]] } },
        "set_id": { "opcode": "data_setvariableto", "parent": "set_d", "next": "set_ht", "fields": { "VARIABLE": ["my_id", "my_id"] }, "inputs": { "VALUE": [2, "rep_id"] } },
        "rep_id": { "opcode": "instance_my_id", "parent": "set_id" },
        "set_ht": { "opcode": "data_setvariableto", "parent": "set_id", "next": "set_ex", "fields": { "VARIABLE": ["has_tag", "has_tag"] }, "inputs": { "VALUE": [2, "rep_ht"] } },
        "rep_ht": { "opcode": "instance_has_tag", "parent": "set_ht", "inputs": { "TAG": [1, [10, "enemy"]] } },
        "set_ex": { "opcode": "data_setvariableto", "parent": "set_ht", "fields": { "VARIABLE": ["exists_self", "exists_self"] }, "inputs": { "VALUE": [2, "rep_ex"] } },
        "rep_ex": { "opcode": "instance_exists", "parent": "set_ex", "inputs": { "ID": [2, "rep_id2"] } },
        "rep_id2": { "opcode": "instance_my_id", "parent": "rep_ex" },

        "s_hat": { "opcode": "event_on_step", "next": "s_cnt", "topLevel": true },
        "s_cnt": { "opcode": "data_changevariableby", "parent": "s_hat", "next": "s_n", "fields": { "VARIABLE": ["steps", "steps"] }, "inputs": { "VALUE": [1, [4, "1"]] } },
        "s_n": { "opcode": "data_setvariableto", "parent": "s_cnt", "next": "s_tch", "fields": { "VARIABLE": ["cnt", "cnt"] }, "inputs": { "VALUE": [2, "rep_n"] } },
        "rep_n": { "opcode": "instance_count", "parent": "s_n", "inputs": { "OBJECT": [1, [10, "Blob"]] } },
        "s_tch": { "opcode": "data_setvariableto", "parent": "s_n", "fields": { "VARIABLE": ["touching", "touching"] }, "inputs": { "VALUE": [2, "rep_tch"] } },
        "rep_tch": { "opcode": "sensing_touchingobject", "parent": "s_tch", "inputs": { "TOUCHINGOBJECTMENU": [1, [10, "Blob"]] } }
    });

    let blob = make_sprite("Blob", false, false, box_hb, 1, vars, blocks);
    let mut eng = RustiEngine::from_project(make_project(vec![blob]));
    eng.start_green_flag();

    let id1 = eng.instance_create("Blob", 0.0, 0.0).unwrap();
    eng.step(1.0 / 60.0);
    eng.step(1.0 / 60.0);

    let i1 = eng.get_instance(id1).unwrap();
    assert_eq!(i1.depth, 7);
    assert!(i1.has_tag("enemy"));
    assert_eq!(i1.variables["my_id"].as_u64(), Some(id1));
    assert_eq!(i1.variables["has_tag"].as_bool(), Some(true));
    assert_eq!(i1.variables["exists_self"].as_bool(), Some(true));
    assert_eq!(i1.variables["cnt"].as_u64(), Some(1));
    assert_eq!(i1.variables["touching"].as_bool(), Some(false)); // never collides with self!
    assert_eq!(i1.variables["steps"].as_f64(), Some(1.0));

    let id2 = eng.instance_create("Blob", 10.0, 0.0).unwrap(); // overlaps id1 (width 20)
    eng.step(1.0 / 60.0);
    eng.step(1.0 / 60.0);
    assert_eq!(eng.get_instance(id1).unwrap().variables["cnt"].as_u64(), Some(2));
    assert_eq!(eng.get_instance(id1).unwrap().variables["touching"].as_bool(), Some(true));
    assert_eq!(eng.get_instance(id2).unwrap().variables["touching"].as_bool(), Some(true));

    // Depth sort order check
    eng.instance_set_depth(id2, -3);
    assert_eq!(eng.pool.render_order_ids(), vec![id2, id1]);

    // Remove tag
    eng.instance_remove_tag(id1, "enemy");
    assert!(!eng.instance_has_tag(id1, "enemy"));
}

#[test]
fn loads_demo_test_v019_cleanly() {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("rusti_inst_load_{}", nanos));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("objects/Stage")).unwrap();
    std::fs::create_dir_all(root.join("objects/Player/scripts")).unwrap();
    std::fs::write(root.join("project.rusti.json"), r#"{"format":"rusti-project","name":"SelfContainedV019","objectsOrder":["Stage","Player"],"settings":{"stageWidth":480,"stageHeight":360}}"#).unwrap();
    std::fs::write(root.join("objects/Stage/object.json"), r#"{"name":"Stage","isStage":true,"variables":{"v_pts":["puntos",0]}}"#).unwrap();
    std::fs::write(root.join("objects/Stage/blocks.json"), "{}").unwrap();
    std::fs::write(root.join("objects/Player/object.json"), r#"{"name":"Player","isStage":false,"spawnOnStart":true,"nodes":[{"id":"s1","kind":"script","name":"Mov","file":"blocks.json"},{"id":"s2","kind":"script","name":"Col","file":"scripts/s2.blocks.json"}]}"#).unwrap();
    std::fs::write(root.join("objects/Player/blocks.json"), r#"{"h":{"opcode":"event_whenflagclicked","next":"x","topLevel":true},"x":{"opcode":"motion_changexby","parent":"h","inputs":{"DX":[1,[4,"2"]]}}}"#).unwrap();
    std::fs::write(root.join("objects/Player/scripts/s2.blocks.json"), "{}").unwrap();

    let mut eng = RustiEngine::load_from_folder(&root).unwrap();
    assert!(!eng.sprites.is_empty());
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert_eq!(eng.snapshot_json()["ticks"], 1);
    let _ = std::fs::remove_dir_all(&root);
}

