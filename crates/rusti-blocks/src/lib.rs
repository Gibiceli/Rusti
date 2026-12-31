pub mod block_anim;
pub mod bubble;
pub mod canvas;
pub mod canvas_drag;
pub mod canvas_paint;
pub mod catalog;
pub mod collapse;
pub mod color_input;
pub mod comments;
pub mod comments_ui;
pub mod context_menu;
pub mod custom_blocks;
pub mod custom_blocks_modal;
pub mod custom_blocks_paint;
pub mod drag;
pub mod empty_menu;
pub mod events_ui;
pub mod hit_test;
pub mod inline_inputs;
pub mod join_controls;
pub mod key_picker;
pub mod layout;
pub mod layout_cache;
pub mod multi_branch;
pub mod multi_branch_paint;
pub mod object_drop;
pub mod ops;
pub mod palette;
pub mod palette_preview;
pub mod quick_add;
pub mod reporters;
pub mod script_persist;
pub mod searchable_dropdown;
pub mod shapes;
pub mod snap;
pub mod variables_ui;
pub mod viewport_nav;

pub use bubble::{BubbleRequest, InspectBubble};
pub use canvas::BlocksCanvas;
pub use catalog::{BlockCatalog, BlockShape, BlockSpec, CategoryDef, InputSpec, ThemeTokens};
pub use custom_blocks::{CustomBlockAction, CustomBlockDef, CustomParam, ParamKind};
pub use events_ui::{EventAction, EventsUiState};
pub use variables_ui::{VariableAction, VariableItem};

#[cfg(test)]
mod canvas_tests;
#[cfg(test)]
mod custom_blocks_tests;
#[cfg(test)]
mod multi_branch_tests;
#[cfg(test)]
mod palette_preview_tests;
#[cfg(test)]
mod patch_26c_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Rect, Vec2};
    use rusti_player::RustiProject;

    fn is_monotone_x(pts: &[Pos2]) -> bool {
        pts.windows(2).all(|w| w[1].x + 1e-4 >= w[0].x)
    }

    #[test]
    fn loads_embedded_blocks_catalog_with_all_categories() {
        let cat = BlockCatalog::load_embedded().expect("embedded catalog should load");
        assert!(cat.categories.len() >= 9);
        assert!(cat.blocks.len() >= 60);
        assert!(cat.get_block("event_whenflagclicked").is_some());
        assert!(cat.get_block("pmCamera_followTargetSmooth").is_some());
        assert!(cat.get_block("rustiTime_changeXYWithDt").is_some());
    }

    #[test]
    fn resolves_demo_rusti_folder_blocks_against_catalog() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let blocks = serde_json::json!({
            "h": { "opcode": "event_whenflagclicked", "next": "lp", "topLevel": true },
            "lp": { "opcode": "control_forever", "parent": "h", "inputs": { "SUBSTACK": [2, "mv"] } },
            "mv": { "opcode": "rustiTime_moveWithDt", "parent": "lp", "inputs": { "PX_SEG": [1, [4, "160"]] } }
        });
        let proj = RustiProject {
            name: "DemoMem".into(),
            root_path: std::path::PathBuf::from("."),
            settings: Default::default(),
            extensions: Vec::new(),
            events: Vec::new(),
            sounds: Vec::new(),
            objects: vec![rusti_player::project::SpriteDef {
                name: "Dango".into(), is_stage: false, folder: String::new(), spawn_on_start: true,
                tags: Vec::new(), hitbox: Default::default(), hitboxes: Vec::new(),
                x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
                current_costume: 0, rotation_style: "all around".into(), variables: Default::default(),
                costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
                blocks: rusti_player::project::parse_blocks(&blocks), nodes: Vec::new(),
            }],
            tilemaps: Vec::new(),
            rooms_order: Vec::new(),
            initial_room: None,
            rooms: Vec::new(),
        };
        let dango = proj.objects.iter().find(|o| o.name == "Dango").unwrap();
        assert!(!dango.blocks.is_empty());
        for blk in dango.blocks.values() {
            assert!(
                cat.get_block(&blk.opcode).is_some() || blk.shadow,
                "Opcode no encontrado en catálogo: {}",
                blk.opcode
            );
        }
    }

    #[test]
    fn hat_has_curved_dome_and_bottom_notch() {
        let rect = Rect::from_min_size(Pos2::new(20.0, 40.0), Vec2::new(220.0, 32.0));
        let (top, bottom) = shapes::build_block_edges(rect, BlockShape::Hat, 1.0);
        assert!(is_monotone_x(&top));
        assert!(is_monotone_x(&bottom));
        assert!(top.iter().any(|p| p.y < rect.min.y - 6.0));
        assert!(bottom.iter().any(|p| p.y > rect.max.y + 3.0));
    }

    #[test]
    fn stack_has_top_and_bottom_notches() {
        let rect = Rect::from_min_size(Pos2::new(20.0, 40.0), Vec2::new(220.0, 30.0));
        let (top, bottom) = shapes::build_block_edges(rect, BlockShape::Stack, 1.0);
        assert!(is_monotone_x(&top));
        assert!(is_monotone_x(&bottom));
        assert!(top.iter().any(|p| p.y > rect.min.y + 3.0));
        assert!(bottom.iter().any(|p| p.y > rect.max.y + 3.0));
    }

    #[test]
    fn cap_has_top_notch_and_flat_bottom() {
        let rect = Rect::from_min_size(Pos2::new(20.0, 40.0), Vec2::new(220.0, 30.0));
        let (top, bottom) = shapes::build_block_edges(rect, BlockShape::Cap, 1.0);
        assert!(is_monotone_x(&top));
        assert!(is_monotone_x(&bottom));
        assert!(top.iter().any(|p| p.y > rect.min.y + 3.0));
        assert!(bottom.iter().all(|p| p.y <= rect.max.y + 0.01));
    }

    #[test]
    fn nested_boolean_expands_parent_and_ejects_without_deleting() {
        use rusti_player::project::BlockDef;
        use serde_json::json;
        use std::collections::HashMap;
        let cat = BlockCatalog::load_embedded().unwrap();
        let mut blocks = HashMap::from([
            ("k1".into(), BlockDef {
                opcode: "sensing_keypressed".into(), next: None, parent: Some("or1".into()),
                inputs: HashMap::from([("KEY_OPTION".into(), json!([1, [10, "d"]]))]),
                fields: HashMap::new(), shadow: false, top_level: false, collapsed: false,
            }),
            ("or1".into(), BlockDef {
                opcode: "operator_or".into(), next: None, parent: Some("if1".into()),
                inputs: HashMap::from([("OPERAND1".into(), json!([2, "k1"]))]),
                fields: HashMap::new(), shadow: false, top_level: false, collapsed: false,
            }),
            ("if1".into(), BlockDef {
                opcode: "control_if".into(), next: None, parent: None,
                inputs: HashMap::from([("CONDITION".into(), json!([2, "or1"]))]),
                fields: HashMap::new(), shadow: false, top_level: true, collapsed: false,
            }),
            ("k2".into(), BlockDef {
                opcode: "sensing_keypressed".into(), next: None, parent: None,
                inputs: HashMap::from([("KEY_OPTION".into(), json!([1, [10, "a"]]))]),
                fields: HashMap::new(), shadow: false, top_level: true, collapsed: false,
            }),
        ]);
        let (w_nested, h_nested) = reporters::measure_block_header("if1", &cat, &blocks, 1.0, 0);
        assert!(h_nested > 30.0, "control_if debe crecer en alto con booleano anidado");
        assert!(w_nested > 180.0, "control_if debe crecer en ancho con operator_or");

        let target = reporters::SlotDropTarget {
            parent_id: "if1".into(), slot_name: "CONDITION".into(),
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(40.0, 20.0)),
            is_boolean: true, occupied_id: Some("or1".into()),
        };
        let (mut dropped, mut z) = (HashMap::new(), Vec::new());
        let ejected = reporters::apply_expr_drop("k2", &target, &mut blocks, &mut dropped, &mut z, Pos2::new(10.0, 10.0));
        assert_eq!(ejected.as_deref(), Some("or1"));
        assert!(blocks["or1"].top_level && blocks["or1"].parent.is_none());
        assert!(dropped.contains_key("or1"));
        assert_eq!(blocks["if1"].inputs["CONDITION"], json!([2, "k2"]));

        reporters::detach_expr_from_parent("k2", "if1", "CONDITION", &mut blocks, &cat);
        assert!(!blocks["if1"].inputs.contains_key("CONDITION"));
        assert!(blocks["k2"].top_level && blocks["k2"].parent.is_none());
    }
}

#[cfg(test)]
mod patch_1_8d_tests {
    use super::*;
    use egui::{Pos2, Rect, Vec2};

    #[test]
    fn left_anchor_snap_and_permissive_slotting_work() {
        let anchor = snap::expr_left_anchor(Pos2::new(100.0, 40.0), 24.0, 1.0);
        assert_eq!(anchor, Pos2::new(112.0, 52.0));

        assert!(reporters::slot_accepts_expr("number", BlockShape::Boolean));
        assert!(reporters::slot_accepts_expr("string", BlockShape::Boolean));
        assert!(reporters::slot_accepts_expr("menu", BlockShape::Reporter));
        assert!(reporters::slot_accepts_expr("menu", BlockShape::Boolean));
        assert!(reporters::slot_accepts_expr("boolean", BlockShape::Boolean));
        assert!(!reporters::slot_accepts_expr("boolean", BlockShape::Reporter));
        assert!(!reporters::slot_accepts_expr("field", BlockShape::Reporter));
        assert!(!reporters::slot_accepts_expr("substack", BlockShape::Reporter));

        let cat = BlockCatalog::load_embedded().unwrap();
        let tilemap = cat.blocks_in_category("tilemap");
        assert_eq!(tilemap.len(), 10);
        assert!(cat.blocks_in_category("sensing").iter().all(|b| b.opcode != "sensing_timer"));
        assert!(cat.get_block("sensing_timer").is_some());
        assert!(cat.blocks_in_category("camera").iter().all(|b| b.opcode != "pmCamera_moveSteps"));
        assert!(cat.get_block("pmCamera_moveSteps").is_some());

        let r = Rect::from_min_size(Pos2::new(100.0, 40.0), Vec2::new(120.0, 24.0));
        assert!(snap::expr_left_anchor(r.min, r.height(), 1.0).x < r.center().x);
    }

    #[test]
    fn demo_test_v019_loads_resolves_catalog_and_simulates() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("rusti_blocks_v019_{}", nanos));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("objects/Stage")).unwrap();
        std::fs::create_dir_all(dir.join("objects/Player/scripts")).unwrap();
        std::fs::create_dir_all(dir.join("objects/Player/costumes")).unwrap();
        for extra in ["Meta", "Trampa", "Coin"] {
            std::fs::create_dir_all(dir.join("objects").join(extra)).unwrap();
            std::fs::write(dir.join("objects").join(extra).join("object.json"), format!(r#"{{"name":"{extra}","isStage":false}}"#)).unwrap();
            std::fs::write(dir.join("objects").join(extra).join("blocks.json"), "{}").unwrap();
        }
        std::fs::create_dir_all(dir.join("tilemaps")).unwrap();
        std::fs::write(dir.join("tilemaps/arena.tilemap.json"), r#"{"name":"arena","tileSize":32,"cols":15,"rows":11,"palette":[{"id":0,"name":"air","solid":false},{"id":1,"name":"wall","solid":true}],"layers":[{"id":"ground","name":"ground","visible":true,"solid":true,"data":[]}]}"#).unwrap();
        std::fs::write(dir.join("project.rusti.json"), r#"{"format":"rusti-project","name":"TestV019","objectsOrder":["Stage","Player","Meta","Trampa","Coin"],"settings":{"stageWidth":480,"stageHeight":360}}"#).unwrap();
        std::fs::write(dir.join("objects/Stage/object.json"), r#"{"name":"Stage","isStage":true,"variables":{"v_t":["tecla_turbo","shift"]}}"#).unwrap();
        std::fs::write(dir.join("objects/Stage/blocks.json"), "{}").unwrap();
        std::fs::write(dir.join("objects/Player/costumes/p.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28"><rect width="28" height="28" fill="#3b82f6"/></svg>"##).unwrap();
        std::fs::write(dir.join("objects/Player/object.json"), r#"{"name":"Player","isStage":false,"currentCostume":0,"costumes":[{"name":"p","dataFormat":"svg","file":"costumes/p.svg","rotationCenterX":14,"rotationCenterY":14}],"nodes":[{"id":"s1","kind":"script","name":"Mov","file":"blocks.json"},{"id":"s2","kind":"script","name":"Col","file":"scripts/s2.blocks.json"},{"id":"c1","kind":"costume","name":"Disfraz"},{"id":"h1","kind":"hitbox","name":"Hitbox"}]}"#).unwrap();
        let blocks = serde_json::json!({
            "h": { "opcode": "event_whenflagclicked", "next": "lp", "topLevel": true },
            "lp": { "opcode": "control_forever", "parent": "h", "inputs": { "SUBSTACK": [2, "if_d"] } },
            "if_d": { "opcode": "control_if", "parent": "lp", "inputs": { "CONDITION": [2, "kd"], "SUBSTACK": [2, "if_sh"] } },
            "kd": { "opcode": "sensing_keypressed", "parent": "if_d", "inputs": { "KEY_OPTION": [1, [10, "d"]] } },
            "if_sh": { "opcode": "control_if", "parent": "if_d", "inputs": { "CONDITION": [2, "ks"], "SUBSTACK": [2, "mv"] } },
            "ks": { "opcode": "sensing_keypressed", "parent": "if_sh", "inputs": { "KEY_OPTION": [1, [12, "tecla_turbo"]] } },
            "mv": { "opcode": "rustiTime_moveWithDt", "parent": "if_sh", "inputs": { "PX_SEG": [1, [4, "240"]] } }
        });
        std::fs::write(dir.join("objects/Player/blocks.json"), serde_json::to_string_pretty(&blocks).unwrap()).unwrap();
        std::fs::write(dir.join("objects/Player/scripts/s2.blocks.json"), "{}").unwrap();

        let proj = rusti_player::RustiProject::load_from_folder(&dir).expect("proyecto self-contained debe cargar");
        assert!(proj.objects.len() >= 5);
        assert!(!proj.tilemaps.is_empty(), "debe cargar el tilemap arena");
        let player = proj.objects.iter().find(|o| o.name == "Player").expect("Player existe");
        assert_eq!(player.nodes.len(), 4);
        for obj in &proj.objects {
            for blk in obj.blocks.values() {
                assert!(cat.get_block(&blk.opcode).is_some() || blk.shadow, "Opcode desconocido: {}", blk.opcode);
            }
        }
        let mut engine = rusti_player::RustiEngine::from_project(proj);
        engine.start_green_flag();
        engine.step(1.0 / 60.0);
        let pi = engine.sprites.iter().position(|s| s.name == "Player").unwrap();
        let x0 = engine.sprites[pi].x;
        engine.input.keys_down.insert("d".into());
        engine.input.keys_down.insert("shift".into());
        for _ in 0..20 {
            engine.step(1.0 / 60.0);
        }
        assert!(engine.sprites[pi].x > x0 + 30.0, "Player debe avanzar con d + shift (tecla_turbo)");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
