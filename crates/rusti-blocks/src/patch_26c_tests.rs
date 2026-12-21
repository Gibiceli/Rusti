use crate::canvas::BlocksCanvas;
use crate::canvas_drag;
use crate::catalog::BlockCatalog;
use crate::custom_blocks::{self, CustomParam, ParamChipHit, ParamKind};
use crate::drag;
use crate::hit_test::{self, TopCanvasHit};
use crate::ops;
use crate::script_persist;
use egui::{Pos2, Rect, Vec2};
use rusti_player::project::{parse_blocks, BlockDef};
use serde_json::{json, Value};
use std::collections::HashMap;

fn mk(opcode: &str, parent: Option<&str>, next: Option<&str>, top: bool) -> BlockDef {
    BlockDef {
        opcode: opcode.to_string(),
        parent: parent.map(str::to_string),
        next: next.map(str::to_string),
        inputs: HashMap::new(),
        fields: HashMap::new(),
        shadow: false,
        top_level: top,
        collapsed: false,
    }
}

#[test]
fn sticky_duplicate_follows_cursor_confirms_or_cancels_cleanly() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks: HashMap<String, BlockDef> = HashMap::from([
        ("hat".into(), mk("event_whenflagclicked", None, Some("mv"), true)),
        ("mv".into(), {
            let mut b = mk("motion_movesteps", Some("hat"), None, false);
            b.inputs.insert("STEPS".into(), json!([2, "rep"]));
            b
        }),
        ("rep".into(), mk("motion_xposition", Some("mv"), None, false)),
    ]);
    let mut canvas = BlocksCanvas::default();
    canvas.last_canvas_rect = Rect::from_min_size(Pos2::new(200.0, 60.0), Vec2::new(800.0, 600.0));
    canvas.dropped_positions.insert("hat".into(), Pos2::new(20.0, 20.0));
    let (_, layouts) = drag::layout_all_stacks(
        &blocks, &canvas.dropped_positions, &canvas.z_order, None,
        canvas.last_canvas_rect.min, canvas.pan, canvas.zoom, &cat,
    );

    // 1. Duplicar reportero anidado activa sticky_drag pegado al cursor y cancela con Esc/cancel.
    let cursor = Pos2::new(420.0, 220.0);
    let dup_rep = canvas_drag::start_sticky_duplicate(&mut canvas, "rep", cursor, &layouts, &mut blocks, &cat, 10).unwrap();
    assert_eq!(blocks.len(), 4);
    assert!(blocks[&dup_rep].top_level && blocks[&dup_rep].parent.is_none());
    let active = canvas.active_drag.as_ref().expect("sticky_drag debe estar activo");
    assert!(active.sticky_drag);
    assert!(active.cancel_deletes_root);
    assert_eq!(active.root_id, dup_rep);
    assert_eq!(active.started_frame, 10);
    assert!(ops::verify_links_integrity(&blocks).is_ok());

    // Cancelar elimina únicamente la copia y deja el original anidado íntegro.
    assert!(canvas_drag::cancel_active_drag(&mut canvas, &mut blocks));
    assert!(canvas.active_drag.is_none());
    assert_eq!(blocks.len(), 3);
    assert!(blocks.contains_key("rep"));
    assert!(ops::verify_links_integrity(&blocks).is_ok());

    // 2. Duplicar pila y confirmar (siguiente clic izquierdo) fija la copia al frente con su (x, y).
    let dup_hat = canvas_drag::start_sticky_duplicate(&mut canvas, "hat", Pos2::new(520.0, 260.0), &layouts, &mut blocks, &cat, 12).unwrap();
    let expected_pos = Pos2::new(240.0, 180.0);
    canvas.active_drag.as_mut().unwrap().world_pos = expected_pos;
    assert!(canvas_drag::commit_active_drag(&mut canvas, &mut blocks, &cat, false, None));
    assert!(canvas.active_drag.is_none());
    assert_eq!(blocks.len(), 6);
    assert_eq!(canvas.dropped_positions.get(&dup_hat).copied(), Some(expected_pos));
    assert_eq!(canvas.z_order.last().map(String::as_str), Some(dup_hat.as_str()));
    assert!(ops::verify_links_integrity(&blocks).is_ok());
}

#[test]
fn z_order_picks_loose_param_over_param_chip_and_definition_body() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let params = vec![CustomParam { id: "arg_p1".into(), name: "param1".into(), kind: ParamKind::StringNumber }];
    let mut blocks = HashMap::new();
    let def_id = custom_blocks::create_definition_block(&mut blocks, "mover", &params, false);
    let loose_p1 = custom_blocks::instantiate_param_reporter(&mut blocks, "param1", ParamKind::StringNumber);

    let mut canvas = BlocksCanvas::default();
    let canvas_min = Pos2::ZERO;
    canvas.pan = Vec2::ZERO;
    canvas.zoom = 1.0;
    canvas.last_canvas_rect = Rect::from_min_size(canvas_min, Vec2::new(900.0, 600.0));
    canvas.dropped_positions.insert(def_id.clone(), Pos2::new(40.0, 60.0));
    // Colocar param1 suelto encima del sombrero `definir` (en la zona del chip).
    canvas.dropped_positions.insert(loose_p1.clone(), Pos2::new(125.0, 72.0));
    canvas.z_order = vec![def_id.clone(), loose_p1.clone()];

    let (origins, layouts) = drag::layout_all_stacks(
        &blocks, &canvas.dropped_positions, &canvas.z_order, None, canvas_min, canvas.pan, canvas.zoom, &cat,
    );
    let chip_rect = Rect::from_min_size(Pos2::new(130.0, 75.0), Vec2::new(48.0, 20.0));
    canvas.exprs.param_chip_hits.push(ParamChipHit {
        def_block_id: def_id.clone(),
        rect: chip_rect,
        name: "param1".into(),
        kind: ParamKind::StringNumber,
    });

    // Clic sobre el área superpuesta: debe agarrar `loose_p1`, NO generar otro param1 ni agarrar `definir`.
    let click = Pos2::new(145.0, 84.0);
    let top_hit = hit_test::hit_test_canvas_topmost(click, &layouts, &blocks, &[], &[], 1.0, true).unwrap();
    match &top_hit {
        TopCanvasHit::Block { hit, stack_root_id } => {
            assert_eq!(hit.id, loose_p1);
            assert_eq!(stack_root_id, &loose_p1);
        }
        other => panic!("esperaba loose param1, obtuve {:?}", other),
    }
    let count_before = blocks.len();
    canvas_drag::handle_drag_start(&mut canvas, click, top_hit, &origins, &mut blocks, &cat, canvas_min, false, 1);
    assert_eq!(blocks.len(), count_before, "no debe regenerar un param1 nuevo");
    assert_eq!(canvas.active_drag.as_ref().unwrap().root_id, loose_p1);
    let _ = canvas_drag::cancel_active_drag(&mut canvas, &mut blocks);

    // Ahora quitamos el param1 suelto de encima: el clic en ParamChipHit sí crea y engancha al arrastre activo.
    canvas.dropped_positions.insert(loose_p1.clone(), Pos2::new(400.0, 300.0));
    let (origins2, layouts2) = drag::layout_all_stacks(
        &blocks, &canvas.dropped_positions, &canvas.z_order, None, canvas_min, canvas.pan, canvas.zoom, &cat,
    );
    let hit_def = hit_test::hit_test_canvas_topmost(click, &layouts2, &blocks, &[], &[], 1.0, true).unwrap();
    assert_eq!(hit_def.stack_root_id(), def_id);
    canvas_drag::handle_drag_start(&mut canvas, click, hit_def, &origins2, &mut blocks, &cat, canvas_min, false, 2);
    assert_eq!(blocks.len(), count_before + 1);
    let drag_new = canvas.active_drag.as_ref().unwrap();
    assert!(!drag_new.sticky_drag);
    assert!(drag_new.cancel_deletes_root);
    assert_eq!(blocks[&drag_new.root_id].opcode, "argument_reporter_string_number");
    assert!(drag_new.grab_offset.x <= 14.1, "ancla natural cerca del borde izquierdo");
    let spawned_id = drag_new.root_id.clone();

    // Soltarlo encima de `definir` lo trae al frente; el siguiente clic lo agarra a él, jamás genera otro.
    assert!(canvas_drag::commit_active_drag(&mut canvas, &mut blocks, &cat, false, None));
    assert_eq!(canvas.z_order.last().map(String::as_str), Some(spawned_id.as_str()));
}

#[test]
fn root_positions_persist_through_json_and_camera_store_keeps_per_script_pan_zoom() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks: HashMap<String, BlockDef> = HashMap::from([
        ("def1".into(), mk("procedures_definition", None, None, true)),
        ("rep1".into(), mk("motion_xposition", None, None, true)),
        ("nested".into(), mk("motion_movesteps", Some("def1"), None, false)),
    ]);
    blocks.get_mut("def1").unwrap().next = Some("nested".into());
    let mut positions = HashMap::from([
        ("def1".into(), Pos2::new(142.5, 88.25)),
        ("rep1".into(), Pos2::new(310.0, 215.5)),
        ("nested".into(), Pos2::new(999.0, 999.0)), // anidado: debe limpiarse al guardar
    ]);

    // Serializar bloques + posiciones en el formato real de blocks.json.
    let mut out = serde_json::Map::new();
    for (id, b) in &blocks {
        out.insert(id.clone(), json!({
            "opcode": b.opcode, "next": b.next, "parent": b.parent,
            "inputs": b.inputs, "fields": b.fields, "shadow": b.shadow, "topLevel": b.top_level
        }));
    }
    script_persist::write_positions_to_json(&mut out, &blocks, &positions);
    let saved = Value::Object(out);

    let reloaded_blocks = parse_blocks(&saved);
    let mut reloaded_pos = script_persist::parse_positions_from_json(&saved);
    assert_eq!(reloaded_pos.get("def1").copied(), Some(Pos2::new(142.5, 88.3)));
    assert_eq!(reloaded_pos.get("rep1").copied(), Some(Pos2::new(310.0, 215.5)));
    assert!(!reloaded_pos.contains_key("nested"), "bloques anidados no deben persistir x/y");

    // Añadir un bloque sin coords y otro con NaN: solo rellena los que faltan/son NaN sin mover los guardados.
    reloaded_pos.insert("missing_nan".into(), Pos2::new(f32::NAN, 10.0));
    let mut expanded = reloaded_blocks.clone();
    expanded.insert("missing_nan".into(), mk("looks_show", None, None, true));
    assert!(script_persist::fill_missing_root_positions(&expanded, &mut reloaded_pos, &cat));
    assert_eq!(reloaded_pos.get("def1").copied(), Some(Pos2::new(142.5, 88.3)));
    assert_eq!(reloaded_pos.get("rep1").copied(), Some(Pos2::new(310.0, 215.5)));
    assert!(reloaded_pos["missing_nan"].x.is_finite() && reloaded_pos["missing_nan"].y.is_finite());

    // Duplicar un bloque raíz y verificar persistencia de la copia.
    let dup = ops::duplicate_stack("rep1", &mut expanded, &mut reloaded_pos, &mut Vec::new(), Pos2::new(310.0, 215.5)).unwrap();
    let mut out2 = serde_json::Map::new();
    for (id, b) in &expanded {
        out2.insert(id.clone(), json!({ "opcode": b.opcode, "next": b.next, "parent": b.parent, "inputs": b.inputs, "fields": b.fields, "shadow": b.shadow, "topLevel": b.top_level }));
    }
    script_persist::write_positions_to_json(&mut out2, &expanded, &reloaded_pos);
    let reloaded_pos2 = script_persist::parse_positions_from_json(&Value::Object(out2));
    assert_eq!(reloaded_pos2.get(&dup).copied(), Some(Pos2::new(334.0, 239.5)));

    // Conservación exacta de (pan, zoom) por clave `objeto/script`.
    let mut cams = script_persist::ScriptCameraMap::new();
    script_persist::save_script_camera(&mut cams, "Player/blocks.json", Vec2::new(-120.0, 45.0), 1.35);
    script_persist::save_script_camera(&mut cams, "Player/scripts/ui.blocks.json", Vec2::new(400.0, -80.0), 0.72);
    assert_eq!(script_persist::load_script_camera(&cams, "Player/blocks.json"), (Vec2::new(-120.0, 45.0), 1.35));
    assert_eq!(script_persist::load_script_camera(&cams, "Player/scripts/ui.blocks.json"), (Vec2::new(400.0, -80.0), 0.72));
    assert_eq!(script_persist::load_script_camera(&cams, "Enemy/blocks.json"), (script_persist::DEFAULT_PAN, script_persist::DEFAULT_ZOOM));
    cams.clear();
    assert_eq!(script_persist::load_script_camera(&cams, "Player/blocks.json"), (script_persist::DEFAULT_PAN, script_persist::DEFAULT_ZOOM));
    let _ = &mut positions;
}

