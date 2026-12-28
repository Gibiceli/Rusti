use crate::project::{
    BlockDef, HitboxConfig, NamedHitbox, ProjectSettings, RustiProject, SpriteDef,
};
use crate::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn parse_test_blocks(val: Value) -> HashMap<String, BlockDef> {
    crate::project::parse_blocks(&val)
}

fn box_hb(w: f32, h: f32, ox: f32, oy: f32, is_trigger: bool) -> HitboxConfig {
    HitboxConfig {
        shape: "box".to_string(),
        width: w,
        height: h,
        radius: w.min(h) * 0.5,
        offset_x: ox,
        offset_y: oy,
        is_trigger,
        debug_visible: false,
    }
}

fn make_sprite(
    name: &str,
    x: f32,
    y: f32,
    hitbox: HitboxConfig,
    hitboxes: Vec<NamedHitbox>,
    tags: Vec<&str>,
    blocks: Value,
) -> SpriteDef {
    SpriteDef {
        name: name.to_string(),
        is_stage: false,
        folder: String::new(),
        spawn_on_start: true,
        tags: tags.into_iter().map(|s| s.to_string()).collect(),
        hitbox,
        hitboxes,
        x,
        y,
        size: 100.0,
        direction: 90.0,
        visible: true,
        layer_order: 1,
        current_costume: 0,
        rotation_style: "all around".to_string(),
        variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_test_blocks(blocks),
        nodes: Vec::new(),
    }
}

fn make_engine(objects: Vec<SpriteDef>, events: Vec<&str>) -> RustiEngine {
    RustiEngine::from_project(RustiProject {
        name: "TestV021b".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(),
        events: events.into_iter().map(|s| s.to_string()).collect(),
        sounds: Vec::new(),
        objects,
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    })
}

#[test]
fn named_hitbox_disabled_ignores_enemy_until_enabled_by_block() {
    let sword = NamedHitbox {
        name: "espada".to_string(),
        node_id: Some("hitbox_sword".to_string()),
        enabled: false,
        config: box_hb(50.0, 20.0, 55.0, 0.0, true),
    };
    let hero_blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "c1", "topLevel": true },
        "c1": { "opcode": "data_setvariableto", "parent": "hat", "next": "c2",
                "fields": { "VARIABLE": ["hit_before", null] }, "inputs": { "VALUE": [2, "t1"] } },
        "t1": { "opcode": "hitbox_touching", "parent": "c1",
                "inputs": { "NAME": [1, [10, "espada"]], "TARGET": [1, [10, "Enemigo"]] } },
        "c2": { "opcode": "data_setvariableto", "parent": "c1", "next": "en",
                "fields": { "VARIABLE": ["any_before", null] }, "inputs": { "VALUE": [2, "t2"] } },
        "t2": { "opcode": "sensing_touchingobject", "parent": "c2",
                "inputs": { "TOUCHINGOBJECTMENU": [1, [10, "Enemigo"]] } },
        "en": { "opcode": "hitbox_enable", "parent": "c2", "next": "c3",
                "inputs": { "NAME": [1, [10, "espada"]] } },
        "c3": { "opcode": "data_setvariableto", "parent": "en", "next": "c4",
                "fields": { "VARIABLE": ["hit_on", null] }, "inputs": { "VALUE": [2, "t3"] } },
        "t3": { "opcode": "hitbox_touching", "parent": "c3",
                "inputs": { "NAME": [1, [10, "espada"]], "TARGET": [1, [10, "Enemigo"]] } },
        "c4": { "opcode": "data_setvariableto", "parent": "c3", "next": "dis",
                "fields": { "VARIABLE": ["any_on", null] }, "inputs": { "VALUE": [2, "t4"] } },
        "t4": { "opcode": "sensing_touchingobject", "parent": "c4",
                "inputs": { "TOUCHINGOBJECTMENU": [1, [10, "Enemigo"]] } },
        "dis": { "opcode": "hitbox_disable", "parent": "c4", "next": "c5",
                 "inputs": { "NAME": [1, [10, "espada"]] } },
        "c5": { "opcode": "data_setvariableto", "parent": "dis",
                "fields": { "VARIABLE": ["hit_after", null] }, "inputs": { "VALUE": [2, "t5"] } },
        "t5": { "opcode": "hitbox_touching", "parent": "c5",
                "inputs": { "NAME": [1, [10, "espada"]], "TARGET": [1, [10, "Enemigo"]] } }
    });
    let hero = make_sprite("Heroe", 0.0, 0.0, box_hb(24.0, 24.0, 0.0, 0.0, false), vec![sword], vec!["player"], hero_blocks);
    let enemy = make_sprite("Enemigo", 55.0, 0.0, box_hb(24.0, 24.0, 0.0, 0.0, false), vec![], vec!["enemigo"], json!({}));

    let mut eng = make_engine(vec![hero, enemy], vec![]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let vars = &eng.pool.items[&1].variables;
    assert_eq!(vars["hit_before"], json!(false));
    assert_eq!(vars["any_before"], json!(false));
    assert_eq!(vars["hit_on"], json!(true));
    assert_eq!(vars["any_on"], json!(true));
    assert_eq!(vars["hit_after"], json!(false));
    assert!(!eng.pool.items[&1].hitboxes[0].enabled);
}

#[test]
fn events_v2_broadcast_with_data_delivers_exact_payload() {
    let sender = make_sprite("Emisor", 0.0, 0.0, HitboxConfig::default(), vec![], vec![], json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "emit", "topLevel": true },
        "emit": { "opcode": "event_broadcast_data", "parent": "hat",
                  "inputs": { "EVENT": [1, [10, "danio"]], "DATA": [1, [4, "42"]] } }
    }));
    let recv = make_sprite("Receptor", 0.0, 0.0, HitboxConfig::default(), vec![], vec![], json!({
        "rhat": { "opcode": "event_whenbroadcastreceived", "next": "save", "topLevel": true,
                  "fields": { "BROADCAST_OPTION": ["danio", null] } },
        "save": { "opcode": "data_setvariableto", "parent": "rhat",
                  "fields": { "VARIABLE": ["recibido", null] }, "inputs": { "VALUE": [2, "d"] } },
        "d": { "opcode": "event_received_data", "parent": "save" }
    }));
    let mut eng = make_engine(vec![sender, recv], vec!["danio"]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0); // sender queues broadcast
    eng.step(1.0 / 60.0); // receiver reads payload
    assert_eq!(eng.pool.items[&2].variables["recibido"], json!("42"));
}

#[test]
fn events_v2_directed_to_instance_id_only_hits_that_instance() {
    let enemy = make_sprite("Enemigo", 0.0, 0.0, HitboxConfig::default(), vec![], vec!["enemigo"], json!({
        "rhat": { "opcode": "event_whenbroadcastreceived", "next": "save", "topLevel": true,
                  "fields": { "BROADCAST_OPTION": ["golpe", null] } },
        "save": { "opcode": "data_setvariableto", "parent": "rhat",
                  "fields": { "VARIABLE": ["impacto", null] }, "inputs": { "VALUE": [2, "d"] } },
        "d": { "opcode": "event_received_data", "parent": "save" }
    }));
    let mut eng = make_engine(vec![enemy], vec!["golpe"]);
    let id1 = eng.pool.sorted_ids()[0];
    let id2 = eng.instance_create("Enemigo", 40.0, 0.0).unwrap();
    eng.flush_deferred_ops();

    eng.trigger_broadcast_v2("golpe", Some(&id2.to_string()), json!("solo_id2"));
    eng.step(1.0 / 60.0);

    assert!(!eng.pool.items[&id1].variables.contains_key("impacto"));
    assert_eq!(eng.pool.items[&id2].variables["impacto"], json!("solo_id2"));
}

#[test]
fn events_v2_directed_to_tag_only_hits_tagged_instances() {
    let a = make_sprite("A", 0.0, 0.0, HitboxConfig::default(), vec![], vec!["fuego"], json!({
        "rhat": { "opcode": "event_whenbroadcastreceived", "next": "save", "topLevel": true,
                  "fields": { "BROADCAST_OPTION": ["pulso", null] } },
        "save": { "opcode": "data_setvariableto", "parent": "rhat",
                  "fields": { "VARIABLE": ["ok", null] }, "inputs": { "VALUE": [1, [10, "si"]] } }
    }));
    let b = make_sprite("B", 0.0, 0.0, HitboxConfig::default(), vec![], vec!["hielo"], json!({
        "rhat": { "opcode": "event_whenbroadcastreceived", "next": "save", "topLevel": true,
                  "fields": { "BROADCAST_OPTION": ["pulso", null] } },
        "save": { "opcode": "data_setvariableto", "parent": "rhat",
                  "fields": { "VARIABLE": ["ok", null] }, "inputs": { "VALUE": [1, [10, "si"]] } }
    }));
    let c = make_sprite("C", 0.0, 0.0, HitboxConfig::default(), vec![], vec!["fuego"], json!({
        "rhat": { "opcode": "event_whenbroadcastreceived", "next": "save", "topLevel": true,
                  "fields": { "BROADCAST_OPTION": ["pulso", null] } },
        "save": { "opcode": "data_setvariableto", "parent": "rhat",
                  "fields": { "VARIABLE": ["ok", null] }, "inputs": { "VALUE": [1, [10, "si"]] } }
    }));
    let mut eng = make_engine(vec![a, b, c], vec!["pulso"]);
    eng.trigger_broadcast_v2("pulso", Some("fuego"), json!(1));
    eng.step(1.0 / 60.0);

    assert_eq!(eng.pool.items[&1].variables.get("ok"), Some(&json!("si")));
    assert_eq!(eng.pool.items[&2].variables.get("ok"), None);
    assert_eq!(eng.pool.items[&3].variables.get("ok"), Some(&json!("si")));
}

#[test]
fn events_v2_broadcast_and_wait_runs_before_next_block_and_returns_value() {
    let caller = make_sprite("Caller", 0.0, 0.0, HitboxConfig::default(), vec![], vec![], json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "call", "topLevel": true },
        "call": { "opcode": "event_broadcast_data_wait", "parent": "hat", "next": "store_ret",
                  "inputs": { "EVENT": [1, [10, "calcular"]], "DATA": [1, [4, "7"]] } },
        "store_ret": { "opcode": "data_setvariableto", "parent": "call", "next": "store_order",
                       "fields": { "VARIABLE": ["resultado", null] }, "inputs": { "VALUE": [2, "ret"] } },
        "ret": { "opcode": "event_last_return", "parent": "store_ret" },
        "store_order": { "opcode": "data_setvariableto", "parent": "store_ret",
                         "fields": { "VARIABLE": ["orden", null] }, "inputs": { "VALUE": [2, "j"] } },
        "j": { "opcode": "operator_join", "parent": "store_order",
               "inputs": { "STRING1": [3, [12, "traza", ""], [10, ""]], "STRING2": [1, [10, "->caller"]] } }
    }));
    let worker = make_sprite("Worker", 0.0, 0.0, HitboxConfig::default(), vec![], vec![], json!({
        "rhat": { "opcode": "event_whenbroadcastreceived", "next": "mark", "topLevel": true,
                  "fields": { "BROADCAST_OPTION": ["calcular", null] } },
        "mark": { "opcode": "data_setvariableto", "parent": "rhat", "next": "ret",
                  "fields": { "VARIABLE": ["traza", null] }, "inputs": { "VALUE": [1, [10, "worker"]] } },
        "ret": { "opcode": "event_return", "parent": "mark", "inputs": { "VALUE": [2, "mul"] } },
        "mul": { "opcode": "operator_multiply", "parent": "ret",
                 "inputs": { "NUM1": [2, "d"], "NUM2": [1, [4, "3"]] } },
        "d": { "opcode": "event_received_data", "parent": "mul" }
    }));
    let mut stage = make_sprite("Stage", 0.0, 0.0, HitboxConfig::default(), vec![], vec![], json!({}));
    stage.is_stage = true;
    stage.variables.insert("traza".to_string(), json!("init"));

    let mut eng = make_engine(vec![stage, caller, worker], vec!["calcular"]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    assert_eq!(eng.pool.items[&2].variables["resultado"], json!(21.0));
    assert_eq!(eng.pool.items[&2].variables["orden"], json!("worker->caller"));
    assert_eq!(eng.last_event_return, json!(21.0));
}

#[test]
fn classic_broadcast_remains_compatible() {
    let sender = make_sprite("S", 0.0, 0.0, HitboxConfig::default(), vec![], vec![], json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "b", "topLevel": true },
        "b": { "opcode": "event_broadcast", "parent": "hat", "inputs": { "BROADCAST_INPUT": [1, [10, "hola"]] } }
    }));
    let recv = make_sprite("R", 0.0, 0.0, HitboxConfig::default(), vec![], vec![], json!({
        "h": { "opcode": "event_whenbroadcastreceived", "next": "s", "topLevel": true,
               "fields": { "BROADCAST_OPTION": ["hola", null] } },
        "s": { "opcode": "data_setvariableto", "parent": "h",
               "fields": { "VARIABLE": ["v", null] }, "inputs": { "VALUE": [1, [10, "ok"]] } }
    }));
    let mut eng = make_engine(vec![sender, recv], vec![]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    eng.step(1.0 / 60.0);
    assert_eq!(eng.pool.items[&2].variables["v"], json!("ok"));
}

