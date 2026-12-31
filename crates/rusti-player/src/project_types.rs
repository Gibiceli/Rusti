use crate::animation::AnimationDef;
use crate::nineslice::NineSlice;
use crate::nodes::NodeDef;
use crate::sounds::SoundAsset;
use crate::tilemap::TilemapData;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSettings {
    #[serde(rename = "fpsMode", default = "default_fps_mode")]
    pub fps_mode: String,
    #[serde(rename = "targetFps", default = "default_target_fps")]
    pub target_fps: u32,
    #[serde(rename = "stageWidth", default = "default_stage_width")]
    pub stage_width: u32,
    #[serde(rename = "stageHeight", default = "default_stage_height")]
    pub stage_height: u32,
    #[serde(rename = "smoothTextures", default = "default_smooth_textures")]
    pub smooth_textures: bool,
    #[serde(default)]
    pub vsync: bool,
    #[serde(rename = "renderScale", default = "default_one_f32")]
    pub render_scale: f32,
    #[serde(rename = "antialiasingStrength", default = "default_one_f32")]
    pub antialiasing_strength: f32,
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(rename = "debugMode", default)]
    pub debug_mode: bool,
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_fps_mode() -> String {
    "delta_time".to_string()
}

fn default_target_fps() -> u32 {
    60
}

pub const DEFAULT_STAGE_WIDTH: u32 = 480;
pub const DEFAULT_STAGE_HEIGHT: u32 = 360;

fn default_stage_width() -> u32 {
    DEFAULT_STAGE_WIDTH
}

fn default_stage_height() -> u32 {
    DEFAULT_STAGE_HEIGHT
}

fn default_smooth_textures() -> bool {
    true
}

impl Default for ProjectSettings {
    fn default() -> Self {
        Self {
            fps_mode: default_fps_mode(),
            target_fps: default_target_fps(),
            stage_width: default_stage_width(),
            stage_height: default_stage_height(),
            smooth_textures: default_smooth_textures(),
            vsync: false,
            render_scale: 1.0,
            antialiasing_strength: 1.0,
            fullscreen: false,
            debug_mode: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HitboxConfig {
    #[serde(default = "default_hitbox_shape")]
    pub shape: String,
    #[serde(default = "default_dim")]
    pub width: f32,
    #[serde(default = "default_dim")]
    pub height: f32,
    #[serde(default = "default_radius")]
    pub radius: f32,
    #[serde(rename = "offsetX", default)]
    pub offset_x: f32,
    #[serde(rename = "offsetY", default)]
    pub offset_y: f32,
    #[serde(rename = "isTrigger", default)]
    pub is_trigger: bool,
    #[serde(rename = "debugVisible", default)]
    pub debug_visible: bool,
}

fn default_hitbox_shape() -> String {
    "none".to_string()
}

fn default_dim() -> f32 {
    64.0
}

fn default_radius() -> f32 {
    32.0
}

impl Default for HitboxConfig {
    fn default() -> Self {
        Self {
            shape: default_hitbox_shape(),
            width: 64.0,
            height: 64.0,
            radius: 32.0,
            offset_x: 0.0,
            offset_y: 0.0,
            is_trigger: false,
            debug_visible: false,
        }
    }
}

fn default_hitbox_enabled() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedHitbox {
    pub name: String,
    #[serde(rename = "nodeId", default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    #[serde(default = "default_hitbox_enabled")]
    pub enabled: bool,
    #[serde(flatten)]
    pub config: HitboxConfig,
}

#[derive(Debug, Clone, Deserialize)]
struct CostumeMeta {
    #[serde(default, rename = "nineSlice")]
    nine_slice: Option<NineSlice>,
    #[serde(default, rename = "svgScale", alias = "svg_scale")]
    svg_scale: Option<u8>,
}

/// Retrocompatible alias for costume metadata (`CostumeRef`).
pub type CostumeDef = CostumeRef;

#[derive(Debug, Clone, PartialEq)]
pub struct CostumeRef {
    pub name: String,
    pub data_format: String,
    pub file: String,
    pub full_path: PathBuf,
    pub rotation_center_x: f32,
    pub rotation_center_y: f32,
    pub has_rotation_center: bool,
    pub bitmap_resolution: f32,
    pub logical_size: Option<(f32, f32)>,
    pub nine_slice: Option<NineSlice>,
    /// SVG raster scale (`1`, `2`, `4`, `8`). `None` defaults to `4x` for `.svg` and is ignored for raster images.
    pub svg_scale: Option<u8>,
}

impl CostumeRef {
    pub fn parse_nine_slice(val: &Value) -> Option<NineSlice> {
        serde_json::from_value::<CostumeMeta>(val.clone())
            .ok()
            .and_then(|m| m.nine_slice)
            .map(NineSlice::sanitized)
    }

    pub fn parse_svg_scale(val: &Value) -> Option<u8> {
        serde_json::from_value::<CostumeMeta>(val.clone())
            .ok()
            .and_then(|m| m.svg_scale)
            .map(|s| s.clamp(1, 8))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BlockDef {
    pub opcode: String,
    pub next: Option<String>,
    pub parent: Option<String>,
    pub inputs: HashMap<String, Value>,
    pub fields: HashMap<String, Value>,
    pub top_level: bool,
    pub shadow: bool,
    pub collapsed: bool,
}

/// Per-category collision, sensor, and unified pivot data loaded from `sprite.rml`.
#[derive(Debug, Clone, PartialEq)]
pub struct CategoryCollisionDef {
    pub name: String,
    pub pivot: (f32, f32),
    pub hitbox: HitboxConfig,
    pub sensors: Vec<NamedHitbox>,
}

#[derive(Debug, Clone)]
pub struct SpriteDef {
    pub name: String,
    pub is_stage: bool,
    pub folder: String,
    pub spawn_on_start: bool,
    pub tags: Vec<String>,
    pub hitbox: HitboxConfig,
    pub hitboxes: Vec<NamedHitbox>,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub direction: f32,
    pub visible: bool,
    pub layer_order: i32,
    pub current_costume: usize,
    pub rotation_style: String,
    pub variables: HashMap<String, Value>,
    pub costumes: Vec<CostumeRef>,
    pub animations: Vec<AnimationDef>,
    pub rml_sprite: Option<crate::rml::RmlSprite>,
    pub category_defs: Vec<CategoryCollisionDef>,
    pub blocks: HashMap<String, BlockDef>,
    pub nodes: Vec<NodeDef>,
}

#[derive(Debug, Clone)]
pub struct RustiProject {
    pub name: String,
    pub root_path: PathBuf,
    pub settings: ProjectSettings,
    pub extensions: Vec<String>,
    pub events: Vec<String>,
    pub sounds: Vec<SoundAsset>,
    pub objects: Vec<SpriteDef>,
    pub tilemaps: Vec<TilemapData>,
    pub rooms_order: Vec<String>,
    pub initial_room: Option<String>,
    pub rooms: Vec<crate::rooms::RoomDef>,
}

