use serde::{Deserialize, Serialize};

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

