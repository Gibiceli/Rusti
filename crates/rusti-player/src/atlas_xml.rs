use crate::animation::{AnimFrameRef, AnimLoopMode, AnimationDef, AtlasFrame};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparrowSubTexture {
    pub name: String,
    pub frame: AtlasFrame,
}

pub const DEFAULT_SPARROW_FPS: f32 = 24.0;

#[derive(Debug, Clone, PartialEq)]
pub struct SparrowAtlas {
    pub image_path: Option<String>,
    pub fps: Option<f32>,
    pub subtextures: Vec<SparrowSubTexture>,
}

fn unescape_xml(s: &str) -> String {
    if !s.contains('&') { return s.to_string(); }
    s.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn parse_attrs(raw: &str) -> Result<Vec<(String, String)>, String> {
    let (bytes, mut i, mut attrs) = (raw.as_bytes(), 0usize, Vec::new());
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; }
        if i >= bytes.len() || bytes[i] == b'/' { break; }
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'/' { i += 1; }
        if i == name_start { return Err("Atributo XML inválido".into()); }
        let name = raw[name_start..i].to_string();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; }
        if i >= bytes.len() || bytes[i] != b'=' { return Err(format!("Falta '=' en atributo XML '{}'", name)); }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; }
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            return Err(format!("Faltan comillas para atributo XML '{}'", name));
        }
        let quote = bytes[i];
        i += 1;
        let val_start = i;
        while i < bytes.len() && bytes[i] != quote { i += 1; }
        if i >= bytes.len() { return Err(format!("Comillas sin cerrar en atributo XML '{}'", name)); }
        attrs.push((name, unescape_xml(&raw[val_start..i])));
        i += 1;
    }
    Ok(attrs)
}

fn find_attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn parse_req_u32(attrs: &[(String, String)], key: &str) -> Result<u32, String> {
    let raw = find_attr(attrs, key).ok_or_else(|| format!("Falta atributo obligatorio '{}' en <SubTexture>", key))?;
    raw.trim().parse::<u32>().map_err(|_| format!("Valor entero no válido '{}' para '{}'", raw, key))
}

fn parse_opt_i32(attrs: &[(String, String)], key: &str) -> Result<i32, String> {
    match find_attr(attrs, key) {
        Some(raw) => raw.trim().parse::<i32>().map_err(|_| format!("Valor '{}' no válido para '{}'", raw, key)),
        None => Ok(0),
    }
}

fn parse_opt_u32(attrs: &[(String, String)], key: &str) -> Result<Option<u32>, String> {
    match find_attr(attrs, key) {
        Some(raw) => raw.trim().parse::<u32>().map(Some).map_err(|_| format!("Valor '{}' no válido para '{}'", raw, key)),
        None => Ok(None),
    }
}

fn parse_opt_fps(attrs: &[(String, String)]) -> Option<f32> {
    attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case("fps") || k.eq_ignore_ascii_case("framerate"))
        .and_then(|(_, v)| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
}

/// Parses a Sparrow/Starling `<TextureAtlas>` XML document in pure Rust without external crates.
pub fn parse_sparrow_xml(xml: &str) -> Result<SparrowAtlas, String> {
    let (mut pos, mut seen_atlas, mut atlas_closed) = (0usize, false, false);
    let (mut image_path, mut atlas_fps, mut subtextures, bytes) = (None, None, Vec::new(), xml.as_bytes());
    while let Some(rel) = xml[pos..].find('<') {
        let start = pos + rel;
        if xml[start..].starts_with("<!--") {
            let end = xml[start + 4..].find("-->").ok_or_else(|| "Comentario XML sin cerrar".to_string())?;
            pos = start + 4 + end + 3;
            continue;
        }
        if xml[start..].starts_with("<?") {
            let end = xml[start + 2..].find("?>").ok_or_else(|| "Declaración XML <?...?> sin cerrar".to_string())?;
            pos = start + 2 + end + 2;
            continue;
        }
        if xml[start..].starts_with("<!") {
            let end = xml[start + 2..].find('>').ok_or_else(|| "Directiva XML sin cerrar".to_string())?;
            pos = start + 2 + end + 1;
            continue;
        }
        let (mut i, mut quote, mut tag_end) = (start + 1, None, None);
        while i < bytes.len() {
            let b = bytes[i];
            if let Some(q) = quote { if b == q { quote = None; } }
            else if b == b'"' || b == b'\'' { quote = Some(b); }
            else if b == b'>' { tag_end = Some(i); break; }
            i += 1;
        }
        let end = tag_end.ok_or_else(|| "Etiqueta XML sin cerrar".to_string())?;
        let inner = xml[start + 1..end].trim();
        pos = end + 1;
        if inner.is_empty() { return Err("Etiqueta XML vacía '<>'".into()); }
        if inner.starts_with('/') {
            if inner[1..].trim() == "TextureAtlas" {
                if !seen_atlas { return Err("Etiqueta </TextureAtlas> sin apertura".into()); }
                atlas_closed = true;
            }
            continue;
        }
        let self_closing = inner.ends_with('/');
        let body = if self_closing { inner[..inner.len() - 1].trim() } else { inner };
        let split_at = body.find(|c: char| c.is_ascii_whitespace()).unwrap_or(body.len());
        let attrs = parse_attrs(&body[split_at..])?;
        match &body[..split_at] {
            "TextureAtlas" => {
                if seen_atlas { return Err("Múltiples etiquetas <TextureAtlas>".into()); }
                seen_atlas = true;
                image_path = find_attr(&attrs, "imagePath").map(str::to_string);
                atlas_fps = parse_opt_fps(&attrs);
                if self_closing { atlas_closed = true; }
            }
            "SubTexture" => {
                if !seen_atlas { return Err("<SubTexture> encontrado fuera de <TextureAtlas>".into()); }
                let name = find_attr(&attrs, "name").ok_or_else(|| "Falta atributo obligatorio 'name' en <SubTexture>".to_string())?.to_string();
                let rotated = match find_attr(&attrs, "rotated").map(|s| s.trim().to_ascii_lowercase()) {
                    Some(v) if v == "true" || v == "1" => true,
                    Some(v) if v == "false" || v == "0" => false,
                    None => false,
                    Some(other) => return Err(format!("Valor inválido '{}' para 'rotated'", other)),
                };
                subtextures.push(SparrowSubTexture {
                    name,
                    frame: AtlasFrame {
                        x: parse_req_u32(&attrs, "x")?, y: parse_req_u32(&attrs, "y")?,
                        w: parse_req_u32(&attrs, "width")?, h: parse_req_u32(&attrs, "height")?,
                        frame_x: parse_opt_i32(&attrs, "frameX")?, frame_y: parse_opt_i32(&attrs, "frameY")?,
                        frame_w: parse_opt_u32(&attrs, "frameWidth")?, frame_h: parse_opt_u32(&attrs, "frameHeight")?,
                        rotated,
                    },
                });
            }
            _ => {}
        }
    }
    if !seen_atlas { return Err("No se encontró la etiqueta <TextureAtlas>".into()); }
    if !atlas_closed { return Err("Falta etiqueta de cierre </TextureAtlas>".into()); }
    Ok(SparrowAtlas { image_path, fps: atlas_fps, subtextures })
}

/// Splits `"run_0002"` -> `("run", Some(2))` or `"idle0000"` -> `("idle", Some(0))`.
pub fn split_anim_prefix_and_index(raw_name: &str) -> (String, Option<u32>) {
    let trimmed = raw_name.trim();
    let digit_start = trimmed.rfind(|c: char| !c.is_ascii_digit()).map(|i| i + 1).unwrap_or(0);
    if digit_start >= trimmed.len() { return (trimmed.to_string(), None); }
    let idx = trimmed[digit_start..].parse::<u32>().ok();
    let prefix = trimmed[..digit_start].trim_end_matches(|c: char| c == '_' || c == '-' || c.is_ascii_whitespace());
    if prefix.is_empty() { (trimmed.to_string(), idx) } else { (prefix.to_string(), idx) }
}

/// Groups Sparrow subtextures by prefix with numeric sorting on trailing frame indices.
pub fn group_subtextures_to_animations(
    subtextures: &[SparrowSubTexture],
    costume_index: usize,
    default_fps: f32,
) -> Vec<AnimationDef> {
    let fps = if default_fps.is_finite() && default_fps > 0.0 { default_fps } else { DEFAULT_SPARROW_FPS };
    let mut groups: BTreeMap<String, Vec<(Option<u32>, usize, AtlasFrame)>> = BTreeMap::new();
    for (ord, st) in subtextures.iter().enumerate() {
        let (prefix, num) = split_anim_prefix_and_index(&st.name);
        groups.entry(prefix).or_default().push((num, ord, st.frame));
    }
    groups.into_iter().map(|(name, mut entries)| {
        entries.sort_by_key(|(num, ord, _)| (num.unwrap_or(u32::MAX), *ord));
        AnimationDef {
            name, costume_index, fps, loop_mode: AnimLoopMode::Loop,
            frames: entries.into_iter().map(|(_, _, f)| AnimFrameRef::Atlas(f)).collect(),
        }
    }).collect()
}

/// Generates grid frames left->right, top->bottom for a SpriteStrip texture.
#[allow(clippy::too_many_arguments)]
pub fn build_strip_frames(
    tex_w: u32, tex_h: u32, frame_w: u32, frame_h: u32,
    cols: u32, rows: u32, margin: u32, spacing: u32, frame_count: Option<usize>,
) -> Vec<AtlasFrame> {
    if frame_w == 0 || frame_h == 0 || tex_w < frame_w || tex_h < frame_h { return Vec::new(); }
    let (step_x, step_y) = (frame_w.saturating_add(spacing).max(1), frame_h.saturating_add(spacing).max(1));
    let fit = |dim: u32, fdim: u32, step: u32| {
        let usable = dim.saturating_sub(margin.saturating_mul(2));
        if usable < fdim { 0 } else { 1 + (usable - fdim) / step }
    };
    let (eff_cols, eff_rows) = (if cols == 0 { fit(tex_w, frame_w, step_x) } else { cols }, if rows == 0 { fit(tex_h, frame_h, step_y) } else { rows });
    let limit = frame_count.unwrap_or(usize::MAX);
    let mut frames = Vec::new();
    'outer: for r in 0..eff_rows {
        let y = margin.saturating_add(r.saturating_mul(step_y));
        if y.saturating_add(frame_h) > tex_h { break; }
        for c in 0..eff_cols {
            if frames.len() >= limit { break 'outer; }
            let x = margin.saturating_add(c.saturating_mul(step_x));
            if x.saturating_add(frame_w) > tex_w { break; }
            frames.push(AtlasFrame { x, y, w: frame_w, h: frame_h, frame_x: 0, frame_y: 0, frame_w: Some(frame_w), frame_h: Some(frame_h), rotated: false });
        }
    }
    frames
}

fn copy_unique_costume_file(costumes_dir: &Path, src: &Path) -> Result<(String, String, String), String> {
    fs::create_dir_all(costumes_dir).map_err(|e| format!("Error creando costumes/: {}", e))?;
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    let stem: String = src.file_stem().and_then(|s| s.to_str()).unwrap_or("atlas")
        .chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let stem = if stem.is_empty() { "atlas".to_string() } else { stem };
    let (mut name, mut candidate, mut idx) = (stem.clone(), format!("{}.{}", stem, ext), 2usize);
    while costumes_dir.join(&candidate).exists() {
        name = format!("{}_{}", stem, idx);
        candidate = format!("{}.{}", name, ext);
        idx += 1;
    }
    fs::copy(src, costumes_dir.join(&candidate)).map_err(|e| format!("Error copiando imagen '{}': {}", src.display(), e))?;
    Ok((name, format!("costumes/{}", candidate), ext))
}

fn register_costume_and_anims(
    object_dir: &Path,
    image_src: &Path,
    make_anims: impl FnOnce(usize) -> Result<Vec<AnimationDef>, String>,
) -> Result<Vec<AnimationDef>, String> {
    let obj_path = object_dir.join("object.json");
    let raw = fs::read_to_string(&obj_path).map_err(|e| format!("Error leyendo object.json: {}", e))?;
    let mut val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido en object.json: {}", e))?;
    let (cname, rel_file, fmt) = copy_unique_costume_file(&object_dir.join("costumes"), image_src)?;
    let (rcx, rcy) = crate::costume_metrics::probe_costume_logical_size(image_src, &fmt, 1.0).map(|(w, h)| (w * 0.5, h * 0.5)).unwrap_or((32.0, 32.0));
    let map = val.as_object_mut().ok_or_else(|| "object.json debe ser un objeto".to_string())?;
    let costumes = map.entry("costumes").or_insert_with(|| json!([])).as_array_mut().ok_or_else(|| "costumes debe ser un array".to_string())?;
    let costume_index = costumes.len();
    costumes.push(json!({ "name": cname, "dataFormat": fmt, "file": rel_file, "bitmapResolution": 1, "rotationCenterX": rcx, "rotationCenterY": rcy }));
    let anims = make_anims(costume_index)?;
    if anims.is_empty() { return Err("No se generaron animaciones ni frames válidos".into()); }
    let mut existing: Vec<AnimationDef> = map.get("animations").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    for a in &anims {
        if let Some(pos) = existing.iter().position(|e| e.name.eq_ignore_ascii_case(&a.name)) { existing[pos] = a.clone(); }
        else { existing.push(a.clone()); }
    }
    map.insert("animations".to_string(), serde_json::to_value(&existing).map_err(|e| e.to_string())?);
    if let Some(nodes) = map.get_mut("nodes").and_then(Value::as_array_mut) {
        if !nodes.iter().any(|n| n.get("kind").and_then(Value::as_str) == Some("costume")) {
            nodes.push(json!({ "id": "costume_main", "kind": "costume", "name": "Disfraz" }));
        }
    }
    fs::write(&obj_path, serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Error guardando object.json: {}", e))?;
    Ok(anims)
}

/// Imports a Sparrow/Starling XML atlas + image into `object_dir`, updating `object.json`.
pub fn import_sparrow_xml_to_object(
    object_dir: &Path, xml_path: &Path, image_path_override: Option<&Path>, default_fps: f32,
) -> Result<Vec<AnimationDef>, String> {
    let xml = fs::read_to_string(xml_path).map_err(|e| format!("Error leyendo XML '{}': {}", xml_path.display(), e))?;
    let atlas = parse_sparrow_xml(&xml)?;
    let img_path = if let Some(p) = image_path_override { p.to_path_buf() }
        else if let Some(ref ip) = atlas.image_path { xml_path.parent().unwrap_or_else(|| Path::new(".")).join(ip) }
        else { xml_path.with_extension("png") };
    if !img_path.is_file() { return Err(format!("No se encontró la imagen del atlas '{}'", img_path.display())); }
    let eff_fps = atlas.fps.unwrap_or(default_fps);
    let eff_fps = if eff_fps.is_finite() && eff_fps > 0.0 { eff_fps } else { DEFAULT_SPARROW_FPS };
    register_costume_and_anims(object_dir, &img_path, |ci| Ok(group_subtextures_to_animations(&atlas.subtextures, ci, eff_fps)))
}

/// Imports a SpriteStrip image into `object_dir`, generating a named animation in `object.json`.
#[allow(clippy::too_many_arguments)]
pub fn import_sprite_strip_to_object(
    object_dir: &Path, image_path: &Path, anim_name: &str, frame_w: u32, frame_h: u32,
    cols: u32, rows: u32, margin: u32, spacing: u32, frame_count: Option<usize>, fps: f32, loop_mode: AnimLoopMode,
) -> Result<AnimationDef, String> {
    let (tw, th) = image::image_dimensions(image_path).map_err(|e| format!("Error leyendo dimensiones de '{}': {}", image_path.display(), e))?;
    let frames = build_strip_frames(tw, th, frame_w, frame_h, cols, rows, margin, spacing, frame_count);
    if frames.is_empty() { return Err("El SpriteStrip no produjo ningún frame válido".into()); }
    let clean_name = if anim_name.trim().is_empty() { "strip" } else { anim_name.trim() };
    let anim_fps = if fps.is_finite() && fps > 0.0 { fps } else { 12.0 };
    let mut created = register_costume_and_anims(object_dir, image_path, |ci| {
        Ok(vec![AnimationDef { name: clean_name.to_string(), costume_index: ci, fps: anim_fps, loop_mode, frames: frames.into_iter().map(AnimFrameRef::Atlas).collect() }])
    })?;
    Ok(created.remove(0))
}
