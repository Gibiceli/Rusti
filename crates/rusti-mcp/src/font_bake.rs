//! Headless `.ttf`/`.otf` -> `fonts/<nombre>.png` + `.json` v2 baker matching `rusti-editor/src/font_io.rs`.

use crate::fs_util::write_bytes_atomic;
use ab_glyph::{point, Font, FontArc, ScaleFont};
use image::{ImageFormat, RgbaImage};
use rusti_player::bitmap_font_data::{GlyphEntry, DEFAULT_FONT_NAME};
use serde_json::{json, Value};
use std::fs;
use std::io::Cursor;
use std::path::Path;

const FONT_ATLAS_PAD: u32 = 2;
const MAX_ATLAS_DIM: u32 = 2048;
const SPANISH_EXTRA: &str = "áéíóúüñÁÉÍÓÚÜÑ¡¿";
const PIXEL_ALPHA_CUTOFF: f32 = 0.45;

pub fn sanitize_font_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else if ch.is_whitespace() && !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches(|c| c == '_' || c == '-').to_string();
    if trimmed.is_empty() {
        "mi_fuente".to_string()
    } else if trimmed.eq_ignore_ascii_case(DEFAULT_FONT_NAME) {
        "default_custom".to_string()
    } else {
        trimmed
    }
}

fn font_charset() -> Vec<char> {
    let mut chars: Vec<char> = (32u8..=126).map(|b| b as char).collect();
    chars.extend(SPANISH_EXTRA.chars());
    chars
}

struct RasterGlyph {
    ch: char,
    w: u32,
    h: u32,
    x_offset: f32,
    y_offset: f32,
    advance: f32,
    alpha: Vec<u8>,
}

fn pack_shelves(rasters: &[RasterGlyph]) -> Result<(u32, u32, Vec<(u32, u32)>), String> {
    for width in [256u32, 512, 1024, MAX_ATLAS_DIM] {
        let (mut x, mut y, mut row_h) = (FONT_ATLAS_PAD, FONT_ATLAS_PAD, 0u32);
        let mut placements = Vec::with_capacity(rasters.len());
        let mut ok = true;
        for rg in rasters {
            if rg.w == 0 || rg.h == 0 {
                placements.push((0, 0));
                continue;
            }
            if rg.w + FONT_ATLAS_PAD * 2 > width {
                ok = false;
                break;
            }
            if x + rg.w + FONT_ATLAS_PAD > width {
                x = FONT_ATLAS_PAD;
                y = y.saturating_add(row_h + FONT_ATLAS_PAD);
                row_h = 0;
            }
            if y + rg.h + FONT_ATLAS_PAD > MAX_ATLAS_DIM {
                ok = false;
                break;
            }
            placements.push((x, y));
            x = x.saturating_add(rg.w + FONT_ATLAS_PAD);
            row_h = row_h.max(rg.h);
        }
        if ok {
            let total_h = (y + row_h + FONT_ATLAS_PAD).max(16).next_power_of_two().min(MAX_ATLAS_DIM);
            if width == MAX_ATLAS_DIM || total_h <= width * 2 {
                return Ok((width, total_h, placements));
            }
        }
    }
    Err("La tipografía excede un atlas de 2048×2048 px".to_string())
}

pub fn bake_and_save_font(
    root: &Path,
    source_path: &Path,
    raw_name: &str,
    size_px: f32,
    smooth: bool,
) -> Result<Value, String> {
    let bytes = fs::read(source_path)
        .map_err(|e| format!("No se pudo leer fuente '{}': {}", source_path.display(), e))?;
    let font = FontArc::try_from_vec(bytes)
        .map_err(|_| "El archivo no es una tipografía .ttf / .otf válida".to_string())?;
    let sz = if size_px.is_finite() { size_px.clamp(10.0, 96.0) } else { 24.0 };
    let scaled = font.as_scaled(sz);
    let (ascent, descent) = (scaled.ascent(), scaled.descent());
    let line_height = (ascent - descent + scaled.line_gap()).max(sz);
    let clean_name = sanitize_font_name(raw_name);

    let mut rasters = Vec::new();
    for ch in font_charset() {
        let gid = scaled.glyph_id(ch);
        let advance = scaled.h_advance(gid);
        if ch == ' ' {
            rasters.push(RasterGlyph { ch, w: 0, h: 0, x_offset: 0.0, y_offset: 0.0, advance, alpha: Vec::new() });
            continue;
        }
        if let Some(outlined) = scaled.outline_glyph(gid.with_scale_and_position(sz, point(0.0, 0.0))) {
            let bb = outlined.px_bounds();
            let w = (bb.max.x - bb.min.x).ceil().max(0.0) as u32;
            let h = (bb.max.y - bb.min.y).ceil().max(0.0) as u32;
            if w > 0 && h > 0 {
                let mut alpha = vec![0u8; (w * h) as usize];
                outlined.draw(|gx, gy, cov| {
                    if gx < w && gy < h {
                        alpha[(gy * w + gx) as usize] = if smooth {
                            (cov.clamp(0.0, 1.0) * 255.0).round() as u8
                        } else if cov >= PIXEL_ALPHA_CUTOFF {
                            255
                        } else {
                            0
                        };
                    }
                });
                rasters.push(RasterGlyph { ch, w, h, x_offset: bb.min.x, y_offset: bb.min.y, advance, alpha });
                continue;
            }
        }
        rasters.push(RasterGlyph { ch, w: 0, h: 0, x_offset: 0.0, y_offset: 0.0, advance, alpha: Vec::new() });
    }

    let (atlas_w, atlas_h, placements) = pack_shelves(&rasters)?;
    let mut rgba = vec![0u8; (atlas_w * atlas_h * 4) as usize];
    let mut entries = Vec::with_capacity(rasters.len());
    for (rg, (ax, ay)) in rasters.iter().zip(placements.iter().copied()) {
        for py in 0..rg.h {
            for px in 0..rg.w {
                let a = rg.alpha[(py * rg.w + px) as usize];
                if a > 0 {
                    let off = (((ay + py) * atlas_w + (ax + px)) * 4) as usize;
                    rgba[off] = 255;
                    rgba[off + 1] = 255;
                    rgba[off + 2] = 255;
                    rgba[off + 3] = a;
                }
            }
        }
        entries.push(GlyphEntry {
            ch: rg.ch, x: ax, y: ay, w: rg.w, h: rg.h,
            x_offset: rg.x_offset, y_offset: rg.y_offset, advance: rg.advance,
        });
    }

    let img = RgbaImage::from_raw(atlas_w, atlas_h, rgba)
        .ok_or_else(|| "Buffer RGBA inválido al hornear fuente".to_string())?;
    let mut png_bytes = Cursor::new(Vec::new());
    img.write_to(&mut png_bytes, ImageFormat::Png)
        .map_err(|e| format!("Error codificando PNG de fuente: {}", e))?;

    let meta = json!({
        "version": 2,
        "image": format!("{}.png", clean_name),
        "base_size": sz,
        "line_height": line_height,
        "ascent": ascent,
        "smooth": smooth,
        "glyphs": entries,
    });
    let dir = root.join("fonts");
    write_bytes_atomic(&dir.join(format!("{}.png", clean_name)), &png_bytes.into_inner())?;
    let meta_str = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
    write_bytes_atomic(&dir.join(format!("{}.json", clean_name)), meta_str.as_bytes())?;

    Ok(json!({
        "status": "saved",
        "name": clean_name,
        "base_size": sz,
        "smooth": smooth,
        "atlas_size": [atlas_w, atlas_h],
        "glyph_count": entries.len(),
        "files": [format!("fonts/{}.png", clean_name), format!("fonts/{}.json", clean_name)]
    }))
}

pub fn list_fonts_json(root: &Path) -> Vec<Value> {
    let mut out = vec![json!({
        "name": DEFAULT_FONT_NAME,
        "builtin": true,
        "base_size": 8,
        "smooth": false,
        "glyph_count": 111
    })];
    let dir = root.join("fonts");
    if !dir.is_dir() {
        return out;
    }
    let mut entries: Vec<_> = fs::read_dir(&dir).into_iter().flatten().flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        if !p.is_file() || p.extension().and_then(|e| e.to_str()).is_none_or(|e| !e.eq_ignore_ascii_case("json")) {
            continue;
        }
        let Some(name) = p.file_stem().and_then(|s| s.to_str()) else { continue };
        if name.eq_ignore_ascii_case(DEFAULT_FONT_NAME) { continue; }
        let Ok(raw) = fs::read_to_string(&p) else { continue };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else { continue };
        let base_size = val.get("base_size").and_then(Value::as_f64)
            .or_else(|| val.get("char_h").and_then(Value::as_f64)).unwrap_or(8.0);
        let smooth = val.get("smooth").and_then(Value::as_bool).unwrap_or(false);
        let glyph_count = val.get("glyphs").and_then(Value::as_array).map(|a| a.len())
            .or_else(|| val.get("chars").and_then(Value::as_str).map(|s| s.chars().count())).unwrap_or(0);
        let image_name = val.get("image").and_then(Value::as_str).unwrap_or("");
        let has_png = !image_name.is_empty() && dir.join(image_name).is_file()
            || dir.join(format!("{}.png", name)).is_file();
        out.push(json!({
            "name": name,
            "builtin": false,
            "base_size": base_size,
            "smooth": smooth,
            "glyph_count": glyph_count,
            "has_png": has_png
        }));
    }
    out
}

pub fn delete_font_files(root: &Path, raw_name: &str) -> Result<bool, String> {
    let clean = raw_name.trim();
    if clean.is_empty() || clean.eq_ignore_ascii_case(DEFAULT_FONT_NAME)
        || clean.contains("..") || clean.contains('/') || clean.contains('\\')
    {
        return Err("No se puede eliminar esta fuente".to_string());
    }
    let dir = root.join("fonts");
    let mut removed = false;
    for ext in ["png", "json"] {
        let p = dir.join(format!("{}.{}", clean, ext));
        if p.is_file() {
            fs::remove_file(&p).map_err(|e| format!("Error borrando {}: {}", p.display(), e))?;
            removed = true;
        }
    }
    Ok(removed)
}

