use crate::autosave::{create_autosave_snapshot, format_utc_stamp, list_autosaves};
use crate::editor_prefs::{load_prefs_from, save_prefs_to, EditorPrefs};
use crate::mcp_sync::{diff_snapshots, snapshot_folder_files};
use crate::project_compat::{inspect_project_version, parse_semver_tuple, repair_project_folder, VersionCheck};
use rusti_blocks::block_anim::BlockAnimState;
use rusti_player::project::BlockDef;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("rusti_v0410h_{}_{}", tag, n));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn prefs_recents_and_clamping_roundtrip() {
    let d = temp_dir("prefs");
    let valid_proj = d.join("mi_juego");
    fs::create_dir_all(&valid_proj).unwrap();
    fs::write(valid_proj.join("project.rusti.json"), r#"{"name":"MiJuego"}"#).unwrap();

    let mut p = EditorPrefs { autosave_enabled: true, autosave_interval_secs: 2, autosave_max_count: 500, autosave_dir: None, recent_projects: vec![] };
    p.record_recent(&d.join("borrado"), "Borrado", "v0.4.9");
    p.record_recent(&valid_proj, "MiJuego", "v0.4.10");
    p.record_recent(&valid_proj, "MiJuego", "v0.4.10");
    let pf = d.join("editor_prefs.json");
    save_prefs_to(&pf, &p).unwrap();

    let mut loaded = load_prefs_from(&pf);
    assert_eq!(loaded.autosave_interval_secs, 10);
    assert_eq!(loaded.autosave_max_count, 100);
    assert_eq!(loaded.recent_projects.len(), 2);
    assert_eq!(loaded.recent_projects[0].name, "MiJuego");
    assert_eq!(loaded.prune_missing(), 1);
    assert_eq!(loaded.recent_projects.len(), 1);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn autosave_creates_readable_snapshots_rotates_and_skips_hidden_dirs() {
    let d = temp_dir("autosave");
    let src = d.join("proj");
    fs::create_dir_all(src.join(".git")).unwrap();
    fs::create_dir_all(src.join(".rusti_autosave/old")).unwrap();
    fs::write(src.join(".git/HEAD"), "ref: main").unwrap();
    fs::write(src.join("project.rusti.json"), r#"{"name":"Demo"}"#).unwrap();
    let target = src.join(".rusti_autosave");

    assert_eq!(format_utc_stamp(0), "1970-01-01_00-00-00");
    for _ in 0..4 {
        let (snap, _, _) = create_autosave_snapshot(&src, &target, 2).unwrap();
        assert!(snap.join("project.rusti.json").is_file());
        assert!(!snap.join(".git").exists());
        assert!(!snap.join(".rusti_autosave").exists());
    }
    assert_eq!(list_autosaves(&target).len(), 2);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn project_compat_detects_outdated_newer_current_and_repairs_with_backup() {
    let d = temp_dir("compat");
    assert_eq!(parse_semver_tuple("v0.4.10"), Some((0, 4, 10)));
    assert_eq!(parse_semver_tuple("0.3.7"), Some((0, 3, 7)));

    let old_dir = d.join("old");
    fs::create_dir_all(old_dir.join("objects/Hero")).unwrap();
    fs::write(old_dir.join("project.rusti.json"), r#"{"name":"Viejo"}"#).unwrap();
    fs::write(old_dir.join("objects/Hero/object.json"), r#"{"name":"Hero"}"#).unwrap();
    assert!(matches!(inspect_project_version(&old_dir, "v0.4.10"), VersionCheck::Outdated { detected: None, .. }));

    let broot = d.join("backups");
    let msg = repair_project_folder(&old_dir, &broot, "v0.4.10").unwrap();
    assert!(msg.contains("Respaldo en"));
    assert!(old_dir.join("objects/Hero/blocks.json").is_file());
    let manifest: Value = serde_json::from_str(&fs::read_to_string(old_dir.join("project.rusti.json")).unwrap()).unwrap();
    assert_eq!(manifest["rustiVersion"], "v0.4.10");
    assert_eq!(manifest["formatVersion"], 1);
    assert_eq!(manifest["settings"]["stageWidth"], 480);
    assert_eq!(inspect_project_version(&old_dir, "v0.4.10"), VersionCheck::Current);

    fs::write(old_dir.join("project.rusti.json"), r#"{"name":"Futuro","rustiVersion":"v0.9.0"}"#).unwrap();
    assert!(matches!(inspect_project_version(&old_dir, "v0.4.10"), VersionCheck::Newer { .. }));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn live_anim_glides_moved_blocks_glows_new_blocks_and_prunes_when_idle() {
    let mut anim = BlockAnimState::default();
    let b = |op: &str| BlockDef { opcode: op.into(), next: None, parent: None, inputs: HashMap::new(), fields: HashMap::new(), top_level: true, shadow: false, collapsed: false };
    let old_blocks = HashMap::from([("a".to_string(), b("event_whenflagclicked"))]);
    let new_blocks = HashMap::from([("a".to_string(), b("event_whenflagclicked")), ("b".to_string(), b("motion_movesteps"))]);
    let old_pos = HashMap::from([("a".to_string(), eframe::egui::Pos2::new(10.0, 20.0))]);
    let new_pos = HashMap::from([("a".to_string(), eframe::egui::Pos2::new(110.0, 20.0)), ("b".to_string(), eframe::egui::Pos2::new(110.0, 60.0))]);

    anim.record_transition(&old_pos, &old_blocks, &new_pos, &new_blocks, 1.0);
    assert!(anim.is_active(1.0));
    let off = anim.visual_offset("a", 1.0, 1.0);
    assert!((off.x + 100.0).abs() < 1e-2);
    assert!(anim.glow_alpha("b", 1.05) > 0.5);
    assert!(!anim.is_active(3.0));
    anim.prune(3.0);
    assert!(!anim.is_active(3.0));
}

#[test]
fn snapshot_folder_files_detects_backgrounds_changes() {
    let d = temp_dir("watch_bg");
    fs::create_dir_all(d.join("backgrounds")).unwrap();
    fs::write(d.join("project.rusti.json"), "{}").unwrap();
    let s1 = snapshot_folder_files(&d);
    fs::write(d.join("backgrounds/sky.png"), b"png").unwrap();
    let s2 = snapshot_folder_files(&d);
    assert_eq!(diff_snapshots(&s1, &s2), vec!["backgrounds/sky.png"]);
    let _ = fs::remove_dir_all(&d);
}
