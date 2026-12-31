//! Tests for v0.4.10d: `screen_fx` post-FX state/clamping and `lighting_2d` ambient/point/cone lights.

use crate::lighting_2d::{LightKind, MAX_LIGHTS_STATE};
use crate::project::{HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::screen_fx::parse_wipe_mode;
use crate::vm::RustiEngine;
use serde_json::json;
use std::collections::HashMap;

fn make_engine() -> RustiEngine {
    let sp = SpriteDef {
        name: "Fx".into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: vec![], hitbox: HitboxConfig::default(), hitboxes: vec![],
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(),
        costumes: vec![], animations: vec![], rml_sprite: None, category_defs: vec![],
        blocks: HashMap::new(), nodes: vec![],
    };
    RustiEngine::from_project(RustiProject {
        name: "V0410d".into(), root_path: std::env::temp_dir(), settings: ProjectSettings::default(),
        extensions: vec!["screen_fx".into(), "lighting_2d".into()], events: vec![], sounds: vec![],
        objects: vec![sp], tilemaps: vec![], rooms_order: vec![], initial_room: None, rooms: vec![],
    })
}

#[test]
fn screen_fx_defaults_inactive_clamps_and_resets() {
    let mut eng = make_engine();
    assert!(!eng.screen_fx.is_active());
    assert!(eng.post_fx_snapshot().is_none());
    assert_eq!(parse_wipe_mode("circle"), 4);

    let id = eng.pool.sorted_ids()[0];
    assert!(eng.try_exec_extension_command(id, "screenfx_set_blur", &HashMap::from([("AMOUNT".into(), json!([1, [4, "99"]]))])));
    assert!((eng.screen_fx.blur - 16.0).abs() < 1e-4);
    assert!(eng.screen_fx.is_active());
    assert_eq!(eng.try_eval_extension_reporter(id, "screenfx_is_active", &HashMap::new()), Some(json!(true)));
    assert_eq!(eng.try_eval_extension_reporter(id, "screenfx_get_blur", &HashMap::new()), Some(json!(16.0)));

    assert!(eng.try_exec_extension_command(id, "screenfx_set_vignette", &HashMap::from([("STRENGTH".into(), json!([1, [4, "0.6"]])), ("RADIUS".into(), json!([1, [4, "0.5"]]))])));
    assert!(eng.try_exec_extension_command(id, "screenfx_set_rain", &HashMap::from([("INTENSITY".into(), json!([1, [4, "0.8"]])), ("COLOR".into(), json!([1, [9, "#6680cc"]])), ("SCALE".into(), json!([1, [4, "1.5"]]))])));
    assert!(eng.post_fx_snapshot().is_some());

    assert!(eng.try_exec_extension_command(id, "screenfx_set_rain_ex", &HashMap::from([("INTENSITY".into(), json!([1, [4, "0.9"]])), ("COLOR".into(), json!([1, [9, "#7394e0"]])), ("SCALE".into(), json!([1, [4, "1.0"]])), ("SPEED".into(), json!([1, [4, "9.0"]])), ("SLANT".into(), json!([1, [4, "-2.0"]])), ("REFRACT".into(), json!([1, [4, "5.0"]]))])));
    assert!((eng.screen_fx.rain_speed - 5.0).abs() < 1e-4);
    assert!((eng.screen_fx.rain_slant + 1.0).abs() < 1e-4);
    assert!((eng.screen_fx.rain_refract - 3.0).abs() < 1e-4);

    assert!(eng.try_exec_extension_command(id, "screenfx_set_rain_mask", &HashMap::from([("SURFACE".into(), json!([1, [10, "rain_mask"]]))])));
    assert_eq!(eng.screen_fx.rain_mask_surface.as_deref(), Some("rain_mask"));
    assert!(eng.try_exec_extension_command(id, "screenfx_set_rain_mask", &HashMap::from([("SURFACE".into(), json!([1, [10, ""]]))])));
    assert_eq!(eng.screen_fx.rain_mask_surface, None);

    assert!(eng.try_exec_extension_command(id, "screenfx_clear", &HashMap::new()));
    assert!(!eng.screen_fx.is_active());
    assert!(eng.post_fx_snapshot().is_none());

    assert!(eng.try_exec_extension_command(id, "screenfx_set_wet_lens", &HashMap::from([("AMOUNT".into(), json!([1, [4, "0.7"]])), ("SCALE".into(), json!([1, [4, "1.2"]])), ("SPEED".into(), json!([1, [4, "1.0"]])), ("DISTORT".into(), json!([1, [4, "1.5"]])), ("FOG".into(), json!([1, [4, "0.6"]])), ("LIGHT_REACT".into(), json!([1, [4, "1.4"]]))])));
    assert!(eng.screen_fx.is_active());
    assert!((eng.screen_fx.wet_amount - 0.7).abs() < 1e-4 && (eng.screen_fx.wet_fog - 0.6).abs() < 1e-4);
    eng.reset();
    assert!(!eng.screen_fx.is_active());
    assert_eq!(eng.screen_fx.rain_mask_surface, None);
}

#[test]
fn lighting_2d_ambient_upsert_cone_cap_and_reset() {
    let mut eng = make_engine();
    let id = eng.pool.sorted_ids()[0];
    assert!(!eng.lighting.is_active());
    assert_eq!(eng.try_eval_extension_reporter(id, "light_count", &HashMap::new()), Some(json!(0)));

    assert!(eng.try_exec_extension_command(id, "light_set_ambient", &HashMap::from([("COLOR".into(), json!([1, [9, "#101830"]])), ("STRENGTH".into(), json!([1, [4, "0.85"]]))])));
    assert!(eng.lighting.is_active());
    assert!(eng.post_fx_snapshot().is_some());

    assert!(eng.try_exec_extension_command(id, "light_set_point", &HashMap::from([("ID".into(), json!([1, [10, "lamp"]])), ("X".into(), json!([1, [4, "100"]])), ("Y".into(), json!([1, [4, "50"]])), ("RADIUS".into(), json!([1, [4, "200"]])), ("COLOR".into(), json!([1, [9, "#ffd080"]])), ("INTENSITY".into(), json!([1, [4, "1.2"]]))])));
    assert!(eng.try_exec_extension_command(id, "light_set_cone", &HashMap::from([("ID".into(), json!([1, [10, "lamp"]])), ("X".into(), json!([1, [4, "10"]])), ("Y".into(), json!([1, [4, "20"]])), ("ANGLE".into(), json!([1, [4, "45"]])), ("SPREAD".into(), json!([1, [4, "60"]])), ("RADIUS".into(), json!([1, [4, "300"]])), ("COLOR".into(), json!([1, [9, "#ffffff"]])), ("INTENSITY".into(), json!([1, [4, "1.0"]]))])));
    assert_eq!(eng.lighting.lights.len(), 1, "mismo ID debe actualizar en vez de duplicar");
    assert!(matches!(eng.lighting.lights[0].1, LightKind::Cone { .. }));

    for i in 0..(MAX_LIGHTS_STATE + 10) {
        eng.lighting.upsert(&format!("l{}", i), LightKind::Point { x: 0.0, y: 0.0, radius: 50.0, color: [1.0; 3], intensity: 1.0 });
    }
    assert_eq!(eng.lighting.lights.len(), MAX_LIGHTS_STATE);

    assert!(eng.try_exec_extension_command(id, "light_remove", &HashMap::from([("ID".into(), json!([1, [10, "l73"]]))])));
    assert_eq!(eng.lighting.lights.len(), MAX_LIGHTS_STATE - 1);

    eng.reset();
    assert!(!eng.lighting.is_active());
    assert_eq!(eng.lighting.lights.len(), 0);
    assert!(!eng.screen_fx.is_active());
}
