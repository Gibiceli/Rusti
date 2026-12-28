use crate::animation::{
    compute_atlas_frame_quad_params, effective_hitbox_for_frame,
    AnimFrameRef, AnimLoopMode, AnimationDef, AtlasFrame,
};
use crate::atlas_xml::{
    build_strip_frames, group_subtextures_to_animations, import_sparrow_xml_to_object,
    import_sprite_strip_to_object, parse_sparrow_xml,
};
use crate::costume::{load_costume_image_scaled, rasterize_svg_scaled, SVG_MAX_TEXTURE_DIM};
use crate::costume_metrics::{probe_costume_logical_size, CostumeMetrics};
use crate::project::{parse_blocks, CostumeRef, HitboxConfig, RustiProject, SpriteDef};
use crate::renderer_batch::BatchList;
use crate::{RustiEngine, RUSTI_VERSION};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn make_sprite(name: &str, costumes: Vec<CostumeRef>, animations: Vec<AnimationDef>, hb: HitboxConfig, blocks: Value) -> SpriteDef {
    SpriteDef {
        name: name.to_string(),
        is_stage: false,
        folder: String::new(),
        spawn_on_start: true,
        tags: Vec::new(),
        hitbox: hb,
        hitboxes: Vec::new(),
        x: 0.0,
        y: 0.0,
        size: 100.0,
        direction: 90.0,
        visible: true,
        layer_order: 1,
        current_costume: 0,
        rotation_style: "all around".to_string(),
        variables: HashMap::new(),
        costumes,
        animations, rml_sprite: None, category_defs: Vec::new(),
        blocks: parse_blocks(&blocks),
        nodes: Vec::new(),
    }
}

fn make_costume(name: &str, path: &Path, fmt: &str, logical: (f32, f32), svg_scale: Option<u8>) -> CostumeRef {
    CostumeRef {
        name: name.to_string(),
        data_format: fmt.to_string(),
        file: format!("costumes/{}.{}", name, fmt),
        full_path: path.to_path_buf(),
        rotation_center_x: logical.0 * 0.5,
        rotation_center_y: logical.1 * 0.5,
        has_rotation_center: true,
        bitmap_resolution: 1.0,
        logical_size: Some(logical),
        nine_slice: None,
        svg_scale,
    }
}

fn make_engine(sprites: Vec<SpriteDef>) -> RustiEngine {
    RustiEngine::from_project(RustiProject {
        name: "TestV041".to_string(),
        root_path: PathBuf::from("."),
        settings: Default::default(),
        extensions: Vec::new(), events: Vec::new(),
        sounds: Vec::new(),
        objects: sprites,
        tilemaps: Vec::new(), rooms_order: Vec::new(), initial_room: None, rooms: Vec::new(),
    })
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rusti_v041_{}_{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn svg_configurable_scale_preserves_logical_size_and_caps_at_2048() {
    assert!(RUSTI_VERSION.starts_with("v0.4."));
    assert_eq!(SVG_MAX_TEXTURE_DIM, 2048);

    let tmp = temp_dir("svg_scale");
    let svg_path = tmp.join("hero.svg");
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><rect x="4" y="4" width="56" height="56" fill="#4f9d7b"/></svg>"##;
    fs::write(&svg_path, svg).unwrap();

    let img_1x = load_costume_image_scaled(&svg_path, "svg", Some(1));
    let img_4x = load_costume_image_scaled(&svg_path, "svg", None);
    let img_8x = load_costume_image_scaled(&svg_path, "svg", Some(8));
    assert_eq!((img_1x.width, img_1x.height), (64, 64));
    assert_eq!((img_4x.width, img_4x.height), (256, 256));
    assert_eq!((img_8x.width, img_8x.height), (512, 512));
    assert!(img_8x.width > img_4x.width && img_4x.width > img_1x.width);

    let logical = probe_costume_logical_size(&svg_path, "svg", 1.0).unwrap();
    assert_eq!(logical, (64.0, 64.0));
    let m1 = CostumeMetrics::from_costume(&make_costume("h", &svg_path, "svg", logical, Some(1)), Some((64.0, 64.0)), true);
    let m8 = CostumeMetrics::from_costume(&make_costume("h", &svg_path, "svg", logical, Some(8)), Some((512.0, 512.0)), true);
    assert_eq!((m1.world_w, m1.world_h, m1.pivot_x, m1.pivot_y), (m8.world_w, m8.world_h, m8.pivot_x, m8.pivot_y));
    assert_eq!((m8.tex_w, m8.tex_h), (512.0, 512.0));

    // Cap at 2048 px on large SVG at 8x.
    let huge = r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="256" viewBox="0 0 512 256"><rect width="512" height="256" fill="#ff0000"/></svg>"##;
    let img_huge = rasterize_svg_scaled(huge, 8, SVG_MAX_TEXTURE_DIM).unwrap();
    assert_eq!((img_huge.width, img_huge.height), (2048, 1024));

    // PNG ignores svg_scale (stays natural 1x).
    let png_path = tmp.join("dot.png");
    let mut raw_png = Vec::new();
    image::RgbaImage::new(24, 18).write_to(&mut std::io::Cursor::new(&mut raw_png), image::ImageFormat::Png).unwrap();
    fs::write(&png_path, raw_png).unwrap();
    let png_img = load_costume_image_scaled(&png_path, "png", Some(8));
    assert_eq!((png_img.width, png_img.height), (24, 18));
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn sparrow_xml_parser_grouping_uv_rotation_trim_and_errors() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
    <!-- Comentario de prueba -->
    <TextureAtlas imagePath='sheet.png'>
        <SubTexture height="60" width="40" y="10" x="20" name="idle0002" frameX="-10" frameY="-5" frameWidth="100" frameHeight="100"/>
        <SubTexture name="idle0000" x="0" y="0" width="32" height="32"/>
        <SubTexture name="idle0001" x="32" y="0" width="32" height="32"/>
        <SubTexture name="run_0002" x="100" y="0" width="60" height="40" rotated="true" frameX="-10" frameY="-5" frameWidth="100" frameHeight="100"/>
        <SubTexture name="run_0001" x="0" y="64" width="40" height="60"/>
    </TextureAtlas>"#;

    let atlas = parse_sparrow_xml(xml).unwrap();
    assert_eq!(atlas.image_path.as_deref(), Some("sheet.png"));
    assert_eq!(atlas.subtextures.len(), 5);

    let anims = group_subtextures_to_animations(&atlas.subtextures, 0, 24.0);
    assert_eq!(anims.len(), 2);
    assert_eq!(anims[0].name, "idle");
    assert_eq!(anims[0].frames.len(), 3);
    assert_eq!(anims[1].name, "run");
    assert_eq!(anims[1].frames.len(), 2);
    // Numeric sorting: idle0000 -> x=0, idle0001 -> x=32, idle0002 -> x=20
    match &anims[0].frames[0] { AnimFrameRef::Atlas(f) => assert_eq!(f.x, 0), _ => panic!() }
    match &anims[0].frames[2] { AnimFrameRef::Atlas(f) => assert_eq!(f.x, 20), _ => panic!() }

    // Trim offset (+X right, +Y up): logical 100x100, draw 40x60 at (10, 5) -> (-20, +15).
    let trimmed = AtlasFrame { x: 20, y: 10, w: 40, h: 60, frame_x: -10, frame_y: -5, frame_w: Some(100), frame_h: Some(100), rotated: false };
    let qp = compute_atlas_frame_quad_params(200.0, 200.0, trimmed);
    assert_eq!(qp.draw_size, (40.0, 60.0));
    assert_eq!(qp.logical_size, (100.0, 100.0));
    assert_eq!(qp.trim_offset_local, (-20.0, 15.0));
    assert_eq!(qp.uv_corners, [[0.1, 0.05], [0.3, 0.05], [0.3, 0.35], [0.1, 0.35]]);

    // Rotated=true: atlas stores w=60, h=40 -> upright draw_size=(40, 60), UV rotated 90 deg CCW from CW atlas.
    let rot_frame = AtlasFrame { x: 100, y: 0, w: 60, h: 40, frame_x: -10, frame_y: -5, frame_w: Some(100), frame_h: Some(100), rotated: true };
    let rqp = compute_atlas_frame_quad_params(200.0, 200.0, rot_frame);
    assert_eq!(rqp.draw_size, (40.0, 60.0));
    assert_eq!(rqp.trim_offset_local, (-20.0, 15.0));
    assert_eq!(rqp.uv_corners, [[0.8, 0.0], [0.8, 0.2], [0.5, 0.2], [0.5, 0.0]]);

    // Malformed XML returns clean Err without panic.
    for bad in [
        "",
        "<WrongRoot/>",
        "<TextureAtlas><SubTexture name='a' x='bad' y='0' width='10' height='10'/></TextureAtlas>",
        "<TextureAtlas><SubTexture name='a' x='0' y='0' width='10'/></TextureAtlas>",
        "<TextureAtlas><!-- unclosed comment",
        "<TextureAtlas><SubTexture name=\"unclosed></TextureAtlas>",
        "<TextureAtlas><SubTexture name='a' x='0' y='0' width='10' height='10'/>",
    ] {
        assert!(parse_sparrow_xml(bad).is_err(), "Expected Err for: {}", bad);
    }
}

#[test]
fn sprite_strip_uvs_and_20_instances_merge_into_one_draw_call() {
    let frames = build_strip_frames(128, 64, 32, 32, 0, 0, 0, 0, None);
    assert_eq!(frames.len(), 8);
    assert_eq!((frames[0].x, frames[0].y), (0, 0));
    assert_eq!((frames[4].x, frames[4].y), (0, 32));
    assert_eq!((frames[7].x, frames[7].y), (96, 32));

    let spaced = build_strip_frames(128, 64, 32, 32, 0, 0, 2, 2, Some(2));
    assert_eq!(spaced.len(), 2);
    assert_eq!((spaced[0].x, spaced[0].y), (2, 2));
    assert_eq!((spaced[1].x, spaced[1].y), (36, 2));

    for f in frames.iter().chain(spaced.iter()) {
        let qp = compute_atlas_frame_quad_params(128.0, 64.0, *f);
        assert_eq!(qp.draw_size, (32.0, 32.0));
        for [u, v] in qp.uv_corners {
            assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v));
        }
    }

    let anim = AnimationDef {
        name: "walk".to_string(),
        costume_index: 0,
        fps: 12.0,
        loop_mode: AnimLoopMode::Loop,
        frames: frames.iter().copied().map(AnimFrameRef::Atlas).collect(),
    };
    let c = make_costume("strip", Path::new("strip.png"), "png", (128.0, 64.0), None);
    let mut eng = make_engine(vec![make_sprite("Unit", vec![c], vec![anim], HitboxConfig::default(), json!({}))]);
    eng.set_costume_texture_metrics(0, 0, 128, 64);
    let tpl = eng.templates[0].clone();
    for i in 1..20 { eng.pool.spawn_immediate(&tpl, i as f32 * 10.0, 0.0); }
    for (i, id) in eng.pool.sorted_ids().into_iter().enumerate() {
        eng.anim_play(id, "walk", true);
        if let Some(inst) = eng.pool.items.get_mut(&id) {
            inst.anim.frame_index = i % frames.len();
            inst.anim.active_atlas_frame = Some(frames[i % frames.len()]);
        }
    }
    let mut batch = BatchList::new();
    for id in eng.pool.sorted_ids() {
        let inst = &eng.pool.items[&id];
        batch.push_costumed_instance_quad(inst, &eng.costume_metrics[0][0], inst.x, inst.y, 0.0, false, 1.0, 1.0);
    }
    assert_eq!(batch.draw_calls(), 1);
    assert_eq!(batch.triangle_count(), 40);
    // Verify quad size matches 32x32 frame rather than 128x64 atlas sheet.
    let v = &batch.vertices;
    assert!((v[12] - v[0] - 32.0).abs() < 1e-4);
}

#[test]
fn playback_delta_time_modes_targeted_anim_end_bytecode_and_hitbox_stability() {
    let f = |x: u32| AnimFrameRef::Atlas(AtlasFrame { x, y: 0, w: 18, h: 28, frame_x: -7, frame_y: -2, frame_w: Some(32), frame_h: Some(32), rotated: false });
    let anims = vec![
        AnimationDef { name: "loop_a".into(), costume_index: 0, fps: 10.0, loop_mode: AnimLoopMode::Loop, frames: vec![f(0), f(20), f(40)] },
        AnimationDef { name: "once_a".into(), costume_index: 0, fps: 10.0, loop_mode: AnimLoopMode::Once, frames: vec![f(0), f(20)] },
        AnimationDef { name: "ping".into(), costume_index: 0, fps: 10.0, loop_mode: AnimLoopMode::PingPong, frames: vec![f(0), f(20), f(40)] },
    ];
    let blocks = json!({
        "flag": { "opcode": "event_whenflagclicked", "next": "play", "topLevel": true },
        "play": { "opcode": "anim_play", "parent": "flag", "next": "spd", "inputs": { "ANIM": [1, [10, "loop_a"]] } },
        "spd": { "opcode": "anim_set_speed", "parent": "play", "inputs": { "SPEED": [1, [4, "1"]] } },
        "end_hat": { "opcode": "event_on_anim_end", "next": "mark", "topLevel": true, "fields": { "ANIM": ["once_a", null] } },
        "mark": { "opcode": "data_setvariableto", "parent": "end_hat", "fields": { "VARIABLE": ["ended", null] }, "inputs": { "VALUE": [1, [10, "yes"]] } }
    });
    let hb = HitboxConfig { shape: "box".into(), width: 256.0, height: 256.0, ..Default::default() };
    let c = make_costume("atlas", Path::new("atlas.png"), "png", (256.0, 256.0), None);
    let mut eng = make_engine(vec![make_sprite("Actor", vec![c], anims, hb.clone(), blocks)]);
    eng.set_costume_texture_metrics(0, 0, 256, 256);
    assert!(!eng.compiled_program().templates[0].scripts[0].fallback_only, "anim_* must keep script compiled to bytecode");

    let id_a = eng.pool.sorted_ids()[0];
    let tpl = eng.templates[0].clone();
    let id_b = eng.pool.spawn_immediate(&tpl, 100.0, 0.0);

    // Bytecode green flag starts loop_a on both instances on the first step.
    eng.start_green_flag(); eng.step(0.01);
    assert_eq!(eng.pool.items[&id_a].anim.current_anim.as_deref(), Some("loop_a"));
    // Stable hitbox uses logical_size (32x32), NOT atlas (256x256) or trimmed rect (18x28).
    let eff_hb = effective_hitbox_for_frame(&hb, eng.pool.items[&id_a].anim.active_atlas_frame);
    assert_eq!((eff_hb.width, eff_hb.height), (32.0, 32.0));

    // Loop mode wraps cleanly; idempotent anim_play does NOT reset frame 0.
    eng.step(0.1);
    assert_eq!(eng.pool.items[&id_a].anim.frame_index, 1);
    eng.anim_play(id_a, "loop_a", false);
    assert_eq!(eng.pool.items[&id_a].anim.frame_index, 1);
    eng.anim_play(id_a, "loop_a", true);
    assert_eq!(eng.pool.items[&id_a].anim.frame_index, 0);

    // Pause / resume.
    eng.try_exec_anim_command(id_a, 0, "anim_pause", &HashMap::new());
    eng.step(0.1);
    assert_eq!(eng.pool.items[&id_a].anim.frame_index, 0);
    eng.try_exec_anim_command(id_a, 0, "anim_resume", &HashMap::new());

    // Once mode triggers event_on_anim_end ONLY on id_a, never on sibling id_b!
    eng.anim_play(id_a, "once_a", true);
    eng.step(0.1); // frame 0 -> 1
    assert!(!eng.pool.items[&id_a].anim.finished);
    eng.step(0.1); // frame 1 finishes
    assert!(eng.pool.items[&id_a].anim.finished);
    assert!(!eng.pool.items[&id_a].anim.playing);
    assert_eq!(eng.pool.items[&id_a].anim.frame_index, 1);
    assert_eq!(eng.pool.items[&id_a].variables.get_by_name("ended"), Some(&json!("yes")));
    assert_eq!(eng.pool.items[&id_b].variables.get_by_name("ended"), None);

    // PingPong: 0 -> 1 -> 2 -> 1 -> 0.
    eng.anim_play(id_b, "ping", true);
    let mut seq = vec![eng.pool.items[&id_b].anim.frame_index];
    for _ in 0..4 {
        eng.step(0.1);
        seq.push(eng.pool.items[&id_b].anim.frame_index);
    }
    assert_eq!(seq, vec![0, 1, 2, 1, 0]);

    // reset() preserves costume_metrics.
    eng.reset();
    assert!(eng.costume_metrics[0][0].has_texture);
    assert_eq!((eng.costume_metrics[0][0].tex_w, eng.costume_metrics[0][0].tex_h), (256.0, 256.0));
}

#[test]
fn disk_import_helpers_legacy_compat_and_blocks_catalog() {
    let tmp = temp_dir("disk_import");
    let obj_dir = tmp.join("objects/Hero");
    fs::create_dir_all(obj_dir.join("costumes")).unwrap();
    fs::write(tmp.join("project.rusti.json"), r#"{"format":"rusti-project","name":"Legacy","objectsOrder":["Hero"]}"#).unwrap();
    fs::write(obj_dir.join("object.json"), r#"{"name":"Hero","isStage":false,"costumes":[{"name":"old","dataFormat":"png","file":"costumes/old.png"}]}"#).unwrap();
    fs::write(obj_dir.join("blocks.json"), "{}").unwrap();

    // Legacy project without animations / svgScale loads cleanly.
    let legacy = RustiProject::load_from_folder(&tmp).unwrap();
    assert!(legacy.objects[0].animations.is_empty());
    assert_eq!(legacy.objects[0].costumes[0].svg_scale, None);

    // Create sheet PNG + XML and import both XML and SpriteStrip.
    let sheet_png = tmp.join("sheet.png");
    let mut bytes = Vec::new();
    image::RgbaImage::new(128, 64).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
    fs::write(&sheet_png, bytes).unwrap();
    let xml_path = tmp.join("sheet.xml");
    fs::write(&xml_path, r#"<TextureAtlas imagePath="sheet.png"><SubTexture name="idle0000" x="0" y="0" width="32" height="32"/><SubTexture name="idle0001" x="32" y="0" width="32" height="32"/></TextureAtlas>"#).unwrap();
    let xml_anims = import_sparrow_xml_to_object(&obj_dir, &xml_path, None, 24.0).unwrap();
    assert_eq!(xml_anims.len(), 1);
    let strip_anim = import_sprite_strip_to_object(&obj_dir, &sheet_png, "run", 32, 32, 4, 2, 0, 0, Some(6), 12.0, AnimLoopMode::Loop).unwrap();
    assert_eq!(strip_anim.frames.len(), 6);

    let reloaded = RustiProject::load_from_folder(&tmp).unwrap();
    assert_eq!(reloaded.objects[0].animations.len(), 2);
    assert_eq!(reloaded.objects[0].costumes.len(), 3);
    let _ = fs::remove_dir_all(&tmp);

    // Verify all 11 new opcodes exist in assets/blocks_catalog.json.
    let raw = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json")).unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    let blocks = cat["blocks"].as_array().unwrap();
    for (op, expected_cat) in [
        ("anim_play", "looks"),
        ("anim_play_restart", "looks"),
        ("anim_stop", "looks"),
        ("anim_pause", "looks"),
        ("anim_resume", "looks"),
        ("anim_set_speed", "looks"),
        ("anim_set_frame", "looks"),
        ("anim_current_name", "looks"),
        ("anim_current_frame", "looks"),
        ("anim_is_finished", "looks"),
        ("event_on_anim_end", "events"),
    ] {
        let entry = blocks.iter().find(|b| b["opcode"] == op).unwrap_or_else(|| panic!("Missing opcode {}", op));
        assert_eq!(entry["category"], expected_cat, "Wrong category for {}", op);
    }
}
