//! Strict tests for v0.4.4b / v0.4.5c integrated Image Editor (PNG, SVG, history, external reload).

use crate::img_editor_io::{
    create_new_drawing_frame, load_png_to_canvas, load_svg_to_doc, save_canvas_to_png,
    save_doc_to_svg, ExternalFileWatch,
};
use crate::img_editor_pixel::{mirror_x_coord, PixelDrawState};
use crate::img_editor_svg::SvgDrawState;
use rusti_core::pixel_doc::PixelCanvas;
use rusti_core::svg_doc::{PathCmd, Rgba8, SvgDocument, SvgShapeKind, SvgStyle};
use rusti_core::svg_ops::{add_layer, add_shape, translate_shape};
use rusti_player::project::{HitboxConfig, RustiProject, SpriteDef};
use rusti_player::rml::{serialize_rml, RmlCategory, RmlHitbox, RmlLoopMode, RmlPivot, RmlSprite};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let ns = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("rusti_v044_{}_{}", tag, ns));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_minimal_sprite_project(dir: &PathBuf, obj_name: &str) -> SpriteDef {
    let obj_dir = dir.join("objects").join(obj_name);
    fs::create_dir_all(obj_dir.join("frames")).unwrap();
    fs::write(
        dir.join("project.rusti.json"),
        format!(
            r#"{{"format":"rusti-project","name":"DrawTest","objectsOrder":["{obj_name}"],"settings":{{"stageWidth":640,"stageHeight":360}}}}"#
        ),
    )
    .unwrap();
    fs::write(
        obj_dir.join("object.json"),
        format!(
            r#"{{"name":"{obj_name}","isStage":false,"currentCostume":0,"nodes":[{{"id":"sprite_1","kind":"costume","name":"Sprite"}}]}}"#
        ),
    )
    .unwrap();
    fs::write(obj_dir.join("blocks.json"), "{}").unwrap();
    SpriteDef {
        name: obj_name.into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: HitboxConfig::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: None,
        category_defs: Vec::new(), blocks: HashMap::new(), nodes: Vec::new(),
    }
}

#[test]
fn png_round_trip_mirror_and_flood_fill() {
    let dir = temp_dir("png_rt");
    let png_path = dir.join("sprite.png");
    let mut px = PixelDrawState::new(PixelCanvas::new(32, 32));
    px.color = Rgba8::new(240, 80, 96, 255);
    px.brush_size = 1;
    px.mirror_x = true;

    px.begin_stroke();
    px.apply_brush_segment(2, 4, 10, 12, false);
    assert!(px.finish_stroke());

    // Exact horizontal symmetry across the entire 32×32 canvas.
    for y in 0..32u32 {
        for x in 0..32u32 {
            let mx = mirror_x_coord(x as i32, 32) as u32;
            assert_eq!(px.canvas.get_pixel(x, y), px.canvas.get_pixel(mx, y), "asymmetry at ({x}, {y})");
        }
    }
    assert_eq!(px.canvas.get_pixel(2, 4), Some(px.color));
    assert_eq!(px.canvas.get_pixel(29, 4), Some(px.color));

    // Close a box and flood fill its interior.
    px.mirror_x = false;
    px.rect_filled = false;
    px.apply_rect(12, 12, 20, 20);
    let fill_col = Rgba8::new(40, 200, 160, 255);
    let filled = px.canvas.flood_fill(16, 16, fill_col);
    assert_eq!(filled, 7 * 7);
    assert_eq!(px.canvas.get_pixel(16, 16), Some(fill_col));

    save_canvas_to_png(&px.canvas, &png_path).unwrap();
    let reloaded = load_png_to_canvas(&png_path).unwrap();
    assert_eq!(reloaded.width, 32);
    assert_eq!(reloaded.height, 32);
    assert_eq!(reloaded, px.canvas);

    // Reject images exceeding 1024×1024 without panicking.
    let big_path = dir.join("too_big.png");
    let big = image::RgbaImage::new(1025, 16);
    big.save_with_format(&big_path, image::ImageFormat::Png).unwrap();
    assert!(load_png_to_canvas(&big_path).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn svg_round_trip_two_layers_and_rml_project_load() {
    let dir = temp_dir("svg_rml");
    let _obj = make_minimal_sprite_project(&dir, "Hero");
    let svg_path = dir.join("objects/Hero/frames/draw_1.svg");

    let mut doc = SvgDocument::new(64.0, 64.0);
    let l1 = add_layer(&mut doc, "Detalles");
    let st_fill = SvgStyle { fill: Some(Rgba8::new(59, 130, 246, 255)), stroke: Some(Rgba8::new(15, 23, 42, 255)), stroke_width: 2.0, opacity: 0.9 };
    let st_line = SvgStyle { fill: None, stroke: Some(Rgba8::new(250, 204, 21, 255)), stroke_width: 3.0, opacity: 1.0 };
    add_shape(&mut doc, 0, "Cuerpo", st_fill, SvgShapeKind::Rect { x: 8.0, y: 12.0, w: 48.0, h: 40.0, rx: 4.0 });
    add_shape(&mut doc, 0, "Cabeza", st_fill, SvgShapeKind::Ellipse { cx: 32.0, cy: 24.0, rx: 10.0, ry: 8.0 });
    add_shape(&mut doc, l1, "Rayo", st_line, SvgShapeKind::Line { x1: 4.0, y1: 4.0, x2: 60.0, y2: 60.0 });
    add_shape(&mut doc, l1, "Trazo", st_line, SvgShapeKind::Path { commands: vec![PathCmd::MoveTo(10.0, 50.0), PathCmd::LineTo(24.0, 38.0), PathCmd::LineTo(44.0, 46.0)] });
    save_doc_to_svg(&doc, &svg_path).unwrap();
    let (loaded, warn) = load_svg_to_doc(&svg_path).unwrap();
    assert!(warn.is_none(), "clean Rusti SVG should not warn: {warn:?}");
    assert_eq!((loaded.layers.len(), loaded.layers[0].shapes.len(), loaded.layers[1].shapes.len()), (2, 2, 2));
    assert!(matches!(loaded.layers[0].shapes[0].kind, SvgShapeKind::Rect { .. }));
    assert!(matches!(loaded.layers[0].shapes[1].kind, SvgShapeKind::Ellipse { .. }));
    assert!(matches!(loaded.layers[1].shapes[0].kind, SvgShapeKind::Line { .. }));
    assert!(matches!(loaded.layers[1].shapes[1].kind, SvgShapeKind::Path { .. }));
    let mut rml = RmlSprite::empty();
    rml.categories.push(RmlCategory {
        name: "idle".into(), fps: 12.0, loop_mode: RmlLoopMode::Loop, pivot: RmlPivot::Auto,
        hitbox: RmlHitbox::None, sensors: Vec::new(), frames: vec!["frames/draw_1.svg".into()], frame_rects: Vec::new(),
    });
    fs::write(dir.join("objects/Hero/sprite.rml"), serialize_rml(&rml)).unwrap();
    let proj = RustiProject::load_from_folder(&dir).unwrap();
    assert_eq!((proj.objects.len(), proj.objects[0].costumes.len()), (1, 1));
    assert!(proj.objects[0].costumes[0].file.ends_with("frames/draw_1.svg"));

    // Advanced external SVG warns gracefully; malformed XML returns Err without panic.
    let adv_path = dir.join("adv.svg");
    fs::write(&adv_path, r#"<svg width="32" height="32"><text>hi</text><rect x="0" y="0" width="8" height="8"/></svg>"#).unwrap();
    let (_, adv_warn) = load_svg_to_doc(&adv_path).unwrap();
    assert!(adv_warn.is_some());
    let bad_path = dir.join("bad.svg");
    fs::write(&bad_path, "not valid xml at all").unwrap();
    assert!(load_svg_to_doc(&bad_path).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn draw_atomic_undo_redo_single_step_per_stroke() {
    // Pixel mode: 5-segment continuous drag collapses into 1 single Undo / Redo step.
    let mut px = PixelDrawState::new(PixelCanvas::new(16, 16));
    let blank = px.canvas.clone();
    px.color = Rgba8::new(255, 160, 0, 255);
    px.begin_stroke();
    px.apply_brush_segment(0, 0, 3, 2, false);
    px.apply_brush_segment(3, 2, 6, 4, false);
    px.apply_brush_segment(6, 4, 9, 6, false);
    px.apply_brush_segment(9, 6, 12, 8, false);
    px.apply_brush_segment(12, 8, 15, 10, false);
    assert!(px.finish_stroke());
    let after_stroke = px.canvas.clone();
    assert_ne!(after_stroke, blank);
    assert_eq!(px.history.undo_len(), 1);
    assert!(px.undo());
    assert_eq!(px.canvas, blank);
    assert!(px.redo());
    assert_eq!(px.canvas, after_stroke);

    // SVG mode: multi-step translation collapses into 1 single Undo / Redo step.
    let mut doc = SvgDocument::new(64.0, 64.0);
    add_shape(&mut doc, 0, "Caja", SvgStyle::default(), SvgShapeKind::Rect { x: 4.0, y: 4.0, w: 12.0, h: 12.0, rx: 0.0 });
    let mut svg = SvgDrawState::new(doc);
    let initial = svg.doc.clone();
    svg.capture_pending();
    translate_shape(&mut svg.doc, 0, 0, 2.0, 1.0);
    translate_shape(&mut svg.doc, 0, 0, 3.0, 2.0);
    translate_shape(&mut svg.doc, 0, 0, 5.0, 4.0);
    assert!(svg.commit_pending());
    let moved = svg.doc.clone();
    assert_eq!(svg.history.undo_len(), 1);
    assert!(svg.undo());
    assert_eq!(svg.doc, initial);
    assert!(svg.redo());
    assert_eq!(svg.doc, moved);
}

#[test]
fn external_file_watch_detects_overwrite_without_false_positives() {
    let dir = temp_dir("watch");
    let path = dir.join("frame.png");
    let mut c1 = PixelCanvas::new(8, 8);
    c1.set_pixel(0, 0, Rgba8::new(255, 0, 0, 255));
    save_canvas_to_png(&c1, &path).unwrap();

    let mut watch = ExternalFileWatch::default();
    watch.watch(&path);
    assert!(watch.poll_changed(Duration::ZERO).is_none(), "no false positive immediately after watch");

    std::thread::sleep(Duration::from_millis(30));
    let mut c2 = PixelCanvas::new(8, 8);
    c2.fill_rect(0, 0, 8, 8, Rgba8::new(0, 255, 128, 255));
    save_canvas_to_png(&c2, &path).unwrap();

    assert_eq!(watch.poll_changed(Duration::ZERO), Some(path.clone()));
    assert!(watch.poll_changed(Duration::ZERO).is_none(), "no false positive after consuming change");

    // Temporarily missing file (atomic editor save) must not panic or trigger spurious reload.
    fs::remove_file(&path).unwrap();
    assert!(watch.poll_changed(Duration::ZERO).is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn create_new_drawing_frame_auto_creates_default_category() {
    let dir = temp_dir("new_draw");
    let mut obj = make_minimal_sprite_project(&dir, "Player");

    let (ci1, fi1, rel1, full1) = create_new_drawing_frame(&dir, &mut obj, None, false, 32, 32).unwrap();
    let (ci2, fi2, rel2, full2) = create_new_drawing_frame(&dir, &mut obj, Some(ci1), true, 64, 64).unwrap();
    assert_eq!((ci1, fi1, ci2, fi2), (0, 0, 0, 1));
    assert_eq!(obj.rml_sprite.as_ref().unwrap().categories[0].name, "default");
    assert!(rel1.ends_with(".png") && full1.is_file());
    assert!(rel2.ends_with(".svg") && full2.is_file());
    assert_ne!(rel1, rel2);

    let proj = RustiProject::load_from_folder(&dir).unwrap();
    assert_eq!(proj.objects[0].costumes.len(), 2);

    let _ = fs::remove_dir_all(&dir);
}

fn find_text_center(shapes: &[eframe::egui::epaint::ClippedShape], needle: &str) -> Option<eframe::egui::Pos2> {
    fn walk(s: &eframe::egui::epaint::Shape, needle: &str) -> Option<eframe::egui::Pos2> {
        match s {
            eframe::egui::epaint::Shape::Text(t) if t.galley.job.text.contains(needle) => Some(t.visual_bounding_rect().center()),
            eframe::egui::epaint::Shape::Vec(v) => v.iter().find_map(|c| walk(c, needle)),
            _ => None,
        }
    }
    shapes.iter().find_map(|cs| walk(&cs.shape, needle))
}

#[test]
fn new_drawing_modal_receives_real_click_and_exit_modal_stays_on_top() {
    use crate::img_editor_modals::{show_new_drawing_modal, NewDrawModal, NewDrawModalOutcome};
    use crate::unsaved_session::{show_unsaved_leave_modal, LeaveChoice, PendingLeaveAction};
    use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};

    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 768.0));
    let ctx = egui::Context::default();
    let mut modal = NewDrawModal { open: true, is_svg: true, width: 64, height: 48 };
    let (mut card, mut shapes1) = (Rect::NOTHING, Vec::new());
    for _ in 0..2 {
        let fo = ctx.run(RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
            assert!(matches!(show_new_drawing_modal(ctx, &mut modal), NewDrawModalOutcome::Pending));
            card = ctx.memory(|m| m.area_rect(egui::Id::new("new_draw_modal"))).unwrap_or(Rect::NOTHING);
        });
        shapes1 = fo.shapes;
    }
    assert!(card.is_positive() && card.height() < 260.0, "modal should be compact, got {card:?}");
    let create_pos = find_text_center(&shapes1, "Crear y dibujar").expect("Crear y dibujar button text");
    let mut created = None;
    for pressed in [true, false] {
        let events = vec![Event::PointerMoved(create_pos), Event::PointerButton { pos: create_pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
        let _ = ctx.run(RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| {
            if let NewDrawModalOutcome::Create(spec) = show_new_drawing_modal(ctx, &mut modal) { created = Some(spec); }
        });
    }
    let spec = created.expect("click on 'Crear y dibujar' must reach the button");
    assert!(spec.is_svg && spec.width == 64 && spec.height == 48 && !modal.open);

    let ctx2 = egui::Context::default();
    let mut modal2 = NewDrawModal { open: true, is_svg: false, width: 32, height: 32 };
    let pending = Some(PendingLeaveAction::CloseWindow);
    let mut shapes2 = Vec::new();
    for _ in 0..2 {
        let fo = ctx2.run(RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
            let _ = show_new_drawing_modal(ctx, &mut modal2);
            assert_eq!(show_unsaved_leave_modal(ctx, &pending), None);
        });
        shapes2 = fo.shapes;
    }
    let discard_pos = find_text_center(&shapes2, "Descartar cambios").expect("Descartar cambios button text");
    let mut leave_out = None;
    for pressed in [true, false] {
        let events = vec![Event::PointerMoved(discard_pos), Event::PointerButton { pos: discard_pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
        let _ = ctx2.run(RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| {
            let _ = show_new_drawing_modal(ctx, &mut modal2);
            leave_out = show_unsaved_leave_modal(ctx, &pending);
        });
    }
    assert_eq!(leave_out, Some(LeaveChoice::Discard), "exit modal must receive clicks above Studio modal");
    assert!(modal2.open, "click on exit modal must not leak into Studio modal");
}

#[test]
fn draw_session_auto_save_keeps_saved_path_untouched() {
    use crate::img_editor::DrawDocument;
    use crate::sprite_studio::{SpriteStudioState, SpriteViewMode};
    use crate::work_session::WorkSession;

    let saved_dir = temp_dir("draw_autosave_saved");
    let mut obj = make_minimal_sprite_project(&saved_dir, "Hero");
    let (_, _, rel_png, full_saved_png) = create_new_drawing_frame(&saved_dir, &mut obj, None, false, 16, 16).unwrap();
    let orig_saved_bytes = fs::read(&full_saved_png).unwrap();

    let mut ws = WorkSession::open_saved(&saved_dir).unwrap();
    let work_png = ws.work_dir.join("objects/Hero").join(&rel_png);
    let mut studio = SpriteStudioState::default();
    studio.draw_editor.open_existing(work_png.clone(), rel_png).unwrap();
    studio.mode = SpriteViewMode::Draw;
    if let Some(DrawDocument::Pixel(p)) = studio.draw_editor.doc.as_mut() {
        p.color = Rgba8::new(255, 40, 80, 255);
        p.begin_stroke(); p.apply_brush_segment(2, 2, 6, 2, false);
        assert!(p.flush_pending_stroke());
    }
    studio.draw_editor.dirty = true;
    let flushed = studio.flush_active_drawing_to_work_dir().unwrap();
    assert_eq!(flushed.as_deref(), Some(work_png.as_path()));
    assert_eq!(fs::read(&full_saved_png).unwrap(), orig_saved_bytes, "saved_path must stay untouched");
    let reloaded = load_png_to_canvas(&work_png).unwrap();
    assert_eq!(reloaded.get_pixel(2, 2), Some(Rgba8::new(255, 40, 80, 255)));

    ws.save_to_current().unwrap();
    assert_eq!(load_png_to_canvas(&full_saved_png).unwrap().get_pixel(2, 2), Some(Rgba8::new(255, 40, 80, 255)));
    ws.cleanup(); let _ = fs::remove_dir_all(&saved_dir);
}

#[test]
fn project_smooth_textures_persists_and_reloads() {
    use crate::project_create::{create_new_project_with_settings, update_project_settings};
    use rusti_player::RustiEngine;

    let parent = temp_dir("smooth_setting");
    let proj_dir = create_new_project_with_settings(&parent, "PixelGame", 640, 360, false, false).unwrap();
    let proj = RustiProject::load_from_folder(&proj_dir).unwrap();
    assert!(!proj.settings.smooth_textures);
    assert!(!RustiEngine::from_project(proj).smooth_textures_runtime);

    update_project_settings(&proj_dir, 1280, 720, true).unwrap();
    let proj2 = RustiProject::load_from_folder(&proj_dir).unwrap();
    assert!((proj2.settings.stage_width, proj2.settings.stage_height, proj2.settings.smooth_textures) == (1280, 720, true));
    assert!(RustiEngine::from_project(proj2).smooth_textures_runtime);
    let _ = fs::remove_dir_all(&parent);
}

#[test]
fn project_settings_full_and_extensions_persist_round_trip() {
    use crate::project_create::{
        create_new_project_with_settings, update_project_extensions, update_project_settings_full,
    };
    use rusti_player::project_types::ProjectSettings;

    let parent = temp_dir("settings_full_ext");
    let proj_dir = create_new_project_with_settings(&parent, "FullSettings", 640, 480, false, true).unwrap();
    let next = ProjectSettings {
        fps_mode: "fixed".into(),
        target_fps: 144,
        stage_width: 1280,
        stage_height: 720,
        smooth_textures: true,
        vsync: true,
        render_scale: 0.65,
        antialiasing_strength: 0.4,
        fullscreen: true,
    };
    update_project_settings_full(&proj_dir, &next).unwrap();
    update_project_extensions(&proj_dir, &["sys_files".into(), "debug_engine".into()]).unwrap();
    let reloaded = RustiProject::load_from_folder(&proj_dir).unwrap();
    assert_eq!(reloaded.settings.fps_mode, "fixed");
    assert_eq!(reloaded.settings.target_fps, 144);
    assert!(reloaded.settings.vsync);
    assert!(reloaded.settings.fullscreen);
    assert!((reloaded.settings.render_scale - 0.65).abs() < 1e-4);
    assert!((reloaded.settings.antialiasing_strength - 0.4).abs() < 1e-4);
    assert_eq!(reloaded.extensions, vec!["sys_files", "debug_engine"]);
    let _ = fs::remove_dir_all(&parent);
}

