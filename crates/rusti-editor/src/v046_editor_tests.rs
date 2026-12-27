//! Strict test suite for Tarea 4.6 (`v0.4.6`) — Native Room Editor.

use crate::history::{HistoryManager, HistoryScope, HistorySnapshot};
use crate::room_io;
use crate::room_modal::{show_room_delete_modal, RoomModalOutcome, RoomModalTarget};
use crate::room_render_ui::{screen_to_world, world_to_screen};
use crate::work_session::WorkSession;
use eframe::egui::{self, epaint::Shape, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use rusti_blocks::catalog::BlockCatalog;
use rusti_blocks::searchable_dropdown::{
    build_room_dropdown_options, filter_dropdown_options, is_room_name_slot,
};
use rusti_player::room_render::RoomView;
use rusti_player::rooms::{RoomAssetStamp, RoomInstanceDef, RoomLayer, RoomLayerKind};
use rusti_player::{RustiEngine, RustiProject};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn make_temp_project(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("rusti_v046_{}_{}", tag, nanos));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("objects/Hero/costumes")).unwrap();
    fs::create_dir_all(dir.join("objects/Coin/costumes")).unwrap();
    fs::write(
        dir.join("project.rusti.json"),
        r#"{"format":"rusti-project","name":"RoomTest","objectsOrder":["Hero","Coin"],"settings":{"stageWidth":640,"stageHeight":480,"smoothTextures":false}}"#,
    ).unwrap();
    fs::write(
        dir.join("objects/Hero/object.json"),
        r#"{"name":"Hero","isStage":false,"spawnOnStart":true,"costumes":[{"name":"idle","dataFormat":"svg","file":"costumes/idle.svg","rotationCenterX":16,"rotationCenterY":16}]}"#,
    ).unwrap();
    fs::write(dir.join("objects/Hero/blocks.json"), "{}").unwrap();
    fs::write(dir.join("objects/Hero/costumes/idle.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#3b82f6"/></svg>"##).unwrap();
    fs::write(
        dir.join("objects/Coin/object.json"),
        r#"{"name":"Coin","isStage":false,"spawnOnStart":true,"costumes":[{"name":"coin","dataFormat":"svg","file":"costumes/coin.svg","rotationCenterX":8,"rotationCenterY":8}]}"#,
    ).unwrap();
    fs::write(dir.join("objects/Coin/blocks.json"), "{}").unwrap();
    fs::write(dir.join("objects/Coin/costumes/coin.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><circle cx="8" cy="8" r="8" fill="#facc15"/></svg>"##).unwrap();
    dir
}

#[test]
fn room_crud_in_work_dir_is_isolated_from_saved_path() {
    let saved_dir = make_temp_project("crud");
    let orig_manifest = fs::read_to_string(saved_dir.join("project.rusti.json")).unwrap();
    let mut ws = WorkSession::open_saved(&saved_dir).unwrap();
    let mut proj = RustiProject::load_from_folder(&ws.work_dir).unwrap();

    let created = room_io::create_room(&ws.work_dir, &mut proj, "room_1").unwrap();
    assert_eq!(created, "room_1");
    assert_eq!(proj.initial_room.as_deref(), Some("room_1"));
    assert!(ws.work_dir.join("rooms/room_1.room.json").is_file());
    assert!(!saved_dir.join("rooms").exists(), "saved_path must stay untouched before Save");

    let renamed = room_io::rename_room(&ws.work_dir, &mut proj, "room_1", "nivel_bosque").unwrap();
    assert_eq!(renamed, "nivel_bosque");
    assert_eq!(proj.initial_room.as_deref(), Some("nivel_bosque"));
    assert!(!ws.work_dir.join("rooms/room_1.room.json").exists());
    assert!(ws.work_dir.join("rooms/nivel_bosque.room.json").is_file());

    let dup = room_io::duplicate_room(&ws.work_dir, &mut proj, "nivel_bosque").unwrap();
    assert!(ws.work_dir.join("rooms").join(format!("{}.room.json", dup)).is_file());
    room_io::set_initial_room(&ws.work_dir, &mut proj, &dup).unwrap();
    assert_eq!(proj.initial_room.as_deref(), Some(dup.as_str()));
    assert_eq!(fs::read_to_string(saved_dir.join("project.rusti.json")).unwrap(), orig_manifest);

    ws.save_to_current().unwrap();
    let reloaded = RustiProject::load_from_folder(&saved_dir).unwrap();
    assert_eq!(reloaded.rooms.len(), 2);
    assert_eq!(reloaded.initial_room.as_deref(), Some(dup.as_str()));

    ws.cleanup();
    let _ = fs::remove_dir_all(&saved_dir);
}

#[test]
fn room_editor_to_player_parity_instances_and_zero_cost_assets() {
    let dir = make_temp_project("parity");
    let mut ws = WorkSession::open_saved(&dir).unwrap();
    let mut proj = RustiProject::load_from_folder(&ws.work_dir).unwrap();
    let rname = room_io::create_room(&ws.work_dir, &mut proj, "sala_test").unwrap();

    let room = proj.rooms.iter_mut().find(|r| r.name == rname).unwrap();
    room.layers.push(RoomLayer {
        name: "Decor".into(),
        depth: -20,
        visible: true,
        kind: RoomLayerKind::Assets {
            items: vec![
                RoomAssetStamp { object: "Coin".into(), category: None, frame: Some(0), x: -100.0, y: -50.0, scale_x: 1.0, scale_y: 1.0, rotation: 0.0, alpha: 1.0, flip_x: false, flip_y: false },
                RoomAssetStamp { object: "Coin".into(), category: None, frame: Some(0), x: 0.0, y: -50.0, scale_x: 1.0, scale_y: 1.0, rotation: 15.0, alpha: 0.8, flip_x: true, flip_y: false },
                RoomAssetStamp { object: "Coin".into(), category: None, frame: Some(0), x: 100.0, y: -50.0, scale_x: 2.0, scale_y: 2.0, rotation: 0.0, alpha: 1.0, flip_x: false, flip_y: true },
            ],
        },
    });
    let inst_layer = room.layers.iter_mut().find(|l| matches!(l.kind, RoomLayerKind::Instances { .. })).unwrap();
    if let RoomLayerKind::Instances { items } = &mut inst_layer.kind {
        items.push(RoomInstanceDef { object: "Hero".into(), x: -120.0, y: 64.0, scale_x: Some(1.5), scale_y: None, rotation: Some(90.0), visible: Some(true) });
        items.push(RoomInstanceDef { object: "Coin".into(), x: 185.0, y: -42.0, scale_x: None, scale_y: None, rotation: None, visible: Some(true) });
    }
    let saved_room = room.clone();
    room_io::save_room(&ws.work_dir, &saved_room).unwrap();

    let loaded_proj = RustiProject::load_from_folder(&ws.work_dir).unwrap();
    let engine = RustiEngine::from_project(loaded_proj);
    assert_eq!(engine.active_room_name(), Some("sala_test"));
    // Exactly 2 Instances spawned, 0 VM instances created for the 3 Assets stamps.
    assert_eq!(engine.pool.items.len(), 2);
    let hero = engine.pool.items.values().find(|i| i.template_name == "Hero").unwrap();
    let coin = engine.pool.items.values().find(|i| i.template_name == "Coin").unwrap();
    assert!((hero.x - (-120.0)).abs() < 0.01 && (hero.y - 64.0).abs() < 0.01);
    assert!((coin.x - 185.0).abs() < 0.01 && (coin.y - (-42.0)).abs() < 0.01);

    ws.cleanup();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn room_history_undo_redo_is_atomic_without_phantom_steps() {
    let mut history = HistoryManager::default();
    let scope = HistoryScope::Room("nivel_1".into());
    let s0 = room_io::default_room_def("nivel_1".into(), 640, 480);

    let mut s1 = s0.clone();
    if let RoomLayerKind::Instances { items } = &mut s1.layers[1].kind {
        items.push(RoomInstanceDef { object: "Hero".into(), x: 16.0, y: 32.0, scale_x: None, scale_y: None, rotation: None, visible: None });
    }
    assert!(history.record(scope.clone(), HistorySnapshot::Room(s0.clone()), &HistorySnapshot::Room(s1.clone())));
    // Duplicate identical state must NOT record a phantom step.
    assert!(!history.record(scope.clone(), HistorySnapshot::Room(s1.clone()), &HistorySnapshot::Room(s1.clone())));

    let mut s2 = s1.clone();
    if let RoomLayerKind::Instances { items } = &mut s2.layers[1].kind {
        items[0].x = 144.0;
        items[0].y = -64.0;
    }
    assert!(history.record(scope.clone(), HistorySnapshot::Room(s1.clone()), &HistorySnapshot::Room(s2.clone())));
    assert_eq!(history.undo_len(&scope), 2);

    let u1 = history.undo(&scope, HistorySnapshot::Room(s2.clone())).unwrap();
    assert_eq!(u1, HistorySnapshot::Room(s1.clone()));
    let r1 = history.redo(&scope, u1).unwrap();
    assert_eq!(r1, HistorySnapshot::Room(s2));
    let u_move = history.undo(&scope, r1).unwrap();
    let u_place = history.undo(&scope, u_move).unwrap();
    assert_eq!(u_place, HistorySnapshot::Room(s0));
    assert!(!history.can_undo(&scope));
}

fn find_text_center(shapes: &[eframe::egui::epaint::ClippedShape], needle: &str) -> Option<Pos2> {
    fn walk(s: &Shape, needle: &str) -> Option<Pos2> {
        match s {
            Shape::Text(t) if t.galley.job.text == needle => Some(t.visual_bounding_rect().center()),
            Shape::Vec(v) => v.iter().find_map(|c| walk(c, needle)),
            _ => None,
        }
    }
    shapes.iter().find_map(|cs| walk(&cs.shape, needle))
}

#[test]
fn room_delete_modal_receives_clicks_and_suspends_on_pending_leave() {
    let target = RoomModalTarget::Room("nivel_1".into());
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));

    // Suspended when pending_leave is active.
    let ctx_s = egui::Context::default();
    let mut susp = RoomModalOutcome::Confirm;
    let _ = ctx_s.run(RawInput {
        screen_rect: Some(screen),
        events: vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
        ..Default::default()
    }, |ctx| {
        susp = show_room_delete_modal(ctx, &target, true);
    });
    assert_eq!(susp, RoomModalOutcome::Pending);

    // Real pointer clicks on Eliminar and Cancelar.
    for (label, expected) in [("Eliminar", RoomModalOutcome::Confirm), ("Cancelar", RoomModalOutcome::Cancel)] {
        let ctx = egui::Context::default();
        let mut last_shapes = Vec::new();
        for _ in 0..2 {
            let fo = ctx.run(RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
                assert_eq!(show_room_delete_modal(ctx, &target, false), RoomModalOutcome::Pending);
            });
            last_shapes = fo.shapes;
        }
        let pos = find_text_center(&last_shapes, label).expect("modal button present");
        let mut out = RoomModalOutcome::Pending;
        for pressed in [true, false] {
            let _ = ctx.run(RawInput {
                screen_rect: Some(screen),
                events: vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE },
                ],
                ..Default::default()
            }, |ctx| { out = show_room_delete_modal(ctx, &target, false); });
        }
        assert_eq!(out, expected);
    }
}

#[test]
fn room_goto_dropdown_uses_project_room_names() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let spec = cat.get_block("room_goto").unwrap();
    assert_eq!(spec.inputs[0].kind, "menu");
    assert!(is_room_name_slot("room_goto", "ROOM"));
    let rooms = vec!["salon_inicio".into(), "bosque_nivel2".into(), "SALON_INICIO".into()];
    let opts = build_room_dropdown_options(&rooms, "");
    assert_eq!(opts, vec!["salon_inicio", "bosque_nivel2"]);
    assert_eq!(filter_dropdown_options(&opts, "bosque"), vec!["bosque_nivel2"]);
    let with_custom = build_room_dropdown_options(&rooms, "jefe_final");
    assert_eq!(with_custom[0], "jefe_final");
    assert_eq!(with_custom.len(), 3);
}

#[test]
fn room_canvas_coords_match_player_room_view_1_to_1() {
    let center = Pos2::new(500.0, 320.0);
    let pan = Vec2::new(18.0, -12.0);
    let zoom = 1.75_f32;
    let rv = RoomView {
        cam_x: 0.0, cam_y: 0.0, cam_dir_deg: 0.0, cam_scale: 1.0,
        center_x: center.x + pan.x, center_y: center.y + pan.y, base_scale: zoom,
    };
    for (wx, wy) in [(0.0, 0.0), (120.0, -45.0), (-240.0, 180.0), (319.5, -239.5)] {
        let ed = world_to_screen(wx, wy, center, pan, zoom);
        let (px, py) = rv.world_to_screen(wx, wy);
        assert!((ed.x - px).abs() < 1e-3 && (ed.y - py).abs() < 1e-3);
        let (rx, ry) = screen_to_world(ed, center, pan, zoom);
        assert!((rx - wx).abs() < 1e-3 && (ry - wy).abs() < 1e-3);
    }
}

#[test]
fn clamp_camera_persists_and_defaults_false_for_legacy_room_json() {
    let legacy_raw = r#"{"name":"vieja","width":800,"height":480,"layers":[]}"#;
    let legacy: rusti_player::rooms::RoomDef = serde_json::from_str(legacy_raw).unwrap();
    assert!(!legacy.clamp_camera);

    let dir = make_temp_project("clamp_persist");
    let mut ws = WorkSession::open_saved(&dir).unwrap();
    let mut proj = RustiProject::load_from_folder(&ws.work_dir).unwrap();
    let name = room_io::create_room(&ws.work_dir, &mut proj, "nivel_largo").unwrap();
    let r = proj.rooms.iter_mut().find(|r| r.name == name).unwrap();
    assert!(!r.clamp_camera);
    r.width = 1600;
    r.clamp_camera = true;
    let snap = r.clone();
    room_io::save_room(&ws.work_dir, &snap).unwrap();

    let reloaded = RustiProject::load_from_folder(&ws.work_dir).unwrap();
    let loaded = reloaded.rooms.iter().find(|r| r.name == "nivel_largo").unwrap();
    assert!(loaded.clamp_camera);
    assert_eq!(loaded.width, 1600);
    ws.cleanup();
    let _ = fs::remove_dir_all(&dir);
}

