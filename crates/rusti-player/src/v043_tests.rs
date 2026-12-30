use crate::nineslice::NineSlice;
use crate::physics;
use crate::rml::{
    parse_rml, serialize_rml, RmlCategory, RmlHitbox, RmlLoopMode, RmlPivot, RmlSensor,
    RmlSensorShape, RmlSettings, RmlSmooth, RmlSprite, RmlSvgScale,
};
use crate::vm_visuals::compute_sprite_quad_fast;
use crate::{HitboxConfig, RustiEngine, RustiProject};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const TINY_PNG_32: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0x20, 0x08, 0x06, 0x00, 0x00, 0x00, 0x73, 0x7A, 0x7A,
    0xF4, 0x00, 0x00, 0x00, 0x1F, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x81, 0x18, 0x18, 0x40, 0x80, 0xC4, 0x20, 0x62, 0x10, 0x31, 0x88, 0x18, 0x44, 0x0C, 0x22,
    0x06, 0x11, 0x03, 0x00, 0x61, 0x40, 0x00, 0xFF, 0x7D, 0xF3, 0x6B, 0x12, 0x00, 0x00, 0x00, 0x00,
    0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn temp_dir(tag: &str) -> PathBuf {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("rusti_v043_{}_{}", tag, n));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn write_svg(path: &std::path::Path, w: u32, h: u32, fill: &str) {
    let s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\" fill=\"{fill}\"/></svg>");
    fs::write(path, s).unwrap();
}

#[test]
fn rml_parse_serialize_round_trip_with_escapes_comments_and_all_variants() {
    let doc = RmlSprite {
        version: 1,
        settings: RmlSettings {
            smooth: RmlSmooth::False,
            svg_scale: RmlSvgScale::Fixed(4),
            nine_slice: Some(NineSlice::new(4.0, 6.0, 8.0, 10.0)),
        },
        categories: vec![
            RmlCategory {
                name: "default".into(), fps: 12.0, loop_mode: RmlLoopMode::Loop,
                pivot: RmlPivot::Auto, hitbox: RmlHitbox::None, sensors: vec![],
                frames: vec!["frames/my \"idle\" #1.svg".into()], frame_rects: vec![],
            },
            RmlCategory {
                name: "correr\\rapido".into(), fps: 16.5, loop_mode: RmlLoopMode::PingPong,
                pivot: RmlPivot::Fixed(32.0, 64.0),
                hitbox: RmlHitbox::Rect { w: 40.0, h: 58.0, ox: 0.0, oy: 3.0, trigger: false, debug: true },
                sensors: vec![
                    RmlSensor {
                        name: "espada".into(), enabled: true, trigger: true,
                        shape: RmlSensorShape::Rect { w: 36.0, h: 20.0, ox: 28.0, oy: 0.0 },
                    },
                    RmlSensor {
                        name: "escudo \"pro\"".into(), enabled: false, trigger: false,
                        shape: RmlSensorShape::Circle { r: 18.0, ox: -12.0, oy: 4.0 },
                    },
                ],
                frames: vec!["frames/run 01.png".into(), "frames/run 02.png".into()], frame_rects: vec![],
            },
            RmlCategory {
                name: "feliz".into(), fps: 8.0, loop_mode: RmlLoopMode::Once,
                pivot: RmlPivot::Fixed(16.0, 16.0),
                hitbox: RmlHitbox::Circle { r: 15.0, ox: 1.0, oy: -2.0, trigger: true, debug: false },
                sensors: vec![],
                frames: vec!["frames/happy.png".into()], frame_rects: vec![],
            },
        ],
    };
    let text = serialize_rml(&doc);
    assert!(!text.contains("<TextureAtlas") && !text.trim_start().starts_with('{'));
    let parsed = parse_rml(&text).expect("round-trip parse");
    assert_eq!(parsed, doc);

    // Ensure comments and optional debug flag parse cleanly.
    let with_comments = "# cabecera\nrml 1\nsettings {\n  smooth = auto\n  svg_scale = auto\n  nine_slice = none\n}\ncategory \"idle\" {\n  # fps comment\n  fps = 12\n  loop = loop\n  pivot = 10, 20\n  hitbox = rect 20 30 0 0 false\n  frame \"frames/a #b.png\" # inline\n}\n";
    let p2 = parse_rml(with_comments).expect("comments parse");
    assert_eq!(p2.categories[0].frames[0], "frames/a #b.png");
    assert_eq!(p2.categories[0].hitbox, RmlHitbox::Rect { w: 20.0, h: 30.0, ox: 0.0, oy: 0.0, trigger: false, debug: false });
    assert!(parse_rml("rml 1\ncategory \"bad\" {\n  fps = 0\n}\n").is_err());
    assert!(parse_rml("rml 2\n").is_err());
}

#[test]
fn empty_rml_and_empty_object_step_and_collide_without_panic() {
    let root = temp_dir("empty");
    let obj_empty = root.join("objects/Vacio");
    let obj_rml = root.join("objects/SinFrames");
    fs::create_dir_all(&obj_empty).unwrap();
    fs::create_dir_all(&obj_rml).unwrap();
    fs::write(root.join("project.rusti.json"), json!({"format":"rusti-project","name":"Empty","objectsOrder":["Vacio","SinFrames"]}).to_string()).unwrap();
    fs::write(obj_empty.join("object.json"), json!({"name":"Vacio","isStage":false,"costumes":[],"hitbox":{"shape":"none"},"nodes":[]}).to_string()).unwrap();
    fs::write(obj_empty.join("blocks.json"), "{}").unwrap();
    fs::write(obj_rml.join("object.json"), json!({"name":"SinFrames","isStage":false,"costumes":[],"hitbox":{"shape":"none"},"nodes":[{"id":"s1","kind":"sprite","name":"Sprite"}]}).to_string()).unwrap();
    fs::write(obj_rml.join("sprite.rml"), serialize_rml(&RmlSprite::empty())).unwrap();
    fs::write(obj_rml.join("blocks.json"), "{}").unwrap();

    let proj = RustiProject::load_from_folder(&root).unwrap();
    assert_eq!(proj.objects[0].costumes.len(), 0);
    assert!(proj.objects[1].rml_sprite.is_some());
    assert_eq!(proj.objects[1].costumes.len(), 0);
    assert_eq!(proj.objects[1].hitbox.shape, "none");

    let mut eng = RustiEngine::from_project(proj);
    eng.start_green_flag();
    for _ in 0..10 { eng.step(1.0 / 60.0); }
    for inst in eng.pool.items.values() {
        assert!(physics::active_hitboxes_world(inst.x, inst.y, inst.size_pct, &inst.hitbox, inst.hitbox_enabled, &inst.hitboxes).is_empty());
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn e2e_rml_categories_single_vs_multi_frame_sensor_espada_and_unified_pivot() {
    let root = temp_dir("e2e");
    let hero_dir = root.join("objects/Hero");
    let frames_dir = hero_dir.join("frames");
    let foe_dir = root.join("objects/Foe");
    fs::create_dir_all(&frames_dir).unwrap();
    fs::create_dir_all(&foe_dir).unwrap();
    write_svg(&frames_dir.join("idle.svg"), 64, 64, "#22c55e");
    write_svg(&frames_dir.join("happy.svg"), 48, 48, "#facc15");
    fs::write(frames_dir.join("run_01.png"), TINY_PNG_32).unwrap();
    fs::write(frames_dir.join("run_02.png"), TINY_PNG_32).unwrap();

    let hero_rml = RmlSprite {
        version: 1,
        settings: RmlSettings::default(),
        categories: vec![
            RmlCategory {
                name: "default".into(), fps: 12.0, loop_mode: RmlLoopMode::Loop,
                pivot: RmlPivot::Fixed(32.0, 64.0), // Base-Center on 64x64
                hitbox: RmlHitbox::Rect { w: 64.0, h: 64.0, ox: 0.0, oy: 32.0, trigger: false, debug: false },
                sensors: vec![],
                frames: vec!["frames/idle.svg".into()], frame_rects: vec![],
            },
            RmlCategory {
                name: "feliz".into(), fps: 12.0, loop_mode: RmlLoopMode::Once,
                pivot: RmlPivot::Fixed(24.0, 48.0),
                hitbox: RmlHitbox::Rect { w: 30.0, h: 40.0, ox: 0.0, oy: 20.0, trigger: false, debug: false },
                sensors: vec![],
                frames: vec!["frames/happy.svg".into()], frame_rects: vec![],
            },
            RmlCategory {
                name: "correr".into(), fps: 10.0, loop_mode: RmlLoopMode::Loop,
                pivot: RmlPivot::Fixed(16.0, 32.0),
                hitbox: RmlHitbox::Rect { w: 20.0, h: 28.0, ox: 0.0, oy: 14.0, trigger: false, debug: false },
                sensors: vec![RmlSensor {
                    name: "espada".into(), enabled: true, trigger: true,
                    shape: RmlSensorShape::Rect { w: 40.0, h: 20.0, ox: 30.0, oy: 14.0 },
                }],
                frames: vec!["frames/run_01.png".into(), "frames/run_02.png".into()], frame_rects: vec![],
            },
            RmlCategory {
                name: "correr_alias".into(), fps: 10.0, loop_mode: RmlLoopMode::Loop,
                pivot: RmlPivot::Fixed(16.0, 32.0),
                hitbox: RmlHitbox::Rect { w: 20.0, h: 28.0, ox: 0.0, oy: 14.0, trigger: false, debug: false },
                sensors: vec![],
                frames: vec!["frames/run_01.png".into()], frame_rects: vec![], // Duplicate path -> MUST deduplicate!
            },
        ],
    };
    fs::write(root.join("project.rusti.json"), json!({"format":"rusti-project","name":"RmlE2E","objectsOrder":["Hero","Foe"],"settings":{"stageWidth":480,"stageHeight":360}}).to_string()).unwrap();
    fs::write(hero_dir.join("object.json"), json!({"name":"Hero","isStage":false,"x":0,"y":0,"nodes":[{"id":"spr","kind":"sprite","name":"Sprite"}]}).to_string()).unwrap();
    fs::write(hero_dir.join("sprite.rml"), serialize_rml(&hero_rml)).unwrap();
    fs::write(hero_dir.join("blocks.json"), "{}").unwrap();
    fs::write(foe_dir.join("object.json"), json!({"name":"Foe","isStage":false,"x":35,"y":14,"hitbox":{"shape":"box","width":20,"height":20,"offsetX":0,"offsetY":0},"costumes":[]}).to_string()).unwrap();
    fs::write(foe_dir.join("blocks.json"), "{}").unwrap();

    let proj = RustiProject::load_from_folder(&root).unwrap();
    // Deduplication: 4 unique files (idle.svg, happy.svg, run_01.png, run_02.png), not 5!
    assert_eq!(proj.objects[0].costumes.len(), 4);
    assert_eq!(proj.objects[0].animations.len(), 4);

    let mut eng = RustiEngine::from_project(proj);
    eng.start_green_flag();
    let hero_id = eng.pool.items.values().find(|i| i.template_name == "Hero").unwrap().id;
    let h0 = &eng.pool.items[&hero_id];
    assert_eq!(h0.anim.current_anim.as_deref(), Some("default"));
    assert_eq!(h0.active_pivot, Some((32.0, 64.0)));
    assert_eq!((h0.hitbox.width, h0.hitbox.height, h0.hitbox.offset_x, h0.hitbox.offset_y), (64.0, 64.0, 0.0, 32.0));

    // Unified pivot mathematical parity between render quad and physics hitbox (Base-Center 32, 64).
    let quad = compute_sprite_quad_fast(64.0, 64.0, 32.0, 64.0, 100.0, 1.0, 1.0, false, 0.0, 0.0, 0.0, 1.0, 1.0);
    let q_top = -quad[0].1;
    let q_bot = -quad[2].1;
    let hb_world = physics::get_hitbox_world(0.0, 0.0, 100.0, &h0.hitbox).unwrap();
    assert!((q_top - hb_world.bounds.top).abs() < 1e-4 && (q_bot - hb_world.bounds.bottom).abs() < 1e-4);

    // 1-frame category ("feliz"): immediate switch, playing=false, hitbox updated.
    assert!(eng.anim_play(hero_id, "feliz", true));
    let hf = &eng.pool.items[&hero_id];
    assert_eq!(hf.current_costume, 1);
    assert!(!hf.anim.playing);
    assert_eq!((hf.hitbox.width, hf.hitbox.height), (30.0, 40.0));
    assert_eq!(hf.active_pivot, Some((24.0, 48.0)));
    eng.step(0.1);
    assert_eq!(eng.pool.items[&hero_id].anim.frame_index, 0);

    // Multi-frame category ("correr"): plays frames and exposes sensor "espada" touching Foe.
    assert!(eng.anim_play(hero_id, "correr", true));
    assert!(eng.pool.items[&hero_id].anim.playing);
    assert!(eng.is_hitbox_touching_object(hero_id, "espada", "Foe"));
    assert!(eng.set_instance_hitbox_enabled(hero_id, "espada", false));
    assert!(!eng.is_hitbox_touching_object(hero_id, "espada", "Foe"));
    assert!(eng.set_instance_hitbox_enabled(hero_id, "espada", true));
    assert!(eng.is_hitbox_touching_object(hero_id, "espada", "Foe"));
    eng.step(0.1); // 10 FPS => advances 0 -> 1
    assert_eq!(eng.pool.items[&hero_id].anim.frame_index, 1);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn legacy_object_json_without_rml_remains_100_percent_compatible() {
    let root = temp_dir("legacy");
    let dir = root.join("objects/Old");
    fs::create_dir_all(dir.join("costumes")).unwrap();
    write_svg(&dir.join("costumes/a.svg"), 40, 40, "#4f9d7b");
    fs::write(root.join("project.rusti.json"), json!({"format":"rusti-project","name":"Legacy","objectsOrder":["Old"]}).to_string()).unwrap();
    fs::write(dir.join("object.json"), json!({
        "name":"Old","isStage":false,"currentCostume":0,
        "hitbox":{"shape":"box","width":36,"height":36,"offsetX":0,"offsetY":0},
        "costumes":[{"name":"a","dataFormat":"svg","file":"costumes/a.svg","rotationCenterX":20,"rotationCenterY":20}]
    }).to_string()).unwrap();
    fs::write(dir.join("blocks.json"), "{}").unwrap();

    let proj = RustiProject::load_from_folder(&root).unwrap();
    let old = &proj.objects[0];
    assert!(old.rml_sprite.is_none());
    assert_eq!(old.costumes.len(), 1);
    assert_eq!(old.costumes[0].name, "a");
    let _hb = HitboxConfig::default();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn explicit_shared_hitbox_stays_40x60_across_666x666_and_440x440_frames() {
    let root = temp_dir("hb_indep");
    let dir = root.join("objects/Hero");
    let frames = dir.join("frames");
    fs::create_dir_all(&frames).unwrap();
    write_svg(&frames.join("big_666.svg"), 666, 666, "#3b82f6");
    write_svg(&frames.join("mid_440.svg"), 440, 440, "#ef4444");

    let shared_hb = RmlHitbox::Rect { w: 40.0, h: 60.0, ox: 0.0, oy: 0.0, trigger: false, debug: false };
    let rml = RmlSprite {
        version: 1,
        settings: RmlSettings::default(),
        categories: vec![
            RmlCategory {
                name: "default".into(), fps: 12.0, loop_mode: RmlLoopMode::Loop,
                pivot: RmlPivot::Auto, hitbox: shared_hb.clone(), sensors: vec![],
                frames: vec!["frames/big_666.svg".into()], frame_rects: vec![],
            },
            RmlCategory {
                name: "compacto".into(), fps: 12.0, loop_mode: RmlLoopMode::Loop,
                pivot: RmlPivot::Auto, hitbox: shared_hb, sensors: vec![],
                frames: vec!["frames/mid_440.svg".into()], frame_rects: vec![],
            },
        ],
    };
    fs::write(root.join("project.rusti.json"), json!({"format":"rusti-project","name":"HbIndep","objectsOrder":["Hero"]}).to_string()).unwrap();
    fs::write(dir.join("object.json"), json!({"name":"Hero","isStage":false,"x":10,"y":-5,"nodes":[{"id":"spr","kind":"sprite","name":"Sprite"}]}).to_string()).unwrap();
    fs::write(dir.join("sprite.rml"), serialize_rml(&rml)).unwrap();
    fs::write(dir.join("blocks.json"), "{}").unwrap();

    let proj = RustiProject::load_from_folder(&root).unwrap();
    assert_eq!(proj.objects[0].costumes[0].logical_size, Some((666.0, 666.0)));
    assert_eq!(proj.objects[0].costumes[1].logical_size, Some((440.0, 440.0)));
    let mut eng = RustiEngine::from_project(proj);
    eng.start_green_flag();
    let hid = eng.pool.items.values().find(|i| i.template_name == "Hero").unwrap().id;
    let hb_a = physics::get_hitbox_world(0.0, 0.0, 100.0, &physics::effective_hitbox_for_instance(&eng.pool.items[&hid])).unwrap();
    assert_eq!((hb_a.hw * 2.0, hb_a.hh * 2.0), (40.0, 60.0));
    assert!(eng.anim_play(hid, "compacto", true));
    let hb_b = physics::get_hitbox_world(0.0, 0.0, 100.0, &physics::effective_hitbox_for_instance(&eng.pool.items[&hid])).unwrap();
    assert_eq!((hb_b.hw * 2.0, hb_b.hh * 2.0), (40.0, 60.0));
    assert_eq!(hb_a.bounds, hb_b.bounds);
    let _ = fs::remove_dir_all(&root);
}

