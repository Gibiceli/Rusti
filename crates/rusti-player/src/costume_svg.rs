#[derive(Debug, Clone)]
pub(crate) struct Poly {
    pub(crate) points: Vec<(f32, f32)>,
}

pub(crate) fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{}=\"", name);
    let mut start_search = 0;
    while let Some(rel) = tag[start_search..].find(&needle) {
        let pos = start_search + rel;
        let prev = if pos > 0 { tag.as_bytes()[pos - 1] } else { b' ' };
        if prev.is_ascii_whitespace() || prev == b'<' || prev == b'/' {
            let val_start = pos + needle.len();
            return tag[val_start..].find('"').map(|e| tag[val_start..val_start + e].to_string());
        }
        start_search = pos + needle.len();
    }
    None
}

pub(crate) fn parse_numbers(s: &str) -> Vec<f32> {
    let (mut out, bytes, mut i) = (Vec::new(), s.as_bytes(), 0);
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

pub(crate) fn parse_translate(transform: &str) -> (f32, f32) {
    if let Some(idx) = transform.find("translate(") {
        let rest = &transform[idx + 10..];
        if let Some(end) = rest.find(')') {
            let nums = parse_numbers(&rest[..end]);
            return (nums.first().copied().unwrap_or(0.0), nums.get(1).copied().unwrap_or(0.0));
        }
    }
    (0.0, 0.0)
}

fn flatten_cubic(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), steps: usize, out: &mut Vec<(f32, f32)>) {
    for s in 1..=steps {
        let t = s as f32 / steps as f32;
        let u = 1.0 - t;
        let (uu, tt) = (u * u, t * t);
        let x = uu * u * p0.0 + 3.0 * uu * t * p1.0 + 3.0 * u * tt * p2.0 + tt * t * p3.0;
        let y = uu * u * p0.1 + 3.0 * uu * t * p1.1 + 3.0 * u * tt * p2.1 + tt * t * p3.1;
        out.push((x, y));
    }
}

fn flatten_quad(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), steps: usize, out: &mut Vec<(f32, f32)>) {
    for s in 1..=steps {
        let t = s as f32 / steps as f32;
        let u = 1.0 - t;
        out.push((u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0, u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1));
    }
}

pub(crate) fn parse_path_d(d: &str, tx: f32, ty: f32) -> Vec<Poly> {
    let (mut polys, mut current) = (Vec::new(), Vec::new());
    let (bytes, mut i, mut cmd) = (d.as_bytes(), 0usize, b'M');
    let (mut cx, mut cy, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);

    let read_num = |i: &mut usize| -> Option<f32> {
        while *i < bytes.len() && (bytes[*i].is_ascii_whitespace() || bytes[*i] == b',') { *i += 1; }
        if *i >= bytes.len() { return None; }
        let b = bytes[*i];
        if !(b.is_ascii_digit() || b == b'-' || b == b'+' || b == b'.') { return None; }
        let start = *i;
        *i += 1;
        let mut seen_dot = b == b'.';
        while *i < bytes.len() {
            let c = bytes[*i];
            if c.is_ascii_digit() { *i += 1; }
            else if c == b'.' && !seen_dot { seen_dot = true; *i += 1; }
            else if (c == b'e' || c == b'E') && *i + 1 < bytes.len() {
                *i += 1;
                if *i < bytes.len() && (bytes[*i] == b'-' || bytes[*i] == b'+') { *i += 1; }
            } else { break; }
        }
        d[start..*i].parse::<f32>().ok()
    };

    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') { i += 1; }
        if i >= bytes.len() { break; }
        if bytes[i].is_ascii_alphabetic() { cmd = bytes[i]; i += 1; }
        match cmd {
            b'M' | b'm' => {
                if !current.is_empty() { polys.push(Poly { points: std::mem::take(&mut current) }); }
                let (Some(x), Some(y)) = (read_num(&mut i), read_num(&mut i)) else { break };
                if cmd == b'm' { cx += x; cy += y; } else { cx = x; cy = y; }
                sx = cx; sy = cy;
                current.push((cx + tx, cy + ty));
                cmd = if cmd == b'm' { b'l' } else { b'L' };
            }
            b'L' | b'l' => {
                let (Some(x), Some(y)) = (read_num(&mut i), read_num(&mut i)) else { break };
                if cmd == b'l' { cx += x; cy += y; } else { cx = x; cy = y; }
                current.push((cx + tx, cy + ty));
            }
            b'H' | b'h' => {
                let Some(x) = read_num(&mut i) else { break };
                if cmd == b'h' { cx += x; } else { cx = x; }
                current.push((cx + tx, cy + ty));
            }
            b'V' | b'v' => {
                let Some(y) = read_num(&mut i) else { break };
                if cmd == b'v' { cy += y; } else { cy = y; }
                current.push((cx + tx, cy + ty));
            }
            b'C' | b'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    read_num(&mut i), read_num(&mut i), read_num(&mut i),
                    read_num(&mut i), read_num(&mut i), read_num(&mut i),
                ) else { break };
                let (p1, p2, p3) = if cmd == b'c' {
                    ((cx + x1, cy + y1), (cx + x2, cy + y2), (cx + x, cy + y))
                } else { ((x1, y1), (x2, y2), (x, y)) };
                let mut tmp = Vec::new();
                flatten_cubic((cx, cy), p1, p2, p3, 12, &mut tmp);
                for (px, py) in tmp { current.push((px + tx, py + ty)); }
                cx = p3.0; cy = p3.1;
            }
            b'Q' | b'q' => {
                let (Some(x1), Some(y1), Some(x), Some(y)) = (
                    read_num(&mut i), read_num(&mut i), read_num(&mut i), read_num(&mut i),
                ) else { break };
                let (p1, p2) = if cmd == b'q' { ((cx + x1, cy + y1), (cx + x, cy + y)) } else { ((x1, y1), (x, y)) };
                let mut tmp = Vec::new();
                flatten_quad((cx, cy), p1, p2, 10, &mut tmp);
                for (px, py) in tmp { current.push((px + tx, py + ty)); }
                cx = p2.0; cy = p2.1;
            }
            b'Z' | b'z' => {
                cx = sx; cy = sy;
                if !current.is_empty() { polys.push(Poly { points: std::mem::take(&mut current) }); }
            }
            _ => { if read_num(&mut i).is_none() { i += 1; } }
        }
    }
    if !current.is_empty() { polys.push(Poly { points: current }); }
    polys
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_polys(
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
    let (mut min_y, mut max_y) = (bh as f32, 0.0f32);
    let scaled_polys: Vec<Vec<(f32, f32)>> = polys
        .iter()
        .filter(|p| p.points.len() >= 3)
        .map(|p| {
            p.points
                .iter()
                .map(|&(px, py)| {
                    let (sx, sy) = ((px - vb_x) * scale_x, (py - vb_y) * scale_y);
                    min_y = min_y.min(sy);
                    max_y = max_y.max(sy);
                    (sx, sy)
                })
                .collect()
        })
        .collect();
    if scaled_polys.is_empty() {
        return;
    }
    let (y0, y1) = (min_y.floor().max(0.0) as usize, max_y.ceil().min(bh as f32 - 1.0) as usize);
    let mut intersections: Vec<(f32, i32)> = Vec::new();
    let src_a = color[3] as f32 / 255.0;
    for y in y0..=y1 {
        let sy = y as f32 + 0.5;
        intersections.clear();
        for poly in &scaled_polys {
            let n = poly.len();
            for j in 0..n {
                let ((x1, y1p), (x2, y2p)) = (poly[j], poly[(j + 1) % n]);
                if (y1p <= sy && y2p > sy) || (y2p <= sy && y1p > sy) {
                    let t = (sy - y1p) / (y2p - y1p);
                    intersections.push((x1 + t * (x2 - x1), if y2p > y1p { 1 } else { -1 }));
                }
            }
        }
        if intersections.len() < 2 { continue; }
        intersections.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut winding = 0i32;
        for idx in 0..intersections.len() - 1 {
            winding += intersections[idx].1;
            if winding == 0 { continue; }
            let x_start = intersections[idx].0.floor().max(0.0) as usize;
            let x_end = intersections[idx + 1].0.ceil().min(bw as f32) as usize;
            for x in x_start..x_end {
                let off = (y * bw + x) * 4;
                let dst_a = buf[off + 3] as f32 / 255.0;
                let out_a = src_a + dst_a * (1.0 - src_a);
                if out_a > 0.001 {
                    for c in 0..3 {
                        buf[off + c] = ((color[c] as f32 * src_a + buf[off + c] as f32 * dst_a * (1.0 - src_a)) / out_a)
                            .clamp(0.0, 255.0) as u8;
                    }
                    buf[off + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

