use crate::bytecode::script_requires_fallback;
use crate::draw_2d::{BlendMode, DrawKind};
use crate::pen_canvas::PEN_SURFACE_NAME;
use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::renderer_batch::{BatchList, BatchTextureKey};
use crate::surfaces::SurfacePassOp;
use crate::vector_draw::{
    arc_triangles, bezier_triangles, line_ex_triangles, polygon_triangles, quad_triangles, triangle_triangles,
};
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

fn parse_blocks(blocks_json: Value) -> HashMap<String, BlockDef> {
    let mut blocks = HashMap::new();
    for (id, val) in blocks_json.as_object().unwrap() {
        let opcode = val["opcode"].as_str().unwrap().to_string();
        let next = val.get("next").and_then(Value::as_str).map(String::from);
        let parent = val.get("parent").and_then(Value::as_str).map(String::from);
        let inputs = val.get("inputs").and_then(Value::as_object)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        let fields = val.get("fields").and_then(Value::as_object)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        let top_level = val.get("topLevel").and_then(Value::as_bool).unwrap_or(false);
        blocks.insert(id.clone(), BlockDef {
            opcode, next, parent, inputs, fields, top_level, shadow: false, collapsed: false,
        });
    }
    blocks
}

fn make_engine(blocks_json: Value) -> RustiEngine {
    let sprite = SpriteDef {
        name: "Pen".to_string(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: HitboxConfig::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".to_string(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_blocks(blocks_json), nodes: Vec::new(),
    };
    let proj = RustiProject {
        name: "v048_pen".to_string(), root_path: Path::new(".").to_path_buf(),
        settings: ProjectSettings { stage_width: 640, stage_height: 360, ..Default::default() },
        extensions: vec!["pen_canvas".to_string()], events: Vec::new(), sounds: Vec::new(),
        objects: vec![sprite], tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    };
    RustiEngine::from_project(proj)
}

#[test]
fn vector_primitives_are_finite_and_batch_into_single_solid_draw_call() {
    let shapes = [
        line_ex_triangles(-50.0, 0.0, 50.0, 20.0, 6.0),
        triangle_triangles(0.0, 40.0, -40.0, -20.0, 40.0, -20.0),
        quad_triangles(-30.0, 20.0, 30.0, 10.0, 25.0, -25.0, -20.0, -15.0),
        bezier_triangles(-60.0, 0.0, 0.0, 80.0, 60.0, 0.0, 4.0),
        arc_triangles(0.0, 0.0, 40.0, 6.0, 0.0, 270.0),
        polygon_triangles(0.0, 0.0, 35.0, 6.0, 15.0, true),
        polygon_triangles(0.0, 0.0, 35.0, 5.0, 0.0, false),
    ];
    let mut batch = BatchList::new();
    for s in &shapes {
        assert!(s.len() >= 3 && s.len() % 3 == 0);
        assert!(s.iter().all(|p| p[0].is_finite() && p[1].is_finite()));
        batch.push_solid_triangles(BlendMode::Normal, s, [0.06, 0.74, 0.55], 0.9);
    }
    assert_eq!(batch.batches.len(), 1, "todas las primitivas sólidas deben consolidarse en 1 draw call");
    assert_eq!(batch.batches[0].key, BatchTextureKey::Solid);
}

#[test]
fn vector_blocks_execute_in_world_gui_and_surfaces_without_fallback() {
    let blocks = json!({
        "h": { "opcode": "event_on_step", "next": "v1", "topLevel": true },
        "v1": { "opcode": "vec_draw_line_ex", "next": "v2", "parent": "h", "inputs": {
            "X1": [1, [4, "0"]], "Y1": [1, [4, "0"]], "X2": [1, [4, "50"]], "Y2": [1, [4, "10"]],
            "THICKNESS": [1, [4, "4"]], "COLOR": [1, [10, "#0FBD8C"]], "ALPHA": [1, [4, "100"]]
        } },
        "v2": { "opcode": "vec_draw_triangle", "next": "v3", "parent": "v1", "inputs": {
            "X1": [1, [4, "0"]], "Y1": [1, [4, "10"]], "X2": [1, [4, "-10"]], "Y2": [1, [4, "-10"]],
            "X3": [1, [4, "10"]], "Y3": [1, [4, "-10"]], "COLOR": [1, [10, "#FFFFFF"]], "ALPHA": [1, [4, "80"]]
        } },
        "v3": { "opcode": "vec_draw_quad", "next": "v4", "parent": "v2", "inputs": {
            "X1": [1, [4, "-10"]], "Y1": [1, [4, "10"]], "X2": [1, [4, "10"]], "Y2": [1, [4, "10"]],
            "X3": [1, [4, "10"]], "Y3": [1, [4, "-10"]], "X4": [1, [4, "-10"]], "Y4": [1, [4, "-10"]],
            "COLOR": [1, [10, "#FF0000"]], "ALPHA": [1, [4, "100"]]
        } },
        "v4": { "opcode": "vec_draw_bezier", "next": "v5", "parent": "v3", "inputs": {
            "X1": [1, [4, "-40"]], "Y1": [1, [4, "0"]], "CX": [1, [4, "0"]], "CY": [1, [4, "40"]],
            "X2": [1, [4, "40"]], "Y2": [1, [4, "0"]], "THICKNESS": [1, [4, "3"]],
            "COLOR": [1, [10, "#00FF00"]], "ALPHA": [1, [4, "100"]]
        } },
        "v5": { "opcode": "vec_draw_arc", "next": "v6", "parent": "v4", "inputs": {
            "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "RADIUS": [1, [4, "30"]], "THICKNESS": [1, [4, "5"]],
            "START_DEG": [1, [4, "0"]], "END_DEG": [1, [4, "180"]],
            "COLOR": [1, [10, "#0000FF"]], "ALPHA": [1, [4, "100"]]
        } },
        "v6": { "opcode": "vec_draw_polygon", "parent": "v5", "inputs": {
            "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "RADIUS": [1, [4, "25"]], "SIDES": [1, [4, "6"]],
            "ROT": [1, [4, "0"]], "COLOR": [1, [10, "#FFFF00"]], "ALPHA": [1, [4, "100"]], "MODE": [1, [10, "relleno"]]
        } },
        "hg": { "opcode": "event_on_draw_gui", "next": "g1", "topLevel": true },
        "g1": { "opcode": "vec_draw_polygon", "parent": "hg", "inputs": {
            "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "RADIUS": [1, [4, "20"]], "SIDES": [1, [4, "5"]],
            "ROT": [1, [4, "0"]], "COLOR": [1, [10, "#0FBD8C"]], "ALPHA": [1, [4, "100"]], "MODE": [1, [10, "contorno"]]
        } }
    });
    let mut eng = make_engine(blocks);
    assert!(!script_requires_fallback(&eng.templates[0].blocks, "h"));
    assert!(!eng.compiled.templates[0].scripts[0].fallback_only);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert_eq!(eng.draw_queue.len(), 6);
    assert_eq!(eng.gui_draw_queue.len(), 1);
    assert!(eng.draw_queue.commands().iter().all(|c| matches!(c.kind, DrawKind::Vector(_))));
    assert!(!eng.surfaces.exists(PEN_SURFACE_NAME), "no debe crear __rusti_pen__ si no se usa el lápiz");
}

#[test]
fn persistent_pen_tracks_only_when_down_stamps_clears_and_resets() {
    let mut eng = make_engine(json!({}));
    eng.start_green_flag();
    let id = eng.sprites[0].instance_id;
    assert!(!eng.surfaces.exists(PEN_SURFACE_NAME));

    let inp = |pairs: &[(&str, Value)]| -> HashMap<String, Value> {
        pairs.iter().map(|(k, v)| ((*k).to_string(), json!([1, [10, v.as_str().unwrap_or(&v.to_string())]]))).collect()
    };
    assert!(eng.try_exec_pen_command(id, "pen_set_color", &inp(&[("COLOR", json!("#FF00AA"))])));
    assert!(eng.try_exec_pen_command(id, "pen_set_size", &inp(&[("SIZE", json!(8))])));
    assert!(eng.try_exec_pen_command(id, "pen_set_alpha", &inp(&[("ALPHA", json!(75))])));
    assert!(eng.try_exec_pen_command(id, "pen_set_depth", &inp(&[("DEPTH", json!(-5))])));
    assert!(eng.try_exec_pen_command(id, "pen_down", &HashMap::new()));
    assert!(eng.surfaces.exists(PEN_SURFACE_NAME));

    // Movimiento con lápiz abajo -> 1 segmento
    eng.pool.items.get_mut(&id).unwrap().x = 50.0;
    eng.pool.items.get_mut(&id).unwrap().y = 20.0;
    eng.step(1.0 / 60.0);
    let ops_after_down_move: usize = eng.surfaces.pending_ops().iter()
        .filter(|op| matches!(op, SurfacePassOp::Draw { name, .. } if name == PEN_SURFACE_NAME))
        .count();
    assert_eq!(ops_after_down_move, 2, "punto inicial de pen_down + 1 segmento al moverse");
    assert!(eng.draw_queue.commands().iter().any(|c| c.depth == -5 && matches!(&c.kind, DrawKind::Surface { name, .. } if name == PEN_SURFACE_NAME)));

    // Subir lápiz y mover -> NO traza segmento extra
    assert!(eng.try_exec_pen_command(id, "pen_up", &HashMap::new()));
    eng.pool.items.get_mut(&id).unwrap().x = 100.0;
    eng.pool.items.get_mut(&id).unwrap().y = 0.0;
    eng.step(1.0 / 60.0);
    let ops_after_up_move: usize = eng.surfaces.pending_ops().iter()
        .filter(|op| matches!(op, SurfacePassOp::Draw { name, .. } if name == PEN_SURFACE_NAME))
        .count();
    assert_eq!(ops_after_up_move, ops_after_down_move);

    // Sellar sprite
    assert!(eng.try_exec_pen_command(id, "pen_stamp", &HashMap::new()));
    assert!(eng.surfaces.pending_ops().iter().any(|op| {
        matches!(op, SurfacePassOp::Draw { name, cmd } if name == PEN_SURFACE_NAME && matches!(cmd.kind, DrawKind::SpriteAt { .. }))
    }));

    // Limpiar lienzo
    assert!(eng.try_exec_pen_command(id, "pen_clear", &HashMap::new()));
    let clear_count = eng.surfaces.pending_ops().iter()
        .filter(|op| matches!(op, SurfacePassOp::Clear { name, .. } if name == PEN_SURFACE_NAME))
        .count();
    assert!(clear_count >= 2, "clear inicial + pen_clear");

    // Reset libera __rusti_pen__
    eng.reset();
    assert!(!eng.surfaces.exists(PEN_SURFACE_NAME));
    assert!(!eng.pen.active);
}

#[test]
fn catalog_registers_pen_canvas_and_color_inputs_cleanly() {
    let raw = include_str!("../../../assets/blocks_catalog.json");
    let v: Value = serde_json::from_str(raw).expect("blocks_catalog.json inválido");
    let blocks = v["blocks"].as_array().unwrap();
    let mut seen = HashSet::new();
    for b in blocks {
        let op = b["opcode"].as_str().unwrap();
        assert!(seen.insert(op.to_string()), "opcode duplicado: {}", op);
    }

    let expected_pen: HashSet<&str> = [
        "vec_draw_line_ex", "vec_draw_triangle", "vec_draw_quad", "vec_draw_bezier",
        "vec_draw_arc", "vec_draw_polygon", "pen_clear", "pen_down", "pen_up",
        "pen_set_color", "pen_set_size", "pen_set_alpha", "pen_stamp", "pen_set_depth",
    ].into_iter().collect();
    let pen_blocks: Vec<&Value> = blocks.iter()
        .filter(|b| b.get("extension").and_then(Value::as_str) == Some("pen_canvas"))
        .collect();
    assert_eq!(pen_blocks.len(), 14, "pen_canvas debe tener exactamente 14 bloques");
    for b in &pen_blocks {
        let op = b["opcode"].as_str().unwrap();
        assert!(expected_pen.contains(op), "bloque inesperado en pen_canvas: {}", op);
    }

    let all_25: HashSet<&str> = expected_pen.into_iter().chain([
        "sensing_mouse_just_pressed", "sensing_mouse_just_released",
        "sensing_gui_mouse_x", "sensing_gui_mouse_y", "sensing_gui_width",
        "sensing_gui_height", "sensing_point_in_rect",
        "draw_roundrect", "looks_set_text_valign", "looks_set_text_shadow", "text_measure_height_ext",
    ]).collect();
    for op in &all_25 {
        let b = blocks.iter().find(|b| b["opcode"].as_str() == Some(*op))
            .unwrap_or_else(|| panic!("falta bloque {} en catálogo", op));
        if let Some(ins) = b["inputs"].as_array() {
            for inp in ins {
                let name = inp["name"].as_str().unwrap_or("");
                if name.contains("COLOR") {
                    assert_eq!(inp["kind"].as_str(), Some("color"), "input {} en {} debe ser kind=color", name, op);
                }
            }
        }
    }
    assert!(v["categories"].as_array().unwrap().iter().any(|c| {
        c["id"].as_str() == Some("pen_canvas") && c.get("extension").and_then(Value::as_str) == Some("pen_canvas")
    }));
    let sensing = v["categories"].as_array().unwrap().iter()
        .find(|c| c["id"].as_str() == Some("sensing"))
        .expect("falta categoría sensing");
    assert_eq!(sensing["color"].as_str(), Some("#C2185B"));
    assert_eq!(sensing["colorSecondary"].as_str(), Some("#8C1041"));
}

#[test]
fn pen_depth_interleaves_correctly_in_world_and_room_scenes() {
    use crate::draw_2d::{build_draw_order, DrawItem};
    use crate::room_render::{build_room_draw_order, RoomDrawItem};
    use crate::rooms::{RoomDef, RoomLayer, RoomLayerKind};

    let mut eng = make_engine(json!({}));
    eng.start_green_flag();
    let id = eng.sprites[0].instance_id;
    eng.pool.items.get_mut(&id).unwrap().depth = 0;

    let room = RoomDef {
        name: "arena".to_string(),
        width: 640,
        height: 360,
        background_color: None,
        clamp_camera: false,
        layers: vec![
            RoomLayer { name: "BG".into(), depth: -100, visible: true, kind: RoomLayerKind::Background { color: Some([10, 12, 14, 255]), image: None, parallax_x: 1.0, parallax_y: 1.0, tile_x: false, tile_y: false, offset_x: 0.0, offset_y: 0.0 } },
            RoomLayer { name: "TM".into(), depth: -50, visible: true, kind: RoomLayerKind::Tilemap { tilemap: "m1".into(), offset_x: 0.0, offset_y: 0.0 } },
            RoomLayer { name: "Props".into(), depth: 40, visible: true, kind: RoomLayerKind::Assets { items: Vec::new() } },
        ],
    };

    let depth_inp = |d: i32| -> HashMap<String, Value> {
        [("DEPTH".to_string(), json!([1, [4, d.to_string()]]))].into_iter().collect()
    };

    // Caso 1: pen_depth = -10 -> detrás de instancia (0), delante de BG (-100) y TM (-50)
    assert!(eng.try_exec_pen_command(id, "pen_set_depth", &depth_inp(-10)));
    assert!(eng.try_exec_pen_command(id, "pen_down", &HashMap::new()));
    eng.step(1.0 / 60.0);
    let pen_idx = eng.draw_queue.commands().iter()
        .position(|c| matches!(&c.kind, DrawKind::Surface { name, .. } if name == PEN_SURFACE_NAME))
        .expect("debe emitir __rusti_pen__");
    assert_eq!(eng.draw_queue.commands()[pen_idx].depth, -10);

    let world_order = build_draw_order(
        eng.pool.items.values().enumerate().map(|(i, s)| (i, s.depth, s.id)),
        eng.draw_queue.commands(),
    );
    let w_pen = world_order.iter().position(|it| *it == DrawItem::Primitive { index: pen_idx }).unwrap();
    let w_spr = world_order.iter().position(|it| matches!(it, DrawItem::Sprite { .. })).unwrap();
    assert!(w_pen < w_spr, "en mundo, pen(-10) debe ir antes que instancia(0)");

    let room_order: Vec<RoomDrawItem> = build_room_draw_order(&room, &eng.pool.items, eng.draw_queue.commands())
        .into_iter().map(|(_, _, _, it)| it).collect();
    assert_eq!(room_order, vec![
        RoomDrawItem::RoomLayer(0),       // BG (-100)
        RoomDrawItem::RoomLayer(1),       // TM (-50)
        RoomDrawItem::Primitive(pen_idx), // __rusti_pen__ (-10)
        RoomDrawItem::Instance(id),       // Instancia (0)
        RoomDrawItem::RoomLayer(2),       // Props (40)
    ]);

    // Caso 2: pen_depth = 25 -> delante de instancia (0), detrás de Props (40)
    assert!(eng.try_exec_pen_command(id, "pen_set_depth", &depth_inp(25)));
    eng.step(1.0 / 60.0);
    let pen_idx2 = eng.draw_queue.commands().iter()
        .position(|c| matches!(&c.kind, DrawKind::Surface { name, .. } if name == PEN_SURFACE_NAME))
        .expect("debe emitir __rusti_pen__");
    assert_eq!(eng.draw_queue.commands()[pen_idx2].depth, 25);

    let world_order2 = build_draw_order(
        eng.pool.items.values().enumerate().map(|(i, s)| (i, s.depth, s.id)),
        eng.draw_queue.commands(),
    );
    let w_pen2 = world_order2.iter().position(|it| *it == DrawItem::Primitive { index: pen_idx2 }).unwrap();
    let w_spr2 = world_order2.iter().position(|it| matches!(it, DrawItem::Sprite { .. })).unwrap();
    assert!(w_spr2 < w_pen2, "en mundo, instancia(0) debe ir antes que pen(25)");

    let room_order2: Vec<RoomDrawItem> = build_room_draw_order(&room, &eng.pool.items, eng.draw_queue.commands())
        .into_iter().map(|(_, _, _, it)| it).collect();
    assert_eq!(room_order2, vec![
        RoomDrawItem::RoomLayer(0),        // BG (-100)
        RoomDrawItem::RoomLayer(1),        // TM (-50)
        RoomDrawItem::Instance(id),        // Instancia (0)
        RoomDrawItem::Primitive(pen_idx2), // __rusti_pen__ (25)
        RoomDrawItem::RoomLayer(2),        // Props (40)
    ]);
}
