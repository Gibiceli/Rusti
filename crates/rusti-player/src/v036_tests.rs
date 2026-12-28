use crate::draw_2d::{BlendMode, DrawKind};
use crate::perf_stats::PerfStats;
use crate::project::{parse_blocks, ProjectSettings, RustiProject, SpriteDef};
use crate::renderer_batch::{BatchList, BatchTextureKey, BATCH_VERTEX_FLOATS};
use crate::vm::RustiEngine;
use crate::{HitboxConfig, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

fn make_quad(offset: f32) -> [(f32, f32, f32, f32); 4] {
    [
        (offset, offset, 0.0, 0.0),
        (offset + 10.0, offset, 1.0, 0.0),
        (offset + 10.0, offset + 10.0, 1.0, 1.0),
        (offset, offset + 10.0, 0.0, 1.0),
    ]
}

#[test]
fn batcher_merges_500_sprites_varying_visuals_into_single_draw_call() {
    let mut batch = BatchList::new();
    for i in 0..500usize {
        let t = (i % 100) as f32 / 100.0;
        let tint = [1.0 - t, t, 0.5];
        let alpha = 0.25 + 0.75 * t;
        let flash_color = [1.0, 0.8 * t, 0.2];
        let flash_amount = t * 0.5;
        batch.push_quad(
            BatchTextureKey::Sprite(0, 0),
            BlendMode::Normal,
            make_quad(i as f32),
            tint,
            alpha,
            flash_color,
            flash_amount,
        );
    }
    assert_eq!(batch.draw_calls(), 1);
    assert_eq!(batch.triangle_count(), 1000);
    assert_eq!(batch.vertex_count(), 3000);
    assert_eq!(batch.vertices.len(), 3000 * BATCH_VERTEX_FLOATS);
    assert!(batch.vertices.iter().all(|v| v.is_finite()));

    // Verify per-vertex tint/alpha/flash attributes are preserved for distinct instances.
    let first_r = batch.vertices[4];
    let second_r = batch.vertices[6 * BATCH_VERTEX_FLOATS + 4];
    assert!((first_r - second_r).abs() > 0.005);
}

#[test]
fn batcher_splits_on_blend_mode_or_solid_preserving_depth_order() {
    // 1. BlendMode::Add in the middle splits into 3 batches.
    let mut b_blend = BatchList::new();
    b_blend.push_quad(BatchTextureKey::Sprite(0, 0), BlendMode::Normal, make_quad(0.0), [1.0, 0.0, 0.0], 1.0, [0.0; 3], 0.0);
    b_blend.push_quad(BatchTextureKey::Sprite(0, 0), BlendMode::Add, make_quad(20.0), [0.0, 1.0, 0.0], 1.0, [0.0; 3], 0.0);
    b_blend.push_quad(BatchTextureKey::Sprite(0, 0), BlendMode::Normal, make_quad(40.0), [0.0, 0.0, 1.0], 1.0, [0.0; 3], 0.0);
    assert_eq!(b_blend.draw_calls(), 3);
    assert_eq!(b_blend.batches[0].blend_mode, BlendMode::Normal);
    assert_eq!(b_blend.batches[1].blend_mode, BlendMode::Add);
    assert_eq!(b_blend.batches[2].blend_mode, BlendMode::Normal);
    assert_eq!(b_blend.batches[0].vert_start, 0);
    assert_eq!(b_blend.batches[1].vert_start, 6);
    assert_eq!(b_blend.batches[2].vert_start, 12);
    // Exact order: red -> green -> blue.
    assert_eq!(b_blend.vertices[4], 1.0);
    assert_eq!(b_blend.vertices[6 * BATCH_VERTEX_FLOATS + 5], 1.0);
    assert_eq!(b_blend.vertices[12 * BATCH_VERTEX_FLOATS + 6], 1.0);

    // 2. Solid primitive in the middle also splits into 3 batches.
    let mut b_solid = BatchList::new();
    b_solid.push_quad(BatchTextureKey::Sprite(0, 0), BlendMode::Normal, make_quad(0.0), [1.0; 3], 1.0, [0.0; 3], 0.0);
    b_solid.push_solid_triangles(BlendMode::Normal, &[[0.0, 0.0], [10.0, 0.0], [5.0, 10.0]], [0.2, 0.4, 0.8], 0.9);
    b_solid.push_quad(BatchTextureKey::Sprite(0, 0), BlendMode::Normal, make_quad(40.0), [1.0; 3], 1.0, [0.0; 3], 0.0);
    assert_eq!(b_solid.draw_calls(), 3);
    assert_eq!(b_solid.batches[0].key, BatchTextureKey::Sprite(0, 0));
    assert_eq!(b_solid.batches[1].key, BatchTextureKey::Solid);
    assert_eq!(b_solid.batches[1].vert_count, 3);
    assert_eq!(b_solid.batches[2].key, BatchTextureKey::Sprite(0, 0));
    assert_eq!(b_solid.triangle_count(), 5);
}

#[test]
fn batcher_interleaves_surface_and_font_preserving_inverted_fbo_uvs() {
    let mut batch = BatchList::new();
    let surf_quad = [(10.0, 20.0), (110.0, 20.0), (110.0, 70.0), (10.0, 70.0)];
    batch.push_surface_quad("luz".to_string(), BlendMode::Normal, surf_quad, [1.0; 3], 1.0, [0.0; 3], 0.0);
    batch.push_quad(BatchTextureKey::Font("default".to_string()), BlendMode::Normal, make_quad(0.0), [1.0; 3], 1.0, [0.0; 3], 0.0);
    batch.push_surface_quad("luz".to_string(), BlendMode::Normal, surf_quad, [1.0; 3], 0.5, [0.0; 3], 0.0);

    assert_eq!(batch.draw_calls(), 3);
    assert_eq!(batch.vertex_count(), 18);
    assert_eq!(batch.batches[0].key, BatchTextureKey::Surface("luz".to_string()));
    assert_eq!(batch.batches[1].key, BatchTextureKey::Font("default".to_string()));
    assert_eq!(batch.batches[2].key, BatchTextureKey::Surface("luz".to_string()));

    // Verify FBO vertical UV inversion: top vertices (a, b) have v = 1.0; bottom vertices (c, d) have v = 0.0.
    let v0_uv_v = batch.vertices[3];
    let v1_uv_v = batch.vertices[BATCH_VERTEX_FLOATS + 3];
    let v2_uv_v = batch.vertices[2 * BATCH_VERTEX_FLOATS + 3];
    let v5_uv_v = batch.vertices[5 * BATCH_VERTEX_FLOATS + 3];
    assert_eq!(v0_uv_v, 1.0);
    assert_eq!(v1_uv_v, 1.0);
    assert_eq!(v2_uv_v, 0.0);
    assert_eq!(v5_uv_v, 0.0);
}

#[test]
fn perf_stats_handles_edge_deltas_and_reset_without_nan_or_inf() {
    let mut stats = PerfStats::new();
    for bad in [0.0_f32, f32::NAN, -0.016, f32::INFINITY, f32::NEG_INFINITY] {
        stats.set_frame(bad, bad, f32::NAN, 12, 3, 24);
        assert!(stats.fps.is_finite() && stats.fps >= 0.0);
        assert!(stats.vm_ms.is_finite() && stats.vm_ms == 0.0);
        assert!(stats.render_ms.is_finite() && stats.render_ms == 0.0);
    }
    stats.set_frame(1.0 / 60.0, 0.8, 0.3, 120, 2, 240);
    assert!((stats.fps - 60.0).abs() < 0.5);
    assert_eq!(stats.instances, 120);
    assert_eq!(stats.draw_calls, 2);
    assert_eq!(stats.triangles, 240);
    assert_eq!(stats.format_viewport_summary(true), "60 FPS · 120 inst · 2 dc · VM 0.8ms · GPU 0.3ms");
    assert_eq!(stats.format_viewport_summary(false), "0 FPS · 120 inst · 2 dc · VM 0.0ms · GPU 0.0ms");

    // Reset clears everything cleanly and recovers from corrupted state.
    stats.fps = f32::NAN;
    stats.update_fps(1.0 / 30.0);
    assert!(stats.fps.is_finite() && (stats.fps - 30.0).abs() < 0.5);
    stats.reset();
    assert_eq!(stats, PerfStats::default());
}

#[test]
fn catalog_draw_category_and_moved_opcodes_remain_executable() {
    assert!(RUSTI_VERSION.starts_with("v0."));
    let raw = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json"),
    )
    .unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    let draw_cat = cat["categories"].as_array().unwrap().iter().find(|c| c["id"] == "draw")
        .expect("Missing 'draw' category");
    assert_eq!(draw_cat["name"], "Dibujo / GUI");
    assert_eq!(draw_cat["color"], "#00BFA5");
    assert_eq!(draw_cat["colorSecondary"], "#008E76");

    let blocks = cat["blocks"].as_array().unwrap();
    let moved = [
        "draw_rect", "draw_line", "draw_circle", "draw_triangle",
        "looks_set_nineslice", "looks_clear_nineslice", "draw_nineslice", "draw_sprite_at",
        "surface_create", "surface_set_target", "surface_reset_target", "surface_clear",
        "surface_draw", "surface_free", "surface_exists", "surface_width", "surface_height",
        "draw_text", "draw_text_ext", "looks_set_font", "text_measure_width", "text_measure_height",
    ];
    for op in moved {
        let b = blocks.iter().find(|b| b["opcode"] == op).unwrap_or_else(|| panic!("Missing {}", op));
        assert_eq!(b["category"], "draw", "Opcode {} must be in 'draw'", op);
    }
    for op in ["looks_show", "looks_hide", "looks_set_alpha", "looks_set_tint", "looks_set_blend_mode"] {
        let b = blocks.iter().find(|b| b["opcode"] == op).unwrap();
        assert_eq!(b["category"], "looks", "Opcode {} must stay in 'looks'", op);
    }
    let gui_hat = blocks.iter().find(|b| b["opcode"] == "event_on_draw_gui").unwrap();
    assert_eq!(gui_hat["category"], "events");

    // Verify moved opcodes still execute identically in RustiEngine.
    let blocks_json = json!({
        "hat": { "opcode": "event_on_step", "next": "r", "topLevel": true },
        "r": { "opcode": "draw_rect", "parent": "hat", "next": "t", "inputs": {
            "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "20"]], "H": [1, [4, "10"]],
            "COLOR": [1, [10, "#00BFA5"]], "FILLED": [1, [10, "sí"]]
        }},
        "t": { "opcode": "draw_text", "parent": "r", "inputs": {
            "TEXT": [1, [10, "OK"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]],
            "SIZE": [1, [4, "8"]], "COLOR": [1, [10, "#FFFFFF"]]
        }}
    });
    let sprite = SpriteDef {
        name: "Fx".to_string(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: HitboxConfig::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".to_string(),
        variables: HashMap::new(), costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(), blocks: parse_blocks(&blocks_json), nodes: Vec::new(),
    };
    let mut eng = RustiEngine::from_project(RustiProject {
        name: "v036".to_string(), root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings::default(), extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(),
        objects: vec![sprite], tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    });
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert_eq!(eng.draw_queue.len(), 2);
    assert!(matches!(eng.draw_queue.commands()[0].kind, DrawKind::Rect { .. }));
    assert!(matches!(eng.draw_queue.commands()[1].kind, DrawKind::Text(_)));
}

