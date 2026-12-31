pub mod animation;
pub mod atlas_xml;
pub mod audio; mod audio_async; mod audio_clock; mod audio_external; mod audio_master; mod audio_poll; mod audio_track;
pub mod bitmap_font_data; pub mod bitmap_text;
pub mod bytecode; mod bytecode_compiler; mod bytecode_compiler_ext; mod bytecode_expr; mod bytecode_vm;
pub mod costume; pub mod costume_metrics; mod costume_svg;
pub mod draw_2d; pub mod draw_gui; pub mod draw_part; pub mod input; pub mod instances;
pub mod loading_screen; pub mod lighting_2d; pub mod nineslice; pub mod nodes; pub mod pen_canvas; pub mod perf_stats; pub mod physics; pub mod physics_ext; pub mod physics_scale;
pub mod project; pub mod project_types; pub mod raycast; pub mod renderer_batch; pub mod runtime_json;
pub mod rml; pub mod rml_bridge; mod rml_frame; pub mod room_render; pub mod rooms; pub mod runtime_atlas; pub mod screen_fx; pub mod sprite_fx;
pub mod sounds; pub mod surfaces; pub mod svg_dynamic; pub mod sys_dialog; pub mod text_input; mod text_style; pub mod math_easing; pub mod tilemap; pub mod tilemap_render; pub mod vector_draw;
pub mod vm; mod vm_anim; mod vm_api; mod vm_collections; mod vm_control; mod vm_eval;
mod vm_events; mod vm_exec; mod vm_extensions; mod vm_helpers; mod vm_math; mod vm_object_sense; mod vm_procedures;
mod vm_rooms; mod vm_sound; mod vm_sync; mod vm_text; pub mod vm_visuals; mod vm_world_ops;

#[cfg(feature = "gui")] pub mod player_hud;
#[cfg(feature = "gui")] pub mod renderer;
#[cfg(feature = "gui")] pub mod renderer_batch_gl;
#[cfg(feature = "gui")] mod renderer_overlays;
#[cfg(feature = "gui")] pub mod renderer_room_gl;
#[cfg(feature = "gui")] pub mod room_bg_gl;
#[cfg(feature = "gui")] pub mod renderer_primitives;
#[cfg(feature = "gui")] pub mod renderer_scale_gl;
#[cfg(feature = "gui")] mod renderer_rain_wet_glsl;
#[cfg(feature = "gui")] pub mod renderer_screen_fx;
#[cfg(feature = "gui")] mod renderer_screen_fx_glsl;
#[cfg(feature = "gui")] pub mod renderer_shaders;
#[cfg(feature = "gui")] pub mod renderer_sprite_fx;
#[cfg(feature = "gui")] mod renderer_sprite_fx_glsl;
#[cfg(feature = "gui")] pub mod renderer_surfaces;
#[cfg(feature = "gui")] pub mod renderer_text;

pub const RUSTI_VERSION: &str = "v0.4.10";

pub use animation::{AnimFrameRef, AnimLoopMode, AnimState, AnimationDef, AtlasFrame, AtlasFrameQuadParams};
pub use audio::AudioEngine;
pub use bitmap_font_data::{default_font, load_custom_font, BitmapFont, GlyphEntry, ProportionalGlyph};
pub use bitmap_text::{build_text_quads, measure_text, TextAlign, TextDraw, TextQuad};
pub use bytecode::{CompiledProgram, CompiledScript, ExprOp, Op, VarSlot, VarStore, VarTable};
pub use costume_metrics::CostumeMetrics;
pub use draw_2d::{BlendMode, DrawCommand, DrawItem, DrawKind, DrawQueue};
pub use draw_gui::gui_to_screen;
pub use nineslice::{build_nineslice_quads, NineSlice, NineSliceQuad};
pub use perf_stats::PerfStats;
pub use renderer_batch::{BatchList, BatchTextureKey, RenderBatch, SceneBatchScratch, BATCH_VERTEX_FLOATS};
pub use rooms::{RoomAssetStamp, RoomDef, RoomInstanceDef, RoomLayer, RoomLayerKind, RoomRuntimeState};
pub use sounds::SoundAsset;
pub use surfaces::{SurfaceManager, SurfacePassOp, SurfaceSpec};

pub use input::InputState;
pub use instances::{Instance, ObjectTemplate};
pub use nodes::{NodeDef, NodeKind};
pub use physics_ext::{MoveCollideResult, RaycastHit};
pub use project::{CategoryCollisionDef, HitboxConfig, NamedHitbox, RustiProject, TilemapData};
pub use rml::{
    parse_rml, serialize_rml, RmlCategory, RmlHitbox, RmlLoopMode, RmlPivot, RmlSensor,
    RmlSensorShape, RmlSettings, RmlSmooth, RmlSprite, RmlSvgScale,
};
pub use vm::RustiEngine;

#[cfg(test)] mod instance_tests;
#[cfg(test)] mod v021b_tests;
#[cfg(test)] mod v022a_tests;
#[cfg(test)] mod v022b_tests;
#[cfg(test)] mod v023_tests;
#[cfg(test)] mod v024_tests;
#[cfg(test)] mod v025_tests;
#[cfg(test)] mod v026_tests;
#[cfg(test)] mod v031_tests;
#[cfg(test)] mod v032_tests;
#[cfg(test)] mod v033_tests;
#[cfg(test)] mod v034_tests;
#[cfg(test)] mod v035_tests;
#[cfg(test)] mod v036_tests;
#[cfg(test)] mod v037_tests;
#[cfg(test)] mod v041_tests;
#[cfg(test)] mod v042_tests;
#[cfg(test)] mod v042c_tests;
#[cfg(test)] mod v043_tests;
#[cfg(test)] mod v045_tests;
#[cfg(test)] mod v045b_tests;
#[cfg(test)] mod v045e_tests;
#[cfg(test)] mod v047_tests; #[cfg(test)] mod v047b_tests; #[cfg(test)] mod v047c_tests; #[cfg(test)] mod v047d_tests; #[cfg(test)] mod v047e_tests; #[cfg(test)] mod v047f_tests; #[cfg(test)] mod v047g_tests;
#[cfg(test)] mod v047h_tests; #[cfg(test)] mod v047i_tests; #[cfg(test)] mod v047k_tests; #[cfg(test)] mod v048_ui_tests; #[cfg(test)] mod v048_pen_tests; #[cfg(test)] mod v049b_tests; #[cfg(test)] mod v049c_tests; #[cfg(test)] mod v049d_tests; #[cfg(test)] mod v0410_tests; #[cfg(test)] mod v0410b_tests; #[cfg(test)] mod v0410c_tests; #[cfg(test)] mod v0410d_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;
    use std::path::Path;

    fn make_engine_with_blocks(
        hitbox: HitboxConfig,
        blocks_json: serde_json::Value,
    ) -> RustiEngine {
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
                project::BlockDef {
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

        let sprite = project::SpriteDef {
            name: "Dango".to_string(),
            is_stage: false,
            folder: "Jugador".to_string(),
            spawn_on_start: true,
            tags: Vec::new(),
            hitbox,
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
            costumes: Vec::new(),
            animations: Vec::new(),
            rml_sprite: None,
            category_defs: Vec::new(),
            blocks,
            nodes: Vec::new(),
        };

        let proj = RustiProject {
            name: "Test".to_string(),
            root_path: Path::new(".").to_path_buf(),
            settings: project::ProjectSettings::default(),
            extensions: Vec::new(),
            events: Vec::new(),
            sounds: Vec::new(),
            objects: vec![sprite],
            tilemaps: vec![project::TilemapData {
                name: "m1".to_string(),
                tile_size: 32.0,
                cols: 15,
                rows: 12,
                palette: vec![
                    project::TilePaletteEntry {
                        id: 0,
                        name: "Vacío".to_string(),
                        color: None,
                        solid: false,
                    },
                    project::TilePaletteEntry {
                        id: 1,
                        name: "Piedra".to_string(),
                        color: Some("#4a5d54".to_string()),
                        solid: true,
                    },
                ],
                layers: vec![project::TileLayer {
                    id: "colision".to_string(),
                    name: "Colisión".to_string(),
                    visible: true,
                    solid: true,
                    data: vec![0; 15 * 12], transforms: Vec::new(),
                }], tileset: None, solid_tiles: Vec::new(),
            }],
            rooms_order: Vec::new(),
            initial_room: None,
            rooms: Vec::new(),
        };

        RustiEngine::from_project(proj)
    }

    #[test]
    fn delta_time_moves_same_distance_at_30_60_120_fps() {
        let blocks = json!({
            "hat": { "opcode": "event_whenflagclicked", "next": "loop", "topLevel": true },
            "loop": { "opcode": "control_forever", "parent": "hat", "inputs": { "SUBSTACK": [2, "mv"] } },
            "mv": { "opcode": "rustiTime_moveWithDt", "parent": "loop", "inputs": { "PX_SEG": [1, [4, "180"]] } }
        });

        let mut distances = Vec::new();
        for fps in [30usize, 60, 120] {
            let mut eng = make_engine_with_blocks(HitboxConfig::default(), blocks.clone());
            eng.start_green_flag();
            let dt = 1.0 / (fps as f32);
            for _ in 0..fps {
                eng.step(dt);
            }
            distances.push(eng.sprites[0].x);
        }

        for d in &distances {
            assert!(
                (*d - 180.0).abs() < 0.1,
                "Expected ~180px after 1s, got {} (all: {:?})",
                d,
                distances
            );
        }
    }

    #[test]
    fn optional_hitbox_none_never_bounces_and_circle_bounces_at_border() {
        let blocks = json!({
            "hat": { "opcode": "event_whenflagclicked", "next": "bounce", "topLevel": true },
            "bounce": { "opcode": "motion_ifonedgebounce", "parent": "hat" }
        });

        // shape = none -> never bounces even far past edge
        let mut eng_none = make_engine_with_blocks(HitboxConfig::default(), blocks.clone());
        eng_none.sprites[0].x = 230.0;
        eng_none.sprites[0].direction = 90.0;
        eng_none.start_green_flag();
        eng_none.step(1.0 / 60.0);
        assert_eq!(eng_none.sprites[0].x, 230.0);
        assert_eq!(eng_none.sprites[0].direction, 90.0);

        // shape = circle (radius 25) at x=230 -> right edge 255 > 240 -> bounces to x=215, dir=-90
        let circle_hb = HitboxConfig {
            shape: "circle".to_string(),
            radius: 25.0,
            ..Default::default()
        };
        let mut eng_circle = make_engine_with_blocks(circle_hb, blocks);
        eng_circle.sprites[0].x = 230.0;
        eng_circle.sprites[0].direction = 90.0;
        eng_circle.start_green_flag();
        eng_circle.step(1.0 / 60.0);
        assert!((eng_circle.sprites[0].x - 215.0).abs() < 0.1);
        assert!((eng_circle.sprites[0].direction + 90.0).abs() < 0.1);
    }

    #[test]
    fn tilemap_solid_collision_and_camera_smooth_follow() {
        let hb = HitboxConfig {
            shape: "box".to_string(),
            width: 30.0,
            height: 30.0,
            ..Default::default()
        };
        let blocks = json!({
            "hat": { "opcode": "event_whenflagclicked", "next": "cam", "topLevel": true },
            "cam": {
                "opcode": "pmCamera_followTargetSmooth",
                "parent": "hat",
                "inputs": {
                    "TARGET": [1, [10, "Dango"]],
                    "SMOOTH": [1, [4, "0.5"]]
                }
            }
        });
        let mut eng = make_engine_with_blocks(hb, blocks);
        eng.sprites[0].x = 100.0;
        eng.sprites[0].y = 40.0;
        eng.start_green_flag();
        eng.step(1.0 / 60.0);
        assert!((eng.camera.x - 50.0).abs() < 0.1);
        assert!((eng.camera.y - 20.0).abs() < 0.1);

        // Air cell is not solid
        assert!(!physics::is_hitbox_touching_solid(
            0.0,
            0.0,
            100.0,
            &eng.sprites[0].hitbox,
            &eng.tilemaps[0]
        ));
        // Place solid tile at world (0,0)
        let (col, row) = physics::world_to_tile(0.0, 0.0, &eng.tilemaps[0]);
        eng.tilemaps[0].set_tile("colision", col, row, 1);
        assert!(physics::is_hitbox_touching_solid(
            0.0,
            0.0,
            100.0,
            &eng.sprites[0].hitbox,
            &eng.tilemaps[0]
        ));
    }

    #[test]
    fn rasterizes_dango_svg_with_real_colors() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dango_path = std::env::temp_dir().join(format!("rusti_dango_{}.svg", nanos));
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96">
          <circle cx="24" cy="48" r="20" fill="#fcb1e3"/>
          <circle cx="48" cy="48" r="20" fill="#ffd983"/>
          <circle cx="72" cy="48" r="20" fill="#a6d388"/>
        </svg>"##;
        std::fs::write(&dango_path, svg).unwrap();
        let img = costume::load_costume_image(&dango_path, "svg");
        let _ = std::fs::remove_file(&dango_path);
        assert!(img.width >= 64 && img.height >= 64);

        let (mut opaque_count, mut found_pink, mut found_yellow, mut found_green) = (0usize, false, false, false);
        for px in img.rgba.chunks_exact(4) {
            if px[3] > 200 {
                opaque_count += 1;
                if px[0] > 235 && px[1] > 160 && px[2] > 210 { found_pink = true; }
                if px[0] > 235 && px[1] > 200 && px[2] < 155 { found_yellow = true; }
                if px[0] < 190 && px[1] > 195 && px[2] < 160 { found_green = true; }
            }
        }
        assert!(opaque_count > 500, "Expected opaque dango pixels, got {}", opaque_count);
        assert!(found_pink, "Expected pink dango ball (#fcb1e3)");
        assert!(found_yellow, "Expected yellow dango ball (#ffd983)");
        assert!(found_green, "Expected green dango ball (#a6d388)");
    }

    #[test]
    fn loads_demo_rusti_folder_cleanly() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("rusti_demo_load_{}", nanos));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("objects/Dango/costumes")).unwrap();
        std::fs::write(root.join("project.rusti.json"), r#"{"format":"rusti-project","name":"SelfContained","objectsOrder":["Dango"],"settings":{"stageWidth":480,"stageHeight":360}}"#).unwrap();
        std::fs::write(root.join("objects/Dango/costumes/dango.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#fcb1e3"/></svg>"##).unwrap();
        std::fs::write(root.join("objects/Dango/object.json"), r#"{"name":"Dango","isStage":false,"currentCostume":0,"costumes":[{"name":"dango","dataFormat":"svg","file":"costumes/dango.svg","rotationCenterX":16,"rotationCenterY":16}]}"#).unwrap();
        std::fs::write(root.join("objects/Dango/blocks.json"), r#"{"h":{"opcode":"event_whenflagclicked","next":"m","topLevel":true},"m":{"opcode":"motion_changexby","parent":"h","inputs":{"DX":[1,[4,"5"]]}}}"#).unwrap();

        let mut eng = RustiEngine::load_from_folder(&root).unwrap();
        assert!(!eng.sprites.is_empty());
        eng.start_green_flag();
        eng.step(1.0 / 60.0);
        assert_eq!(eng.snapshot_json()["ticks"], 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}

