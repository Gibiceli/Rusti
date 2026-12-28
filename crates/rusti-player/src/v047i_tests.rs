//! Unit tests for v0.4.7i: extended `ProjectSettings`, `extensions` manifest round-trip,
//! `loading_screen`, `debug_engine`, and `sys_files` VM dispatch.

use crate::project::RustiProject;
use crate::vm::RustiEngine;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn project_settings_and_extensions_round_trip_and_sanitize() {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("rusti_v047i_proj_{}", nanos));
    fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "format": "rusti-project",
        "name": "ExtTest",
        "objectsOrder": [],
        "extensions": ["sys_files", "debug_engine", "loading_screen"],
        "settings": {
            "fpsMode": "fixed",
            "targetFps": 0,
            "stageWidth": 1280,
            "stageHeight": 720,
            "smoothTextures": false,
            "vsync": true,
            "renderScale": 0.5,
            "antialiasingStrength": 0.25,
            "fullscreen": true
        }
    });
    fs::write(dir.join("project.rusti.json"), serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
    let proj = RustiProject::load_from_folder(&dir).unwrap();
    assert_eq!(proj.extensions, vec!["sys_files", "debug_engine", "loading_screen"]);
    assert_eq!(proj.settings.fps_mode, "fixed");
    assert_eq!(proj.settings.target_fps, 0);
    assert!((proj.settings.render_scale - 0.5).abs() < 1e-4);
    assert!((proj.settings.antialiasing_strength - 0.25).abs() < 1e-4);
    assert!(proj.settings.fullscreen);
    assert!(proj.settings.vsync);

    let eng = RustiEngine::from_project(proj);
    assert_eq!(eng.target_fps, 0);
    assert!((eng.render_scale - 0.5).abs() < 1e-4);
    assert!((eng.antialiasing_strength - 0.25).abs() < 1e-4);
    assert!(eng.fullscreen_runtime);

    // Out-of-range values sanitize cleanly.
    let bad = json!({
        "format": "rusti-project",
        "name": "Sanitize",
        "objectsOrder": [],
        "settings": { "targetFps": 999, "renderScale": 0.01, "antialiasingStrength": 5.0 }
    });
    fs::write(dir.join("project.rusti.json"), serde_json::to_string(&bad).unwrap()).unwrap();
    let p2 = RustiProject::load_from_folder(&dir).unwrap();
    assert_eq!(p2.settings.target_fps, 240);
    assert!((p2.settings.render_scale - 0.25).abs() < 1e-4);
    assert!((p2.settings.antialiasing_strength - 1.0).abs() < 1e-4);
    assert!(p2.extensions.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn extension_opcodes_control_engine_loading_and_files() {
    let proj = RustiProject {
        name: "ExtVm".into(),
        root_path: std::env::temp_dir(),
        settings: Default::default(),
        extensions: vec!["sys_files".into(), "debug_engine".into(), "loading_screen".into()],
        events: Vec::new(),
        sounds: Vec::new(),
        objects: Vec::new(),
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    };
    let mut eng = RustiEngine::from_project(proj);
    let mut inputs = HashMap::new();

    inputs.insert("FPS".into(), json!([1, [4, "120"]]));
    assert!(eng.try_exec_extension_command(0, "engine_set_fps", &inputs));
    assert_eq!(eng.target_fps, 120);
    assert_eq!(eng.pending_fps_cap, Some(120));

    inputs.clear();
    inputs.insert("SCALE".into(), json!([1, [4, "50"]]));
    assert!(eng.try_exec_extension_command(0, "engine_set_render_scale", &inputs));
    assert!((eng.render_scale - 0.5).abs() < 1e-4);

    inputs.clear();
    inputs.insert("STRENGTH".into(), json!([1, [4, "35"]]));
    assert!(eng.try_exec_extension_command(0, "engine_set_aa_strength", &inputs));
    assert!((eng.antialiasing_strength - 0.35).abs() < 1e-4);

    inputs.clear();
    inputs.insert("ENABLED".into(), json!([1, [10, "sí"]]));
    assert!(eng.try_exec_extension_command(0, "engine_set_fullscreen", &inputs));
    assert!(eng.fullscreen_runtime);
    assert_eq!(eng.pending_fullscreen, Some(true));

    inputs.clear();
    inputs.insert("TITLE".into(), json!([1, [10, "Nivel 1"]]));
    inputs.insert("SUBTITLE".into(), json!([1, [10, "Inicio"]]));
    assert!(eng.try_exec_extension_command(0, "loading_show", &inputs));
    assert!(eng.loading_screen.active);
    assert_eq!(eng.loading_screen.title, "Nivel 1");

    inputs.clear();
    inputs.insert("PERCENT".into(), json!([1, [4, "72"]]));
    inputs.insert("LABEL".into(), json!([1, [10, "Texturas"]]));
    assert!(eng.try_exec_extension_command(0, "loading_set_progress", &inputs));
    assert!((eng.loading_screen.progress - 72.0).abs() < 1e-4);
    assert_eq!(eng.try_eval_extension_reporter(0, "loading_is_active", &inputs), Some(json!(true)));

    assert!(eng.try_exec_extension_command(0, "loading_hide", &HashMap::new()));
    assert!(!eng.loading_screen.active);

    // time_scale = 0 freezes elapsed simulation while keeping smooth_fps updating.
    inputs.clear();
    inputs.insert("SCALE".into(), json!([1, [4, "0"]]));
    assert!(eng.try_exec_extension_command(0, "engine_set_time_scale", &inputs));
    let el0 = eng.elapsed;
    eng.step(1.0 / 60.0);
    assert!((eng.elapsed - el0).abs() < 1e-6);

    assert_eq!(
        eng.try_eval_extension_reporter(0, "engine_os_name", &HashMap::new()),
        Some(json!(crate::sys_dialog::current_os_name()))
    );

    // Pixel perfect + AA strength synchronization even at render_scale == 1.0.
    inputs.clear();
    inputs.insert("STRENGTH".into(), json!([1, [4, "0"]]));
    assert!(eng.try_exec_extension_command(0, "engine_set_aa_strength", &inputs));
    assert!(!eng.smooth_textures_runtime);
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_is_pixel_perfect", &HashMap::new()), Some(json!(true)));

    inputs.clear();
    inputs.insert("ENABLED".into(), json!([1, [10, "no"]]));
    assert!(eng.try_exec_extension_command(0, "engine_set_pixel_perfect", &inputs));
    assert!(eng.smooth_textures_runtime);
    assert!((eng.antialiasing_strength - 1.0).abs() < 1e-4);
    assert_eq!(eng.try_eval_extension_reporter(0, "engine_is_pixel_perfect", &HashMap::new()), Some(json!(false)));

    // Built-in 8x8 bitmap font stays crisp (GL_NEAREST) even when sprites use smooth filtering.
    assert_eq!(crate::bitmap_font_data::default_font().smooth, Some(false));
    assert!(!crate::bitmap_font_data::default_font().effective_smooth(true));

    // Real loader queue custom steps & live reporters.
    assert!(eng.try_exec_extension_command(0, "loading_reset", &HashMap::new()));
    inputs.clear();
    inputs.insert("LABEL".into(), json!([1, [10, "paso_1"]]));
    assert!(eng.try_exec_extension_command(0, "loading_add_custom", &inputs));
    inputs.insert("LABEL".into(), json!([1, [10, "paso_2"]]));
    assert!(eng.try_exec_extension_command(0, "loading_add_custom", &inputs));
    assert!(eng.try_exec_extension_command(0, "loading_start", &HashMap::new()));
    assert_eq!(eng.try_eval_extension_reporter(0, "loading_total_count", &HashMap::new()), Some(json!(2)));
    assert_eq!(eng.try_eval_extension_reporter(0, "loading_loaded_count", &HashMap::new()), Some(json!(0)));
    assert_eq!(eng.try_eval_extension_reporter(0, "loading_is_active", &HashMap::new()), Some(json!(true)));
    assert!(!eng.loading_screen.overlay_active, "loading_start must NOT force pre-programmed overlay");
    inputs.insert("LABEL".into(), json!([1, [10, "paso_1"]]));
    assert!(eng.try_exec_extension_command(0, "loading_complete_custom", &inputs));
    assert_eq!(eng.try_eval_extension_reporter(0, "loading_progress", &HashMap::new()), Some(json!(50.0)));
    inputs.insert("LABEL".into(), json!([1, [10, "paso_2"]]));
    assert!(eng.try_exec_extension_command(0, "loading_complete_custom", &inputs));
    assert_eq!(eng.try_eval_extension_reporter(0, "loading_is_done", &HashMap::new()), Some(json!(true)));
    assert_eq!(eng.try_eval_extension_reporter(0, "loading_is_active", &HashMap::new()), Some(json!(false)));
}

