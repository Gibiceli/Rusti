use crate::bitmap_font_data::{default_font, load_custom_font, resolve_font, DEFAULT_FONT_NAME};
use crate::bitmap_text::{build_text_quads_with_font, measure_text_with_font, TextAlign};
use crate::RUSTI_VERSION;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

fn make_temp_project(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("rusti_v047b_{}_{}", tag, nanos));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("fonts")).unwrap();
    dir
}

fn write_solid_png(path: &Path, w: u32, h: u32) {
    let mut img = image::RgbaImage::new(w, h);
    for p in img.pixels_mut() {
        *p = image::Rgba([255, 255, 255, 255]);
    }
    img.save_with_format(path, image::ImageFormat::Png).unwrap();
}

#[test]
fn version_is_v047b() {
    assert!(RUSTI_VERSION.starts_with("v0.4."), "unexpected version: {}", RUSTI_VERSION);
}

#[test]
fn proportional_font_loads_layouts_spanish_newlines_wrap_align_and_smooth() {
    let root = make_temp_project("prop");
    write_solid_png(&root.join("fonts/arcade.png"), 128, 64);

    // Glifos con anchos distintos ('i' estrecho advance=5, 'W' ancho advance=18, 'ñ'/'¡' españoles).
    let meta = json!({
        "version": 2,
        "image": "arcade.png",
        "base_size": 20.0,
        "line_height": 26.0,
        "ascent": 16.0,
        "smooth": false,
        "glyphs": [
            { "ch": " ", "x": 0, "y": 0, "w": 0, "h": 0, "x_offset": 0.0, "y_offset": 0.0, "advance": 6.0 },
            { "ch": "i", "x": 2, "y": 2, "w": 3, "h": 14, "x_offset": 1.0, "y_offset": -14.0, "advance": 5.0 },
            { "ch": "W", "x": 8, "y": 2, "w": 16, "h": 14, "x_offset": 1.0, "y_offset": -14.0, "advance": 18.0 },
            { "ch": "ñ", "x": 26, "y": 2, "w": 10, "h": 16, "x_offset": 0.0, "y_offset": -16.0, "advance": 11.0 },
            { "ch": "¡", "x": 38, "y": 2, "w": 4, "h": 16, "x_offset": 0.0, "y_offset": -12.0, "advance": 5.0 },
            { "ch": "?", "x": 44, "y": 2, "w": 9, "h": 14, "x_offset": 0.0, "y_offset": -14.0, "advance": 10.0 }
        ]
    });
    fs::write(root.join("fonts/arcade.json"), serde_json::to_string_pretty(&meta).unwrap()).unwrap();

    let font = load_custom_font(&root, "arcade").expect("debe cargar fuente proporcional");
    assert_eq!(font.smooth, Some(false));
    assert!(!font.effective_smooth(true), "smooth=false debe anular motor suave");
    assert!(font.proportional.is_some());

    // Ancho proporcional real: 'i' (5) != 'W' (18).
    let (wi, hi) = measure_text_with_font(&font, "i", 20.0, 0.0);
    let (ww, _) = measure_text_with_font(&font, "W", 20.0, 0.0);
    assert!((wi - 5.0).abs() < 1e-3 && (ww - 18.0).abs() < 1e-3);
    assert!((hi - 20.0).abs() < 1e-3);

    // Glifos españoles + salto de línea '\n'.
    let (wnl, hnl) = measure_text_with_font(&font, "¡ñ!\nWW", 20.0, 0.0);
    // Línea 1: ¡(5) + ñ(11) + fallback '!'->?(10) = 26; Línea 2: W(18)+W(18) = 36
    assert!((wnl - 36.0).abs() < 1e-3, "wnl={}", wnl);
    assert!((hnl - (26.0 + 20.0)).abs() < 1e-3, "hnl={}", hnl);

    // Word-wrap con max_width = 25px -> "W" (18) y "ñ" (11) se separan en 2 líneas.
    let (wwrap, hwrap) = measure_text_with_font(&font, "W ñ", 20.0, 25.0);
    assert!(wwrap <= 25.0 + 1e-3, "wwrap={}", wwrap);
    assert!((hwrap - 46.0).abs() < 1e-3, "hwrap={}", hwrap);

    // Alineaciones Left / Center / Right y descendente en '¡'.
    let ql = build_text_quads_with_font(&font, "¡i", 100.0, 50.0, 20.0, TextAlign::Left, 0.0);
    let qc = build_text_quads_with_font(&font, "¡i", 100.0, 50.0, 20.0, TextAlign::Center, 0.0);
    let qr = build_text_quads_with_font(&font, "¡i", 100.0, 50.0, 20.0, TextAlign::Right, 0.0);
    assert_eq!(ql.len(), 2);
    // Ancho total = 5 + 5 = 10; 'i' tiene x_offset=1.
    assert!((ql[0].pos_rect[0] - 100.0).abs() < 1e-3);
    assert!((qc[0].pos_rect[0] - 95.0).abs() < 1e-3);
    assert!((qr[0].pos_rect[0] - 90.0).abs() < 1e-3);
    // '¡' y_offset=-12 h=16 -> baseline=50-16=34 -> top=46, bot=30 (descendente bajo línea base).
    assert!((ql[0].pos_rect[3] - 46.0).abs() < 1e-3 && (ql[0].pos_rect[1] - 30.0).abs() < 1e-3);

    // Fuente desconocida y "default" siguen funcionando; invalidación limpia cache.
    let mut cache = HashMap::new();
    assert_eq!(resolve_font(&mut cache, &root, "arcade").name, "arcade");
    assert_eq!(resolve_font(&mut cache, &root, DEFAULT_FONT_NAME).name, default_font().name);
    assert_eq!(resolve_font(&mut cache, &root, "no_existe").name, DEFAULT_FONT_NAME);
    assert_eq!(resolve_font(&mut cache, &root, "../escape").name, DEFAULT_FONT_NAME);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn legacy_fixed_grid_font_json_remains_retrocompatible() {
    let root = make_temp_project("legacy");
    write_solid_png(&root.join("fonts/retro.png"), 32, 16);
    let meta = json!({
        "char_w": 8,
        "char_h": 8,
        "chars": "ABCD?¡ñ "
    });
    fs::write(root.join("fonts/retro.json"), serde_json::to_string_pretty(&meta).unwrap()).unwrap();

    let font = load_custom_font(&root, "retro").expect("JSON antiguo sin glyphs debe cargar");
    assert!(font.proportional.is_none());
    assert_eq!(font.char_w, 8);
    assert_eq!(font.char_h, 8);
    assert!(font.effective_smooth(true) && !font.effective_smooth(false));
    let (w, h) = measure_text_with_font(&font, "AB", 16.0, 0.0);
    assert!((w - 32.0).abs() < 1e-3 && (h - 16.0).abs() < 1e-3);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn catalog_marks_all_color_inputs_as_color_and_set_font_as_menu() {
    let raw = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocks_catalog.json"),
    )
    .unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    let blocks = cat["blocks"].as_array().unwrap();

    for (opcode, slots) in [
        ("looks_set_tint", &["COLOR"][..]),
        ("looks_set_flash", &["COLOR"][..]),
        ("looks_trigger_flash", &["COLOR"][..]),
        ("draw_rect", &["COLOR"][..]),
        ("draw_line", &["COLOR"][..]),
        ("draw_circle", &["COLOR"][..]),
        ("draw_triangle", &["COLOR"][..]),
        ("surface_clear", &["COLOR"][..]),
        ("draw_text", &["COLOR"][..]),
        ("draw_text_ext", &["COLOR"][..]),
        ("operator_merge_color", &["COLOR1", "COLOR2"][..]),
    ] {
        let blk = blocks.iter().find(|b| b["opcode"] == opcode).unwrap_or_else(|| panic!("falta {}", opcode));
        for slot in slots {
            let inp = blk["inputs"].as_array().unwrap().iter().find(|i| i["name"] == *slot).unwrap();
            assert_eq!(inp["kind"], "color", "{}::{} debe ser kind='color'", opcode, slot);
            let def = inp["default"].as_str().unwrap_or("");
            assert!(def.starts_with('#') && def.len() == 7, "{}::{} default inválido: {}", opcode, slot, def);
        }
    }

    // Asegura que no quede ningún input con default "#RRGGBB" olvidado como string.
    for blk in blocks {
        let op = blk["opcode"].as_str().unwrap_or("");
        for inp in blk["inputs"].as_array().into_iter().flatten() {
            if let Some(def) = inp["default"].as_str() {
                if def.starts_with('#') && def.len() == 7 {
                    assert_eq!(inp["kind"], "color", "{}::{} tiene hex {} pero no es kind='color'", op, inp["name"], def);
                }
            }
        }
    }

    let set_font = blocks.iter().find(|b| b["opcode"] == "looks_set_font").unwrap();
    assert_eq!(set_font["inputs"][0]["kind"], "menu");
    assert_eq!(set_font["inputs"][0]["default"], "default");
}

