//! Tilemap CRUD and tileset image import isolated inside `work_dir/tilemaps/`.

use crate::object_io::sanitize_name;
use rusti_player::rooms::RoomLayerKind;
use rusti_player::tilemap::{TileLayer, TilemapData};
use rusti_player::RustiProject;
use std::fs;
use std::path::{Path, PathBuf};

/// Returns a safe tilemap filename stem stripped of forbidden path characters.
pub fn sanitize_tilemap_name(raw: &str) -> String {
    let clean = sanitize_name(raw).replace(' ', "_");
    let filtered: String = clean
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
        .collect();
    filtered.trim_matches(['_', '-']).to_string()
}

pub fn unique_tilemap_name(tilemaps: &[TilemapData], base: &str) -> String {
    let stem = sanitize_tilemap_name(base);
    let stem = if stem.is_empty() { "tilemap_1".to_string() } else { stem };
    if !tilemaps.iter().any(|t| t.name.eq_ignore_ascii_case(&stem)) {
        return stem;
    }
    let prefix = if let Some((left, right)) = stem.rsplit_once('_') {
        if !left.is_empty() && right.chars().all(|c| c.is_ascii_digit()) {
            format!("{}_", left)
        } else {
            format!("{}_", stem)
        }
    } else {
        format!("{}_", stem)
    };
    let mut n = 1usize;
    loop {
        let cand = format!("{}{}", prefix, n);
        if !tilemaps.iter().any(|t| t.name.eq_ignore_ascii_case(&cand)) {
            return cand;
        }
        n += 1;
    }
}

/// Computes `(cols, rows)` needed to cover `room_w × room_h` at `tile_size`, clamped to `1..=512`.
pub fn suggested_grid_dims(room_w: u32, room_h: u32, tile_size: f32) -> (usize, usize) {
    let ts = tile_size.clamp(4.0, 512.0);
    let cols = ((room_w as f32) / ts).ceil().max(1.0) as usize;
    let rows = ((room_h as f32) / ts).ceil().max(1.0) as usize;
    (cols.clamp(1, 512), rows.clamp(1, 512))
}

/// Copies a PNG or SVG tileset into `work_dir/tilemaps/` and returns its relative path `"tilemaps/<file>"`.
pub fn import_tileset_image(work_dir: &Path, src_path: &Path) -> Result<String, String> {
    if !src_path.is_file() {
        return Err(format!("No existe el archivo '{}'", src_path.display()));
    }
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "png" | "svg") {
        return Err("Solo se admiten imágenes PNG o SVG para tilesets".to_string());
    }
    let tm_dir = work_dir.join("tilemaps");
    fs::create_dir_all(&tm_dir).map_err(|e| format!("Error creando tilemaps/: {}", e))?;
    let stem = sanitize_tilemap_name(
        src_path.file_stem().and_then(|s| s.to_str()).unwrap_or("tileset"),
    );
    let stem = if stem.is_empty() { "tileset".to_string() } else { stem };
    let mut file_name = format!("{}.{}", stem, ext);
    let mut n = 2usize;
    while tm_dir.join(&file_name).exists() {
        file_name = format!("{}_{}.{}", stem, n, ext);
        n += 1;
    }
    fs::copy(src_path, tm_dir.join(&file_name))
        .map_err(|e| format!("Error copiando tileset: {}", e))?;
    Ok(format!("tilemaps/{}", file_name))
}

pub fn save_tilemap(work_dir: &Path, tm: &TilemapData) -> Result<PathBuf, String> {
    tm.save_to_folder(work_dir)
}

pub fn flush_all_tilemaps(work_dir: &Path, tilemaps: &[TilemapData]) -> Result<(), String> {
    for tm in tilemaps {
        save_tilemap(work_dir, tm)?;
    }
    Ok(())
}

/// Creates a new `TilemapData`, writes `work_dir/tilemaps/<name>.tilemap.json`, and appends it to `project.tilemaps`.
pub fn create_tilemap(
    work_dir: &Path,
    project: &mut RustiProject,
    requested_name: &str,
    tile_size: f32,
    cols: usize,
    rows: usize,
    tileset_rel: Option<String>,
) -> Result<String, String> {
    let name = unique_tilemap_name(&project.tilemaps, requested_name);
    let ts = tile_size.clamp(4.0, 512.0);
    let c = cols.clamp(1, 512);
    let r = rows.clamp(1, 512);
    let clean_ts = tileset_rel
        .map(|s| s.trim().replace('\\', "/"))
        .filter(|s| !s.is_empty());
    let tm = TilemapData {
        name: name.clone(),
        tile_size: ts,
        cols: c,
        rows: r,
        palette: Vec::new(),
        layers: vec![TileLayer {
            id: "tiles".to_string(),
            name: "Tiles".to_string(),
            visible: true,
            solid: false,
            data: vec![0u32; c * r],
            transforms: Vec::new(),
        }],
        tileset: clean_ts,
        solid_tiles: Vec::new(),
    };
    save_tilemap(work_dir, &tm)?;
    project.tilemaps.push(tm);
    Ok(name)
}

/// Deletes a tilemap from `work_dir/tilemaps/` and unlinks it from any `RoomLayerKind::Tilemap`.
pub fn delete_tilemap(
    work_dir: &Path,
    project: &mut RustiProject,
    name: &str,
) -> Result<(), String> {
    let pos = project
        .tilemaps
        .iter()
        .position(|t| t.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("No existe el tilemap '{}'", name))?;
    let removed = project.tilemaps.remove(pos);
    let file = work_dir.join("tilemaps").join(format!("{}.tilemap.json", removed.name));
    if file.is_file() {
        let _ = fs::remove_file(&file);
    }
    for room in &mut project.rooms {
        for layer in &mut room.layers {
            if let RoomLayerKind::Tilemap { tilemap, .. } = &mut layer.kind {
                if tilemap.eq_ignore_ascii_case(&removed.name) {
                    tilemap.clear();
                }
            }
        }
    }
    Ok(())
}

