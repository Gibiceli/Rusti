use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Dynamic value used in variables, expressions, and block inputs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Number(f64),
    Text(String),
}

impl Default for Value {
    fn default() -> Self {
        Self::Number(0.0)
    }
}

impl Value {
    pub fn as_number(&self) -> f64 {
        match self {
            Value::Number(n) => *n,
            Value::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Value::Text(s) => s.trim().parse::<f64>().unwrap_or(0.0),
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0,
            Value::Text(s) => !s.is_empty() && s != "false" && s != "0",
        }
    }

    pub fn as_text(&self) -> String {
        match self {
            Value::Text(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => {
                if (n.fract()).abs() < f64::EPSILON {
                    format!("{}", *n as i64)
                } else {
                    format!("{:.2}", n)
                }
            }
        }
    }
}

/// Soft RGBA color representation (0..=255).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    #[serde(default = "default_alpha")]
    pub a: u8,
}

fn default_alpha() -> u8 {
    255
}

impl ColorRgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
}

impl Default for ColorRgba {
    fn default() -> Self {
        Self::rgb(120, 170, 230)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform2D {
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default = "default_one")]
    pub scale_x: f32,
    #[serde(default = "default_one")]
    pub scale_y: f32,
}

fn default_one() -> f32 {
    1.0
}

impl Default for Transform2D {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            rotation: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Collider2D {
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub is_trigger: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ObjectKind {
    Rect {
        width: f32,
        height: f32,
        #[serde(default)]
        rounding: f32,
    },
    Circle {
        radius: f32,
    },
    Text {
        content: String,
        #[serde(default = "default_font_size")]
        font_size: f32,
    },
    Button {
        label: String,
        width: f32,
        height: f32,
    },
    Panel {
        width: f32,
        height: f32,
        #[serde(default = "default_rounding")]
        rounding: f32,
    },
    Sprite {
        asset: String,
        width: f32,
        height: f32,
    },
    Empty,
}

fn default_font_size() -> f32 {
    20.0
}

fn default_rounding() -> f32 {
    10.0
}

impl ObjectKind {
    pub fn bounds(&self) -> (f32, f32) {
        match self {
            ObjectKind::Rect { width, height, .. }
            | ObjectKind::Button { width, height, .. }
            | ObjectKind::Panel { width, height, .. }
            | ObjectKind::Sprite { width, height, .. } => (*width, *height),
            ObjectKind::Circle { radius } => (radius * 2.0, radius * 2.0),
            ObjectKind::Text { content, font_size } => {
                ((content.len().max(1) as f32) * font_size * 0.55, *font_size * 1.2)
            }
            ObjectKind::Empty => (16.0, 16.0),
        }
    }
}

/// A reusable object definition stored in `objects/<id>.obj.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub z_index: i32,
    #[serde(default)]
    pub transform: Transform2D,
    #[serde(default)]
    pub color: ColorRgba,
    pub visual: ObjectKind,
    #[serde(default)]
    pub collider: Option<Collider2D>,
    #[serde(default)]
    pub variables: BTreeMap<String, Value>,
    #[serde(default)]
    pub tags: Vec<String>,
}

fn default_true() -> bool {
    true
}

impl ObjectDef {
    pub fn new_rect(id: impl Into<String>, name: impl Into<String>, width: f32, height: f32) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            folder: None,
            parent: None,
            visible: true,
            z_index: 0,
            transform: Transform2D::default(),
            color: ColorRgba::default(),
            visual: ObjectKind::Rect {
                width,
                height,
                rounding: 8.0,
            },
            collider: Some(Collider2D {
                width,
                height,
                is_trigger: false,
            }),
            variables: BTreeMap::new(),
            tags: Vec::new(),
        }
    }
}

/// A scene stored in `scenes/<id>.scene.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: String,
    pub name: String,
    #[serde(default = "default_bg")]
    pub background: ColorRgba,
    /// Ordered list of object IDs present in this scene.
    #[serde(default)]
    pub objects: Vec<String>,
}

fn default_bg() -> ColorRgba {
    ColorRgba::rgb(22, 24, 29)
}

