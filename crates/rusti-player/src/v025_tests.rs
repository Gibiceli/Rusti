use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::vm_collections::shuffle_slice_seeded;
use crate::{RustiEngine, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

fn make_engine(blocks_json: Value) -> RustiEngine {
    let mut blocks = HashMap::new();
    for (id, val) in blocks_json.as_object().unwrap() {
        let opcode = val["opcode"].as_str().unwrap().to_string();
        let next = val.get("next").and_then(|v| v.as_str()).map(|s| s.to_string());
        let parent = val.get("parent").and_then(|v| v.as_str()).map(|s| s.to_string());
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
        name: "Hero".to_string(),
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
        blocks,
        nodes: Vec::new(),
    };

    RustiEngine::from_project(RustiProject {
        name: "TestV025".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: vec![sprite],
        tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

fn sorted_strings(items: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = items.iter().map(|v| v.to_string()).collect();
    out.sort();
    out
}

#[test]
fn version_is_v02x() {
    assert!(RUSTI_VERSION.starts_with("v0."));
}

#[test]
fn list_crud_1indexed_bounds_and_contains() {
    let mut eng = make_engine(json!({}));

    // Empty / missing list is safe
    assert_eq!(eng.list_len("inv"), 0);
    assert_eq!(eng.list_get("inv", 1.0), json!(""));
    assert!(!eng.list_contains("inv", &json!("espada")));
    eng.list_replace("inv", 1.0, json!("nada"));
    eng.list_delete("inv", 1.0);
    eng.list_clear("inv");

    // Empty name ignored
    eng.list_add("   ", json!("ignorado"));
    assert_eq!(eng.list_len("   "), 0);

    // Add items (1-indexed)
    eng.list_add("inv", json!("espada"));
    eng.list_add("inv", json!("pocion"));
    eng.list_add("inv", json!(42));
    assert_eq!(eng.list_len("inv"), 3);
    assert_eq!(eng.list_get("inv", 1.0), json!("espada"));
    assert_eq!(eng.list_get("inv", 2.0), json!("pocion"));
    assert_eq!(eng.list_get("inv", 3.0), json!(42));

    // Out of bounds never panics
    assert_eq!(eng.list_get("inv", 0.0), json!(""));
    assert_eq!(eng.list_get("inv", -5.0), json!(""));
    assert_eq!(eng.list_get("inv", 4.0), json!(""));
    assert_eq!(eng.list_get("inv", f32::NAN), json!(""));
    assert_eq!(eng.list_get("inv", f32::INFINITY), json!(""));

    // Contains (case-insensitive string & numeric coercion)
    assert!(eng.list_contains("inv", &json!("ESPADA")));
    assert!(eng.list_contains("inv", &json!("42")));
    assert!(!eng.list_contains("inv", &json!("escudo")));

    // Replace valid and invalid indices
    eng.list_replace("inv", 2.0, json!("elixir"));
    eng.list_replace("inv", 0.0, json!("invalido"));
    eng.list_replace("inv", 99.0, json!("invalido"));
    assert_eq!(eng.list_get("inv", 2.0), json!("elixir"));
    assert_eq!(eng.list_len("inv"), 3);

    // Delete shifts following indices left
    eng.list_delete("inv", 1.0);
    assert_eq!(eng.list_len("inv"), 2);
    assert_eq!(eng.list_get("inv", 1.0), json!("elixir"));
    assert_eq!(eng.list_get("inv", 2.0), json!(42));
    eng.list_delete("inv", 0.0);
    eng.list_delete("inv", 10.0);
    assert_eq!(eng.list_len("inv"), 2);

    // Clear removes all items
    eng.list_clear("inv");
    assert_eq!(eng.list_len("inv"), 0);
    assert_eq!(eng.list_get("inv", 1.0), json!(""));
    assert!(!eng.list_contains("inv", &json!("elixir")));
}

#[test]
fn list_shuffle_preserves_multiset_and_length() {
    let mut eng = make_engine(json!({}));
    let original = vec![
        json!("a"),
        json!("b"),
        json!("c"),
        json!("d"),
        json!("e"),
        json!("f"),
        json!("a"),
        json!(7),
        json!(8),
        json!(9),
    ];
    for item in &original {
        eng.list_add("patron", item.clone());
    }
    let expected_sorted = sorted_strings(&original);

    // Deterministic seeded shuffle changes order and preserves multiset
    eng.list_shuffle_seeded("patron", 0x1234_5678_9ABC_DEF0);
    let after_seeded = eng.lists["patron"].clone();
    assert_eq!(after_seeded.len(), original.len());
    assert_eq!(sorted_strings(&after_seeded), expected_sorted);
    assert_ne!(after_seeded, original);

    // Same seed gives identical permutation
    let mut eng2 = make_engine(json!({}));
    for item in &original {
        eng2.list_add("patron", item.clone());
    }
    eng2.list_shuffle_seeded("patron", 0x1234_5678_9ABC_DEF0);
    assert_eq!(eng2.lists["patron"], after_seeded);

    // Seed 0 handled cleanly via fallback
    let mut nums = vec![1, 2, 3, 4, 5, 6];
    let next_state = shuffle_slice_seeded(&mut nums, 0);
    assert_ne!(next_state, 0);
    assert_eq!(nums.len(), 6);

    // Runtime shuffle uses engine RNG and preserves multiset
    eng.list_shuffle("patron");
    let after_runtime = eng.lists["patron"].clone();
    assert_eq!(after_runtime.len(), original.len());
    assert_eq!(sorted_strings(&after_runtime), expected_sorted);

    // Empty and single-item lists do not panic
    eng.list_shuffle("vacia");
    eng.list_add("una", json!("unico"));
    eng.list_shuffle("una");
    assert_eq!(eng.list_get("una", 1.0), json!("unico"));
}

#[test]
fn map_crud_and_overwrite() {
    let mut eng = make_engine(json!({}));

    assert_eq!(eng.map_len("stats"), 0);
    assert_eq!(eng.map_get("stats", "hp"), json!(""));
    assert!(!eng.map_has("stats", "hp"));
    eng.map_delete("stats", "hp");
    eng.map_clear("stats");

    // Empty map name ignored
    eng.map_set("  ", "k", json!("v"));
    assert_eq!(eng.map_len("  "), 0);

    // Create & overwrite
    eng.map_set("stats", "hp", json!(100));
    eng.map_set("stats", "nombre", json!("Dango"));
    assert_eq!(eng.map_len("stats"), 2);
    assert!(eng.map_has("stats", "hp"));
    assert_eq!(eng.map_get("stats", "hp"), json!(100));
    assert_eq!(eng.map_get("stats", "nombre"), json!("Dango"));
    assert_eq!(eng.map_get("stats", "mana"), json!(""));

    eng.map_set("stats", "hp", json!(75));
    assert_eq!(eng.map_len("stats"), 2);
    assert_eq!(eng.map_get("stats", "hp"), json!(75));

    // Delete key
    eng.map_delete("stats", "nombre");
    assert!(!eng.map_has("stats", "nombre"));
    assert_eq!(eng.map_get("stats", "nombre"), json!(""));
    assert_eq!(eng.map_len("stats"), 1);

    // Clear map
    eng.map_clear("stats");
    assert_eq!(eng.map_len("stats"), 0);
    assert!(!eng.map_has("stats", "hp"));
}

#[test]
fn vm_inventory_and_dialogue_block_flow() {
    let blocks = json!({
        "hat": { "opcode": "event_whenflagclicked", "next": "add1", "topLevel": true },
        "add1": { "opcode": "list_add", "parent": "hat", "next": "add2", "inputs": { "LIST": [1, [10, "inv"]], "VALUE": [1, [10, "llave"]] } },
        "add2": { "opcode": "list_add", "parent": "add1", "next": "add3", "inputs": { "LIST": [1, [10, "inv"]], "VALUE": [1, [10, "mapa"]] } },
        "add3": { "opcode": "list_add", "parent": "add2", "next": "rep", "inputs": { "LIST": [1, [10, "inv"]], "VALUE": [1, [10, "pocion"]] } },
        "rep": { "opcode": "list_replace", "parent": "add3", "next": "del", "inputs": { "LIST": [1, [10, "inv"]], "INDEX": [1, [4, "2"]], "VALUE": [1, [10, "brujula"]] } },
        "del": { "opcode": "list_delete", "parent": "rep", "next": "set_len", "inputs": { "LIST": [1, [10, "inv"]], "INDEX": [1, [4, "1"]] } },
        "set_len": { "opcode": "data_setvariableto", "parent": "del", "next": "set_item1", "fields": { "VARIABLE": ["inv_len"] }, "inputs": { "VALUE": [3, "r_len", [10, ""]] } },
        "r_len": { "opcode": "list_len", "parent": "set_len", "inputs": { "LIST": [1, [10, "inv"]] } },
        "set_item1": { "opcode": "data_setvariableto", "parent": "set_len", "next": "set_has", "fields": { "VARIABLE": ["item1"] }, "inputs": { "VALUE": [3, "r_item1", [10, ""]] } },
        "r_item1": { "opcode": "list_get", "parent": "set_item1", "inputs": { "LIST": [1, [10, "inv"]], "INDEX": [1, [4, "1"]] } },
        "set_has": { "opcode": "data_setvariableto", "parent": "set_item1", "next": "set_missing", "fields": { "VARIABLE": ["has_brujula"] }, "inputs": { "VALUE": [2, "r_has"] } },
        "r_has": { "opcode": "list_contains", "parent": "set_has", "inputs": { "LIST": [1, [10, "inv"]], "VALUE": [1, [10, "brujula"]] } },
        "set_missing": { "opcode": "data_setvariableto", "parent": "set_has", "next": "m_set1", "fields": { "VARIABLE": ["oob"] }, "inputs": { "VALUE": [3, "r_oob", [10, ""]] } },
        "r_oob": { "opcode": "list_get", "parent": "set_missing", "inputs": { "LIST": [1, [10, "inv"]], "INDEX": [1, [4, "9"]] } },
        "m_set1": { "opcode": "map_set", "parent": "set_missing", "next": "m_set2", "inputs": { "MAP": [1, [10, "dialogo"]], "KEY": [1, [10, "saludo"]], "VALUE": [1, [10, "Hola viajero"]] } },
        "m_set2": { "opcode": "map_set", "parent": "m_set1", "next": "m_set3", "inputs": { "MAP": [1, [10, "dialogo"]], "KEY": [1, [10, "tienda"]], "VALUE": [1, [10, "Tengo pociones"]] } },
        "m_set3": { "opcode": "map_set", "parent": "m_set2", "next": "m_get_saludo", "inputs": { "MAP": [1, [10, "dialogo"]], "KEY": [1, [10, "saludo"]], "VALUE": [1, [10, "Bienvenido de vuelta"]] } },
        "m_get_saludo": { "opcode": "data_setvariableto", "parent": "m_set3", "next": "m_has_var", "fields": { "VARIABLE": ["texto"] }, "inputs": { "VALUE": [3, "r_mget", [10, ""]] } },
        "r_mget": { "opcode": "map_get", "parent": "m_get_saludo", "inputs": { "MAP": [1, [10, "dialogo"]], "KEY": [1, [10, "saludo"]] } },
        "m_has_var": { "opcode": "data_setvariableto", "parent": "m_get_saludo", "next": "m_len_var", "fields": { "VARIABLE": ["tiene_tienda"] }, "inputs": { "VALUE": [2, "r_mhas"] } },
        "r_mhas": { "opcode": "map_has", "parent": "m_has_var", "inputs": { "MAP": [1, [10, "dialogo"]], "KEY": [1, [10, "tienda"]] } },
        "m_len_var": { "opcode": "data_setvariableto", "parent": "m_has_var", "next": "m_del", "fields": { "VARIABLE": ["claves_antes"] }, "inputs": { "VALUE": [3, "r_mlen", [10, ""]] } },
        "r_mlen": { "opcode": "map_len", "parent": "m_len_var", "inputs": { "MAP": [1, [10, "dialogo"]] } },
        "m_del": { "opcode": "map_delete", "parent": "m_len_var", "next": "shuf", "inputs": { "MAP": [1, [10, "dialogo"]], "KEY": [1, [10, "tienda"]] } },
        "shuf": { "opcode": "list_shuffle", "parent": "m_del", "inputs": { "LIST": [1, [10, "inv"]] } }
    });

    let mut eng = make_engine(blocks);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let vars = &eng.sprites[0].variables;
    assert_eq!(vars["inv_len"], json!(2));
    assert_eq!(vars["item1"], json!("brujula"));
    assert_eq!(vars["has_brujula"], json!(true));
    assert_eq!(vars["oob"], json!(""));
    assert_eq!(vars["texto"], json!("Bienvenido de vuelta"));
    assert_eq!(vars["tiene_tienda"], json!(true));
    assert_eq!(vars["claves_antes"], json!(2));

    // After map_delete and list_shuffle
    assert!(!eng.map_has("dialogo", "tienda"));
    assert_eq!(eng.map_len("dialogo"), 1);
    assert_eq!(eng.list_len("inv"), 2);
    assert!(eng.list_contains("inv", &json!("brujula")));
    assert!(eng.list_contains("inv", &json!("pocion")));
}

#[test]
fn reset_clears_lists_and_maps() {
    let mut eng = make_engine(json!({}));
    eng.list_add("loot", json!("oro"));
    eng.list_add("loot", json!("gema"));
    eng.map_set("npc", "estado", json!("aliado"));
    assert_eq!(eng.list_len("loot"), 2);
    assert_eq!(eng.map_len("npc"), 1);

    eng.reset();
    assert!(eng.lists.is_empty());
    assert!(eng.maps.is_empty());
    assert_eq!(eng.list_len("loot"), 0);
    assert_eq!(eng.map_len("npc"), 0);
    assert_eq!(eng.list_get("loot", 1.0), json!(""));
    assert_eq!(eng.map_get("npc", "estado"), json!(""));
}

#[test]
fn blocks_catalog_declares_all_v025_opcodes() {
    let raw = include_str!("../../../assets/blocks_catalog.json");
    let catalog: Value = serde_json::from_str(raw).unwrap();
    let cats = catalog["categories"].as_array().unwrap();
    assert!(cats.iter().any(|c| c["id"] == "data" && c["name"] == "Datos"));

    let blocks = catalog["blocks"].as_array().unwrap();
    let expected = [
        ("list_add", "stack"),
        ("list_get", "reporter"),
        ("list_replace", "stack"),
        ("list_delete", "stack"),
        ("list_clear", "stack"),
        ("list_len", "reporter"),
        ("list_contains", "boolean"),
        ("list_shuffle", "stack"),
        ("map_set", "stack"),
        ("map_get", "reporter"),
        ("map_has", "boolean"),
        ("map_delete", "stack"),
        ("map_clear", "stack"),
        ("map_len", "reporter"),
    ];
    for (op, shape) in expected {
        let found = blocks.iter().find(|b| b["opcode"] == op);
        assert!(found.is_some(), "Missing opcode {} in blocks_catalog.json", op);
        let b = found.unwrap();
        assert_eq!(b["category"], "data");
        assert_eq!(b["shape"], shape);
    }
}

