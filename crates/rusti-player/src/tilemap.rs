use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const TILE_FLIP_X: u8 = 0b0001;
pub const TILE_FLIP_Y: u8 = 0b0010;
pub const TILE_ROT_MASK: u8 = 0b1100;

/// Bitmask: `bit0 = flip_x`, `bit1 = flip_y`, `bits2..3 = rot_90 (0..=3)` clockwise.
#[inline]
pub fn pack_tile_transform(flip_x: bool, flip_y: bool, rot_90: u8) -> u8 {
    (if flip_x { TILE_FLIP_X } else { 0 })
        | (if flip_y { TILE_FLIP_Y } else { 0 })
        | ((rot_90 & 0b11) << 2)
}

#[inline]
pub fn unpack_tile_transform(bits: u8) -> (bool, bool, u8) {
    (
        (bits & TILE_FLIP_X) != 0,
        (bits & TILE_FLIP_Y) != 0,
        (bits & TILE_ROT_MASK) >> 2,
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TilePaletteEntry {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub solid: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transforms: Vec<u8>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tileset: Option<String>,
    #[serde(rename = "solidTiles", default, skip_serializing_if = "Vec::is_empty")]
    pub solid_tiles: Vec<u32>,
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

    pub fn is_tile_id_solid(&self, tile_id: u32) -> bool {
        if tile_id == 0 {
            return false;
        }
        self.solid_tiles.contains(&tile_id)
            || self.palette_entry(tile_id).is_some_and(|e| e.solid)
    }

    pub fn set_tile_id_solid(&mut self, tile_id: u32, solid: bool) {
        if tile_id == 0 {
            return;
        }
        if solid {
            if !self.solid_tiles.contains(&tile_id) {
                self.solid_tiles.push(tile_id);
                self.solid_tiles.sort_unstable();
            }
        } else {
            self.solid_tiles.retain(|&id| id != tile_id);
        }
        if let Some(entry) = self.palette.iter_mut().find(|p| p.id == tile_id) {
            entry.solid = solid;
        }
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

    pub fn get_transform(&self, layer_id: &str, col: isize, row: isize) -> u8 {
        if !self.in_bounds(col, row) {
            return 0;
        }
        let Some(idx_layer) = self.layer_index(layer_id) else {
            return 0;
        };
        let idx = (row as usize) * self.cols + (col as usize);
        self.layers[idx_layer].transforms.get(idx).copied().unwrap_or(0)
    }

    pub fn set_tile(&mut self, layer_id: &str, col: isize, row: isize, tile_id: u32) -> bool {
        self.set_tile_with_transform(layer_id, col, row, tile_id, 0)
    }

    pub fn set_tile_with_transform(
        &mut self,
        layer_id: &str,
        col: isize,
        row: isize,
        tile_id: u32,
        transform: u8,
    ) -> bool {
        if !self.in_bounds(col, row) {
            return false;
        }
        let Some(idx_layer) = self.layer_index(layer_id) else {
            return false;
        };
        let needed = self.cols * self.rows;
        let idx = (row as usize) * self.cols + (col as usize);
        let layer = &mut self.layers[idx_layer];
        if layer.data.len() < needed {
            layer.data.resize(needed, 0);
        }
        let tx = if tile_id == 0 { 0 } else { transform & 0x0F };
        let prev_id = layer.data[idx];
        let prev_tx = layer.transforms.get(idx).copied().unwrap_or(0);
        if prev_id == tile_id && prev_tx == tx {
            return false;
        }
        layer.data[idx] = tile_id;
        if tx != 0 || !layer.transforms.is_empty() {
            if layer.transforms.len() < needed {
                layer.transforms.resize(needed, 0);
            }
            layer.transforms[idx] = tx;
        }
        true
    }

    /// Resizes all layers while preserving existing tiles and transforms in the overlapping region.
    pub fn resize(&mut self, new_cols: usize, new_rows: usize) -> bool {
        let nc = new_cols.clamp(1, 512);
        let nr = new_rows.clamp(1, 512);
        if nc == self.cols && nr == self.rows {
            return false;
        }
        let copy_c = self.cols.min(nc);
        let copy_r = self.rows.min(nr);
        let needed = nc * nr;
        for layer in &mut self.layers {
            let mut next_data = vec![0u32; needed];
            for r in 0..copy_r {
                for c in 0..copy_c {
                    if let Some(&v) = layer.data.get(r * self.cols + c) {
                        next_data[r * nc + c] = v;
                    }
                }
            }
            layer.data = next_data;
            if !layer.transforms.is_empty() {
                let mut next_tx = vec![0u8; needed];
                for r in 0..copy_r {
                    for c in 0..copy_c {
                        if let Some(&v) = layer.transforms.get(r * self.cols + c) {
                            next_tx[r * nc + c] = v;
                        }
                    }
                }
                if next_tx.iter().any(|&t| t != 0) {
                    layer.transforms = next_tx;
                } else {
                    layer.transforms.clear();
                }
            }
        }
        self.cols = nc;
        self.rows = nr;
        true
    }

    pub fn save_to_folder(&self, root: &Path) -> Result<PathBuf, String> {
        let dir = root.join("tilemaps");
        fs::create_dir_all(&dir)
            .map_err(|e| format!("No se pudo crear '{}': {}", dir.display(), e))?;
        let path = dir.join(format!("{}.tilemap.json", self.name.trim()));
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, json)
            .map_err(|e| format!("No se pudo escribir '{}': {}", path.display(), e))?;
        Ok(path)
    }
}

