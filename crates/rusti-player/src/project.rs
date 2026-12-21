use crate::nodes::{load_and_merge_extra_scripts, parse_nodes_or_infer, NodeDef};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSettings {
    #[serde(rename = "fpsMode", default = "default_fps_mode")]
    pub fps_mode: String,
    #[serde(rename = "targetFps", default = "default_target_fps")]
    pub target_fps: u32,
}

fn default_fps_mode() -> String {
    "delta_time".to_string()
}

fn default_target_fps() -> u32 {
    60
}

impl Default for ProjectSettings {
    fn default() -> Self {
        Self {
            fps_mode: default_fps_mode(),
            target_fps: default_target_fps(),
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

#[derive(Debug, Clone)]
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
}

#[derive(Debug, Clone)]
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

#[derive(Debug, Clone)]
pub struct SpriteDef {
    pub name: String,
    pub is_stage: bool,
    pub folder: String,
    pub hitbox: HitboxConfig,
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
    pub blocks: HashMap<String, BlockDef>,
    pub nodes: Vec<NodeDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TilePaletteEntry {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub solid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TileLayer {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub solid: bool,
    #[serde(default)]
    pub data: Vec<u32>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TilemapData {
    #[serde(default = "default_tilemap_name")]
    pub name: String,
    #[serde(rename = "tileSize", default = "default_tile_size")]
    pub tile_size: f32,
    #[serde(default = "default_cols")]
    pub cols: usize,
    #[serde(default = "default_rows")]
    pub rows: usize,
    #[serde(default)]
    pub palette: Vec<TilePaletteEntry>,
    #[serde(default)]
    pub layers: Vec<TileLayer>,
}

fn default_tilemap_name() -> String {
    "mapa_1".to_string()
}

fn default_tile_size() -> f32 {
    32.0
}

fn default_cols() -> usize {
    15
}

fn default_rows() -> usize {
    12
}

impl TilemapData {
    pub fn palette_entry(&self, tile_id: u32) -> Option<&TilePaletteEntry> {
        self.palette.iter().find(|p| p.id == tile_id)
    }

    pub fn layer_index(&self, layer_id: &str) -> Option<usize> {
        self.layers
            .iter()
            .position(|l| l.id == layer_id || l.name == layer_id)
    }

    pub fn in_bounds(&self, col: isize, row: isize) -> bool {
        col >= 0 && row >= 0 && (col as usize) < self.cols && (row as usize) < self.rows
    }

    pub fn get_tile(&self, layer_id: &str, col: isize, row: isize) -> u32 {
        if !self.in_bounds(col, row) {
            return 0;
        }
        let Some(idx_layer) = self.layer_index(layer_id) else {
            return 0;
        };
        let idx = (row as usize) * self.cols + (col as usize);
        self.layers[idx_layer].data.get(idx).copied().unwrap_or(0)
    }

    pub fn set_tile(&mut self, layer_id: &str, col: isize, row: isize, tile_id: u32) -> bool {
        if !self.in_bounds(col, row) {
            return false;
        }
        let Some(idx_layer) = self.layer_index(layer_id) else {
            return false;
        };
        let idx = (row as usize) * self.cols + (col as usize);
        let layer = &mut self.layers[idx_layer];
        let needed = self.cols * self.rows;
        if layer.data.len() < needed {
            layer.data.resize(needed, 0);
        }
        if layer.data[idx] == tile_id {
            return false;
        }
        layer.data[idx] = tile_id;
        true
    }
}

#[derive(Debug, Clone)]
pub struct RustiProject {
    pub name: String,
    pub root_path: PathBuf,
    pub settings: ProjectSettings,
    pub objects: Vec<SpriteDef>,
    pub tilemaps: Vec<TilemapData>,
}

fn read_json_file(path: &Path) -> Result<Value, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("No se pudo leer '{}': {}", path.display(), e))?;
    serde_json::from_str(&raw)
        .map_err(|e| format!("JSON inválido en '{}': {}", path.display(), e))
}

pub fn parse_blocks(val: &Value) -> HashMap<String, BlockDef> {
    let mut map = HashMap::new();
    let Some(obj) = val.as_object() else {
        return map;
    };
    for (id, bval) in obj {
        let Some(bobj) = bval.as_object() else {
            continue;
        };
        let opcode = bobj
            .get("opcode")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if opcode.is_empty() {
            continue;
        }
        let next = bobj
            .get("next")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let parent = bobj
            .get("parent")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let inputs = bobj
            .get("inputs")
            .and_then(|v| v.as_object())
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        let fields = bobj
            .get("fields")
            .and_then(|v| v.as_object())
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        let top_level = bobj
            .get("topLevel")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let shadow = bobj
            .get("shadow")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let collapsed = bobj
            .get("collapsed")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        map.insert(
            id.clone(),
            BlockDef {
                opcode,
                next,
                parent,
                inputs,
                fields,
                top_level,
                shadow,
                collapsed,
            },
        );
    }
    map
}

fn parse_sprite(dir: &Path) -> Result<SpriteDef, String> {
    let obj_path = dir.join("object.json");
    let obj = read_json_file(&obj_path)?;

    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_else(|| {
            dir.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Sprite")
        })
        .to_string();
    let is_stage = obj
        .get("isStage")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let folder = obj
        .get("folder")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let hitbox: HitboxConfig = obj
        .get("hitbox")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    let x = obj.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let y = obj.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let size = obj.get("size").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
    let direction = obj
        .get("direction")
        .and_then(|v| v.as_f64())
        .unwrap_or(90.0) as f32;
    let visible = obj
        .get("visible")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let layer_order = obj
        .get("layerOrder")
        .and_then(|v| v.as_i64())
        .unwrap_or(if is_stage { 0 } else { 1 }) as i32;
    let current_costume = obj
        .get("currentCostume")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let rotation_style = obj
        .get("rotationStyle")
        .and_then(|v| v.as_str())
        .unwrap_or("all around")
        .to_string();

    // Parse Scratch variable map: { id: [name, initialValue] }
    let mut variables = HashMap::new();
    if let Some(vars_obj) = obj.get("variables").and_then(|v| v.as_object()) {
        for (_id, entry) in vars_obj {
            if let Some(arr) = entry.as_array() {
                if arr.len() >= 2 {
                    if let Some(var_name) = arr[0].as_str() {
                        variables.insert(var_name.to_string(), arr[1].clone());
                    }
                }
            }
        }
    }

    let mut costumes = Vec::new();
    if let Some(arr) = obj.get("costumes").and_then(|v| v.as_array()) {
        for c in arr {
            let file = c
                .get("file")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let c_name = c
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("costume")
                .to_string();
            let data_format = c
                .get("dataFormat")
                .and_then(|v| v.as_str())
                .unwrap_or("svg")
                .to_lowercase();
            let bitmap_resolution = c
                .get("bitmapResolution")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0)
                .max(0.5) as f32;
            let has_rotation_center =
                c.get("rotationCenterX").is_some() && c.get("rotationCenterY").is_some();
            let rotation_center_x = c
                .get("rotationCenterX")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as f32;
            let rotation_center_y = c
                .get("rotationCenterY")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as f32;
            let full_path = dir.join(&file);
            let logical_size = crate::costume_metrics::probe_costume_logical_size(
                &full_path,
                &data_format,
                bitmap_resolution,
            );
            costumes.push(CostumeRef {
                name: c_name,
                data_format,
                full_path,
                file,
                rotation_center_x,
                rotation_center_y,
                has_rotation_center,
                bitmap_resolution,
                logical_size,
            });
        }
    }

    let nodes = parse_nodes_or_infer(&obj, !costumes.is_empty(), hitbox.shape != "none");

    let blocks_path = dir.join("blocks.json");
    let mut blocks = if blocks_path.is_file() {
        let bval = read_json_file(&blocks_path)?;
        parse_blocks(&bval)
    } else {
        HashMap::new()
    };
    load_and_merge_extra_scripts(dir, &nodes, &mut blocks)?;

    Ok(SpriteDef {
        name,
        is_stage,
        folder,
        hitbox,
        x,
        y,
        size,
        direction,
        visible,
        layer_order,
        current_costume,
        rotation_style,
        variables,
        costumes,
        blocks,
        nodes,
    })
}

impl RustiProject {
    pub fn load_from_folder(root: impl AsRef<Path>) -> Result<Self, String> {
        let root_path = root.as_ref().to_path_buf();
        let manifest_path = root_path.join("project.rusti.json");
        if !manifest_path.is_file() {
            return Err(format!(
                "No se encontró project.rusti.json en '{}'",
                root_path.display()
            ));
        }

        let manifest = read_json_file(&manifest_path)?;
        let name = manifest
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Proyecto Rusti")
            .to_string();
        let settings: ProjectSettings = manifest
            .get("settings")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();

        let objects_root = root_path.join("objects");
        let mut folder_names: Vec<String> = manifest
            .get("objectsOrder")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        if objects_root.is_dir() {
            if let Ok(entries) = fs::read_dir(&objects_root) {
                let mut discovered: Vec<String> = entries
                    .flatten()
                    .filter(|e| e.path().is_dir() && e.path().join("object.json").is_file())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect();
                discovered.sort();
                for d in discovered {
                    if !folder_names.iter().any(|n| n.eq_ignore_ascii_case(&d)) {
                        folder_names.push(d);
                    }
                }
            }
        }

        let mut objects = Vec::new();
        for folder_name in folder_names {
            let dir = objects_root.join(&folder_name);
            if !dir.join("object.json").is_file() {
                continue;
            }
            objects.push(parse_sprite(&dir)?);
        }

        let mut tilemaps = Vec::new();
        let tilemaps_root = root_path.join("tilemaps");
        if tilemaps_root.is_dir() {
            let mut files: Vec<PathBuf> = fs::read_dir(&tilemaps_root)
                .map_err(|e| format!("Error leyendo tilemaps/: {}", e))?
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|s| s.to_lowercase().ends_with(".tilemap.json"))
                            .unwrap_or(false)
                })
                .collect();
            files.sort();
            for p in files {
                let val = read_json_file(&p)?;
                if let Ok(tm) = serde_json::from_value::<TilemapData>(val) {
                    tilemaps.push(tm);
                }
            }
        }

        Ok(Self {
            name,
            root_path,
            settings,
            objects,
            tilemaps,
        })
    }
}

