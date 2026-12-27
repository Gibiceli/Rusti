//! Strict v0.4.7 editor tests: isolated work_dir CRUD, pure tilemap ops, atomic Undo/Redo, and headless modal clicks.

use crate::history::{HistoryManager, HistoryScope, HistorySnapshot};
use crate::project_io::compute_folder_signature;
use crate::room_io;
use crate::tilemap_io::{create_tilemap, import_tileset_image, save_tilemap, suggested_grid_dims};
use crate::tilemap_modal::{show_new_tilemap_modal, NewTilemapModal};
use crate::tilemap_ops::{
    erase_line, eyedrop_cell, fill_rect, flood_fill, line_cells, paint_line_brush, resize_tilemap,
    TileBrush,
};
use crate::work_session::WorkSession;
use eframe::egui::{self, Event, PointerButton, Pos2, RawInput, Rect, Vec2};
use rusti_player::rooms::{RoomLayer, RoomLayerKind};
use rusti_player::tilemap::{pack_tile_transform, TileLayer, TilemapData};
use rusti_player::RustiProject;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("rusti_v047_ed_{tag}_{nanos}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn empty_tilemap(cols: usize, rows: usize) -> TilemapData {
    TilemapData {
        name: "test_tm".into(),
        tile_size: 32.0,
        cols,
        rows,
        palette: Vec::new(),
        layers: vec![TileLayer {
            id: "tiles".into(),
            name: "Tiles".into(),
            visible: true,
            solid: false,
            data: vec![0; cols * rows],
            transforms: Vec::new(),
        }],
        tileset: Some("tilemaps/ts.png".into()),
        solid_tiles: Vec::new(),
    }
}

fn write_tiny_png(path: &PathBuf) {
    // Minimal valid 2x2 RGBA PNG via raw bytes or valid SVG; import_tileset_image accepts PNG/SVG.
    // Build a real uncompressed 1x1 PNG using exact CRC32 + Adler32 so image loaders also decode cleanly.
    let data: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10,
        0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137,
        0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 0, 5, 0, 1, 255, 137, 153, 61, 29,
        0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    fs::write(path, data).unwrap();
}

#[test]
fn tilemap_crud_isolated_in_work_dir_and_loads_with_room() {
    let saved = temp_dir("saved");
    fs::write(
        saved.join("project.rusti.json"),
        r#"{"format":"rusti-project","name":"DemoTM","objectsOrder":[],"settings":{"stageWidth":320,"stageHeight":240}}"#,
    ).unwrap();
    let src_png = temp_dir("src").join("terrain.png");
    write_tiny_png(&src_png);

    let mut ws = WorkSession::open_saved(&saved).unwrap();
    let sig_before = compute_folder_signature(&ws.work_dir);
    let mut proj = RustiProject::load_from_folder(&ws.work_dir).unwrap();
    let room_name = room_io::create_room(&ws.work_dir, &mut proj, "nivel_1").unwrap();
    let ts_rel = import_tileset_image(&ws.work_dir, &src_png).unwrap();
    let (gc, gr) = suggested_grid_dims(320, 240, 32.0);
    assert_eq!((gc, gr), (10, 8));
    let tm_name = create_tilemap(&ws.work_dir, &mut proj, "mapa nivel!", 32.0, gc, gr, Some(ts_rel.clone())).unwrap();
    assert_eq!(tm_name, "mapa_nivel");
    assert!(ws.work_dir.join(&ts_rel).is_file());

    // Paint a tile with flip_x + rot 90° and attach tilemap layer to room.
    let mut brush = TileBrush::single(1);
    brush.flip_x = true;
    brush.rot_90 = 1;
    assert!(paint_line_brush(&mut proj.tilemaps[0], 0, (0, 0), (2, 0), &brush));
    proj.tilemaps[0].set_tile_id_solid(1, true);
    save_tilemap(&ws.work_dir, &proj.tilemaps[0]).unwrap();
    proj.rooms[0].layers.push(RoomLayer {
        name: "Suelo".into(),
        depth: -10,
        visible: true,
        kind: RoomLayerKind::Tilemap { tilemap: tm_name.clone(), offset_x: 0.0, offset_y: 0.0 },
    });
    room_io::save_room(&ws.work_dir, &proj.rooms[0]).unwrap();

    // `compute_folder_signature` must react to `tilemaps/` edits, while `saved_path` stays completely untouched!
    assert_ne!(compute_folder_signature(&ws.work_dir), sig_before);
    assert!(!saved.join("tilemaps").exists());
    assert!(!saved.join("rooms").exists());

    // After explicit save, `RustiProject::load_from_folder` loads both tilemap and room layer cleanly.
    ws.save_to_current().unwrap();
    let loaded = RustiProject::load_from_folder(&saved).unwrap();
    assert_eq!(loaded.tilemaps.len(), 1);
    assert_eq!(loaded.tilemaps[0].tileset.as_deref(), Some(ts_rel.as_str()));
    assert!(loaded.tilemaps[0].is_tile_id_solid(1));
    assert_eq!(loaded.tilemaps[0].get_tile("tiles", 2, 0), 1);
    assert_eq!(loaded.tilemaps[0].get_transform("tiles", 2, 0), pack_tile_transform(true, false, 1));
    assert_eq!(loaded.rooms[0].name, room_name);
    assert!(loaded.rooms[0].layers.iter().any(|l| matches!(&l.kind, RoomLayerKind::Tilemap { tilemap, .. } if tilemap == &tm_name)));

    ws.cleanup();
    let _ = fs::remove_dir_all(&saved);
    let _ = fs::remove_dir_all(src_png.parent().unwrap());
}

#[test]
fn tilemap_ops_line_erase_rect_iterative_flood_fill_eyedrop_resize() {
    let mut tm = empty_tilemap(8, 8);
    let mut b = TileBrush::single(2);
    b.flip_x = true;
    b.rot_90 = 3;

    // 1. Continuous diagonal brush line has zero gaps.
    let pts = line_cells(0, 0, 5, 5);
    assert_eq!(pts, vec![(0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5)]);
    assert!(paint_line_brush(&mut tm, 0, (0, 0), (5, 0), &b));
    for c in 0..=5 {
        assert_eq!(tm.get_tile("tiles", c, 0), 2);
        assert_eq!(tm.get_transform("tiles", c, 0), b.transform_bits());
    }

    // 2. Eyedropper copies tile_id + flip_x + flip_y + rot_90.
    assert_eq!(eyedrop_cell(&tm, 0, 3, 0), Some((2, true, false, 3)));
    assert_eq!(eyedrop_cell(&tm, 0, 3, 3), None);

    // 3. Erase line clears tiles and resets transforms to 0.
    assert!(erase_line(&mut tm, 0, (2, 0), (4, 0)));
    assert_eq!(tm.get_tile("tiles", 3, 0), 0);
    assert_eq!(tm.get_transform("tiles", 3, 0), 0);

    // 4. Rect fill (with 2x2 multi-tile brush) tiles pattern across rectangle.
    let stamp = TileBrush::from_palette_rect(0, 0, 1, 1, 4, 2); // ids [1,2; 5,6]
    assert!(fill_rect(&mut tm, 0, 1, 2, 4, 5, &stamp));
    assert_eq!(tm.get_tile("tiles", 1, 2), 1);
    assert_eq!(tm.get_tile("tiles", 2, 2), 2);
    assert_eq!(tm.get_tile("tiles", 1, 3), 5);
    assert_eq!(tm.get_tile("tiles", 2, 3), 6);
    assert_eq!(tm.get_tile("tiles", 3, 2), 1);

    // 5. Flood fill stays strictly enclosed inside a wall ring & never loops on same (tile, transform).
    let mut box_tm = empty_tilemap(7, 7);
    let wall = TileBrush::single(9);
    for i in 1..=5 {
        paint_line_brush(&mut box_tm, 0, (i, 1), (i, 1), &wall);
        paint_line_brush(&mut box_tm, 0, (i, 5), (i, 5), &wall);
        paint_line_brush(&mut box_tm, 0, (1, i), (1, i), &wall);
        paint_line_brush(&mut box_tm, 0, (5, i), (5, i), &wall);
    }
    let fill_tx = pack_tile_transform(false, true, 1);
    assert!(flood_fill(&mut box_tm, 0, 3, 3, 4, fill_tx));
    assert_eq!(box_tm.get_tile("tiles", 2, 2), 4);
    assert_eq!(box_tm.get_transform("tiles", 4, 4), fill_tx);
    assert_eq!(box_tm.get_tile("tiles", 0, 0), 0, "must NOT leak outside the closed ring");
    assert_eq!(box_tm.get_tile("tiles", 1, 1), 9, "wall must stay intact");
    assert!(!flood_fill(&mut box_tm, 0, 3, 3, 4, fill_tx), "same tile+transform must early-return false");

    // 6. Resize preserves existing tiles and transforms.
    assert!(resize_tilemap(&mut box_tm, 10, 9));
    assert_eq!((box_tm.cols, box_tm.rows), (10, 9));
    assert_eq!(box_tm.get_tile("tiles", 3, 3), 4);
    assert_eq!(box_tm.get_transform("tiles", 3, 3), fill_tx);
    assert_eq!(box_tm.get_tile("tiles", 9, 8), 0);
}

#[test]
fn atomic_undo_redo_for_multi_cell_stroke_and_flood_fill() {
    let mut hist = HistoryManager::default();
    let scope = HistoryScope::Tilemap("test_tm".into());
    let mut tm = empty_tilemap(10, 10);
    let initial = tm.clone();

    // 1 single Undo reverts an entire 10-cell brush stroke.
    let before_stroke = tm.clone();
    assert!(paint_line_brush(&mut tm, 0, (0, 0), (9, 0), &TileBrush::single(3)));
    let after_stroke = tm.clone();
    assert!(hist.record(scope.clone(), HistorySnapshot::Tilemap(before_stroke), &HistorySnapshot::Tilemap(after_stroke.clone())));
    assert_eq!(hist.undo_len(&scope), 1);

    // 1 single Undo reverts an entire flood fill.
    let before_fill = tm.clone();
    assert!(flood_fill(&mut tm, 0, 5, 5, 7, pack_tile_transform(true, false, 0)));
    let after_fill = tm.clone();
    assert!(hist.record(scope.clone(), HistorySnapshot::Tilemap(before_fill), &HistorySnapshot::Tilemap(after_fill.clone())));
    assert_eq!(hist.undo_len(&scope), 2);

    let Some(HistorySnapshot::Tilemap(u1)) = hist.undo(&scope, HistorySnapshot::Tilemap(tm)) else { panic!("undo fill"); };
    assert_eq!(u1, after_stroke);
    let Some(HistorySnapshot::Tilemap(u2)) = hist.undo(&scope, HistorySnapshot::Tilemap(u1.clone())) else { panic!("undo stroke"); };
    assert_eq!(u2, initial);
    let Some(HistorySnapshot::Tilemap(r1)) = hist.redo(&scope, HistorySnapshot::Tilemap(u2)) else { panic!("redo stroke"); };
    assert_eq!(r1, after_stroke);
    let Some(HistorySnapshot::Tilemap(r2)) = hist.redo(&scope, HistorySnapshot::Tilemap(r1)) else { panic!("redo fill"); };
    assert_eq!(r2, after_fill);
}

#[test]
fn new_tilemap_modal_handles_real_click_and_suspends_under_pending_leave() {
    let ctx = egui::Context::default();
    let work_dir = temp_dir("modal");
    let mut modal = NewTilemapModal::default();
    modal.open_for_room(640, 360, &[]);
    assert_eq!((modal.cols, modal.rows), (20, 12));
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 720.0));

    fn find_text_center(shape: &egui::Shape, target: &str) -> Option<Pos2> {
        match shape {
            egui::Shape::Text(t) if t.galley.job.text == target => Some(t.pos + t.galley.size() * 0.5),
            egui::Shape::Vec(list) => list.iter().find_map(|s| find_text_center(s, target)),
            _ => None,
        }
    }

    // Warm up 2 frames so `egui::Modal` finishes its sizing pass and centers cleanly.
    let mut btn_pos: Option<Pos2> = None;
    for _ in 0..3 {
        let out = ctx.run(RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
            assert!(show_new_tilemap_modal(ctx, &mut modal, &work_dir, &[], false).is_none());
        });
        btn_pos = out.shapes.iter().find_map(|cs| find_text_center(&cs.shape, "Crear tilemap"));
        if btn_pos.is_some() { break; }
    }
    let click_pos = btn_pos.expect("debe existir el botón 'Crear tilemap'");

    // When pending_leave_active == true, the modal must suspend completely and ignore clicks.
    let click_ev = |pressed: bool| vec![
        Event::PointerMoved(click_pos),
        Event::PointerButton { pos: click_pos, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE },
    ];
    let _ = ctx.run(RawInput { screen_rect: Some(screen), events: click_ev(true), ..Default::default() }, |ctx| {
        assert!(show_new_tilemap_modal(ctx, &mut modal, &work_dir, &[], true).is_none());
    });
    let _ = ctx.run(RawInput { screen_rect: Some(screen), events: click_ev(false), ..Default::default() }, |ctx| {
        assert!(show_new_tilemap_modal(ctx, &mut modal, &work_dir, &[], true).is_none());
    });
    assert!(modal.open, "modal must remain open and suspended while pending_leave is active");

    // When pending_leave_active == false, let the modal render 1 frame after resuming, then click "Crear tilemap".
    let _ = ctx.run(RawInput { screen_rect: Some(screen), events: vec![Event::PointerMoved(click_pos)], ..Default::default() }, |ctx| {
        assert!(show_new_tilemap_modal(ctx, &mut modal, &work_dir, &[], false).is_none());
    });
    assert!(modal.open, "modal must stay open when resuming before click");
    let _ = ctx.run(RawInput { screen_rect: Some(screen), events: click_ev(true), ..Default::default() }, |ctx| {
        assert!(show_new_tilemap_modal(ctx, &mut modal, &work_dir, &[], false).is_none());
    });
    let mut created = None;
    let _ = ctx.run(RawInput { screen_rect: Some(screen), events: click_ev(false), ..Default::default() }, |ctx| {
        created = show_new_tilemap_modal(ctx, &mut modal, &work_dir, &[], false);
    });
    let spec = created.expect("click real en 'Crear tilemap' debe devolver NewTilemapSpec");
    assert_eq!(spec.name, "mapa_1");
    assert_eq!((spec.cols, spec.rows), (20, 12));
    assert!(!modal.open);
    let _ = fs::remove_dir_all(&work_dir);
}

