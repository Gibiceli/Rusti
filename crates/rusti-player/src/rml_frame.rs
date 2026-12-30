use crate::animation::AtlasFrame;

fn norm_num(v: f32) -> f32 {
    if !v.is_finite() || v == 0.0 { 0.0 } else { v }
}

fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn parse_quoted_str(s: &str) -> Result<(String, &str), String> {
    let t = s.trim_start();
    let Some(rest) = t.strip_prefix('"') else {
        return Err("Se esperaba cadena entre comillas".into());
    };
    let (mut out, mut chars) = (String::new(), rest.char_indices());
    while let Some((idx, ch)) = chars.next() {
        if ch == '\\' {
            let Some((_, next)) = chars.next() else {
                return Err("Escape incompleto en cadena".into());
            };
            match next {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                o => return Err(format!("Escape desconocido '\\{}'", o)),
            }
        } else if ch == '"' {
            return Ok((out, &rest[idx + 1..]));
        } else {
            out.push(ch);
        }
    }
    Err("Comillas sin cerrar en archivo .rml".into())
}

fn parse_u32(tok: &str, label: &str) -> Result<u32, String> {
    tok.trim().parse::<u32>().map_err(|_| format!("Entero inválido '{}' para {}", tok, label))
}

fn parse_i32(tok: &str, label: &str) -> Result<i32, String> {
    tok.trim().parse::<i32>().map_err(|_| format!("Entero inválido '{}' para {}", tok, label))
}

/// Parsea una línea `frame "ruta" [rect x y w h] [trim fx fy fw fh] [rotated]`.
pub(crate) fn parse_frame_line(rest: &str) -> Result<(String, Option<AtlasFrame>), String> {
    let (path, tail) = parse_quoted_str(rest)?;
    let norm_path = path.replace('\\', "/");
    let toks: Vec<&str> = tail.split_whitespace().collect();
    if toks.is_empty() {
        return Ok((norm_path, None));
    }
    let (mut i, mut rect_opt, mut trim_opt, mut rotated) = (0usize, None, None, false);
    while i < toks.len() {
        match toks[i] {
            "rect" => {
                if i + 4 >= toks.len() {
                    return Err("frame rect requiere 4 enteros: rect x y w h".into());
                }
                rect_opt = Some((
                    parse_u32(toks[i + 1], "rect.x")?,
                    parse_u32(toks[i + 2], "rect.y")?,
                    parse_u32(toks[i + 3], "rect.w")?,
                    parse_u32(toks[i + 4], "rect.h")?,
                ));
                i += 5;
            }
            "trim" => {
                if i + 4 >= toks.len() {
                    return Err("frame trim requiere 4 enteros: trim fx fy fw fh".into());
                }
                trim_opt = Some((
                    parse_i32(toks[i + 1], "trim.fx")?,
                    parse_i32(toks[i + 2], "trim.fy")?,
                    parse_u32(toks[i + 3], "trim.fw")?,
                    parse_u32(toks[i + 4], "trim.fh")?,
                ));
                i += 5;
            }
            "rotated" => {
                rotated = true;
                i += 1;
            }
            other => return Err(format!("Modificador frame desconocido '{}'", other)),
        }
    }
    let Some((x, y, w, h)) = rect_opt else {
        return Err("frame con trim/rotated requiere también 'rect x y w h'".into());
    };
    let (frame_x, frame_y, frame_w, frame_h) = match trim_opt {
        Some((fx, fy, fw, fh)) => (fx, fy, Some(fw), Some(fh)),
        None => (0, 0, None, None),
    };
    Ok((norm_path, Some(AtlasFrame { x, y, w, h, frame_x, frame_y, frame_w, frame_h, rotated })))
}

/// Serializa una línea `frame` preservando formato antiguo si `rect` es `None`.
pub(crate) fn format_frame_line(path: &str, rect: Option<AtlasFrame>) -> String {
    let clean = escape_str(&path.replace('\\', "/"));
    let Some(af) = rect else {
        return format!("    frame \"{}\"\n", clean);
    };
    let mut line = format!("    frame \"{}\" rect {} {} {} {}", clean, af.x, af.y, af.w, af.h);
    let has_trim = af.frame_x != 0 || af.frame_y != 0 || af.frame_w.is_some() || af.frame_h.is_some();
    if has_trim {
        let fw = af.frame_w.unwrap_or(if af.rotated { af.h } else { af.w });
        let fh = af.frame_h.unwrap_or(if af.rotated { af.w } else { af.h });
        line.push_str(&format!(" trim {} {} {} {}", af.frame_x, af.frame_y, fw, fh));
    }
    if af.rotated {
        line.push_str(" rotated");
    }
    line.push('\n');
    line
}

pub(crate) fn norm_rml_num(v: f32) -> f32 {
    norm_num(v)
}
