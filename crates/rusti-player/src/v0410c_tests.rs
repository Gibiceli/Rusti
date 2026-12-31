//! Tests for v0.4.10c: `BlendMode::Multiply`/`Screen` and `sprite_fx` shader state/batching.

use crate::costume_metrics::CostumeMetrics;
use crate::draw_2d::BlendMode;
use crate::project::{BlockDef, HitboxConfig, ProjectSettings, RustiProject, SpriteDef};
use crate::renderer_batch::{BatchList, BatchTextureKey};
use crate::sprite_fx::{pack_sprite_fx_draw, parse_mask_mode, parse_wiggle_mode, quad_uv_bounds, SpriteFxMode};
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::HashMap;

fn make_blocks(raw: Value) -> HashMap<String, BlockDef> {
    raw.as_object().unwrap().iter().map(|(id, v)| (id.clone(), BlockDef {
        opcode: v["opcode"].as_str().unwrap().into(),
        next: v.get("next").and_then(Value::as_str).map(String::from),
        parent: v.get("parent").and_then(Value::as_str).map(String::from),
        inputs: v.get("inputs").and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default(),
        fields: v.get("fields").and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default(),
        top_level: v.get("topLevel").and_then(Value::as_bool).unwrap_or(false),
        shadow: false, collapsed: false,
    })).collect()
}

fn make_sprite(name: &str, blocks: Value) -> SpriteDef {
    SpriteDef {
        name: name.into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: vec![], hitbox: HitboxConfig::default(), hitboxes: vec![],
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(),
        costumes: vec![], animations: vec![], rml_sprite: None, category_defs: vec![],
        blocks: make_blocks(blocks), nodes: vec![],
    }
}

fn make_engine(objs: Vec<SpriteDef>) -> RustiEngine {
    RustiEngine::from_project(RustiProject {
        name: "V0410c".into(), root_path: std::env::temp_dir(), settings: ProjectSettings::default(),
        extensions: vec!["sprite_fx".into()], events: vec![], sounds: vec![], objects: objs,
        tilemaps: vec![], rooms_order: vec![], initial_room: None, rooms: vec![],
    })
}

#[test]
fn blend_mode_multiply_and_screen_parse_and_roundtrip() {
    assert_eq!(BlendMode::parse("multiply"), Some(BlendMode::Multiply));
    assert_eq!(BlendMode::parse("multiplicar"), Some(BlendMode::Multiply));
    assert_eq!(BlendMode::parse("SCREEN"), Some(BlendMode::Screen));
    assert_eq!(BlendMode::parse("trama"), Some(BlendMode::Screen));
    assert_eq!(BlendMode::Multiply.as_str(), "multiply");
    assert_eq!(BlendMode::Screen.as_str(), "screen");
    assert_eq!(parse_wiggle_mode("flag"), 4);
    assert_eq!(parse_mask_mode("angle"), 4);
}

#[test]
fn sprite_fx_rim_light_preserves_adjust_color_and_clears() {
    let sp = make_sprite("Hero", json!({
        "h": { "opcode": "event_whenflagclicked", "next": "ac", "topLevel": true },
        "ac": { "opcode": "fx_set_adjust_color", "next": "rl", "parent": "h", "inputs": { "BRIGHTNESS": [1, [4, "12"]], "HUE": [1, [4, "-15"]], "CONTRAST": [1, [4, "25"]], "SATURATION": [1, [4, "10"]] } },
        "rl": { "opcode": "fx_set_rim_light", "next": "q", "parent": "ac", "inputs": { "COLOR": [1, [9, "#ff8000"]], "ANGLE": [1, [4, "135"]], "DISTANCE": [1, [4, "8"]], "STRENGTH": [1, [4, "0.9"]], "THRESHOLD": [1, [4, "0.2"]] } },
        "q": { "opcode": "data_setvariableto", "parent": "rl", "fields": { "VARIABLE": ["has", "has"] }, "inputs": { "VALUE": [2, "hq"] } },
        "hq": { "opcode": "fx_has_effect", "parent": "q" }
    }));
    let mut eng = make_engine(vec![sp]);
    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    let id = eng.pool.sorted_ids()[0];
    assert_eq!(eng.get_variable(id, "has"), json!(true));
    let fx = eng.pool.items[&id].fx.as_ref().unwrap();
    match &fx.mode {
        SpriteFxMode::RimLight { angle_deg, distance, strength, threshold, brightness, hue, contrast, saturation, .. } => {
            assert!((*angle_deg - 135.0).abs() < 1e-3 && (*distance - 8.0).abs() < 1e-3);
            assert!((*strength - 0.9).abs() < 1e-3 && (*threshold - 0.2).abs() < 1e-3);
            assert!((*brightness - 12.0).abs() < 1e-3 && (*hue + 15.0).abs() < 1e-3);
            assert!((*contrast - 25.0).abs() < 1e-3 && (*saturation - 10.0).abs() < 1e-3);
        }
        other => panic!("Esperado RimLight, obtenido {:?}", other),
    }
    let packed = pack_sprite_fx_draw(fx, [0.25, 0.5, 0.75, 1.0]);
    assert_eq!(packed.mode_id, 2);
    assert_eq!(packed.frame_bounds, [0.25, 0.5, 0.75, 1.0]);

    assert!(eng.try_exec_extension_command(id, "fx_clear", &HashMap::new()));
    assert!(eng.pool.items[&id].fx.is_none());
}

#[test]
fn sprite_fx_isolates_fx_batch_without_breaking_normal_batching() {
    let mut eng = make_engine(vec![make_sprite("A", json!({})), make_sprite("B", json!({})), make_sprite("C", json!({}))]);
    let ids = eng.pool.sorted_ids();
    // Give only middle sprite B an outline shader.
    eng.try_exec_extension_command(ids[1], "fx_set_outline", &HashMap::from([("COLOR".into(), json!([1, [9, "#00ff00"]])), ("SIZE".into(), json!([1, [4, "3"]]))]));
    let metrics = CostumeMetrics { tex_w: 64.0, tex_h: 64.0, world_w: 64.0, world_h: 64.0, pivot_x: 32.0, pivot_y: 32.0, has_texture: true, has_nine_slice: false };
    let mut batch = BatchList::new();
    // Force same texture key on two normal sprites + one fx sprite in between.
    batch.push_quad(BatchTextureKey::Sprite(0, 0), BlendMode::Normal, [(0.0, 0.0, 0.0, 0.0), (10.0, 0.0, 1.0, 0.0), (10.0, 10.0, 1.0, 1.0), (0.0, 10.0, 0.0, 1.0)], [1.0; 3], 1.0, [0.0; 3], 0.0);
    batch.push_quad(BatchTextureKey::Sprite(0, 0), BlendMode::Normal, [(20.0, 0.0, 0.0, 0.0), (30.0, 0.0, 1.0, 0.0), (30.0, 10.0, 1.0, 1.0), (20.0, 10.0, 0.0, 1.0)], [1.0; 3], 1.0, [0.0; 3], 0.0);
    assert_eq!(batch.draw_calls(), 1, "sprites normales contiguos deben ir en 1 Draw Call");
    assert!(batch.push_costumed_instance_quad(&eng.pool.items[&ids[1]], &metrics, 50.0, 50.0, 0.0, false, 1.0, 1.0));
    assert_eq!(batch.draw_calls(), 2);
    assert_eq!(batch.batches[1].fx_idx, Some(0));
    assert_eq!(batch.fx_items.len(), 1);

    let quad = [(0.0, 0.0, 0.2, 0.3), (1.0, 0.0, 0.6, 0.3), (1.0, 1.0, 0.6, 0.9), (0.0, 1.0, 0.2, 0.9)];
    assert_eq!(quad_uv_bounds(&quad), [0.2, 0.3, 0.6, 0.9]);
}

#[test]
fn external_atlas_fx_full_bounds_rotated_batch_and_surface_pass() {
    use crate::draw_2d::DrawKind;
    use std::fs;
    let ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("rusti_v0410c_ext_fx_{}", ns));
    fs::create_dir_all(dir.join("mods")).unwrap();
    let save_rgba = |p: &std::path::Path, w: u32, h: u32| {
        let buf = vec![200u8, 120, 80, 255].repeat((w * h) as usize);
        image::save_buffer(p, &buf, w, h, image::ColorType::Rgba8).unwrap();
    };
    save_rgba(&dir.join("mods/sheet.png"), 128, 64);
    save_rgba(&dir.join("mods/solo.png"), 64, 32);
    fs::write(dir.join("mods/sheet.xml"), r#"<TextureAtlas imagePath="sheet.png">
  <SubTexture name="idle0000" x="0" y="0" width="32" height="48" rotated="true" />
  <SubTexture name="idle0001" x="64" y="0" width="32" height="32" />
</TextureAtlas>"#).unwrap();

    let sp = make_sprite("Ext", json!({
        "h": { "opcode": "event_whenflagclicked", "next": "l1", "topLevel": true },
        "l1": { "opcode": "atlas_load", "next": "l2", "parent": "h", "inputs": { "KEY": [1, [10, "sheet"]], "PNG_PATH": [1, [10, "mods/sheet.png"]], "XML_PATH": [1, [10, "mods/sheet.xml"]] } },
        "l2": { "opcode": "atlas_load_image", "next": "fx", "parent": "l1", "inputs": { "KEY": [1, [10, "solo"]], "PNG_PATH": [1, [10, "mods/solo.png"]] } },
        "fx": { "opcode": "fx_set_rim_light", "next": "d0", "parent": "l2", "inputs": { "COLOR": [1, [9, "#ffaa00"]], "ANGLE": [1, [4, "90"]], "DISTANCE": [1, [4, "10"]], "STRENGTH": [1, [4, "0.8"]], "THRESHOLD": [1, [4, "0.2"]] } },
        "d0": { "opcode": "atlas_draw", "next": "d1", "parent": "fx", "inputs": { "KEY": [1, [10, "sheet"]], "PREFIX": [1, [10, "idle"]], "FRAME": [1, [4, "0"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "SX": [1, [4, "-1"]], "SY": [1, [4, "1"]], "ROT": [1, [4, "0"]], "PX": [1, [4, "0.5"]], "PY": [1, [4, "0.5"]], "ALPHA": [1, [4, "100"]] } },
        "d1": { "opcode": "atlas_draw_part", "next": "d2", "parent": "d0", "inputs": { "KEY": [1, [10, "sheet"]], "PREFIX": [1, [10, "idle"]], "FRAME": [1, [4, "0"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "48"]], "H": [1, [4, "32"]], "TOP_PCT": [1, [4, "25"]], "BOT_PCT": [1, [4, "75"]], "ALPHA": [1, [4, "100"]] } },
        "d2": { "opcode": "atlas_draw", "next": "sc", "parent": "d1", "inputs": { "KEY": [1, [10, "solo"]], "PREFIX": [1, [10, ""]], "FRAME": [1, [4, "0"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "SX": [1, [4, "1"]], "SY": [1, [4, "1"]], "ROT": [1, [4, "0"]], "PX": [1, [4, "0.5"]], "PY": [1, [4, "0.5"]], "ALPHA": [1, [4, "100"]] } },
        "sc": { "opcode": "surface_create", "next": "st", "parent": "d2", "inputs": { "NAME": [1, [10, "fx_s"]], "WIDTH": [1, [4, "128"]], "HEIGHT": [1, [4, "128"]] } },
        "st": { "opcode": "surface_set_target", "next": "ds", "parent": "sc", "inputs": { "NAME": [1, [10, "fx_s"]] } },
        "ds": { "opcode": "atlas_draw", "next": "sr", "parent": "st", "inputs": { "KEY": [1, [10, "sheet"]], "PREFIX": [1, [10, "idle"]], "FRAME": [1, [4, "1"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "SX": [1, [4, "1"]], "SY": [1, [4, "1"]], "ROT": [1, [4, "0"]], "PX": [1, [4, "0.5"]], "PY": [1, [4, "0.5"]], "ALPHA": [1, [4, "100"]] } },
        "sr": { "opcode": "surface_reset_target", "parent": "ds" }
    }));
    let mut eng = RustiEngine::from_project(RustiProject {
        name: "V0410cExt".into(), root_path: dir.clone(), settings: ProjectSettings::default(),
        extensions: vec!["atlas_xml".into(), "sprite_fx".into()], events: vec![], sounds: vec![],
        objects: vec![sp], tilemaps: vec![], rooms_order: vec![], initial_room: None, rooms: vec![],
    });
    eng.start_green_flag();
    eng.step(1.0 / 60.0);

    let cmds = eng.draw_queue.commands();
    assert_eq!(cmds.len(), 3);
    let (fx0, fx1, fx2) = match (&cmds[0].kind, &cmds[1].kind, &cmds[2].kind) {
        (DrawKind::ExternalAtlasQuad { fx: Some(a), .. }, DrawKind::ExternalAtlasQuad { fx: Some(b), .. }, DrawKind::ExternalAtlasQuad { fx: Some(c), .. }) => (a, b, c),
        _ => panic!("Los 3 draws externos deben preservar fx"),
    };
    assert_eq!(fx0.mode_id, 2);
    assert_eq!(fx0.frame_bounds, [0.0, 0.0, 0.25, 0.75]);
    assert!(fx0.rotated);
    // `atlas_draw_part` debe conservar el bound del frame completo y `rotated=true`.
    assert_eq!(fx1.frame_bounds, [0.0, 0.0, 0.25, 0.75]);
    assert!(fx1.rotated);
    // `atlas_load_image` usa la imagen completa sin rotación.
    assert_eq!(fx2.frame_bounds, [0.0, 0.0, 1.0, 1.0]);
    assert!(!fx2.rotated);

    // Batching: normal + fx + normal no debe fusionar el quad FX.
    let q = [(0.0, 0.0, 0.0, 0.0), (10.0, 0.0, 1.0, 0.0), (10.0, 10.0, 1.0, 1.0), (0.0, 10.0, 0.0, 1.0)];
    let mut batch = BatchList::new();
    batch.push_quad_fx(BatchTextureKey::ExternalAtlas("sheet".into()), BlendMode::Normal, q, [1.0; 3], 1.0, [0.0; 3], 0.0, None);
    batch.push_quad_fx(BatchTextureKey::ExternalAtlas("sheet".into()), BlendMode::Normal, q, [1.0; 3], 1.0, [0.0; 3], 0.0, Some((**fx0).clone()));
    batch.push_quad_fx(BatchTextureKey::ExternalAtlas("sheet".into()), BlendMode::Normal, q, [1.0; 3], 1.0, [0.0; 3], 0.0, None);
    assert_eq!(batch.draw_calls(), 3);
    assert_eq!(batch.batches[0].fx_idx, None);
    assert_eq!(batch.batches[1].fx_idx, Some(0));
    assert_eq!(batch.batches[2].fx_idx, None);

    #[cfg(feature = "gui")]
    {
        let (gl_cache, surf_cache, text_cache) = (crate::renderer_shaders::SpriteGlCache::new_shared(), crate::renderer_surfaces::SurfaceGlCache::new_shared(), crate::renderer_text::TextGlCache::new_shared());
        let (raw_images, textures, costume_metrics) = (HashMap::new(), HashMap::new(), Vec::new());
        let assets = crate::draw_gui::gl_draw::SceneRenderAssets {
            project: &eng.project, raw_images: &raw_images, textures: &textures, costume_metrics: &costume_metrics,
            gl_cache: &gl_cache, surf_cache: &surf_cache, text_cache: &text_cache,
            external_atlases: &eng.atlases.images, smooth_textures: true,
        };
        let pass = crate::renderer_surfaces::prepare_surface_pass(&mut eng.surfaces, &assets, 2.5).expect("surface pass");
        assert!((pass.fx_time() - 2.5).abs() < 1e-5);
        let draws = pass.atlas_fx_draws();
        assert_eq!(draws.len(), 1);
        let sd = draws[0].expect("DrawAtlas en Surface debe conservar fx");
        assert_eq!(sd.mode_id, 2);
        assert_eq!(sd.frame_bounds, [0.5, 0.0, 0.75, 0.5]);
        assert!(!sd.rotated);
    }
    let _ = fs::remove_dir_all(&dir);
}
