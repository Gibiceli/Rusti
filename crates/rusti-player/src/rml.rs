use crate::animation::AnimLoopMode;
use crate::nineslice::NineSlice;
use crate::project_types::{HitboxConfig, NamedHitbox};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RmlSmooth { #[default] Auto, True, False }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RmlSvgScale { #[default] Auto, Fixed(u8) }
impl RmlSvgScale {
    pub fn to_option(self) -> Option<u8> { match self { Self::Auto => None, Self::Fixed(s) => Some(s.clamp(1, 8)) } }
    pub fn from_option(opt: Option<u8>) -> Self {
        match opt { None => Self::Auto, Some(1) => Self::Fixed(1), Some(2) => Self::Fixed(2), Some(4) => Self::Fixed(4), Some(8) => Self::Fixed(8), Some(v) if v < 2 => Self::Fixed(1), Some(v) if v < 4 => Self::Fixed(2), Some(v) if v < 8 => Self::Fixed(4), Some(_) => Self::Fixed(8) }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RmlLoopMode { #[default] Loop, Once, PingPong }
impl RmlLoopMode {
    pub fn to_anim_loop_mode(self) -> AnimLoopMode { match self { Self::Loop => AnimLoopMode::Loop, Self::Once => AnimLoopMode::Once, Self::PingPong => AnimLoopMode::PingPong } }
    pub fn from_anim_loop_mode(m: AnimLoopMode) -> Self { match m { AnimLoopMode::Loop => Self::Loop, AnimLoopMode::Once => Self::Once, AnimLoopMode::PingPong => Self::PingPong } }
    pub fn as_str(self) -> &'static str { match self { Self::Loop => "loop", Self::Once => "once", Self::PingPong => "pingpong" } }
    pub fn display_label(self) -> &'static str { match self { Self::Loop => "Loop", Self::Once => "Once", Self::PingPong => "PingPong" } }
}
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum RmlPivot { #[default] Auto, Fixed(f32, f32) }
#[derive(Debug, Clone, PartialEq, Default)]
pub enum RmlHitbox {
    #[default] None,
    Rect { w: f32, h: f32, ox: f32, oy: f32, trigger: bool, debug: bool },
    Circle { r: f32, ox: f32, oy: f32, trigger: bool, debug: bool },
}
impl RmlHitbox {
    pub fn to_hitbox_config(&self) -> HitboxConfig {
        match *self {
            Self::None => HitboxConfig::default(),
            Self::Rect { w, h, ox, oy, trigger, debug } => HitboxConfig { shape: "box".into(), width: w.max(1.0), height: h.max(1.0), radius: w.min(h).max(1.0) * 0.5, offset_x: ox, offset_y: oy, is_trigger: trigger, debug_visible: debug },
            Self::Circle { r, ox, oy, trigger, debug } => HitboxConfig { shape: "circle".into(), width: r.max(1.0) * 2.0, height: r.max(1.0) * 2.0, radius: r.max(1.0), offset_x: ox, offset_y: oy, is_trigger: trigger, debug_visible: debug },
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum RmlSensorShape { Rect { w: f32, h: f32, ox: f32, oy: f32 }, Circle { r: f32, ox: f32, oy: f32 } }
#[derive(Debug, Clone, PartialEq)]
pub struct RmlSensor { pub name: String, pub shape: RmlSensorShape, pub enabled: bool, pub trigger: bool }
impl RmlSensor {
    pub fn to_named_hitbox(&self) -> NamedHitbox {
        let config = match self.shape {
            RmlSensorShape::Rect { w, h, ox, oy } => HitboxConfig { shape: "box".into(), width: w.max(1.0), height: h.max(1.0), radius: w.min(h).max(1.0) * 0.5, offset_x: ox, offset_y: oy, is_trigger: self.trigger, debug_visible: false },
            RmlSensorShape::Circle { r, ox, oy } => HitboxConfig { shape: "circle".into(), width: r.max(1.0) * 2.0, height: r.max(1.0) * 2.0, radius: r.max(1.0), offset_x: ox, offset_y: oy, is_trigger: self.trigger, debug_visible: false },
        };
        NamedHitbox { name: self.name.clone(), node_id: None, enabled: self.enabled, config }
    }
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RmlSettings { pub smooth: RmlSmooth, pub svg_scale: RmlSvgScale, pub nine_slice: Option<NineSlice> }
#[derive(Debug, Clone, PartialEq)]
pub struct RmlCategory { pub name: String, pub fps: f32, pub loop_mode: RmlLoopMode, pub pivot: RmlPivot, pub hitbox: RmlHitbox, pub sensors: Vec<RmlSensor>, pub frames: Vec<String> }
impl Default for RmlCategory {
    fn default() -> Self { Self { name: "default".into(), fps: 12.0, loop_mode: RmlLoopMode::Loop, pivot: RmlPivot::Auto, hitbox: RmlHitbox::None, sensors: Vec::new(), frames: Vec::new() } }
}
#[derive(Debug, Clone, PartialEq)]
pub struct RmlSprite { pub version: u32, pub settings: RmlSettings, pub categories: Vec<RmlCategory> }
impl Default for RmlSprite { fn default() -> Self { Self::empty() } }
impl RmlSprite {
    pub fn empty() -> Self { Self { version: 1, settings: RmlSettings::default(), categories: Vec::new() } }
    pub fn all_sensor_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for s in self.categories.iter().flat_map(|c| &c.sensors) {
            if !s.name.is_empty() && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&s.name)) { out.push(s.name.clone()); }
        }
        out
    }
    pub fn all_frame_paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        for f in self.categories.iter().flat_map(|c| &c.frames) {
            let norm = f.replace('\\', "/");
            if !norm.is_empty() && !out.iter().any(|x: &String| x == &norm) { out.push(norm); }
        }
        out
    }
}

fn norm_num(v: f32) -> f32 {
    if !v.is_finite() || v == 0.0 { 0.0 } else { v }
}
fn fmt_num(v: f32) -> String { format!("{}", norm_num(v)) }
fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"), '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

pub fn serialize_rml(doc: &RmlSprite) -> String {
    let mut out = String::new();
    out.push_str(&format!("rml {}\n\nsettings {{\n", doc.version.max(1)));
    let smooth = match doc.settings.smooth { RmlSmooth::Auto => "auto", RmlSmooth::True => "true", RmlSmooth::False => "false" };
    let svg = match doc.settings.svg_scale { RmlSvgScale::Auto => "auto".to_string(), RmlSvgScale::Fixed(s) => s.to_string() };
    let ns = match doc.settings.nine_slice {
        None => "none".into(),
        Some(n) => format!("{} {} {} {}", fmt_num(n.l), fmt_num(n.r), fmt_num(n.t), fmt_num(n.b)),
    };
    out.push_str(&format!("    smooth = {}\n    svg_scale = {}\n    nine_slice = {}\n}}\n", smooth, svg, ns));
    for cat in &doc.categories {
        let fps = if cat.fps.is_finite() && cat.fps > 0.0 { cat.fps } else { 12.0 };
        out.push_str(&format!("\ncategory \"{}\" {{\n    fps = {}\n    loop = {}\n", escape_str(&cat.name), fmt_num(fps), cat.loop_mode.as_str()));
        match cat.pivot {
            RmlPivot::Auto => out.push_str("    pivot = auto\n"),
            RmlPivot::Fixed(px, py) => out.push_str(&format!("    pivot = {}, {}\n", fmt_num(px), fmt_num(py))),
        }
        match cat.hitbox {
            RmlHitbox::None => out.push_str("    hitbox = none\n"),
            RmlHitbox::Rect { w, h, ox, oy, trigger, debug } => out.push_str(&format!("    hitbox = rect {} {} {} {} {} {}\n", fmt_num(w), fmt_num(h), fmt_num(ox), fmt_num(oy), trigger, debug)),
            RmlHitbox::Circle { r, ox, oy, trigger, debug } => out.push_str(&format!("    hitbox = circle {} {} {} {} {}\n", fmt_num(r), fmt_num(ox), fmt_num(oy), trigger, debug)),
        }
        for s in &cat.sensors {
            let nm = escape_str(&s.name);
            match s.shape {
                RmlSensorShape::Rect { w, h, ox, oy } => out.push_str(&format!("    sensor \"{}\" rect {} {} {} {} {} {}\n", nm, fmt_num(w), fmt_num(h), fmt_num(ox), fmt_num(oy), s.enabled, s.trigger)),
                RmlSensorShape::Circle { r, ox, oy } => out.push_str(&format!("    sensor \"{}\" circle {} {} {} {} {}\n", nm, fmt_num(r), fmt_num(ox), fmt_num(oy), s.enabled, s.trigger)),
            }
        }
        for f in &cat.frames { out.push_str(&format!("    frame \"{}\"\n", escape_str(&f.replace('\\', "/")))); }
        out.push_str("}\n");
    }
    out
}

fn strip_comment(line: &str) -> &str {
    let (mut in_q, mut esc, bytes) = (false, false, line.as_bytes());
    for (i, &b) in bytes.iter().enumerate() {
        if esc { esc = false; continue; }
        if in_q { if b == b'\\' { esc = true; } else if b == b'"' { in_q = false; } }
        else if b == b'"' { in_q = true; }
        else if b == b'#' { return &line[..i]; }
    }
    line
}

fn parse_quoted(s: &str) -> Result<(String, &str), String> {
    let t = s.trim_start();
    let Some(rest) = t.strip_prefix('"') else { return Err("Se esperaba cadena entre comillas".into()) };
    let (mut out, mut chars) = (String::new(), rest.char_indices());
    while let Some((idx, ch)) = chars.next() {
        if ch == '\\' {
            let Some((_, next)) = chars.next() else { return Err("Escape incompleto en cadena".into()) };
            match next {
                '"' => out.push('"'), '\\' => out.push('\\'), 'n' => out.push('\n'),
                'r' => out.push('\r'), 't' => out.push('\t'), o => return Err(format!("Escape desconocido '\\{}'", o)),
            }
        } else if ch == '"' {
            return Ok((out, &rest[idx + 1..]));
        } else { out.push(ch); }
    }
    Err("Comillas sin cerrar en archivo .rml".into())
}

fn parse_f32(tok: &str, label: &str) -> Result<f32, String> {
    let v = tok.trim().parse::<f32>().map_err(|_| format!("Número inválido '{}' para {}", tok, label))?;
    if !v.is_finite() { return Err(format!("Valor no finito para {}", label)); }
    Ok(norm_num(v))
}

fn parse_bool(tok: &str, label: &str) -> Result<bool, String> {
    match tok.trim() {
        "true" => Ok(true), "false" => Ok(false),
        other => Err(format!("Booleano inválido '{}' para {}", other, label)),
    }
}

fn split_kv(line: &str) -> Result<(&str, &str), String> {
    let (k, v) = line.split_once('=').ok_or_else(|| format!("Se esperaba 'clave = valor' en '{}'", line))?;
    Ok((k.trim(), v.trim()))
}

fn parse_settings_line(settings: &mut RmlSettings, line: &str) -> Result<(), String> {
    let (k, v) = split_kv(line)?;
    match k {
        "smooth" => settings.smooth = match v {
            "auto" => RmlSmooth::Auto, "true" => RmlSmooth::True, "false" => RmlSmooth::False,
            _ => return Err(format!("Valor smooth inválido '{}'", v)),
        },
        "svg_scale" => settings.svg_scale = match v {
            "auto" => RmlSvgScale::Auto, "1" => RmlSvgScale::Fixed(1), "2" => RmlSvgScale::Fixed(2),
            "4" => RmlSvgScale::Fixed(4), "8" => RmlSvgScale::Fixed(8),
            _ => return Err(format!("Valor svg_scale inválido '{}'", v)),
        },
        "nine_slice" => settings.nine_slice = if v == "none" { None } else {
            let p: Vec<&str> = v.split_whitespace().collect();
            if p.len() != 4 { return Err("nine_slice requiere 'none' o 'L R T B'".into()); }
            Some(NineSlice::new(parse_f32(p[0], "L")?, parse_f32(p[1], "R")?, parse_f32(p[2], "T")?, parse_f32(p[3], "B")?))
        },
        _ => return Err(format!("Propiedad settings desconocida '{}'", k)),
    }
    Ok(())
}

fn parse_hitbox_val(v: &str) -> Result<RmlHitbox, String> {
    let p: Vec<&str> = v.split_whitespace().collect();
    if p.is_empty() { return Err("hitbox vacía".into()); }
    match p[0] {
        "none" if p.len() == 1 => Ok(RmlHitbox::None),
        "rect" if p.len() == 6 || p.len() == 7 => Ok(RmlHitbox::Rect {
            w: parse_f32(p[1], "w")?, h: parse_f32(p[2], "h")?, ox: parse_f32(p[3], "ox")?, oy: parse_f32(p[4], "oy")?,
            trigger: parse_bool(p[5], "trigger")?, debug: if p.len() == 7 { parse_bool(p[6], "debug")? } else { false },
        }),
        "circle" if p.len() == 5 || p.len() == 6 => Ok(RmlHitbox::Circle {
            r: parse_f32(p[1], "r")?, ox: parse_f32(p[2], "ox")?, oy: parse_f32(p[3], "oy")?,
            trigger: parse_bool(p[4], "trigger")?, debug: if p.len() == 6 { parse_bool(p[5], "debug")? } else { false },
        }),
        _ => Err(format!("Definición hitbox inválida '{}'", v)),
    }
}

fn parse_category_line(cat: &mut RmlCategory, line: &str) -> Result<(), String> {
    if let Some(rest) = line.strip_prefix("frame").filter(|r| r.starts_with(char::is_whitespace)) {
        let (path, tail) = parse_quoted(rest)?;
        if !tail.trim().is_empty() { return Err(format!("Texto inesperado tras frame: '{}'", tail.trim())); }
        cat.frames.push(path.replace('\\', "/"));
        return Ok(());
    }
    if let Some(rest) = line.strip_prefix("sensor").filter(|r| r.starts_with(char::is_whitespace)) {
        let (name, tail) = parse_quoted(rest)?;
        let p: Vec<&str> = tail.split_whitespace().collect();
        let sensor = match p.first().copied() {
            Some("rect") if p.len() == 7 => RmlSensor {
                name, enabled: parse_bool(p[5], "enabled")?, trigger: parse_bool(p[6], "trigger")?,
                shape: RmlSensorShape::Rect { w: parse_f32(p[1], "w")?, h: parse_f32(p[2], "h")?, ox: parse_f32(p[3], "ox")?, oy: parse_f32(p[4], "oy")? },
            },
            Some("circle") if p.len() == 6 => RmlSensor {
                name, enabled: parse_bool(p[4], "enabled")?, trigger: parse_bool(p[5], "trigger")?,
                shape: RmlSensorShape::Circle { r: parse_f32(p[1], "r")?, ox: parse_f32(p[2], "ox")?, oy: parse_f32(p[3], "oy")? },
            },
            _ => return Err(format!("Definición sensor inválida '{}'", line)),
        };
        cat.sensors.push(sensor);
        return Ok(());
    }
    let (k, v) = split_kv(line)?;
    match k {
        "fps" => {
            let f = parse_f32(v, "fps")?;
            if f <= 0.0 { return Err("fps debe ser > 0".into()); }
            cat.fps = f;
        }
        "loop" => cat.loop_mode = match v {
            "loop" => RmlLoopMode::Loop, "once" => RmlLoopMode::Once, "pingpong" => RmlLoopMode::PingPong,
            _ => return Err(format!("Modo loop inválido '{}'", v)),
        },
        "pivot" => cat.pivot = if v == "auto" { RmlPivot::Auto } else {
            let (xs, ys) = v.split_once(',').ok_or_else(|| "pivot requiere 'auto' o 'px, py'".to_string())?;
            RmlPivot::Fixed(parse_f32(xs, "pivot_x")?, parse_f32(ys, "pivot_y")?)
        },
        "hitbox" => cat.hitbox = parse_hitbox_val(v)?,
        _ => return Err(format!("Propiedad category desconocida '{}'", k)),
    }
    Ok(())
}

enum ParseState { Header, Top, Settings, Category(RmlCategory) }

pub fn parse_rml(text: &str) -> Result<RmlSprite, String> {
    let (mut doc, mut state) = (RmlSprite::empty(), ParseState::Header);
    for (line_no, raw) in text.lines().enumerate() {
        let line = strip_comment(raw).trim();
        if line.is_empty() { continue; }
        let res: Result<(), String> = match &mut state {
            ParseState::Header => {
                let Some(ver_s) = line.strip_prefix("rml").filter(|r| r.starts_with(char::is_whitespace)) else {
                    return Err(format!("Línea {}: se esperaba cabecera 'rml 1'", line_no + 1));
                };
                let ver: u32 = ver_s.trim().parse().map_err(|_| format!("Línea {}: versión RML inválida", line_no + 1))?;
                if ver != 1 { return Err(format!("Línea {}: versión RML no soportada '{}'", line_no + 1, ver)); }
                doc.version = ver; state = ParseState::Top; Ok(())
            }
            ParseState::Top => {
                if let Some(rest) = line.strip_prefix("settings") {
                    if rest.trim() != "{" { Err("Se esperaba 'settings {'".into()) } else { state = ParseState::Settings; Ok(()) }
                } else if let Some(rest) = line.strip_prefix("category").filter(|r| r.starts_with(char::is_whitespace)) {
                    let (name, tail) = parse_quoted(rest)?;
                    if tail.trim() != "{" { Err("Se esperaba '{' tras nombre de category".into()) }
                    else { state = ParseState::Category(RmlCategory { name, ..RmlCategory::default() }); Ok(()) }
                } else { Err(format!("Bloque superior desconocido '{}'", line)) }
            }
            ParseState::Settings => if line == "}" { state = ParseState::Top; Ok(()) } else { parse_settings_line(&mut doc.settings, line) },
            ParseState::Category(cat) => if line == "}" {
                let finished = std::mem::replace(cat, RmlCategory::default());
                doc.categories.push(finished); state = ParseState::Top; Ok(())
            } else { parse_category_line(cat, line) },
        };
        res.map_err(|e| format!("Línea {}: {}", line_no + 1, e))?;
    }
    match state {
        ParseState::Header => Err("Archivo .rml vacío o sin cabecera 'rml 1'".into()),
        ParseState::Settings | ParseState::Category(_) => Err("Bloque sin cerrar '}' en archivo .rml".into()),
        ParseState::Top => Ok(doc),
    }
}
