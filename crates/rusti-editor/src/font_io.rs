//! Horneado `.ttf`/`.otf` -> atlas `work_dir/fonts/<nombre>.png` + `.json`, CRUD y vista previa en memoria.

use ab_glyph::{point, Font, FontArc, ScaleFont};
use image::{ImageFormat, RgbaImage};
use rusti_player::bitmap_font_data::{GlyphEntry, DEFAULT_FONT_NAME};
use serde_json::json;
use std::fs;
use std::path::Path;

pub const FONT_ATLAS_PAD: u32 = 2;
const MAX_ATLAS_DIM: u32 = 2048;
const SPANISH_EXTRA: &str = "áéíóúüñÁÉÍÓÚÜÑ¡¿";
const PIXEL_ALPHA_CUTOFF: f32 = 0.45;

#[derive(Debug, Clone, PartialEq)]
pub struct FontListEntry {
    pub name: String,
    pub base_size: f32,
    pub smooth: bool,
    pub glyph_count: usize,
}

#[derive(Debug, Clone)]
pub struct FontBakeOptions {
    pub name: String,
    pub size_px: f32,
    pub smooth: bool,
}

#[derive(Debug, Clone)]
pub struct BakedFontAtlas {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub meta_json: String,
    pub glyph_count: usize,
}

/// Sanitiza un nombre de fuente para usarlo de forma segura como nombre de archivo en `fonts/`.
pub fn sanitize_font_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else if ch.is_whitespace() {
            if !out.ends_with('_') && !out.is_empty() {
                out.push('_');
            }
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

/// Conjunto completo: ASCII imprimible (`32..=126`) + caracteres españoles.
pub fn font_charset() -> Vec<char> {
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

/// Rasteriza una tipografía `.ttf`/`.otf` en memoria a un atlas RGBA8 (texto blanco + alfa) + JSON v2.
pub fn bake_ttf_to_atlas(font_bytes: &[u8], opts: &FontBakeOptions) -> Result<BakedFontAtlas, String> {
    let font = FontArc::try_from_vec(font_bytes.to_vec())
        .map_err(|_| "El archivo no es una tipografía .ttf / .otf válida".to_string())?;
    let size_px = if opts.size_px.is_finite() { opts.size_px.clamp(10.0, 96.0) } else { 24.0 };
    let scaled = font.as_scaled(size_px);
    let ascent = scaled.ascent();
    let descent = scaled.descent();
    let line_height = (ascent - descent + scaled.line_gap()).max(size_px);
    let clean_name = sanitize_font_name(&opts.name);

    let mut rasters = Vec::new();
    for ch in font_charset() {
        let gid = scaled.glyph_id(ch);
        let advance = scaled.h_advance(gid);
        if ch == ' ' {
            rasters.push(RasterGlyph { ch, w: 0, h: 0, x_offset: 0.0, y_offset: 0.0, advance, alpha: Vec::new() });
            continue;
        }
        let glyph = gid.with_scale_and_position(size_px, point(0.0, 0.0));
        if let Some(outlined) = scaled.outline_glyph(glyph) {
            let bb = outlined.px_bounds();
            let w = (bb.max.x - bb.min.x).ceil().max(0.0) as u32;
            let h = (bb.max.y - bb.min.y).ceil().max(0.0) as u32;
            if w > 0 && h > 0 {
                let mut alpha = vec![0u8; (w * h) as usize];
                outlined.draw(|gx, gy, cov| {
                    if gx < w && gy < h {
                        let a = if opts.smooth {
                            (cov.clamp(0.0, 1.0) * 255.0).round() as u8
                        } else if cov >= PIXEL_ALPHA_CUTOFF {
                            255
                        } else {
                            0
                        };
                        alpha[(gy * w + gx) as usize] = a;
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
            ch: rg.ch,
            x: ax,
            y: ay,
            w: rg.w,
            h: rg.h,
            x_offset: rg.x_offset,
            y_offset: rg.y_offset,
            advance: rg.advance,
        });
    }

    let meta = json!({
        "version": 2,
        "image": format!("{}.png", clean_name),
        "base_size": size_px,
        "line_height": line_height,
        "ascent": ascent,
        "smooth": opts.smooth,
        "glyphs": entries,
    });
    let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| format!("Error serializando JSON: {}", e))?;
    Ok(BakedFontAtlas { width: atlas_w, height: atlas_h, rgba, meta_json, glyph_count: entries.len() })
}

fn pack_shelves(rasters: &[RasterGlyph]) -> Result<(u32, u32, Vec<(u32, u32)>), String> {
    for width in [256u32, 512, 1024, MAX_ATLAS_DIM] {
        let mut x = FONT_ATLAS_PAD;
        let mut y = FONT_ATLAS_PAD;
        let mut row_h = 0u32;
        let mut placements = Vec::with_capacity(rasters.len());
        let mut ok = true;
        for rg in rasters {
            if rg.w == 0 || rg.h == 0 {
                placements.push((0, 0));
                continue;
            }
            if rg.w + FONT_ATLAS_PAD * 2 > width { ok = false; break; }
            if x + rg.w + FONT_ATLAS_PAD > width {
                x = FONT_ATLAS_PAD;
                y = y.saturating_add(row_h + FONT_ATLAS_PAD);
                row_h = 0;
            }
            if y + rg.h + FONT_ATLAS_PAD > MAX_ATLAS_DIM { ok = false; break; }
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
    Err("La tipografía es demasiado grande para un atlas de 2048×2048 px".to_string())
}

/// Rasteriza un texto de ejemplo en memoria para la vista previa en vivo dentro de `font_modal.rs`.
pub fn render_font_preview_image(font_bytes: &[u8], size_px: f32, smooth: bool, sample: &str) -> Result<(usize, usize, Vec<u8>), String> {
    let font = FontArc::try_from_vec(font_bytes.to_vec()).map_err(|_| "Tipografía inválida".to_string())?;
    let sz = if size_px.is_finite() { size_px.clamp(10.0, 96.0) } else { 24.0 };
    let scaled = font.as_scaled(sz);
    let pad = 10i32;
    let ascent = scaled.ascent();
    let total_w = sample.chars().map(|c| scaled.h_advance(scaled.glyph_id(c))).sum::<f32>().ceil().max(32.0) as u32;
    let w = (total_w + (pad * 2) as u32).clamp(64, 1024);
    let h = ((ascent - scaled.descent()).ceil().max(sz) as u32 + (pad * 2) as u32).clamp(28, 220);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let mut pen_x = pad as f32;
    let baseline = pad as f32 + ascent;
    for ch in sample.chars() {
        let gid = scaled.glyph_id(ch);
        let adv = scaled.h_advance(gid);
        if let Some(out) = scaled.outline_glyph(gid.with_scale_and_position(sz, point(pen_x, baseline))) {
            let bb = out.px_bounds();
            out.draw(|gx, gy, cov| {
                let px = bb.min.x.floor() as i32 + gx as i32;
                let py = bb.min.y.floor() as i32 + gy as i32;
                if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
                    let a = if smooth { (cov.clamp(0.0, 1.0) * 255.0).round() as u8 } else if cov >= PIXEL_ALPHA_CUTOFF { 255 } else { 0 };
                    let off = ((py as u32 * w + px as u32) * 4) as usize;
                    if a > rgba[off + 3] { rgba[off] = 255; rgba[off + 1] = 255; rgba[off + 2] = 255; rgba[off + 3] = a; }
                }
            });
        }
        pen_x += adv;
    }
    Ok((w as usize, h as usize, rgba))
}

/// Lista las fuentes importadas dentro de `<project_root>/fonts/`.
pub fn list_project_fonts(project_root: &Path) -> Vec<FontListEntry> {
    let dir = project_root.join("fonts");
    if !dir.is_dir() { return Vec::new(); }
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() || p.extension().and_then(|e| e.to_str()).is_none_or(|e| !e.eq_ignore_ascii_case("json")) {
                continue;
            }
            let Some(name) = p.file_stem().and_then(|s| s.to_str()) else { continue };
            if name.eq_ignore_ascii_case(DEFAULT_FONT_NAME) { continue; }
            let Ok(raw) = fs::read_to_string(&p) else { continue };
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
            let base_size = val.get("base_size").and_then(|v| v.as_f64()).or_else(|| val.get("char_h").and_then(|v| v.as_f64())).unwrap_or(8.0) as f32;
            let smooth = val.get("smooth").and_then(|v| v.as_bool()).unwrap_or(false);
            let glyph_count = val.get("glyphs").and_then(|v| v.as_array()).map(|a| a.len())
                .or_else(|| val.get("chars").and_then(|v| v.as_str()).map(|s| s.chars().count())).unwrap_or(0);
            out.push(FontListEntry { name: name.to_string(), base_size, smooth, glyph_count });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn collect_font_names(project_root: &Path) -> Vec<String> {
    let mut names = vec![DEFAULT_FONT_NAME.to_string()];
    for f in list_project_fonts(project_root) { names.push(f.name); }
    names
}

/// Escribe únicamente en `<project_root>/fonts/<nombre>.png` + `.json`.
pub fn save_baked_font(project_root: &Path, raw_name: &str, atlas: &BakedFontAtlas) -> Result<String, String> {
    let clean = sanitize_font_name(raw_name);
    let dir = project_root.join("fonts");
    fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear fonts/: {}", e))?;
    let png_path = dir.join(format!("{}.png", clean));
    let json_path = dir.join(format!("{}.json", clean));
    let img = RgbaImage::from_raw(atlas.width, atlas.height, atlas.rgba.clone())
        .ok_or_else(|| "Buffer RGBA inválido al guardar atlas de fuente".to_string())?;
    img.save_with_format(&png_path, ImageFormat::Png).map_err(|e| format!("Error guardando '{}': {}", png_path.display(), e))?;
    fs::write(&json_path, &atlas.meta_json).map_err(|e| format!("Error guardando '{}': {}", json_path.display(), e))?;
    Ok(clean)
}

pub fn delete_project_font(project_root: &Path, name: &str) -> Result<(), String> {
    let clean = name.trim();
    if clean.is_empty() || clean.eq_ignore_ascii_case(DEFAULT_FONT_NAME) || clean.contains("..") || clean.contains('/') || clean.contains('\\') {
        return Err("No se puede eliminar esta fuente".to_string());
    }
    let dir = project_root.join("fonts");
    for ext in ["png", "json"] {
        let p = dir.join(format!("{}.{}", clean, ext));
        if p.is_file() { fs::remove_file(&p).map_err(|e| format!("Error borrando '{}': {}", p.display(), e))?; }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work_session::WorkSession;

    #[test]
    fn bakes_embedded_ttf_to_work_dir_without_touching_saved_path_and_loads_in_player() {
        let defs = eframe::egui::FontDefinitions::default();
        let font_bytes = defs.font_data.values().next().expect("egui trae fuente TTF embebida").font.as_ref();

        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let saved_dir = std::env::temp_dir().join(format!("rusti_font_saved_{}", nanos));
        fs::create_dir_all(saved_dir.join("objects")).unwrap();
        fs::write(saved_dir.join("project.rusti.json"), r#"{"format":"rusti-project","name":"FontTest","objectsOrder":[],"settings":{"stageWidth":640,"stageHeight":360}}"#).unwrap();

        let mut ws = WorkSession::open_saved(&saved_dir).unwrap();
        let atlas = bake_ttf_to_atlas(font_bytes, &FontBakeOptions { name: "mi_fuente".into(), size_px: 24.0, smooth: true }).unwrap();
        assert!(atlas.width >= 256 && atlas.height >= 16);
        assert!(atlas.glyph_count >= 95 + 16);
        let saved_name = save_baked_font(&ws.work_dir, "mi_fuente", &atlas).unwrap();
        assert_eq!(saved_name, "mi_fuente");
        assert!(ws.work_dir.join("fonts/mi_fuente.png").is_file());
        assert!(ws.work_dir.join("fonts/mi_fuente.json").is_file());
        assert!(!saved_dir.join("fonts").exists(), "saved_path no debe tocarse antes de Guardar");

        let proj = rusti_player::RustiProject::load_from_folder(&ws.work_dir).unwrap();
        let loaded = rusti_player::load_custom_font(&proj.root_path, "mi_fuente").expect("player carga fuente horneada");
        assert_eq!(loaded.smooth, Some(true));
        assert!(loaded.proportional.as_ref().is_some_and(|p| p.contains_key(&'ñ') && p.contains_key(&'¡') && p.contains_key(&'A')));
        assert_eq!(collect_font_names(&ws.work_dir), vec!["default", "mi_fuente"]);

        let (pw, ph, prgba) = render_font_preview_image(font_bytes, 24.0, false, "¡Hola Rusti!").unwrap();
        assert!(pw > 40 && ph > 20 && prgba.len() == pw * ph * 4);
        assert!(prgba.chunks_exact(4).any(|px| px[3] == 255));

        delete_project_font(&ws.work_dir, "mi_fuente").unwrap();
        assert!(list_project_fonts(&ws.work_dir).is_empty());
        assert!(delete_project_font(&ws.work_dir, "default").is_err());

        ws.cleanup();
        let _ = fs::remove_dir_all(&saved_dir);
    }
}

