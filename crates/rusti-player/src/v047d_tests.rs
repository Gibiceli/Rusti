use crate::project::{ProjectSettings, RustiProject};
use crate::vm_helpers::val_to_str;
use crate::{RustiEngine, RUSTI_VERSION};
use serde_json::json;
use std::path::Path;

#[test]
fn v047d_val_to_str_strips_integral_dot_zero() {
    assert!(RUSTI_VERSION.starts_with("v0.4.7"));
    assert_eq!(val_to_str(&json!(0.0)), "0");
    assert_eq!(val_to_str(&json!(-0.0)), "0");
    assert_eq!(val_to_str(&json!(1.0)), "1");
    assert_eq!(val_to_str(&json!(240.0)), "240");
    assert_eq!(val_to_str(&json!(-42.0)), "-42");
    assert_eq!(val_to_str(&json!(1.5)), "1.5");
    assert_eq!(val_to_str(&json!(true)), "true");
    assert_eq!(val_to_str(&json!("hola")), "hola");
}

#[test]
fn v047d_map_keys_match_float_and_int_strings() {
    let mut eng = RustiEngine::from_project(RustiProject {
        name: "TestV047d".to_string(),
        root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: Vec::new(),
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    });
    eng.map_set("gm_g_hp", "1", json!(240));
    let key_from_float = val_to_str(&json!(0.0_f64 + 1.0_f64));
    assert_eq!(key_from_float, "1");
    assert_eq!(eng.map_get("gm_g_hp", &key_from_float), json!(240));
}
