use crate::anim_editor::{apply_fps_to_all, AnimEditorState};
use crate::costume_studio_ui::studio_badge_text;
use crate::history::{HistoryManager, HistoryScope, HistorySnapshot};
use crate::project_dirty::ProjectDirtyState;
use crate::strip_importer_modal::StripImporterModal;
use crate::studio_history::CostumeStudioSnapshot;
use eframe::egui::Pos2;
use rusti_player::animation::{AnimFrameRef, AnimLoopMode, AnimationDef, AtlasFrame};
use rusti_player::atlas_xml::{group_subtextures_to_animations, parse_sparrow_xml, DEFAULT_SPARROW_FPS};
use rusti_player::nineslice::NineSlice;
use rusti_player::project::{BlockDef, CostumeRef};
use rusti_player::RustiProject;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn make_temp_project(tag: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("rusti_v042b_{}_{}", tag, nanos));
    let _ = fs::remove_dir_all(&root);
    let cdir = root.join("objects/Hero/costumes");
    fs::create_dir_all(&cdir).unwrap();
    fs::write(
        root.join("project.rusti.json"),
        r#"{"format":"rusti-project","name":"Demo","objectsOrder":["Hero"],"settings":{"stageWidth":1280,"stageHeight":720}}"#,
    ).unwrap();
    fs::write(
        cdir.join("idle.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><rect width="64" height="64" fill="#22c55e"/></svg>"##,
    ).unwrap();
    fs::write(root.join("objects/Hero/blocks.json"), "{}").unwrap();
    let obj = json!({
        "name": "Hero", "isStage": false, "currentCostume": 0, "x": 10.0, "y": 20.0,
        "costumes": [
            { "name": "costume1", "dataFormat": "svg", "file": "costumes/idle.svg", "bitmapResolution": 1, "rotationCenterX": 32.0, "rotationCenterY": 32.0 },
            { "name": "BOYFRIEND", "dataFormat": "png", "file": "costumes/bf.png", "bitmapResolution": 1, "rotationCenterX": 128.0, "rotationCenterY": 140.0 }
        ],
        "animations": [
            { "name": "BF idle shaking", "costumeIndex": 1, "fps": 12.0, "loopMode": "Loop", "frames": [{ "Atlas": { "x": 0, "y": 0, "w": 256, "h": 280, "frameX": 0, "frameY": 0, "frameWidth": 256, "frameHeight": 280, "rotated": false } }] },
            { "name": "BF NOTE DOWN", "costumeIndex": 1, "fps": 10.0, "loopMode": "Once", "frames": [{ "Atlas": { "x": 256, "y": 0, "w": 256, "h": 280, "frameX": 0, "frameY": 0, "frameWidth": 256, "frameHeight": 280, "rotated": false } }] }
        ]
    });
    fs::write(root.join("objects/Hero/object.json"), serde_json::to_string_pretty(&obj).unwrap()).unwrap();
    root
}

#[test]
fn studio_history_undo_redo_pivot_nineslice_and_apply_fps_all() {
    let root = make_temp_project("hist");
    let mut proj = RustiProject::load_from_folder(&root).unwrap();
    let hero = &mut proj.objects[0];
    let scope = HistoryScope::Costume(hero.name.clone());
    let mut hist = HistoryManager::default();

    let s0 = CostumeStudioSnapshot::from_sprite(hero);
    hero.costumes[0].rotation_center_x = 16.0;
    hero.costumes[0].rotation_center_y = 64.0;
    let s1 = CostumeStudioSnapshot::from_sprite(hero);
    assert!(hist.record(scope.clone(), HistorySnapshot::Costume(s0.clone()), &HistorySnapshot::Costume(s1.clone())));

    let ns = NineSlice::new(8.0, 8.0, 6.0, 10.0);
    hero.costumes[0].nine_slice = Some(ns);
    let s2 = CostumeStudioSnapshot::from_sprite(hero);
    assert!(hist.record(scope.clone(), HistorySnapshot::Costume(s1.clone()), &HistorySnapshot::Costume(s2.clone())));

    assert!(apply_fps_to_all(&mut hero.animations, 24.0));
    assert!(hero.animations.iter().all(|a| (a.fps - 24.0).abs() < 1e-4));
    let s3 = CostumeStudioSnapshot::from_sprite(hero);
    assert!(hist.record(scope.clone(), HistorySnapshot::Costume(s2.clone()), &HistorySnapshot::Costume(s3.clone())));

    // Undo FPS all -> Nine-Slice -> Pivot
    let cur = HistorySnapshot::Costume(CostumeStudioSnapshot::from_sprite(hero));
    let Some(HistorySnapshot::Costume(u1)) = hist.undo(&scope, cur) else { panic!("undo fps") };
    u1.apply_to(hero);
    assert_eq!((hero.animations[0].fps, hero.animations[1].fps), (12.0, 10.0));
    assert_eq!(hero.costumes[0].nine_slice, Some(ns));

    let cur2 = HistorySnapshot::Costume(CostumeStudioSnapshot::from_sprite(hero));
    let Some(HistorySnapshot::Costume(u2)) = hist.undo(&scope, cur2) else { panic!("undo ns") };
    u2.apply_to(hero);
    assert_eq!(hero.costumes[0].nine_slice, None);
    assert_eq!(hero.costumes[0].rotation_center_x, 16.0);

    let cur3 = HistorySnapshot::Costume(CostumeStudioSnapshot::from_sprite(hero));
    let Some(HistorySnapshot::Costume(u3)) = hist.undo(&scope, cur3) else { panic!("undo pivot") };
    u3.apply_to(hero);
    assert_eq!((hero.costumes[0].rotation_center_x, hero.costumes[0].rotation_center_y), (32.0, 32.0));

    // Redo back to pivot
    let Some(HistorySnapshot::Costume(r1)) = hist.redo(&scope, HistorySnapshot::Costume(u3)) else { panic!("redo pivot") };
    r1.apply_to(hero);
    assert_eq!((hero.costumes[0].rotation_center_x, hero.costumes[0].rotation_center_y), (16.0, 64.0));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn costume_view_and_anim_view_switch_cleanly_without_mixing_badge() {
    let root = make_temp_project("views");
    let proj = RustiProject::load_from_folder(&root).unwrap();
    let hero = &proj.objects[0];
    let mut anim_state = AnimEditorState::default();

    // Opening object starts in Costume View (no forced animation).
    anim_state.sync_object(hero);
    assert!(anim_state.selected_anim.is_none());
    assert!(anim_state.active_frames(hero).is_none());

    // Enter Animation View explicitly and check atlas badge.
    anim_state.selected_anim = Some(0);
    let active = anim_state.active_frames(hero).expect("anim active");
    assert_eq!(active.anim_name, "BF idle shaking");
    assert_eq!(active.costume_idx, 1);
    let anim_badge = studio_badge_text(&hero.costumes[1], Some((4096, 2028)), active.atlas, 256.0, 280.0);
    assert!(anim_badge.contains("BOYFRIEND") && anim_badge.contains("256×280") && anim_badge.contains("4096×2028"));

    // Switching costume disables animation preview and never re-selects anim 0 on sync.
    anim_state.exit_anim_preview();
    anim_state.sync_object(hero);
    assert!(anim_state.selected_anim.is_none());
    assert!(anim_state.active_frames(hero).is_none());
    let svg_badge = studio_badge_text(&hero.costumes[0], Some((256, 256)), None, 64.0, 64.0);
    assert!(svg_badge.starts_with("SVG Auto") && svg_badge.contains("256×256") && !svg_badge.contains("4096"));

    // Sanity check CostumeRef PartialEq
    let c: CostumeRef = hero.costumes[0].clone();
    assert_eq!(c, hero.costumes[0]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn dirty_manual_save_leaves_disk_untouched_until_explicit_commit() {
    let root = make_temp_project("dirty");
    let obj_path = root.join("objects/Hero/object.json");
    let blk_path = root.join("objects/Hero/blocks.json");
    let orig_obj = fs::read_to_string(&obj_path).unwrap();
    let orig_blk = fs::read_to_string(&blk_path).unwrap();

    let mut proj = RustiProject::load_from_folder(&root).unwrap();
    let mut dirty = ProjectDirtyState::default();

    proj.objects[0].x = 240.0;
    proj.objects[0].animations[0].fps = 24.0;
    dirty.mark_object_dirty("Hero");
    let mut draft_blocks = HashMap::new();
    draft_blocks.insert("b1".to_string(), BlockDef {
        opcode: "event_whenflagclicked".into(), next: None, parent: None,
        inputs: HashMap::new(), fields: HashMap::new(), shadow: false, top_level: true, collapsed: false,
    });
    let mut draft_pos = HashMap::new();
    draft_pos.insert("b1".to_string(), Pos2::new(40.0, 60.0));
    dirty.mark_script_dirty("Hero", "blocks.json", &draft_blocks, &draft_pos);
    dirty.mark_settings_dirty(640, 480);
    assert!(dirty.dirty);

    // Original files on disk must be 100% untouched.
    assert_eq!(fs::read_to_string(&obj_path).unwrap(), orig_obj);
    assert_eq!(fs::read_to_string(&blk_path).unwrap(), orig_blk);

    // F5 preview copy contains edits without touching original folder.
    let preview = dirty.prepare_preview_copy(&root, &proj.objects).unwrap();
    let prev_proj = RustiProject::load_from_folder(&preview).unwrap();
    assert_eq!(prev_proj.objects[0].x, 240.0);
    assert_eq!(prev_proj.objects[0].animations[0].fps, 24.0);
    assert_eq!(prev_proj.settings.stage_width, 640);
    assert!(prev_proj.objects[0].blocks.contains_key("b1"));
    assert_eq!(fs::read_to_string(&obj_path).unwrap(), orig_obj);

    // Explicit manual save commits edits and clears dirty flag.
    dirty.commit_save(&root, &mut proj.objects).unwrap();
    assert!(!dirty.dirty);
    let saved = RustiProject::load_from_folder(&root).unwrap();
    assert_eq!(saved.objects[0].x, 240.0);
    assert_eq!(saved.objects[0].animations[0].fps, 24.0);
    assert_eq!(saved.settings.stage_width, 640);
    assert!(saved.objects[0].blocks.contains_key("b1"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn sparrow_xml_defaults_to_24_fps_and_respects_fps_or_framerate_attr() {
    assert_eq!(DEFAULT_SPARROW_FPS, 24.0);
    let modal = StripImporterModal::default();
    assert_eq!(modal.xml_fps, 24.0);

    let xml_no_fps = r#"<TextureAtlas imagePath="bf.png"><SubTexture name="idle0000" x="0" y="0" width="32" height="32"/></TextureAtlas>"#;
    let a1 = parse_sparrow_xml(xml_no_fps).unwrap();
    assert_eq!(a1.fps, None);
    let anims1 = group_subtextures_to_animations(&a1.subtextures, 0, DEFAULT_SPARROW_FPS);
    assert_eq!(anims1[0].fps, 24.0);

    let xml_fps = r#"<TextureAtlas imagePath="bf.png" fps="30"><SubTexture name="idle0000" x="0" y="0" width="32" height="32"/></TextureAtlas>"#;
    assert_eq!(parse_sparrow_xml(xml_fps).unwrap().fps, Some(30.0));

    let xml_fr = r#"<TextureAtlas imagePath="bf.png" framerate="18.5"><SubTexture name="run0000" x="0" y="0" width="32" height="32"/></TextureAtlas>"#;
    assert_eq!(parse_sparrow_xml(xml_fr).unwrap().fps, Some(18.5));

    let _unused: (AnimLoopMode, AnimFrameRef, AnimationDef, AtlasFrame) = (
        AnimLoopMode::Loop, AnimFrameRef::Costume(0), anims1[0].clone(),
        AtlasFrame { x: 0, y: 0, w: 1, h: 1, frame_x: 0, frame_y: 0, frame_w: None, frame_h: None, rotated: false },
    );
}

#[test]
fn add_hitbox_node_preserves_unsaved_costumes_animations_staged_and_scripts() {
    let saved_dir = make_temp_project("hb_reg");
    let orig_saved_obj = fs::read_to_string(saved_dir.join("objects/Hero/object.json")).unwrap();
    let mut ws = crate::work_session::WorkSession::open_saved(&saved_dir).unwrap();
    let mut proj = RustiProject::load_from_folder(&ws.work_dir).unwrap();
    let mut dirty = ProjectDirtyState::default();

    // Stage a brand-new costume image, add a new animation, and edit a script (ALL unsaved).
    let src_img = saved_dir.parent().unwrap().join("tmp_stage_src.png");
    fs::write(&src_img, b"fake_png_bytes").unwrap();
    let staged_dst = dirty.stage_file("Hero", "costumes/nuevo.png", &src_img).unwrap();
    let _ = fs::remove_file(&src_img);
    proj.objects[0].costumes.push(CostumeRef {
        name: "nuevo".into(), data_format: "png".into(), file: "costumes/nuevo.png".into(),
        full_path: staged_dst, rotation_center_x: 24.0, rotation_center_y: 30.0,
        has_rotation_center: true, bitmap_resolution: 1.0, logical_size: Some((48.0, 60.0)),
        nine_slice: None, svg_scale: None,
    });
    proj.objects[0].animations.push(AnimationDef {
        name: "salto".into(), costume_index: 2, fps: 24.0, loop_mode: AnimLoopMode::Once,
        frames: vec![AnimFrameRef::Costume(2)],
    });
    let mut draft_blocks = HashMap::new();
    draft_blocks.insert("unsaved_hat".into(), BlockDef {
        opcode: "event_whenflagclicked".into(), next: None, parent: None,
        inputs: HashMap::new(), fields: HashMap::new(), shadow: false, top_level: true, collapsed: false,
    });
    let mut draft_pos = HashMap::new();
    draft_pos.insert("unsaved_hat".into(), Pos2::new(20.0, 30.0));
    dirty.mark_script_dirty("Hero", "blocks.json", &draft_blocks, &draft_pos);

    // Flush to work_dir (NOT saved_dir), execute + Nodo -> Hitbox, reload from work_dir.
    dirty.flush_to_dir_and_keep_dirty(&ws.work_dir, &mut proj.objects).unwrap();
    assert!(dirty.dirty, "dirty must stay true after flushing to work_dir");
    crate::nodes_io::add_node(&ws.work_dir, "Hero", rusti_player::NodeKind::Hitbox).unwrap();
    let reloaded = RustiProject::load_from_folder(&ws.work_dir).unwrap();
    let hero = &reloaded.objects[0];
    assert!(hero.nodes.iter().any(|n| n.kind == rusti_player::NodeKind::Hitbox));
    assert_eq!(hero.costumes.len(), 3, "unsaved costume must survive + Nodo -> Hitbox");
    assert_eq!(hero.costumes[2].name, "nuevo");
    assert!(ws.work_dir.join("objects/Hero/costumes/nuevo.png").is_file(), "staged file must exist in work_dir");
    assert_eq!(hero.animations.len(), 3, "unsaved animation must survive + Nodo -> Hitbox");
    assert_eq!(hero.animations[2].name, "salto");
    assert!(hero.blocks.contains_key("unsaved_hat"), "unsaved script must survive + Nodo -> Hitbox");

    // Verify saved_dir remained 100% untouched.
    assert_eq!(fs::read_to_string(saved_dir.join("objects/Hero/object.json")).unwrap(), orig_saved_obj);
    assert!(!saved_dir.join("objects/Hero/costumes/nuevo.png").exists());

    dirty.clear_and_cleanup();
    ws.cleanup();
    let _ = fs::remove_dir_all(&saved_dir);
}

#[test]
fn atlas_pivot_round_trip_never_crushes_toward_origin() {
    use crate::costume_pivot::{base_pivot_to_frame_pivot, frame_pivot_to_base_pivot};
    let (bw, bh) = (4096.0_f32, 2028.0_f32);
    let (lw, lh) = (256.0_f32, 280.0_f32);
    for (px, py) in [(128.0, 140.0), (128.0, 280.0), (64.0, 210.0), (200.5, 95.5)] {
        let (base_x, base_y) = frame_pivot_to_base_pivot(px, py, lw, lh, bw, bh);
        let (rt_x, rt_y) = base_pivot_to_frame_pivot(base_x, base_y, bw, bh, lw, lh);
        assert!((rt_x - px).abs() < 1e-3, "X crushed: {px} -> {base_x} -> {rt_x}");
        assert!((rt_y - py).abs() < 1e-3, "Y crushed: {py} -> {base_y} -> {rt_y}");
    }
}

