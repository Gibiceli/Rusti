use crate::project::CostumeRef;
use std::fs;
use std::path::Path;

fn extract_svg_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{}=\"", name);
    let mut start = 0;
    while let Some(rel) = tag[start..].find(&needle) {
        let pos = start + rel;
        let prev = if pos > 0 { tag.as_bytes()[pos - 1] } else { b' ' };
        if prev.is_ascii_whitespace() || prev == b'<' || prev == b'/' {
            let vstart = pos + needle.len();
            let end_rel = tag[vstart..].find('"')?;
            return Some(tag[vstart..vstart + end_rel].to_string());
        }
        start = pos + needle.len();
    }
    None
}

fn parse_svg_nums(s: &str) -> Vec<f32> {
    s.split(|c: char| c.is_ascii_whitespace() || c == ',' || c == 'p' || c == 'x')
        .filter(|tok| !tok.is_empty())
        .filter_map(|tok| tok.parse::<f32>().ok())
        .collect()
}

/// Probes the exact logical size `(width, height)` of an SVG or bitmap costume in world pixels (`size = 100%`).
pub fn probe_costume_logical_size(
    path: &Path,
    data_format: &str,
    bitmap_resolution: f32,
) -> Option<(f32, f32)> {
    if !path.is_file() {
        return None;
    }
    if data_format.eq_ignore_ascii_case("svg") {
        let raw = fs::read_to_string(path).ok()?;
        let start = raw.find("<svg")?;
        let end = raw[start..].find('>')? + start;
        let tag = &raw[start..=end];
        if let Some(vb) = extract_svg_attr(tag, "viewBox") {
            let nums = parse_svg_nums(&vb);
            if nums.len() >= 4 && nums[2] > 0.1 && nums[3] > 0.1 {
                return Some((nums[2], nums[3]));
            }
        }
        let w = extract_svg_attr(tag, "width").and_then(|s| parse_svg_nums(&s).first().copied());
        let h = extract_svg_attr(tag, "height").and_then(|s| parse_svg_nums(&s).first().copied());
        if let (Some(w), Some(h)) = (w, h) {
            if w > 0.1 && h > 0.1 {
                return Some((w, h));
            }
        }
        return None;
    }
    let (pw, ph) = image::image_dimensions(path).ok()?;
    let res = bitmap_resolution.max(0.5);
    Some(((pw as f32 / res).max(1.0), (ph as f32 / res).max(1.0)))
}

/// Métricas precalculadas por disfraz `[template_idx][costume_idx]` para acceso O(1) al renderizar.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CostumeMetrics {
    pub world_w: f32,
    pub world_h: f32,
    pub tex_w: f32,
    pub tex_h: f32,
    pub pivot_x: f32,
    pub pivot_y: f32,
    pub has_texture: bool,
    pub has_nine_slice: bool,
}

impl CostumeMetrics {
    pub fn from_costume(cref: &CostumeRef, tex_size: Option<(f32, f32)>, has_texture: bool) -> Self {
        let (world_w, world_h, pivot_x, pivot_y) = costume_world_metrics(cref, tex_size);
        let (tex_w, tex_h) = tex_size.unwrap_or((world_w, world_h));
        Self {
            world_w,
            world_h,
            tex_w: tex_w.max(1.0),
            tex_h: tex_h.max(1.0),
            pivot_x,
            pivot_y,
            has_texture,
            has_nine_slice: cref.nine_slice.is_some(),
        }
    }
}

/// Returns `(world_w, world_h, pivot_x, pivot_y)` in unscaled (`size = 100%`) world coordinates.
pub fn costume_world_metrics(cref: &CostumeRef, tex_size: Option<(f32, f32)>) -> (f32, f32, f32, f32) {
    let res = cref.bitmap_resolution.max(0.5);
    let (world_w, world_h) = if let Some((lw, lh)) = cref.logical_size {
        (lw.max(1.0), lh.max(1.0))
    } else if cref.data_format.eq_ignore_ascii_case("svg") && cref.rotation_center_x > 0.0 && cref.rotation_center_y > 0.0 {
        ((cref.rotation_center_x * 2.0).max(1.0), (cref.rotation_center_y * 2.0).max(1.0))
    } else if let Some((tw, th)) = tex_size {
        ((tw / res).max(1.0), (th / res).max(1.0))
    } else {
        (64.0, 64.0)
    };
    let pivot_x = if cref.has_rotation_center {
        cref.rotation_center_x / if cref.data_format.eq_ignore_ascii_case("svg") { 1.0 } else { res }
    } else {
        world_w * 0.5
    };
    let pivot_y = if cref.has_rotation_center {
        cref.rotation_center_y / if cref.data_format.eq_ignore_ascii_case("svg") { 1.0 } else { res }
    } else {
        world_h * 0.5
    };
    (world_w, world_h, pivot_x, pivot_y)
}

