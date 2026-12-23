//! Pure-Rust lightweight SVG XML parser backing `SvgDocument::from_svg_string`.

use super::{PathCmd, Rgba8, SvgDocument, SvgLayer, SvgShape, SvgShapeKind, SvgStyle, Transform2D};

pub(super) fn parse_svg(src: &str) -> Result<SvgDocument, String> {
    let mut doc = SvgDocument { width: 64.0, height: 64.0, layers: Vec::new(), next_id: 1 };
    let mut saw_svg = false;
    let mut layer_stack: Vec<usize> = Vec::new();
    let mut default_layer: Option<usize> = None;
    let mut max_id: u64 = 0;
    let mut pos = 0;
    while let Some(rel_lt) = src[pos..].find('<') {
        let lt = pos + rel_lt;
        let rest = &src[lt + 1..];
        if rest.starts_with("!--") {
            pos = rest.find("-->").map(|i| lt + 4 + i).ok_or("Comentario XML sin cerrar")?;
            continue;
        }
        if rest.starts_with('?') || rest.starts_with('!') {
            pos = rest.find('>').map(|i| lt + 2 + i).ok_or("Declaracion XML sin cerrar")?;
            continue;
        }
        let gt = find_tag_end(rest).ok_or("Etiqueta SVG sin cerrar")?;
        let inside = rest[..gt].trim();
        pos = lt + 2 + gt;
        if let Some(closing) = inside.strip_prefix('/') {
            if closing.trim().eq_ignore_ascii_case("g") {
                layer_stack.pop();
            }
            continue;
        }
        let self_closing = inside.ends_with('/');
        let (tag, attrs) = split_tag_attrs(inside.trim_end_matches('/').trim());
        match tag.as_str() {
            "svg" => {
                saw_svg = true;
                let mut set_wh = false;
                if let Some(vb) = attr(&attrs, "viewBox") {
                    let v = parse_nums(vb);
                    if v.len() == 4 && v[2] > 0.0 && v[3] > 0.0 {
                        doc.width = v[2].max(1.0);
                        doc.height = v[3].max(1.0);
                        set_wh = true;
                    }
                }
                if !set_wh {
                    if let Some(w) = attr_f32(&attrs, "width").filter(|&x| x > 0.0) { doc.width = w.max(1.0); }
                    if let Some(h) = attr_f32(&attrs, "height").filter(|&x| x > 0.0) { doc.height = h.max(1.0); }
                }
            }
            "g" => {
                let id = parse_prefixed_id(attr(&attrs, "id"), "layer-").unwrap_or_else(|| {
                    max_id += 1;
                    max_id
                });
                max_id = max_id.max(id);
                let name = attr(&attrs, "data-rusti-layer")
                    .or_else(|| attr(&attrs, "id"))
                    .map(unesc)
                    .unwrap_or_else(|| format!("Capa {}", doc.layers.len() + 1));
                let locked = attr(&attrs, "data-locked").is_some_and(|v| v == "true" || v == "1");
                doc.layers.push(SvgLayer { id, name, visible: is_visible(&attrs), locked, shapes: Vec::new() });
                if !self_closing {
                    layer_stack.push(doc.layers.len() - 1);
                }
            }
            "rect" | "circle" | "ellipse" | "line" | "path" => {
                let idx = match layer_stack.last().copied() {
                    Some(i) => i,
                    None => *default_layer.get_or_insert_with(|| {
                        max_id += 1;
                        doc.layers.push(SvgLayer {
                            id: max_id,
                            name: "Capa 1".into(),
                            visible: true,
                            locked: false,
                            shapes: Vec::new(),
                        });
                        doc.layers.len() - 1
                    }),
                };
                if let Some(mut shape) = parse_shape(&tag, &attrs) {
                    if shape.id == 0 {
                        max_id += 1;
                        shape.id = max_id;
                    } else {
                        max_id = max_id.max(shape.id);
                    }
                    doc.layers[idx].shapes.push(shape);
                }
            }
            _ => {}
        }
    }
    if !saw_svg {
        return Err("Falta etiqueta raiz <svg>".into());
    }
    if doc.layers.is_empty() {
        max_id = max_id.max(1);
        doc.layers.push(SvgLayer { id: 1, name: "Capa 1".into(), visible: true, locked: false, shapes: Vec::new() });
    }
    doc.next_id = max_id.saturating_add(1);
    Ok(doc)
}

fn find_tag_end(rest: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (i, &b) in rest.as_bytes().iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(i),
            None => {}
        }
    }
    None
}

fn unesc(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

fn split_tag_attrs(s: &str) -> (String, Vec<(String, String)>) {
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    let tag = s[..end].to_ascii_lowercase();
    let mut attrs = Vec::new();
    let mut rest = s[end..].trim_start();
    while !rest.is_empty() {
        let Some(eq) = rest.find('=') else { break };
        let key = rest[..eq].trim().to_string();
        rest = rest[eq + 1..].trim_start();
        let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
        let after = &rest[1..];
        let Some(end_q) = after.find(quote) else { break };
        attrs.push((key, after[..end_q].to_string()));
        rest = after[end_q + 1..].trim_start();
    }
    (tag, attrs)
}

fn attr<'a>(attrs: &'a [(String, String)], k: &str) -> Option<&'a str> {
    attrs.iter().find(|(ak, _)| ak.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
}

fn attr_f32(attrs: &[(String, String)], k: &str) -> Option<f32> {
    let v: f32 = attr(attrs, k)?.trim().trim_end_matches("px").trim().parse().ok()?;
    v.is_finite().then_some(v)
}

fn parse_prefixed_id(val: Option<&str>, prefix: &str) -> Option<u64> {
    val?.strip_prefix(prefix)?.parse().ok()
}

fn is_visible(attrs: &[(String, String)]) -> bool {
    let disp = attr(attrs, "display").map(|s| s.trim().to_ascii_lowercase());
    let vis = attr(attrs, "visibility").map(|s| s.trim().to_ascii_lowercase());
    disp.as_deref() != Some("none") && vis.as_deref() != Some("hidden")
}

pub(super) fn parse_nums(s: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') { i += 1; }
        if i >= bytes.len() { break; }
        let start = i;
        if bytes[i] == b'-' || bytes[i] == b'+' { i += 1; }
        let mut dot = false;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || (bytes[i] == b'.' && !dot)) {
            if bytes[i] == b'.' { dot = true; }
            i += 1;
        }
        if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
            i += 1;
            if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') { i += 1; }
            while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        }
        if i == start { i += 1; continue; }
        if let Ok(v) = s[start..i].parse::<f32>() {
            if v.is_finite() { out.push(v); }
        }
    }
    out
}

fn parse_shape(tag: &str, attrs: &[(String, String)]) -> Option<SvgShape> {
    let f = |k| attr_f32(attrs, k).unwrap_or(0.0);
    let kind = match tag {
        "rect" => SvgShapeKind::Rect { x: f("x"), y: f("y"), w: f("width"), h: f("height"), rx: f("rx") },
        "circle" => { let r = f("r"); SvgShapeKind::Ellipse { cx: f("cx"), cy: f("cy"), rx: r, ry: r } }
        "ellipse" => SvgShapeKind::Ellipse { cx: f("cx"), cy: f("cy"), rx: f("rx"), ry: f("ry") },
        "line" => SvgShapeKind::Line { x1: f("x1"), y1: f("y1"), x2: f("x2"), y2: f("y2") },
        "path" => SvgShapeKind::Path { commands: parse_path_d(attr(attrs, "d").unwrap_or("")) },
        _ => return None,
    };
    let color = |name: &str, op: &str, default: Option<Rgba8>| {
        let base = match attr(attrs, name).map(|s| s.trim().to_ascii_lowercase()) {
            Some(ref s) if s == "none" || s == "transparent" => None,
            Some(ref hex) => Rgba8::from_hex(hex),
            None => default,
        };
        base.map(|c| attr_f32(attrs, op).map_or(c, |a| c.with_alpha_f32(a)))
    };
    let fill = color("fill", "fill-opacity", if tag == "line" { None } else { Some(Rgba8::BLACK) });
    let stroke = color("stroke", "stroke-opacity", None);
    let style = SvgStyle {
        fill,
        stroke,
        stroke_width: attr_f32(attrs, "stroke-width").unwrap_or(1.0).max(0.0),
        opacity: attr_f32(attrs, "opacity").unwrap_or(1.0).clamp(0.0, 1.0),
    };
    let transform = attr(attrs, "transform").map(Transform2D::from_svg_attr).unwrap_or_default();
    let id = parse_prefixed_id(attr(attrs, "id"), "shape-").unwrap_or(0);
    let name = attr(attrs, "data-rusti-name").or_else(|| attr(attrs, "id")).map(unesc).unwrap_or_else(|| tag.into());
    Some(SvgShape { id, name, visible: is_visible(attrs), style, transform, kind })
}

fn parse_path_d(d: &str) -> Vec<PathCmd> {
    let (mut cmds, mut cx, mut cy, mut sx, mut sy) = (Vec::new(), 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut i, bytes) = (0usize, d.as_bytes());
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') { i += 1; }
        if i >= bytes.len() || !bytes[i].is_ascii_alphabetic() { break; }
        let cmd = bytes[i] as char;
        i += 1;
        let start = i;
        while i < bytes.len() {
            let b = bytes[i];
            if b.is_ascii_alphabetic() {
                // Keep scientific-notation exponents (e.g. `1e-5`, `.5E+2`) attached to their number.
                let is_exp = (b == b'e' || b == b'E')
                    && i > start
                    && (bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.');
                if !is_exp { break; }
            }
            i += 1;
        }
        let nums = parse_nums(&d[start..i]);
        let rel = cmd.is_ascii_lowercase();
        match cmd.to_ascii_uppercase() {
            'M' => for (k, p) in nums.chunks_exact(2).enumerate() {
                let (x, y) = if rel { (cx + p[0], cy + p[1]) } else { (p[0], p[1]) };
                if k == 0 { cmds.push(PathCmd::MoveTo(x, y)); sx = x; sy = y; } else { cmds.push(PathCmd::LineTo(x, y)); }
                cx = x; cy = y;
            },
            'L' => for p in nums.chunks_exact(2) {
                let (x, y) = if rel { (cx + p[0], cy + p[1]) } else { (p[0], p[1]) };
                cmds.push(PathCmd::LineTo(x, y)); cx = x; cy = y;
            },
            'H' => for &v in &nums { cx = if rel { cx + v } else { v }; cmds.push(PathCmd::LineTo(cx, cy)); },
            'V' => for &v in &nums { cy = if rel { cy + v } else { v }; cmds.push(PathCmd::LineTo(cx, cy)); },
            'Q' => for p in nums.chunks_exact(4) {
                let (qx, qy, x, y) = if rel { (cx + p[0], cy + p[1], cx + p[2], cy + p[3]) } else { (p[0], p[1], p[2], p[3]) };
                cmds.push(PathCmd::QuadTo(qx, qy, x, y)); cx = x; cy = y;
            },
            'C' => for p in nums.chunks_exact(6) {
                let (a, b, c, d2, x, y) = if rel {
                    (cx + p[0], cy + p[1], cx + p[2], cy + p[3], cx + p[4], cy + p[5])
                } else { (p[0], p[1], p[2], p[3], p[4], p[5]) };
                cmds.push(PathCmd::CubicTo(a, b, c, d2, x, y)); cx = x; cy = y;
            },
            'Z' => { cmds.push(PathCmd::Close); cx = sx; cy = sy; }
            _ => {}
        }
    }
    cmds
}

