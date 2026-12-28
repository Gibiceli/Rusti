use crate::project::{
    BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef, TileLayer, TilePaletteEntry,
    TilemapData,
};
use crate::{RustiEngine, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn parse_blocks(val: Value) -> HashMap<String, BlockDef> {
    let mut map = HashMap::new();
    for (id, b) in val.as_object().unwrap() {
        map.insert(
            id.clone(),
            BlockDef {
                opcode: b["opcode"].as_str().unwrap().to_string(),
                next: b.get("next").and_then(|v| v.as_str()).map(str::to_string),
                parent: b.get("parent").and_then(|v| v.as_str()).map(str::to_string),
                inputs: b
                    .get("inputs")
                    .and_then(|v| v.as_object())
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default(),
                fields: b
                    .get("fields")
                    .and_then(|v| v.as_object())
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default(),
                top_level: b.get("topLevel").and_then(|v| v.as_bool()).unwrap_or(false),
                shadow: false,
                collapsed: false,
            },
        );
    }
    map
}

fn make_sprite(name: &str, x: f32, y: f32, hb: HitboxConfig, tags: &[&str], blocks: Value) -> SpriteDef {
    SpriteDef {
        name: name.to_string(),
        is_stage: false,
        folder: String::new(),
        spawn_on_start: true,
        tags: tags.iter().map(|s| s.to_string()).collect(),
        hitbox: hb,
        hitboxes: Vec::new(),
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
        blocks: parse_blocks(blocks),
        nodes: Vec::new(),
    }
}

fn make_tilemap(cols: usize, rows: usize, tile_size: f32) -> TilemapData {
    TilemapData {
        name: "m1".to_string(),
        tile_size,
        cols,
        rows,
        palette: vec![
            TilePaletteEntry { id: 0, name: "Air".into(), color: None, solid: false },
            TilePaletteEntry { id: 1, name: "Wall".into(), color: Some("#4a5d54".into()), solid: true },
        ],
        layers: vec![TileLayer {
            id: "colision".into(),
            name: "Colisión".into(),
            visible: true,
            solid: true,
            data: vec![0; cols * rows],
            transforms: Vec::new(),
        }],
        tileset: None,
        solid_tiles: Vec::new(),
    }
}

fn make_engine(objects: Vec<SpriteDef>, tilemaps: Vec<TilemapData>) -> RustiEngine {
    RustiEngine::from_project(RustiProject {
        name: "TestV023".into(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects,
        tilemaps,
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    })
}

fn box_hb(w: f32, h: f32, is_trigger: bool) -> HitboxConfig {
    HitboxConfig { shape: "box".into(), width: w, height: h, is_trigger, ..Default::default() }
}

#[test]
fn version_and_catalog_include_v023_opcodes() {
    assert!(RUSTI_VERSION.starts_with("v0."));
    let raw = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json"),
    )
    .unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    let opcodes: Vec<&str> = cat["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["opcode"].as_str())
        .collect();
    for required in [
        "sensing_key_just_pressed",
        "sensing_key_just_released",
        "motion_move_and_collide",
        "sensing_collided_last_move",
        "sensing_collision_group",
        "sensing_collision_line",
        "sensing_raycast_hit_x",
        "sensing_raycast_hit_y",
        "sensing_raycast_distance",
        "sensing_raycast_hit_id",
    ] {
        assert!(opcodes.contains(&required), "Missing catalog opcode: {required}");
    }
}

#[test]
fn input_just_pressed_and_just_released_edges_and_aliases() {
    let blocks = json!({
        "hat": { "opcode": "event_on_step", "next": "set_jp", "topLevel": true },
        "set_jp": { "opcode": "data_setvariableto", "parent": "hat", "next": "set_jr",
            "fields": { "VARIABLE": ["jp", null] },
            "inputs": { "VALUE": [2, "b_jp"] } },
        "b_jp": { "opcode": "sensing_key_just_pressed", "parent": "set_jp",
            "inputs": { "KEY_OPTION": [1, [10, "espacio"]] } },
        "set_jr": { "opcode": "data_setvariableto", "parent": "set_jp", "next": "set_any",
            "fields": { "VARIABLE": ["jr", null] },
            "inputs": { "VALUE": [2, "b_jr"] } },
        "b_jr": { "opcode": "sensing_key_just_released", "parent": "set_jr",
            "inputs": { "KEY_OPTION": [1, [10, "space"]] } },
        "set_any": { "opcode": "data_setvariableto", "parent": "set_jr",
            "fields": { "VARIABLE": ["any_jp", null] },
            "inputs": { "VALUE": [2, "b_any"] } },
        "b_any": { "opcode": "sensing_key_just_pressed", "parent": "set_any",
            "inputs": { "KEY_OPTION": [1, [10, "cualquiera"]] } }
    });
    let mut eng = make_engine(vec![make_sprite("P", 0.0, 0.0, box_hb(20.0, 20.0, false), &[], blocks)], vec![]);

    // Tick 1: space pressed
    eng.input.set_key("space", true);
    eng.step(1.0 / 60.0);
    assert_eq!(eng.sprites[0].variables["jp"], json!(true));
    assert_eq!(eng.sprites[0].variables["jr"], json!(false));
    assert_eq!(eng.sprites[0].variables["any_jp"], json!(true));

    // Tick 2: space held
    eng.step(1.0 / 60.0);
    assert_eq!(eng.sprites[0].variables["jp"], json!(false));
    assert_eq!(eng.sprites[0].variables["jr"], json!(false));
    assert_eq!(eng.sprites[0].variables["any_jp"], json!(false));

    // Tick 3: space released
    eng.input.set_key("espacio", false);
    eng.step(1.0 / 60.0);
    assert_eq!(eng.sprites[0].variables["jp"], json!(false));
    assert_eq!(eng.sprites[0].variables["jr"], json!(true));
    assert_eq!(eng.sprites[0].variables["any_jp"], json!(false));

    // Tick 4: still released
    eng.step(1.0 / 60.0);
    assert_eq!(eng.sprites[0].variables["jp"], json!(false));
    assert_eq!(eng.sprites[0].variables["jr"], json!(false));
}

#[test]
fn move_and_collide_diagonal_snaps_flush_and_slides_on_wall() {
    // 10x10 tilemap, tile_size 32 -> x spans [-160, 160], col 6 is [32, 64]
    let mut map = make_tilemap(10, 10, 32.0);
    for r in 0..10 {
        map.set_tile("colision", 6, r, 1);
    }
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "mv", "topLevel": true },
        "mv": { "opcode": "motion_move_and_collide", "parent": "hat", "next": "rec",
            "inputs": { "DX": [1, [4, "25"]], "DY": [1, [4, "12"]], "TARGET": [1, [10, "solid"]] } },
        "rec": { "opcode": "data_setvariableto", "parent": "mv",
            "fields": { "VARIABLE": ["hit", null] },
            "inputs": { "VALUE": [2, "b_hit"] } },
        "b_hit": { "opcode": "sensing_collided_last_move", "parent": "rec" }
    });
    // Player 30x30 (half 15) at x=10 (right=25), wall left=32 -> exact flush x = 17.0
    let player = make_sprite("P", 10.0, 0.0, box_hb(30.0, 30.0, false), &[], blocks);
    let mut eng = make_engine(vec![player], vec![map]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let p = &eng.sprites[0];
    assert!((p.x - 17.0).abs() < 1e-3, "Expected flush x=17.0, got {}", p.x);
    assert!((p.y - 12.0).abs() < 1e-3, "Expected full Y slide y=12.0, got {}", p.y);
    assert_eq!(p.variables["hit"], json!(true));

    // Second diagonal step while already flush at x=17 still slides cleanly in Y.
    let res = crate::physics_ext::move_and_collide(1, 20.0, 15.0, "solid", &eng.pool.items, Some(&eng.tilemaps[0]));
    assert!((res.x - 17.0).abs() < 1e-3);
    assert!((res.y - 27.0).abs() < 1e-3);
    assert!(res.collided_x && !res.collided_y && res.collided);
}

#[test]
fn move_and_collide_ignores_trigger_instances_and_respects_solid_tag() {
    let player = make_sprite("P", 0.0, 0.0, box_hb(20.0, 20.0, false), &[], json!({}));
    let trigger = make_sprite("Trig", 25.0, 0.0, box_hb(20.0, 40.0, true), &["solid"], json!({}));
    let wall = make_sprite("Wall", 60.0, 0.0, box_hb(20.0, 80.0, false), &["solid"], json!({}));
    let eng = make_engine(vec![player, trigger, wall], vec![]);

    // Wall left edge is 50; player half-width is 10 -> stops flush at x=40, ignoring trigger at x=25.
    let res = crate::physics_ext::move_and_collide(1, 60.0, 10.0, "solid", &eng.pool.items, None);
    assert!((res.x - 40.0).abs() < 1e-3, "Expected x=40.0, got {}", res.x);
    assert!((res.y - 10.0).abs() < 1e-3);
    assert!(res.collided_x && !res.collided_y);
}

#[test]
fn collision_group_checks_tags_and_excludes_self() {
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "s1", "topLevel": true },
        "s1": { "opcode": "data_setvariableto", "parent": "hat", "next": "s2",
            "fields": { "VARIABLE": ["hit_enemy", null] },
            "inputs": { "VALUE": [2, "b1"] } },
        "b1": { "opcode": "sensing_collision_group", "parent": "s1",
            "inputs": { "TAG": [1, [10, "ENEMIGO"]] } },
        "s2": { "opcode": "data_setvariableto", "parent": "s1", "next": "s3",
            "fields": { "VARIABLE": ["hit_coin", null] },
            "inputs": { "VALUE": [2, "b2"] } },
        "b2": { "opcode": "sensing_collision_group", "parent": "s2",
            "inputs": { "TAG": [1, [10, "moneda"]] } },
        "s3": { "opcode": "data_setvariableto", "parent": "s2",
            "fields": { "VARIABLE": ["hit_self", null] },
            "inputs": { "VALUE": [2, "b3"] } },
        "b3": { "opcode": "sensing_collision_group", "parent": "s3",
            "inputs": { "TAG": [1, [10, "unico"]] } }
    });
    let player = make_sprite("P", 0.0, 0.0, box_hb(30.0, 30.0, false), &["unico"], blocks);
    let enemy = make_sprite("E", 20.0, 0.0, box_hb(20.0, 20.0, false), &["enemigo"], json!({}));
    let coin = make_sprite("C", 5.0, 0.0, box_hb(20.0, 20.0, false), &["pickup"], json!({}));
    let mut eng = make_engine(vec![player, enemy, coin], vec![]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let vars = &eng.sprites[0].variables;
    assert_eq!(vars["hit_enemy"], json!(true));
    assert_eq!(vars["hit_coin"], json!(false));
    assert_eq!(vars["hit_self"], json!(false), "Must never self-collide");
}

#[test]
fn raycast_reports_closest_instance_tilemap_and_miss() {
    let mut map = make_tilemap(10, 10, 32.0);
    for r in 0..10 {
        map.set_tile("colision", 8, r, 1); // x in [96, 128]
    }
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "r_ok", "topLevel": true },
        "r_ok": { "opcode": "data_setvariableto", "parent": "hat", "next": "r_x",
            "fields": { "VARIABLE": ["hit", null] },
            "inputs": { "VALUE": [2, "ray"] } },
        "ray": { "opcode": "sensing_collision_line", "parent": "r_ok",
            "inputs": {
                "X1": [1, [4, "0"]], "Y1": [1, [4, "0"]],
                "X2": [1, [4, "200"]], "Y2": [1, [4, "0"]],
                "TARGET": [1, [10, "target"]]
            } },
        "r_x": { "opcode": "data_setvariableto", "parent": "r_ok", "next": "r_y",
            "fields": { "VARIABLE": ["hx", null] }, "inputs": { "VALUE": [2, "bx"] } },
        "bx": { "opcode": "sensing_raycast_hit_x", "parent": "r_x" },
        "r_y": { "opcode": "data_setvariableto", "parent": "r_x", "next": "r_d",
            "fields": { "VARIABLE": ["hy", null] }, "inputs": { "VALUE": [2, "by"] } },
        "by": { "opcode": "sensing_raycast_hit_y", "parent": "r_y" },
        "r_d": { "opcode": "data_setvariableto", "parent": "r_y", "next": "r_id",
            "fields": { "VARIABLE": ["hd", null] }, "inputs": { "VALUE": [2, "bd"] } },
        "bd": { "opcode": "sensing_raycast_distance", "parent": "r_d" },
        "r_id": { "opcode": "data_setvariableto", "parent": "r_d",
            "fields": { "VARIABLE": ["hid", null] }, "inputs": { "VALUE": [2, "bid"] } },
        "bid": { "opcode": "sensing_raycast_hit_id", "parent": "r_id" }
    });
    let player = make_sprite("P", 0.0, 0.0, box_hb(20.0, 20.0, false), &["target"], blocks);
    let far = make_sprite("Far", 120.0, 0.0, box_hb(20.0, 20.0, false), &["target"], json!({}));
    let near = make_sprite("Near", 60.0, 0.0, box_hb(20.0, 20.0, false), &["target"], json!({}));
    let mut eng = make_engine(vec![player, far, near], vec![map]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let v = &eng.sprites[0].variables;
    assert_eq!(v["hit"], json!(true));
    assert!((v["hx"].as_f64().unwrap() - 50.0).abs() < 1e-3);
    assert!((v["hy"].as_f64().unwrap() - 0.0).abs() < 1e-3);
    assert!((v["hd"].as_f64().unwrap() - 50.0).abs() < 1e-3);
    assert_eq!(v["hid"].as_u64().unwrap(), 3, "Closer instance (id=3) must win");

    // Solid tilemap raycast hits col 8 left edge at x=96 with hit_id=0.
    let tile_hit = crate::raycast::collision_line(1, 0.0, 0.0, 200.0, 0.0, "tilemap", &eng.pool.items, Some(&eng.tilemaps[0])).unwrap();
    assert!((tile_hit.hit_x - 96.0).abs() < 1e-3);
    assert!((tile_hit.distance - 96.0).abs() < 1e-3);
    assert_eq!(tile_hit.hit_id, 0);

    // Miss returns None.
    assert!(crate::raycast::collision_line(1, 0.0, 100.0, 0.0, 120.0, "target", &eng.pool.items, Some(&eng.tilemaps[0])).is_none());
}

