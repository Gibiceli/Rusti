//! Multi-scene (`Rooms`) data model, JSON loader/saver, and runtime state.

use crate::project_types::{DEFAULT_STAGE_HEIGHT, DEFAULT_STAGE_WIDTH};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_room_w() -> u32 {
    DEFAULT_STAGE_WIDTH
}

fn default_room_h() -> u32 {
    DEFAULT_STAGE_HEIGHT
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomAssetStamp {
    pub object: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<usize>,
    pub x: f32,
    pub y: f32,
    #[serde(rename = "scaleX", default = "default_one")]
    pub scale_x: f32,
    #[serde(rename = "scaleY", default = "default_one")]
    pub scale_y: f32,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default = "default_one")]
    pub alpha: f32,
    #[serde(rename = "flipX", default)]
    pub flip_x: bool,
    #[serde(rename = "flipY", default)]
    pub flip_y: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomInstanceDef {
    pub object: String,
    pub x: f32,
    pub y: f32,
    #[serde(rename = "scaleX", default, skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<f32>,
    #[serde(rename = "scaleY", default, skip_serializing_if = "Option::is_none")]
    pub scale_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RoomLayerKind {
    Background {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 4]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image: Option<String>,
        #[serde(rename = "parallaxX", default = "default_one")]
        parallax_x: f32,
        #[serde(rename = "parallaxY", default = "default_one")]
        parallax_y: f32,
        #[serde(rename = "tileX", default)]
        tile_x: bool,
        #[serde(rename = "tileY", default)]
        tile_y: bool,
        #[serde(rename = "offsetX", default)]
        offset_x: f32,
        #[serde(rename = "offsetY", default)]
        offset_y: f32,
    },
    Tilemap {
        tilemap: String,
        #[serde(rename = "offsetX", default)]
        offset_x: f32,
        #[serde(rename = "offsetY", default)]
        offset_y: f32,
    },
    Assets {
        #[serde(default)]
        items: Vec<RoomAssetStamp>,
    },
    Instances {
        #[serde(default)]
        items: Vec<RoomInstanceDef>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomLayer {
    pub name: String,
    #[serde(default)]
    pub depth: i32,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(flatten)]
    pub kind: RoomLayerKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomDef {
    pub name: String,
    #[serde(default = "default_room_w")]
    pub width: u32,
    #[serde(default = "default_room_h")]
    pub height: u32,
    #[serde(rename = "backgroundColor", default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<[u8; 4]>,
    #[serde(rename = "clampCamera", alias = "clamp_camera", default)]
    pub clamp_camera: bool,
    #[serde(default)]
    pub layers: Vec<RoomLayer>,
}

impl Default for RoomDef {
    fn default() -> Self {
        Self {
            name: "sala_1".to_string(),
            width: DEFAULT_STAGE_WIDTH,
            height: DEFAULT_STAGE_HEIGHT,
            background_color: None,
            clamp_camera: false,
            layers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RoomRuntimeState {
    pub active_room_name: Option<String>,
    pub active_room_idx: Option<usize>,
    pub pending_room_goto: Option<String>,
    pub active_room_width: u32,
    pub active_room_height: u32,
    pub active_tilemap_indices: Vec<usize>,
}

impl RoomRuntimeState {
    pub fn from_stage(width: u32, height: u32) -> Self {
        Self {
            active_room_name: None,
            active_room_idx: None,
            pending_room_goto: None,
            active_room_width: width,
            active_room_height: height,
            active_tilemap_indices: Vec::new(),
        }
    }
}

/// Discovers and loads `rooms/*.room.json`, respecting `rooms_order` when provided.
/// Projects without `rooms/` or with an empty folder return `Ok(Vec::new())`.
pub fn load_rooms_from_folder(root: &Path, rooms_order: &[String]) -> Result<Vec<RoomDef>, String> {
    let rooms_root = root.join("rooms");
    if !rooms_root.is_dir() {
        return Ok(Vec::new());
    }
    let mut files: Vec<PathBuf> = fs::read_dir(&rooms_root)
        .map_err(|e| format!("Error leyendo rooms/: {}", e))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|s| s.to_lowercase().ends_with(".room.json"))
        })
        .collect();
    files.sort();
    if files.is_empty() {
        return Ok(Vec::new());
    }

    let mut loaded: Vec<(String, RoomDef)> = Vec::new();
    for p in files {
        let raw = fs::read_to_string(&p)
            .map_err(|e| format!("No se pudo leer '{}': {}", p.display(), e))?;
        let mut room: RoomDef = serde_json::from_str(&raw)
            .map_err(|e| format!("JSON inválido en '{}': {}", p.display(), e))?;
        let stem = p
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|s| s.strip_suffix(".room.json").or_else(|| s.strip_suffix(".ROOM.JSON")))
            .unwrap_or("sala")
            .to_string();
        if room.name.trim().is_empty() {
            room.name = stem.clone();
        }
        room.width = room.width.clamp(160, 32768);
        room.height = room.height.clamp(160, 32768);
        loaded.push((stem, room));
    }

    if rooms_order.is_empty() {
        return Ok(loaded.into_iter().map(|(_, r)| r).collect());
    }

    let mut ordered = Vec::with_capacity(loaded.len());
    let mut used = vec![false; loaded.len()];
    for wanted in rooms_order {
        let w = wanted.trim();
        if let Some(pos) = loaded.iter().enumerate().position(|(i, (stem, r))| {
            !used[i] && (r.name.eq_ignore_ascii_case(w) || stem.eq_ignore_ascii_case(w))
        }) {
            used[pos] = true;
            ordered.push(loaded[pos].1.clone());
        }
    }
    for (i, (_, r)) in loaded.into_iter().enumerate() {
        if !used[i] {
            ordered.push(r);
        }
    }
    Ok(ordered)
}

pub fn save_room_to_folder(root: &Path, room: &RoomDef) -> Result<PathBuf, String> {
    let dir = root.join("rooms");
    fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear '{}': {}", dir.display(), e))?;
    let path = dir.join(format!("{}.room.json", room.name.trim()));
    let json = serde_json::to_string_pretty(room).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("No se pudo escribir '{}': {}", path.display(), e))?;
    Ok(path)
}

