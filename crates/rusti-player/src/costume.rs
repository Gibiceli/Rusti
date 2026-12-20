use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct RasterImage {
    pub width: usize,
    pub height: usize,
    /// Premultiplied-compatible straight RGBA bytes (len = width * height * 4)
    pub rgba: Vec<u8>,
}

impl RasterImage {
    pub fn fallback_lofi(width: usize, height: usize, color: [u8; 4]) -> Self {
        let mut rgba = vec![0u8; width * height * 4];
        let cx = width as f32 * 0.5;
        let cy = height as f32 * 0.5;
        let r = (width.min(height) as f32 * 0.42).max(2.0);
        for y in 0..height {
            for x in 0..width {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist <= r {
                    let i = (y * width + x) * 4;
                    let border = dist >= r - 2.0;
                    if border {
                        rgba[i] = 235;
                        rgba[i + 1] = 245;
                        rgba[i + 2] = 238;
                        rgba[i + 3] = 220;
                    } else {
                        rgba[i] = color[0];
                        rgba[i + 1] = color[1];
                        rgba[i + 2] = color[2];
                        rgba[i + 3] = color[3];
                    }
                }
            }
        }
        Self { width, height, rgba }
    }
}

pub fn load_costume_image(path: &Path, data_format: &str) -> RasterImage {
    let fmt = data_format.to_lowercase();
    if fmt == "svg" {
        if let Ok(svg_text) = fs::read_to_string(path) {
            if let Some(img) = rasterize_svg(&svg_text, 128) {
                return img;
            }
        }
        return RasterImage::fallback_lofi(64, 64, [92, 141, 118, 255]);
    }

    if let Ok(bytes) = fs::read(path) {
        if let Ok(decoded) = image::load_from_memory(&bytes) {
            let rgba_img = decoded.to_rgba8();
            let width = rgba_img.width() as usize;
            let height = rgba_img.height() as usize;
            return RasterImage {
                width,
                height,
                rgba: rgba_img.into_raw(),
            };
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
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some([r, g, b, 255]);
        }
        if hex.len() == 8 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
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

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{}=\"", name);
    let mut start_search = 0;
    while let Some(rel) = tag[start_search..].find(&needle) {
        let pos = start_search + rel;
        let prev = if pos > 0 {
            tag.as_bytes()[pos - 1]
        } else {
            b' '
        };
        if prev.is_ascii_whitespace() || prev == b'<' || prev == b'/' {
            let val_start = pos + needle.len();
            if let Some(end_rel) = tag[val_start..].find('"') {
                return Some(tag[val_start..val_start + end_rel].to_string());
            }
            return None;
        }
        start_search = pos + needle.len();
    }
    None
}

fn parse_numbers(s: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_digit() || b == b'-' || b == b'+' || b == b'.' {
            let start = i;
            i += 1;
            let mut seen_dot = b == b'.';
            while i < bytes.len() {
                let c = bytes[i];
                if c.is_ascii_digit() {
                    i += 1;
                } else if c == b'.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else if (c == b'e' || c == b'E') && i + 1 < bytes.len() {
                    i += 1;
                    if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            if let Ok(v) = s[start..i].parse::<f32>() {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn parse_translate(transform: &str) -> (f32, f32) {
    if let Some(idx) = transform.find("translate(") {
        let rest = &transform[idx + 10..];
        if let Some(end) = rest.find(')') {
            let nums = parse_numbers(&rest[..end]);
            let tx = nums.first().copied().unwrap_or(0.0);
            let ty = nums.get(1).copied().unwrap_or(0.0);
            return (tx, ty);
        }
    }
    (0.0, 0.0)
}

#[derive(Debug, Clone)]
struct Poly {
    points: Vec<(f32, f32)>,
}

fn flatten_cubic(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    steps: usize,
    out: &mut Vec<(f32, f32)>,
) {
    for s in 1..=steps {
        let t = s as f32 / steps as f32;
        let u = 1.0 - t;
        let uu = u * u;
        let tt = t * t;
        let x = uu * u * p0.0 + 3.0 * uu * t * p1.0 + 3.0 * u * tt * p2.0 + tt * t * p3.0;
        let y = uu * u * p0.1 + 3.0 * uu * t * p1.1 + 3.0 * u * tt * p2.1 + tt * t * p3.1;
        out.push((x, y));
    }
}

fn flatten_quad(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    steps: usize,
    out: &mut Vec<(f32, f32)>,
) {
    for s in 1..=steps {
        let t = s as f32 / steps as f32;
        let u = 1.0 - t;
        let x = u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0;
        let y = u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1;
        out.push((x, y));
    }
}

fn parse_path_d(d: &str, tx: f32, ty: f32) -> Vec<Poly> {
    let mut polys: Vec<Poly> = Vec::new();
    let mut current: Vec<(f32, f32)> = Vec::new();
    let bytes = d.as_bytes();
    let mut i = 0;
    let mut cmd = b'M';
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    let mut sx = 0.0f32;
    let mut sy = 0.0f32;

    let read_num = |i: &mut usize| -> Option<f32> {
        while *i < bytes.len()
            && (bytes[*i].is_ascii_whitespace() || bytes[*i] == b',')
        {
            *i += 1;
        }
        if *i >= bytes.len() {
            return None;
        }
        let b = bytes[*i];
        if !(b.is_ascii_digit() || b == b'-' || b == b'+' || b == b'.') {
            return None;
        }
        let start = *i;
        *i += 1;
        let mut seen_dot = b == b'.';
        while *i < bytes.len() {
            let c = bytes[*i];
            if c.is_ascii_digit() {
                *i += 1;
            } else if c == b'.' && !seen_dot {
                seen_dot = true;
                *i += 1;
            } else if (c == b'e' || c == b'E') && *i + 1 < bytes.len() {
                *i += 1;
                if *i < bytes.len() && (bytes[*i] == b'-' || bytes[*i] == b'+') {
                    *i += 1;
                }
            } else {
                break;
            }
        }
        d[start..*i].parse::<f32>().ok()
    };

    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i].is_ascii_alphabetic() {
            cmd = bytes[i];
            i += 1;
        }

        match cmd {
            b'M' | b'm' => {
                if !current.is_empty() {
                    polys.push(Poly { points: std::mem::take(&mut current) });
                }
                let (Some(x), Some(y)) = (read_num(&mut i), read_num(&mut i)) else {
                    break;
                };
                if cmd == b'm' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                sx = cx;
                sy = cy;
                current.push((cx + tx, cy + ty));
                cmd = if cmd == b'm' { b'l' } else { b'L' };
            }
            b'L' | b'l' => {
                let (Some(x), Some(y)) = (read_num(&mut i), read_num(&mut i)) else {
                    break;
                };
                if cmd == b'l' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                current.push((cx + tx, cy + ty));
            }
            b'H' | b'h' => {
                let Some(x) = read_num(&mut i) else { break };
                if cmd == b'h' {
                    cx += x;
                } else {
                    cx = x;
                }
                current.push((cx + tx, cy + ty));
            }
            b'V' | b'v' => {
                let Some(y) = read_num(&mut i) else { break };
                if cmd == b'v' {
                    cy += y;
                } else {
                    cy = y;
                }
                current.push((cx + tx, cy + ty));
            }
            b'C' | b'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                ) else {
                    break;
                };
                let (p1, p2, p3) = if cmd == b'c' {
                    ((cx + x1, cy + y1), (cx + x2, cy + y2), (cx + x, cy + y))
                } else {
                    ((x1, y1), (x2, y2), (x, y))
                };
                let mut tmp = Vec::new();
                flatten_cubic((cx, cy), p1, p2, p3, 12, &mut tmp);
                for (px, py) in tmp {
                    current.push((px + tx, py + ty));
                }
                cx = p3.0;
                cy = p3.1;
            }
            b'Q' | b'q' => {
                let (Some(x1), Some(y1), Some(x), Some(y)) = (
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                ) else {
                    break;
                };
                let (p1, p2) = if cmd == b'q' {
                    ((cx + x1, cy + y1), (cx + x, cy + y))
                } else {
                    ((x1, y1), (x, y))
                };
                let mut tmp = Vec::new();
                flatten_quad((cx, cy), p1, p2, 10, &mut tmp);
                for (px, py) in tmp {
                    current.push((px + tx, py + ty));
                }
                cx = p2.0;
                cy = p2.1;
            }
            b'Z' | b'z' => {
                cx = sx;
                cy = sy;
                if !current.is_empty() {
                    polys.push(Poly { points: std::mem::take(&mut current) });
                }
            }
            _ => {
                // Skip unknown command args safely
                if read_num(&mut i).is_none() {
                    i += 1;
                }
            }
        }
    }

    if !current.is_empty() {
        polys.push(Poly { points: current });
    }
    polys
}

fn fill_polys(
    buf: &mut [u8],
    bw: usize,
    bh: usize,
    polys: &[Poly],
    color: [u8; 4],
    scale_x: f32,
    scale_y: f32,
    vb_x: f32,
    vb_y: f32,
) {
    if polys.is_empty() || color[3] == 0 {
        return;
    }

    let mut min_y = bh as f32;
    let mut max_y = 0.0f32;
    let scaled_polys: Vec<Vec<(f32, f32)>> = polys
        .iter()
        .filter(|p| p.points.len() >= 3)
        .map(|p| {
            p.points
                .iter()
                .map(|&(px, py)| {
                    let sx = (px - vb_x) * scale_x;
                    let sy = (py - vb_y) * scale_y;
                    if sy < min_y {
                        min_y = sy;
                    }
                    if sy > max_y {
                        max_y = sy;
                    }
                    (sx, sy)
                })
                .collect()
        })
        .collect();

    if scaled_polys.is_empty() {
        return;
    }

    let y0 = (min_y.floor().max(0.0)) as usize;
    let y1 = (max_y.ceil().min(bh as f32 - 1.0)) as usize;
    let mut intersections: Vec<(f32, i32)> = Vec::new();
    let src_a = color[3] as f32 / 255.0;

    for y in y0..=y1 {
        let sy = y as f32 + 0.5;
        intersections.clear();
        for poly in &scaled_polys {
            let n = poly.len();
            for j in 0..n {
                let (x1, y1p) = poly[j];
                let (x2, y2p) = poly[(j + 1) % n];
                if (y1p <= sy && y2p > sy) || (y2p <= sy && y1p > sy) {
                    let t = (sy - y1p) / (y2p - y1p);
                    let ix = x1 + t * (x2 - x1);
                    let dir = if y2p > y1p { 1 } else { -1 };
                    intersections.push((ix, dir));
                }
            }
        }
        if intersections.len() < 2 {
            continue;
        }
        intersections.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

        let mut winding = 0i32;
        for idx in 0..intersections.len() - 1 {
            winding += intersections[idx].1;
            if winding != 0 {
                let x_start = intersections[idx].0.floor().max(0.0) as usize;
                let x_end = intersections[idx + 1].0.ceil().min(bw as f32) as usize;
                for x in x_start..x_end {
                    let off = (y * bw + x) * 4;
                    let dst_a = buf[off + 3] as f32 / 255.0;
                    let out_a = src_a + dst_a * (1.0 - src_a);
                    if out_a > 0.001 {
                        for c in 0..3 {
                            let src_c = color[c] as f32;
                            let dst_c = buf[off + c] as f32;
                            buf[off + c] = ((src_c * src_a + dst_c * dst_a * (1.0 - src_a)) / out_a)
                                .clamp(0.0, 255.0) as u8;
                        }
                        buf[off + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
}

pub fn rasterize_svg(svg: &str, max_dim: usize) -> Option<RasterImage> {
    // Parse root <svg ...>
    let svg_start = svg.find("<svg")?;
    let svg_tag_end = svg[svg_start..].find('>')? + svg_start;
    let svg_tag = &svg[svg_start..=svg_tag_end];

    let mut vb_x = 0.0f32;
    let mut vb_y = 0.0f32;
    let mut vb_w = extract_attr(svg_tag, "width")
        .and_then(|s| parse_numbers(&s).first().copied())
        .unwrap_or(64.0);
    let mut vb_h = extract_attr(svg_tag, "height")
        .and_then(|s| parse_numbers(&s).first().copied())
        .unwrap_or(64.0);

    if let Some(vb) = extract_attr(svg_tag, "viewBox") {
        let nums = parse_numbers(&vb);
        if nums.len() >= 4 {
            vb_x = nums[0];
            vb_y = nums[1];
            vb_w = nums[2];
            vb_h = nums[3];
        }
    }

    if vb_w <= 0.1 || vb_h <= 0.1 {
        return None;
    }

    let aspect = vb_w / vb_h;
    let (out_w, out_h) = if aspect >= 1.0 {
        (max_dim, ((max_dim as f32 / aspect).round() as usize).max(16))
    } else {
        (((max_dim as f32 * aspect).round() as usize).max(16), max_dim)
    };

    // 2x supersampling for smooth anti-aliased edges
    let ss = 2usize;
    let bw = out_w * ss;
    let bh = out_h * ss;
    let sx = bw as f32 / vb_w;
    let sy = bh as f32 / vb_h;
    let mut hi_buf = vec![0u8; bw * bh * 4];

    // Walk XML tags tracking nested <g transform="translate(...)">
    let mut tx_stack: Vec<(f32, f32)> = vec![(0.0, 0.0)];
    let mut pos = 0;
    while let Some(rel) = svg[pos..].find('<') {
        let start = pos + rel;
        let Some(end_rel) = svg[start..].find('>') else {
            break;
        };
        let end = start + end_rel;
        let tag = &svg[start..=end];
        pos = end + 1;

        if tag.starts_with("<!--") || tag.starts_with("<?") {
            continue;
        }
        if tag.starts_with("</g") {
            if tx_stack.len() > 1 {
                tx_stack.pop();
            }
            continue;
        }
        if tag.starts_with("<g") {
            let (ptx, pty) = tx_stack.last().copied().unwrap_or((0.0, 0.0));
            let (ntx, nty) = extract_attr(tag, "transform")
                .map(|t| parse_translate(&t))
                .unwrap_or((0.0, 0.0));
            if !tag.ends_with("/>") {
                tx_stack.push((ptx + ntx, pty + nty));
            }
            continue;
        }

        let (ptx, pty) = tx_stack.last().copied().unwrap_or((0.0, 0.0));
        let (ltx, lty) = extract_attr(tag, "transform")
            .map(|t| parse_translate(&t))
            .unwrap_or((0.0, 0.0));
        let tx = ptx + ltx;
        let ty = pty + lty;

        let fill_color = extract_attr(tag, "fill")
            .as_deref()
            .and_then(parse_hex_color);

        if tag.starts_with("<path") {
            if let (Some(color), Some(d)) = (fill_color, extract_attr(tag, "d")) {
                let polys = parse_path_d(&d, tx, ty);
                fill_polys(&mut hi_buf, bw, bh, &polys, color, sx, sy, vb_x, vb_y);
            }
        } else if tag.starts_with("<circle") {
            if let Some(color) = fill_color {
                let cx = extract_attr(tag, "cx")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0)
                    + tx;
                let cy = extract_attr(tag, "cy")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0)
                    + ty;
                let r = extract_attr(tag, "r")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0);
                let mut pts = Vec::with_capacity(32);
                for k in 0..32 {
                    let a = (k as f32 / 32.0) * std::f32::consts::TAU;
                    pts.push((cx + a.cos() * r, cy + a.sin() * r));
                }
                fill_polys(
                    &mut hi_buf,
                    bw,
                    bh,
                    &[Poly { points: pts }],
                    color,
                    sx,
                    sy,
                    vb_x,
                    vb_y,
                );
            }
        } else if tag.starts_with("<ellipse") {
            if let Some(color) = fill_color {
                let cx = extract_attr(tag, "cx")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0)
                    + tx;
                let cy = extract_attr(tag, "cy")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0)
                    + ty;
                let rx = extract_attr(tag, "rx")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0);
                let ry = extract_attr(tag, "ry")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0);
                let mut pts = Vec::with_capacity(32);
                for k in 0..32 {
                    let a = (k as f32 / 32.0) * std::f32::consts::TAU;
                    pts.push((cx + a.cos() * rx, cy + a.sin() * ry));
                }
                fill_polys(
                    &mut hi_buf,
                    bw,
                    bh,
                    &[Poly { points: pts }],
                    color,
                    sx,
                    sy,
                    vb_x,
                    vb_y,
                );
            }
        } else if tag.starts_with("<rect") {
            if let Some(color) = fill_color {
                let rx = extract_attr(tag, "x")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0)
                    + tx;
                let ry = extract_attr(tag, "y")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0)
                    + ty;
                let rw = extract_attr(tag, "width")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0);
                let rh = extract_attr(tag, "height")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0);
                let pts = vec![(rx, ry), (rx + rw, ry), (rx + rw, ry + rh), (rx, ry + rh)];
                fill_polys(
                    &mut hi_buf,
                    bw,
                    bh,
                    &[Poly { points: pts }],
                    color,
                    sx,
                    sy,
                    vb_x,
                    vb_y,
                );
            }
        }
    }

    // Downsample 2x -> 1x
    let mut out = vec![0u8; out_w * out_h * 4];
    for y in 0..out_h {
        for x in 0..out_w {
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            let mut a = 0.0f32;
            for dy in 0..ss {
                for dx in 0..ss {
                    let off = ((y * ss + dy) * bw + (x * ss + dx)) * 4;
                    let pa = hi_buf[off + 3] as f32;
                    r += hi_buf[off] as f32 * pa;
                    g += hi_buf[off + 1] as f32 * pa;
                    b += hi_buf[off + 2] as f32 * pa;
                    a += pa;
                }
            }
            let out_off = (y * out_w + x) * 4;
            if a > 0.0 {
                out[out_off] = (r / a).clamp(0.0, 255.0) as u8;
                out[out_off + 1] = (g / a).clamp(0.0, 255.0) as u8;
                out[out_off + 2] = (b / a).clamp(0.0, 255.0) as u8;
                out[out_off + 3] = (a / (ss * ss) as f32).clamp(0.0, 255.0) as u8;
            }
        }
    }

    Some(RasterImage {
        width: out_w,
        height: out_h,
        rgba: out,
    })
}

