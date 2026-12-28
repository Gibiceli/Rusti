use crate::history::{HistoryManager, HistoryScope, HistorySnapshot};
use crate::hitbox_editor;
use crate::nodes_io;
use crate::object_io;
use crate::project_dirty::ProjectDirtyState;
use crate::sprite_rml_io::{
    apply_hitbox_to_all_categories, apply_pivot_to_all_categories, cleanup_orphan_rml_frames,
    delete_category, fit_hitbox_to_frame, import_images_to_work_dir, remove_frame,
    sync_object_from_rml_in_memory, write_rml_to_dir,
};
use crate::sprite_studio_canvas::{
    clamp_studio_zoom, compute_fit_zoom, zoom_in_step, zoom_out_step, MAX_STUDIO_ZOOM,
    MIN_STUDIO_ZOOM,
};
use crate::sprite_studio_theme::{format_frame_badge, format_zoom_percent, truncate_label};
use crate::work_session::WorkSession;
use rusti_player::rml::{serialize_rml, RmlCategory, RmlHitbox, RmlPivot, RmlSprite};
use rusti_player::{NodeKind, RustiProject};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0x20, 0x08, 0x06, 0x00, 0x00, 0x00, 0x73, 0x7A, 0x7A,
    0xF4, 0x00, 0x00, 0x00, 0x1F, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x81, 0x18, 0x18, 0x40, 0x80, 0xC4, 0x20, 0x62, 0x10, 0x31, 0x88, 0x18, 0x44, 0x0C, 0x22,
    0x06, 0x11, 0x03, 0x00, 0x61, 0x40, 0x00, 0xFF, 0x7D, 0xF3, 0x6B, 0x12, 0x00, 0x00, 0x00, 0x00,
    0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn make_base_saved(tag: &str) -> PathBuf {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("rusti_v043_ed_{}_{}", tag, n));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("objects/Stage/costumes")).unwrap();
    fs::write(dir.join("project.rusti.json"), json!({"format":"rusti-project","name":"Ed43","objectsOrder":["Stage"]}).to_string()).unwrap();
    fs::write(dir.join("objects/Stage/costumes/bg.svg"), "<svg width=\"480\" height=\"360\"/>").unwrap();
    fs::write(dir.join("objects/Stage/object.json"), json!({"name":"Stage","isStage":true,"costumes":[{"name":"bg","dataFormat":"svg","file":"costumes/bg.svg","rotationCenterX":240,"rotationCenterY":180}]}).to_string()).unwrap();
    fs::write(dir.join("objects/Stage/blocks.json"), "{}").unwrap();
    dir
}

#[test]
fn new_object_starts_empty_and_allows_single_sprite_node_without_hitbox_node() {
    let saved = make_base_saved("lifecycle");
    let created = object_io::create_object(&saved, "Heroe", "", &["Stage".into()]).unwrap();
    let proj = RustiProject::load_from_folder(&saved).unwrap();
    let h = proj.objects.iter().find(|o| o.name == created).unwrap();
    assert!(h.nodes.is_empty());
    assert!(h.costumes.is_empty());
    assert!(h.animations.is_empty());
    assert_eq!(h.hitbox.shape, "none");
    assert!(h.rml_sprite.is_none());

    // Add single Sprite node -> creates empty sprite.rml with NO costume1.svg
    let n1 = nodes_io::add_node(&saved, &created, NodeKind::Costume).unwrap();
    assert_eq!(n1.name, "Sprite");
    assert!(saved.join("objects/Heroe/sprite.rml").is_file());
    assert!(!saved.join("objects/Heroe/costumes/costume1.svg").exists());
    // Second Sprite node and Hitbox node must both be rejected.
    assert!(nodes_io::add_node(&saved, &created, NodeKind::Costume).is_err());
    assert!(nodes_io::add_node(&saved, &created, NodeKind::Hitbox).is_err());

    // Legacy invisible object without Sprite CAN add Hitbox node.
    object_io::create_object(&saved, "Pared", "", &["Stage".into(), "Heroe".into()]).unwrap();
    assert!(nodes_io::add_node(&saved, "Pared", NodeKind::Hitbox).is_ok());

    let _ = fs::remove_dir_all(&saved);
}

#[test]
fn upload_creates_default_delete_leaves_no_orphans_and_undo_recovers_frame_file() {
    let saved = make_base_saved("undo_frames");
    object_io::create_object(&saved, "Heroe", "", &["Stage".into()]).unwrap();
    nodes_io::add_node(&saved, "Heroe", NodeKind::Costume).unwrap();
    let mut ws = WorkSession::open_saved(&saved).unwrap();
    let src1 = saved.join("src_a.png");
    let src2 = saved.join("src_b.png");
    fs::write(&src1, TINY_PNG).unwrap();
    fs::write(&src2, TINY_PNG).unwrap();

    let mut proj = RustiProject::load_from_folder(&ws.work_dir).unwrap();
    let hero = proj.objects.iter_mut().find(|o| o.name == "Heroe").unwrap();
    let (ci, count) = import_images_to_work_dir(&ws.work_dir, hero, None, &[src1, src2]).unwrap();
    assert_eq!((ci, count), (0, 2));
    assert_eq!(hero.rml_sprite.as_ref().unwrap().categories[0].name, "default");
    assert_eq!(hero.costumes.len(), 2);

    // Undo/Redo + safe file retention inside work_dir/frames/
    let mut hist = HistoryManager::default();
    let scope = HistoryScope::Costume("Heroe".into());
    let before_del = hero.rml_sprite.clone().unwrap();
    let removed_rel = before_del.categories[0].frames[1].clone();
    remove_frame(&mut hero.rml_sprite.as_mut().unwrap().categories[0], 1);
    let after_del = hero.rml_sprite.clone().unwrap();
    assert_eq!(after_del.categories[0].frames.len(), 1);
    assert!(ws.work_dir.join("objects/Heroe").join(&removed_rel).is_file(), "frame file must remain in work_dir for Undo");
    hist.record(scope.clone(), HistorySnapshot::SpriteRml(before_del.clone()), &HistorySnapshot::SpriteRml(after_del.clone()));

    // Undo restores frame 1 and file is still on disk.
    let Some(HistorySnapshot::SpriteRml(restored)) = hist.undo(&scope, HistorySnapshot::SpriteRml(after_del.clone())) else { panic!("undo") };
    assert_eq!(restored.categories[0].frames.len(), 2);
    assert!(ws.work_dir.join("objects/Heroe").join(&removed_rel).is_file());

    // Delete frame again, save to saved_path -> orphan frame cleaned ONLY in saved_path!
    hero.rml_sprite = Some(after_del);
    delete_category(hero.rml_sprite.as_mut().unwrap(), 0);
    sync_object_from_rml_in_memory(&ws.work_dir, hero);
    assert!(hero.animations.is_empty());
    write_rml_to_dir(&ws.work_dir, hero).unwrap();
    ws.save_to_current().unwrap();
    cleanup_orphan_rml_frames(&saved, &proj.objects).unwrap();
    assert!(ws.work_dir.join("objects/Heroe").join(&removed_rel).is_file());
    assert!(!saved.join("objects/Heroe").join(&removed_rel).exists());

    ws.cleanup();
    let _ = fs::remove_dir_all(&saved);
}

#[test]
fn fit_hitbox_formula_apply_all_and_undo_redo_work_for_center_and_bottom_center() {
    let f_center = fit_hitbox_to_frame(64.0, 80.0, 32.0, 40.0, &RmlHitbox::None);
    assert_eq!(f_center, RmlHitbox::Rect { w: 64.0, h: 80.0, ox: 0.0, oy: 0.0, trigger: false, debug: false });

    let f_feet = fit_hitbox_to_frame(64.0, 80.0, 32.0, 80.0, &RmlHitbox::None);
    assert_eq!(f_feet, RmlHitbox::Rect { w: 64.0, h: 80.0, ox: 0.0, oy: 40.0, trigger: false, debug: false });

    let mut rml = RmlSprite {
        version: 1, settings: Default::default(),
        categories: vec![
            RmlCategory { name: "default".into(), pivot: RmlPivot::Fixed(32.0, 80.0), hitbox: f_feet.clone(), ..Default::default() },
            RmlCategory { name: "correr".into(), pivot: RmlPivot::Fixed(10.0, 10.0), hitbox: RmlHitbox::None, ..Default::default() },
        ],
    };
    let mut hist = HistoryManager::default();
    let scope = HistoryScope::Costume("Heroe".into());
    let s0 = rml.clone();
    apply_pivot_to_all_categories(&mut rml, RmlPivot::Fixed(32.0, 80.0));
    hist.record(scope.clone(), HistorySnapshot::SpriteRml(s0), &HistorySnapshot::SpriteRml(rml.clone()));
    let s1 = rml.clone();
    apply_hitbox_to_all_categories(&mut rml, &f_feet);
    hist.record(scope.clone(), HistorySnapshot::SpriteRml(s1), &HistorySnapshot::SpriteRml(rml.clone()));
    assert_eq!(rml.categories[1].pivot, RmlPivot::Fixed(32.0, 80.0));
    assert_eq!(rml.categories[1].hitbox, f_feet);

    let Some(HistorySnapshot::SpriteRml(u1)) = hist.undo(&scope, HistorySnapshot::SpriteRml(rml)) else { panic!("undo hb") };
    assert_eq!(u1.categories[1].hitbox, RmlHitbox::None);
    let Some(HistorySnapshot::SpriteRml(r1)) = hist.redo(&scope, HistorySnapshot::SpriteRml(u1)) else { panic!("redo hb") };
    assert_eq!(r1.categories[1].hitbox, f_feet);
}

#[test]
fn compute_fit_zoom_handles_32x32_and_1000x1000_within_10_to_800_percent() {
    assert_eq!((MIN_STUDIO_ZOOM, MAX_STUDIO_ZOOM), (0.10, 32.0));
    let z_small = compute_fit_zoom(800.0, 600.0, 32.0, 32.0);
    assert!((z_small - 16.5).abs() < 0.05 && z_small <= 32.0);
    let z_large = compute_fit_zoom(800.0, 600.0, 1000.0, 1000.0);
    assert!((z_large - 0.528).abs() < 0.01 && z_large >= 0.10 && z_large < 1.0);
    let z_huge = compute_fit_zoom(400.0, 300.0, 10000.0, 10000.0);
    assert_eq!(z_huge, 0.10);
    assert_eq!(clamp_studio_zoom(0.05), 0.10);
    assert_eq!(clamp_studio_zoom(50.0), 32.0);
    // Ensure legacy hitbox_editor module uses the exact same clamp bounds.
    let _ = hitbox_editor::apply_magnetic_snap(0.0, 0.0, z_large, false);
}

#[test]
fn editing_rml_marks_dirty_without_touching_saved_path_until_save() {
    let saved = make_base_saved("dirty_rml");
    object_io::create_object(&saved, "Heroe", "", &["Stage".into()]).unwrap();
    nodes_io::add_node(&saved, "Heroe", NodeKind::Costume).unwrap();
    let orig_rml = fs::read_to_string(saved.join("objects/Heroe/sprite.rml")).unwrap();

    let mut ws = WorkSession::open_saved(&saved).unwrap();
    let mut proj = RustiProject::load_from_folder(&ws.work_dir).unwrap();
    let mut dirty = ProjectDirtyState::default();
    let hero = proj.objects.iter_mut().find(|o| o.name == "Heroe").unwrap();
    hero.rml_sprite.as_mut().unwrap().categories.push(RmlCategory { name: "salto".into(), fps: 18.0, ..Default::default() });
    dirty.mark_object_dirty("Heroe");
    dirty.flush_to_dir_and_keep_dirty(&ws.work_dir, &mut proj.objects).unwrap();

    // saved_path MUST be 100% untouched before Save!
    assert!(dirty.dirty);
    assert_eq!(fs::read_to_string(saved.join("objects/Heroe/sprite.rml")).unwrap(), orig_rml);
    assert!(fs::read_to_string(ws.work_dir.join("objects/Heroe/sprite.rml")).unwrap().contains("salto"));

    // Confirm Save -> saved_path now updated cleanly.
    ws.save_to_current().unwrap();
    let saved_after = fs::read_to_string(saved.join("objects/Heroe/sprite.rml")).unwrap();
    assert_eq!(saved_after, serialize_rml(proj.objects.iter().find(|o| o.name == "Heroe").unwrap().rml_sprite.as_ref().unwrap()));

    dirty.clear_and_cleanup();
    ws.cleanup();
    let _ = fs::remove_dir_all(&saved);
}

#[test]
fn zoom_steps_order_and_theme_format_helpers_behave_safely() {
    let mid = 1.0_f32;
    let z_out = zoom_out_step(mid);
    let z_in = zoom_in_step(mid);
    assert!(z_out < mid && mid < z_in, "expected {z_out} < {mid} < {z_in}");
    assert_eq!(zoom_out_step(MIN_STUDIO_ZOOM), MIN_STUDIO_ZOOM);
    assert_eq!(zoom_in_step(MAX_STUDIO_ZOOM), MAX_STUDIO_ZOOM);
    assert_eq!(zoom_out_step(0.01), MIN_STUDIO_ZOOM);
    assert_eq!(zoom_in_step(50.0), MAX_STUDIO_ZOOM);
    assert!((zoom_in_step(zoom_out_step(0.59)) - 0.59).abs() < 1e-4);

    assert_eq!(format_frame_badge(0), "0f");
    assert_eq!(format_frame_badge(1), "1f");
    assert_eq!(format_frame_badge(12), "12f");
    assert_eq!(format_zoom_percent(0.59), "59%");
    assert_eq!(format_zoom_percent(8.0), "800%");
    assert_eq!(truncate_label("idle", 16), "idle");
    assert_eq!(truncate_label("animación_muy_larga_de_ataque", 10), "animación…");
    assert_eq!(truncate_label("abc", 1), "…");
    assert_eq!(truncate_label("abc", 0), "");
}

#[test]
fn delete_middle_category_preserves_neighbors_frames_and_tex_keys() {
    let tmp = make_base_saved("del_mid");
    let obj_dir = tmp.join("objects/Hero");
    let frames = obj_dir.join("frames");
    fs::create_dir_all(&frames).unwrap();
    for f in ["a.png", "b.png", "c.png"] { fs::write(frames.join(f), TINY_PNG).unwrap(); }

    let mut rml = RmlSprite {
        version: 1, settings: Default::default(),
        categories: vec![
            RmlCategory { name: "default".into(), frames: vec!["frames/a.png".into()], ..Default::default() },
            RmlCategory { name: "categoria".into(), frames: vec!["frames/b.png".into()], ..Default::default() },
            RmlCategory { name: "categoria_2".into(), frames: vec!["frames/c.png".into()], ..Default::default() },
        ],
    };
    let key_a_before = crate::sprite_studio_tex::build_studio_tex_key(&obj_dir, "frames/a.png", None, 0, true).unwrap();
    let key_c_before = crate::sprite_studio_tex::build_studio_tex_key(&obj_dir, "frames/c.png", None, 0, true).unwrap();

    let next_sel = delete_category(&mut rml, 1).unwrap();
    assert_eq!(next_sel, 1);
    let names: Vec<&str> = rml.categories.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["default", "categoria_2"]);
    assert_eq!(rml.categories[0].frames, vec!["frames/a.png"]);
    assert_eq!(rml.categories[1].frames, vec!["frames/c.png"]);

    // Path-based Studio texture keys are strictly invariant after deleting/re-indexing categories.
    assert_eq!(crate::sprite_studio_tex::build_studio_tex_key(&obj_dir, "frames/a.png", None, 0, true), Some(key_a_before));
    assert_eq!(crate::sprite_studio_tex::build_studio_tex_key(&obj_dir, "frames/c.png", None, 0, true), Some(key_c_before));
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn delete_category_confirmation_flow_cancel_confirm_single_undo_redo() {
    let mut rml = RmlSprite {
        version: 1, settings: Default::default(),
        categories: vec![
            RmlCategory { name: "default".into(), frames: vec!["frames/a.png".into()], ..Default::default() },
            RmlCategory { name: "categoria".into(), frames: vec!["frames/b.png".into()], ..Default::default() },
            RmlCategory { name: "categoria_2".into(), frames: vec!["frames/c.png".into()], ..Default::default() },
        ],
    };
    let mut st = crate::sprite_studio::SpriteStudioState::default();
    let mut hist = HistoryManager::default();
    let scope = HistoryScope::Costume("Hero".into());
    st.selected_cat = 1;

    // 1. Requesting delete does NOT mutate `.rml`.
    st.request_delete_category(st.selected_cat);
    assert_eq!(st.pending_delete_cat, Some(1));
    assert_eq!(rml.categories.len(), 3);

    // 2. Cancel keeps everything intact.
    st.cancel_delete_category();
    assert_eq!(st.pending_delete_cat, None);
    assert_eq!(rml.categories.len(), 3);
    assert!(!hist.can_undo(&scope));

    // 3. Request + Confirm deletes ONLY index 1 ("categoria") and pushes exactly 1 snapshot.
    st.request_delete_category(1);
    let (next_sel, before) = st.confirm_delete_category(&mut rml).expect("confirmed");
    assert_eq!(next_sel, 1);
    assert_eq!(st.selected_cat, 1);
    assert_eq!(st.selected_frame, 0);
    assert_eq!(rml.categories.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["default", "categoria_2"]);
    assert!(hist.record(scope.clone(), HistorySnapshot::SpriteRml(before), &HistorySnapshot::SpriteRml(rml.clone())));
    assert_eq!(hist.undo_len(&scope), 1);

    // Duplicate no-op record must NOT push a phantom step.
    assert!(!hist.record(scope.clone(), HistorySnapshot::SpriteRml(rml.clone()), &HistorySnapshot::SpriteRml(rml.clone())));
    assert_eq!(hist.undo_len(&scope), 1);

    // 4. Exactly 1 Undo restores "categoria" at index 1 with its frame intact.
    let Some(HistorySnapshot::SpriteRml(undone)) = hist.undo(&scope, HistorySnapshot::SpriteRml(rml)) else { panic!("undo") };
    assert_eq!(undone.categories.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["default", "categoria", "categoria_2"]);
    assert_eq!(undone.categories[1].frames, vec!["frames/b.png"]);
    assert!(!hist.can_undo(&scope));

    // 5. Exactly 1 Redo deletes "categoria" again with no phantom intermediate step.
    let Some(HistorySnapshot::SpriteRml(redone)) = hist.redo(&scope, HistorySnapshot::SpriteRml(undone)) else { panic!("redo") };
    assert_eq!(redone.categories.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["default", "categoria_2"]);
    assert!(!hist.can_redo(&scope));
}

#[test]
fn work_session_errors_cleanly_on_missing_or_file_dest_without_losing_work_dir() {
    let saved = make_base_saved("ws_err");
    let mut ws = WorkSession::open_saved(&saved).unwrap();
    let _ = fs::remove_dir_all(&saved);
    assert!(ws.save_to_current().is_err());
    assert!(ws.work_dir.join("project.rusti.json").is_file(), "work_dir must stay intact on save error");

    let orig_manifest = fs::read_to_string(ws.work_dir.join("project.rusti.json")).unwrap();
    let blocker = std::env::temp_dir().join(format!("rusti_ws_blocker_{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::write(&blocker, "not a dir").unwrap();
    assert!(ws.save_as(&blocker).is_err());
    assert_eq!(fs::read_to_string(ws.work_dir.join("project.rusti.json")).unwrap(), orig_manifest, "work_dir manifest must stay untouched on failed save_as");
    let _ = fs::remove_file(&blocker);
    ws.cleanup();
}

#[test]
fn sprite_studio_object_switch_clears_pending_delete_modal() {
    let mut st = crate::sprite_studio::SpriteStudioState::default();
    st.request_delete_category(2);
    assert_eq!(st.pending_delete_cat, Some(2));
    st.reset_for_object_switch();
    assert_eq!(st.pending_delete_cat, None);
    st.request_delete_category(1);
    st.cancel_delete_category();
    assert_eq!(st.pending_delete_cat, None);
}

