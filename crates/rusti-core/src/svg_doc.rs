//! Pure-Rust SVG document model, layers, serializer, and round-trip parser.

use std::fmt::Write as _;

#[path = "svg_parse.rs"]
mod parse;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);
    pub const BLACK: Self = Self::new(0, 0, 0, 255);
    pub const WHITE: Self = Self::new(255, 255, 255, 255);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
    pub fn alpha_f32(self) -> f32 {
        self.a as f32 / 255.0
    }
    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }
    pub fn with_alpha_f32(self, a: f32) -> Self {
        Self { a: (a.clamp(0.0, 1.0) * 255.0).round() as u8, ..self }
    }

    pub fn from_hex(raw: &str) -> Option<Self> {
        let hex = raw.trim().strip_prefix('#')?;
        if !hex.is_ascii() { return None; }
        match hex.len() {
            3 => Some(Self::new(
                u8::from_str_radix(&hex[0..1], 16).ok()? * 17,
                u8::from_str_radix(&hex[1..2], 16).ok()? * 17,
                u8::from_str_radix(&hex[2..3], 16).ok()? * 17,
                255,
            )),
            6 => Some(Self::new(
                u8::from_str_radix(&hex[0..2], 16).ok()?,
                u8::from_str_radix(&hex[2..4], 16).ok()?,
                u8::from_str_radix(&hex[4..6], 16).ok()?,
                255,
            )),
            8 => Some(Self::new(
                u8::from_str_radix(&hex[0..2], 16).ok()?,
                u8::from_str_radix(&hex[2..4], 16).ok()?,
                u8::from_str_radix(&hex[4..6], 16).ok()?,
                u8::from_str_radix(&hex[6..8], 16).ok()?,
            )),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform2D {
    pub tx: f32,
    pub ty: f32,
    pub sx: f32,
    pub sy: f32,
    pub rot_deg: f32,
}

impl Default for Transform2D {
    fn default() -> Self {
        Self { tx: 0.0, ty: 0.0, sx: 1.0, sy: 1.0, rot_deg: 0.0 }
    }
}

impl Transform2D {
    pub fn is_identity(&self) -> bool {
        self.tx.abs() < 1e-6
            && self.ty.abs() < 1e-6
            && (self.sx - 1.0).abs() < 1e-6
            && (self.sy - 1.0).abs() < 1e-6
            && self.rot_deg.abs() < 1e-6
    }

    /// Applies SVG order: `translate(tx, ty) rotate(rot_deg) scale(sx, sy)`.
    pub fn apply_point(&self, x: f32, y: f32) -> (f32, f32) {
        let (xs, ys) = (x * self.sx, y * self.sy);
        let (sin, cos) = self.rot_deg.to_radians().sin_cos();
        (xs * cos - ys * sin + self.tx, xs * sin + ys * cos + self.ty)
    }

    pub fn inverse_apply_point(&self, px: f32, py: f32) -> Option<(f32, f32)> {
        if !self.sx.is_finite() || !self.sy.is_finite() || !self.tx.is_finite()
            || !self.ty.is_finite() || !self.rot_deg.is_finite()
            || self.sx.abs() < 1e-6 || self.sy.abs() < 1e-6 {
            return None;
        }
        let (dx, dy) = (px - self.tx, py - self.ty);
        let (sin, cos) = (-self.rot_deg).to_radians().sin_cos();
        let (lx, ly) = ((dx * cos - dy * sin) / self.sx, (dx * sin + dy * cos) / self.sy);
        (lx.is_finite() && ly.is_finite()).then_some((lx, ly))
    }

    pub fn to_svg_attr(&self) -> Option<String> {
        if self.is_identity() {
            return None;
        }
        let mut parts = Vec::with_capacity(3);
        if self.tx.abs() >= 1e-6 || self.ty.abs() >= 1e-6 {
            parts.push(format!("translate({} {})", fmt_f(self.tx), fmt_f(self.ty)));
        }
        if self.rot_deg.abs() >= 1e-6 {
            parts.push(format!("rotate({})", fmt_f(self.rot_deg)));
        }
        if (self.sx - 1.0).abs() >= 1e-6 || (self.sy - 1.0).abs() >= 1e-6 {
            parts.push(format!("scale({} {})", fmt_f(self.sx), fmt_f(self.sy)));
        }
        Some(parts.join(" "))
    }

    pub fn from_svg_attr(raw: &str) -> Self {
        let mut t = Self::default();
        let mut rest = raw;
        while let Some(open) = rest.find('(') {
            let name = rest[..open].trim().to_ascii_lowercase();
            let after = &rest[open + 1..];
            let Some(close) = after.find(')') else { break };
            let nums = parse::parse_nums(&after[..close]);
            match name.as_str() {
                "translate" if !nums.is_empty() => {
                    t.tx = nums[0];
                    t.ty = nums.get(1).copied().unwrap_or(0.0);
                }
                "rotate" if !nums.is_empty() => t.rot_deg = nums[0],
                "scale" if !nums.is_empty() => {
                    t.sx = nums[0];
                    t.sy = nums.get(1).copied().unwrap_or(nums[0]);
                }
                _ => {}
            }
            rest = &after[close + 1..];
        }
        t
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SvgStyle {
    pub fill: Option<Rgba8>,
    pub stroke: Option<Rgba8>,
    pub stroke_width: f32,
    pub opacity: f32,
}

impl Default for SvgStyle {
    fn default() -> Self {
        Self { fill: Some(Rgba8::BLACK), stroke: None, stroke_width: 1.0, opacity: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SvgShapeKind {
    Rect { x: f32, y: f32, w: f32, h: f32, rx: f32 },
    Ellipse { cx: f32, cy: f32, rx: f32, ry: f32 },
    Line { x1: f32, y1: f32, x2: f32, y2: f32 },
    Path { commands: Vec<PathCmd> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SvgShape {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub style: SvgStyle,
    pub transform: Transform2D,
    pub kind: SvgShapeKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SvgLayer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub shapes: Vec<SvgShape>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SvgDocument {
    pub width: f32,
    pub height: f32,
    pub layers: Vec<SvgLayer>,
    pub next_id: u64,
}

impl Default for SvgDocument {
    fn default() -> Self {
        Self::new(64.0, 64.0)
    }
}

impl SvgDocument {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width: if width.is_finite() && width > 0.0 { width.max(1.0) } else { 64.0 },
            height: if height.is_finite() && height > 0.0 { height.max(1.0) } else { 64.0 },
            layers: vec![SvgLayer {
                id: 1,
                name: "Capa 1".to_string(),
                visible: true,
                locked: false,
                shapes: Vec::new(),
            }],
            next_id: 2,
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    pub fn to_svg_string(&self) -> String {
        let mut out = String::with_capacity(512);
        let _ = writeln!(
            out,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
            fmt_f(self.width),
            fmt_f(self.height),
            fmt_f(self.width),
            fmt_f(self.height)
        );
        for layer in &self.layers {
            let _ = write!(
                out,
                r#"  <g id="layer-{}" data-rusti-layer="{}""#,
                layer.id,
                esc(&layer.name)
            );
            if !layer.visible {
                out.push_str(r#" display="none""#);
            }
            if layer.locked {
                out.push_str(r#" data-locked="true""#);
            }
            out.push_str(">\n");
            for s in &layer.shapes {
                write_shape(&mut out, s);
            }
            out.push_str("  </g>\n");
        }
        out.push_str("</svg>\n");
        out
    }

    pub fn from_svg_string(src: &str) -> Result<Self, String> {
        parse::parse_svg(src)
    }
}

fn fmt_f(v: f32) -> String {
    if !v.is_finite() { return "0".into(); }
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.into() }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn write_shape(out: &mut String, s: &SvgShape) {
    let tag = match &s.kind {
        SvgShapeKind::Rect { .. } => "rect",
        SvgShapeKind::Ellipse { .. } => "ellipse",
        SvgShapeKind::Line { .. } => "line",
        SvgShapeKind::Path { .. } => "path",
    };
    let _ = write!(out, r#"    <{tag} id="shape-{}" data-rusti-name="{}""#, s.id, esc(&s.name));
    match &s.kind {
        SvgShapeKind::Rect { x, y, w, h, rx } => {
            let _ = write!(out, r#" x="{}" y="{}" width="{}" height="{}""#, fmt_f(*x), fmt_f(*y), fmt_f(*w), fmt_f(*h));
            if *rx > 0.0 { let _ = write!(out, r#" rx="{}""#, fmt_f(*rx)); }
        }
        SvgShapeKind::Ellipse { cx, cy, rx, ry } => {
            let _ = write!(out, r#" cx="{}" cy="{}" rx="{}" ry="{}""#, fmt_f(*cx), fmt_f(*cy), fmt_f(*rx), fmt_f(*ry));
        }
        SvgShapeKind::Line { x1, y1, x2, y2 } => {
            let _ = write!(out, r#" x1="{}" y1="{}" x2="{}" y2="{}""#, fmt_f(*x1), fmt_f(*y1), fmt_f(*x2), fmt_f(*y2));
        }
        SvgShapeKind::Path { commands } => {
            let mut d = String::new();
            for (i, c) in commands.iter().enumerate() {
                if i > 0 { d.push(' '); }
                match c {
                    PathCmd::MoveTo(x, y) => { let _ = write!(d, "M {} {}", fmt_f(*x), fmt_f(*y)); }
                    PathCmd::LineTo(x, y) => { let _ = write!(d, "L {} {}", fmt_f(*x), fmt_f(*y)); }
                    PathCmd::QuadTo(qx, qy, x, y) => { let _ = write!(d, "Q {} {} {} {}", fmt_f(*qx), fmt_f(*qy), fmt_f(*x), fmt_f(*y)); }
                    PathCmd::CubicTo(a, b, c, d2, x, y) => {
                        let _ = write!(d, "C {} {} {} {} {} {}", fmt_f(*a), fmt_f(*b), fmt_f(*c), fmt_f(*d2), fmt_f(*x), fmt_f(*y));
                    }
                    PathCmd::Close => d.push('Z'),
                }
            }
            let _ = write!(out, r#" d="{d}""#);
        }
    }
    match s.style.fill {
        Some(c) => {
            let _ = write!(out, r#" fill="{}""#, c.to_hex());
            if c.a < 255 { let _ = write!(out, r#" fill-opacity="{}""#, fmt_f(c.alpha_f32())); }
        }
        None => out.push_str(r#" fill="none""#),
    }
    if let Some(c) = s.style.stroke {
        let _ = write!(out, r#" stroke="{}" stroke-width="{}""#, c.to_hex(), fmt_f(s.style.stroke_width));
        if c.a < 255 { let _ = write!(out, r#" stroke-opacity="{}""#, fmt_f(c.alpha_f32())); }
    }
    if (s.style.opacity - 1.0).abs() >= 1e-4 {
        let _ = write!(out, r#" opacity="{}""#, fmt_f(s.style.opacity));
    }
    if let Some(tf) = s.transform.to_svg_attr() {
        let _ = write!(out, r#" transform="{tf}""#);
    }
    if !s.visible {
        out.push_str(r#" display="none""#);
    }
    out.push_str("/>\n");
}
