use crate::costume_svg::{extract_attr, fill_polys, parse_numbers, parse_path_d, parse_translate, Poly};
use std::fs;
use std::path::Path;

pub const SVG_RASTER_SCALE: f32 = 4.0;
pub const SVG_MAX_TEXTURE_DIM: usize = 2048;

/// Normalizes an optional SVG raster scale to `1..=8`, defaulting `None` to `4x`.
#[inline]
pub fn effective_svg_scale(svg_scale: Option<u8>) -> u8 {
    svg_scale.unwrap_or(4).clamp(1, 8)
}

#[derive(Debug, Clone)]
pub struct RasterImage {
    pub width: usize,
    pub height: usize,
    /// Straight RGBA bytes (len = width * height * 4)
    pub rgba: Vec<u8>,
}

impl RasterImage {
    pub fn fallback_lofi(width: usize, height: usize, color: [u8; 4]) -> Self {
        let mut rgba = vec![0u8; width * height * 4];
        let (cx, cy) = (width as f32 * 0.5, height as f32 * 0.5);
        let r = (width.min(height) as f32 * 0.42).max(2.0);
        for y in 0..height {
            for x in 0..width {
                let dist = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                if dist <= r {
                    let i = (y * width + x) * 4;
                    let c = if dist >= r - 2.0 { [235, 245, 238, 220] } else { color };
                    rgba[i..i + 4].copy_from_slice(&c);
                }
            }
        }
        Self { width, height, rgba }
    }
}

pub fn load_costume_image(path: &Path, data_format: &str) -> RasterImage {
    load_costume_image_scaled(path, data_format, None)
}

pub fn load_costume_image_scaled(path: &Path, data_format: &str, svg_scale: Option<u8>) -> RasterImage {
    if data_format.eq_ignore_ascii_case("svg") {
        if let Ok(svg_text) = fs::read_to_string(path) {
            let scale = effective_svg_scale(svg_scale);
            if let Some(img) = rasterize_svg_scaled(&svg_text, scale, SVG_MAX_TEXTURE_DIM) {
                return img;
            }
        }
        return RasterImage::fallback_lofi(64, 64, [92, 141, 118, 255]);
    }
    if let Ok(bytes) = fs::read(path) {
        if let Ok(decoded) = image::load_from_memory(&bytes) {
            let rgba_img = decoded.to_rgba8();
            let (width, height) = (rgba_img.width() as usize, rgba_img.height() as usize);
            return RasterImage { width, height, rgba: rgba_img.into_raw() };
        }
    }
    RasterImage::fallback_lofi(64, 64, [92, 141, 118, 255])
}

pub fn parse_hex_color(s: &str) -> Option<[u8; 4]> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("none") || s.eq_ignore_ascii_case("transparent") {
        return None;
    }
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 3 {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            return Some([r, g, b, 255]);
        }
        if hex.len() == 6 || hex.len() == 8 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = if hex.len() == 8 { u8::from_str_radix(&hex[6..8], 16).ok()? } else { 255 };
            return Some([r, g, b, a]);
        }
    }
    match s.to_lowercase().as_str() {
        "white" => Some([255, 255, 255, 255]),
        "black" => Some([0, 0, 0, 255]),
        "red" => Some([235, 70, 70, 255]),
        "green" => Some([92, 168, 118, 255]),
        "blue" => Some([78, 125, 198, 255]),
        "yellow" => Some([255, 217, 131, 255]),
        _ => None,
    }
}

fn parse_svg_viewbox(svg: &str) -> Option<(f32, f32, f32, f32)> {
    let svg_start = svg.find("<svg")?;
    let svg_tag_end = svg[svg_start..].find('>')? + svg_start;
    let svg_tag = &svg[svg_start..=svg_tag_end];
    let (mut vb_x, mut vb_y) = (0.0f32, 0.0f32);
    let mut vb_w = extract_attr(svg_tag, "width").and_then(|s| parse_numbers(&s).first().copied()).unwrap_or(64.0);
    let mut vb_h = extract_attr(svg_tag, "height").and_then(|s| parse_numbers(&s).first().copied()).unwrap_or(64.0);
    if let Some(vb) = extract_attr(svg_tag, "viewBox") {
        let nums = parse_numbers(&vb);
        if nums.len() >= 4 {
            (vb_x, vb_y, vb_w, vb_h) = (nums[0], nums[1], nums[2], nums[3]);
        }
    }
    if vb_w <= 0.1 || vb_h <= 0.1 { None } else { Some((vb_x, vb_y, vb_w, vb_h)) }
}

/// Rasteriza un SVG directamente a `scale` (1x..=8x) de su tamaño lógico con techo `max_dim`.
pub fn rasterize_svg_scaled(svg: &str, scale: u8, max_dim: usize) -> Option<RasterImage> {
    let (vb_x, vb_y, vb_w, vb_h) = parse_svg_viewbox(svg)?;
    let cap = max_dim.max(16) as f32;
    let s = scale.clamp(1, 8) as f32;
    let (raw_w, raw_h) = (vb_w * s, vb_h * s);
    let max_side = raw_w.max(raw_h);
    let k = if max_side > cap { cap / max_side } else { 1.0 };
    let out_w = (raw_w * k).round().clamp(16.0, cap) as usize;
    let out_h = (raw_h * k).round().clamp(16.0, cap) as usize;
    Some(render_svg_buffer(svg, out_w, out_h, vb_x, vb_y, vb_w, vb_h))
}

/// Rasteriza un SVG directamente a `4x` de su tamaño lógico (techo `max_dim`).
pub fn rasterize_svg_4x(svg: &str, max_dim: usize) -> Option<RasterImage> {
    rasterize_svg_scaled(svg, SVG_RASTER_SCALE as u8, max_dim)
}

/// Rasteriza un SVG ajustando su lado mayor a `max_dim` directamente (sin downsample).
pub fn rasterize_svg(svg: &str, max_dim: usize) -> Option<RasterImage> {
    let (vb_x, vb_y, vb_w, vb_h) = parse_svg_viewbox(svg)?;
    let aspect = vb_w / vb_h;
    let max_d = max_dim.max(16);
    let (out_w, out_h) = if aspect >= 1.0 {
        (max_d, ((max_d as f32 / aspect).round() as usize).max(16))
    } else {
        (((max_d as f32 * aspect).round() as usize).max(16), max_d)
    };
    Some(render_svg_buffer(svg, out_w, out_h, vb_x, vb_y, vb_w, vb_h))
}

fn render_svg_buffer(
    svg: &str,
    out_w: usize,
    out_h: usize,
    vb_x: f32,
    vb_y: f32,
    vb_w: f32,
    vb_h: f32,
) -> RasterImage {
    let (sx, sy) = (out_w as f32 / vb_w, out_h as f32 / vb_h);
    let mut buf = vec![0u8; out_w * out_h * 4];
    let mut tx_stack: Vec<(f32, f32)> = vec![(0.0, 0.0)];
    let mut pos = 0;

    while let Some(rel) = svg[pos..].find('<') {
        let start = pos + rel;
        let Some(end_rel) = svg[start..].find('>') else { break };
        let end = start + end_rel;
        let tag = &svg[start..=end];
        pos = end + 1;

        if tag.starts_with("<!--") || tag.starts_with("<?") { continue; }
        if tag.starts_with("</g") {
            if tx_stack.len() > 1 { tx_stack.pop(); }
            continue;
        }
        if tag.starts_with("<g") {
            let (ptx, pty) = tx_stack.last().copied().unwrap_or((0.0, 0.0));
            let (ntx, nty) = extract_attr(tag, "transform").map(|t| parse_translate(&t)).unwrap_or((0.0, 0.0));
            if !tag.ends_with("/>") { tx_stack.push((ptx + ntx, pty + nty)); }
            continue;
        }

        let (ptx, pty) = tx_stack.last().copied().unwrap_or((0.0, 0.0));
        let (ltx, lty) = extract_attr(tag, "transform").map(|t| parse_translate(&t)).unwrap_or((0.0, 0.0));
        let (tx, ty) = (ptx + ltx, pty + lty);
        let Some(color) = extract_attr(tag, "fill").as_deref().and_then(parse_hex_color) else { continue };

        if tag.starts_with("<path") {
            if let Some(d) = extract_attr(tag, "d") {
                let polys = parse_path_d(&d, tx, ty);
                fill_polys(&mut buf, out_w, out_h, &polys, color, sx, sy, vb_x, vb_y);
            }
        } else if tag.starts_with("<circle") || tag.starts_with("<ellipse") {
            let cx = extract_attr(tag, "cx").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0) + tx;
            let cy = extract_attr(tag, "cy").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0) + ty;
            let (rx, ry) = if tag.starts_with("<circle") {
                let r = extract_attr(tag, "r").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                (r, r)
            } else {
                (
                    extract_attr(tag, "rx").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0),
                    extract_attr(tag, "ry").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0),
                )
            };
            let pts: Vec<(f32, f32)> = (0..32)
                .map(|k| {
                    let a = (k as f32 / 32.0) * std::f32::consts::TAU;
                    (cx + a.cos() * rx, cy + a.sin() * ry)
                })
                .collect();
            fill_polys(&mut buf, out_w, out_h, &[Poly { points: pts }], color, sx, sy, vb_x, vb_y);
        } else if tag.starts_with("<rect") {
            let rx = extract_attr(tag, "x").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0) + tx;
            let ry = extract_attr(tag, "y").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0) + ty;
            let rw = extract_attr(tag, "width").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
            let rh = extract_attr(tag, "height").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
            let pts = vec![(rx, ry), (rx + rw, ry), (rx + rw, ry + rh), (rx, ry + rh)];
            fill_polys(&mut buf, out_w, out_h, &[Poly { points: pts }], color, sx, sy, vb_x, vb_y);
        }
    }

    RasterImage { width: out_w, height: out_h, rgba: buf }
}
