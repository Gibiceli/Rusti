//! Pure headless tilemap editing operations (brush line, eraser, rect, iterative flood fill, eyedropper, resize).

use rusti_player::tilemap::{pack_tile_transform, unpack_tile_transform, TileLayer, TilemapData};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TileTool {
    #[default]
    Brush,
    Eraser,
    Fill,
    Rect,
    Eyedropper,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileBrush {
    /// Primary 1-indexed tile ID (`0` when nothing selected).
    pub tile_id: u32,
    pub span_cols: usize,
    pub span_rows: usize,
    /// Row-major `span_cols * span_rows` tile IDs (1-indexed; `0` = skip cell).
    pub tiles: Vec<u32>,
    pub flip_x: bool,
    pub flip_y: bool,
    /// Clockwise 90-degree steps (`0..=3`).
    pub rot_90: u8,
}

impl Default for TileBrush {
    fn default() -> Self { Self::single(1) }
}

impl TileBrush {
    pub fn single(tile_id: u32) -> Self {
        Self { tile_id, span_cols: 1, span_rows: 1, tiles: vec![tile_id], flip_x: false, flip_y: false, rot_90: 0 }
    }

    pub fn from_palette_rect(c0: usize, r0: usize, c1: usize, r1: usize, sheet_cols: usize, sheet_rows: usize) -> Self {
        if sheet_cols == 0 || sheet_rows == 0 { return Self::single(0); }
        let (min_c, max_c) = (c0.min(c1).min(sheet_cols - 1), c0.max(c1).min(sheet_cols - 1));
        let (min_r, max_r) = (r0.min(r1).min(sheet_rows - 1), r0.max(r1).min(sheet_rows - 1));
        let (span_cols, span_rows) = ((max_c - min_c + 1).max(1), (max_r - min_r + 1).max(1));
        let mut tiles = Vec::with_capacity(span_cols * span_rows);
        for r in min_r..=max_r {
            for c in min_c..=max_c { tiles.push((r * sheet_cols + c + 1) as u32); }
        }
        let tile_id = tiles.first().copied().unwrap_or(1);
        Self { tile_id, span_cols, span_rows, tiles, flip_x: false, flip_y: false, rot_90: 0 }
    }

    #[inline]
    pub fn transform_bits(&self) -> u8 { pack_tile_transform(self.flip_x, self.flip_y, self.rot_90) }

    #[inline]
    pub fn effective_span(&self) -> (usize, usize) {
        if (self.rot_90 & 1) == 1 { (self.span_rows.max(1), self.span_cols.max(1)) }
        else { (self.span_cols.max(1), self.span_rows.max(1)) }
    }

    /// Maps each tile in the stamp to `(offset_col, offset_row, tile_id)` after flip + CW rotate.
    pub fn transformed_cells(&self) -> Vec<(usize, usize, u32)> {
        let (sc, sr) = (self.span_cols.max(1), self.span_rows.max(1));
        let mut out = Vec::with_capacity(sc * sr);
        for dr in 0..sr {
            for dc in 0..sc {
                let tid = self.tiles.get(dr * sc + dc).copied().unwrap_or(0);
                if tid == 0 { continue; }
                let fc = if self.flip_x { sc - 1 - dc } else { dc };
                let fr = if self.flip_y { sr - 1 - dr } else { dr };
                let (tc, tr) = match self.rot_90 & 3 {
                    0 => (fc, fr),
                    1 => (sr - 1 - fr, fc),
                    2 => (sc - 1 - fc, sr - 1 - fr),
                    _ => (fr, sc - 1 - fc),
                };
                out.push((tc, tr, tid));
            }
        }
        out
    }

    pub fn tile_at_transformed(&self, off_c: usize, off_r: usize) -> u32 {
        let (ew, eh) = self.effective_span();
        let (mc, mr) = (off_c % ew, off_r % eh);
        let (sc, sr) = (self.span_cols.max(1), self.span_rows.max(1));
        let (mut fc, mut fr) = match self.rot_90 & 3 {
            0 => (mc, mr),
            1 => (mr, sr - 1 - mc),
            2 => (sc - 1 - mc, sr - 1 - mr),
            _ => (sc - 1 - mr, mc),
        };
        if self.flip_x { fc = sc - 1 - fc; }
        if self.flip_y { fr = sr - 1 - fr; }
        self.tiles.get(fr * sc + fc).copied().unwrap_or(self.tile_id)
    }

    pub fn reset_transform(&mut self) { self.flip_x = false; self.flip_y = false; self.rot_90 = 0; }
}

pub fn ensure_editable_layer_index(map: &mut TilemapData) -> usize {
    if map.layers.is_empty() {
        map.layers.push(TileLayer {
            id: "tiles".to_string(), name: "Tiles".to_string(), visible: true, solid: false,
            data: vec![0u32; map.cols * map.rows], transforms: Vec::new(),
        });
    }
    0
}

fn set_cell_by_idx(map: &mut TilemapData, layer_idx: usize, col: isize, row: isize, tile_id: u32, transform: u8) -> bool {
    if !map.in_bounds(col, row) || layer_idx >= map.layers.len() { return false; }
    let layer_id = map.layers[layer_idx].id.clone();
    map.set_tile_with_transform(&layer_id, col, row, tile_id, transform)
}

/// Integer Bresenham line between `(c0, r0)` and `(c1, r1)` (inclusive) for gap-free strokes.
pub fn line_cells(c0: isize, r0: isize, c1: isize, r1: isize) -> Vec<(isize, isize)> {
    let mut out = Vec::new();
    let (mut x, mut y) = (c0, r0);
    let (dx, dy) = ((c1 - c0).abs(), -(r1 - r0).abs());
    let (sx, sy) = (if c0 < c1 { 1 } else { -1 }, if r0 < r1 { 1 } else { -1 });
    let mut err = dx + dy;
    let max_steps = (dx - dy).max(1) as usize + 4;
    for _ in 0..max_steps {
        out.push((x, y));
        if x == c1 && y == r1 { break; }
        let e2 = 2 * err;
        if e2 >= dy { err += dy; x += sx; }
        if e2 <= dx { err += dx; y += sy; }
    }
    out
}

pub fn stamp_brush_at(map: &mut TilemapData, layer_idx: usize, anchor_col: isize, anchor_row: isize, brush: &TileBrush) -> bool {
    if brush.tile_id == 0 { return false; }
    let tx = brush.transform_bits();
    let mut changed = false;
    for (dc, dr, tid) in brush.transformed_cells() {
        changed |= set_cell_by_idx(map, layer_idx, anchor_col + dc as isize, anchor_row + dr as isize, tid, tx);
    }
    changed
}

pub fn paint_line_brush(map: &mut TilemapData, layer_idx: usize, from: (isize, isize), to: (isize, isize), brush: &TileBrush) -> bool {
    let mut changed = false;
    for (c, r) in line_cells(from.0, from.1, to.0, to.1) { changed |= stamp_brush_at(map, layer_idx, c, r, brush); }
    changed
}

pub fn erase_line(map: &mut TilemapData, layer_idx: usize, from: (isize, isize), to: (isize, isize)) -> bool {
    let mut changed = false;
    for (c, r) in line_cells(from.0, from.1, to.0, to.1) { changed |= set_cell_by_idx(map, layer_idx, c, r, 0, 0); }
    changed
}

pub fn fill_rect(map: &mut TilemapData, layer_idx: usize, c0: isize, r0: isize, c1: isize, r1: isize, brush: &TileBrush) -> bool {
    if brush.tile_id == 0 || map.cols == 0 || map.rows == 0 { return false; }
    let (min_c, max_c) = (c0.min(c1).max(0), c0.max(c1).min(map.cols as isize - 1));
    let (min_r, max_r) = (r0.min(r1).max(0), r0.max(r1).min(map.rows as isize - 1));
    if min_c > max_c || min_r > max_r { return false; }
    let tx = brush.transform_bits();
    let mut changed = false;
    for r in min_r..=max_r {
        for c in min_c..=max_c {
            let tid = brush.tile_at_transformed((c - min_c) as usize, (r - min_r) as usize);
            changed |= set_cell_by_idx(map, layer_idx, c, r, tid, tx);
        }
    }
    changed
}

/// Iterative 4-connected flood fill using an explicit `Vec<(usize, usize)>` stack (never recursive).
pub fn flood_fill(map: &mut TilemapData, layer_idx: usize, start_col: isize, start_row: isize, target_tile: u32, target_transform: u8) -> bool {
    if !map.in_bounds(start_col, start_row) || layer_idx >= map.layers.len() { return false; }
    let (cols, rows, needed) = (map.cols, map.rows, map.cols * map.rows);
    let layer = &mut map.layers[layer_idx];
    if layer.data.len() < needed { layer.data.resize(needed, 0); }
    let (sc, sr) = (start_col as usize, start_row as usize);
    let sidx = sr * cols + sc;
    let src_tile = layer.data[sidx];
    let src_tx = layer.transforms.get(sidx).copied().unwrap_or(0);
    let dst_tx = if target_tile == 0 { 0 } else { target_transform & 0x0F };
    if src_tile == target_tile && src_tx == dst_tx { return false; }
    if dst_tx != 0 && layer.transforms.len() < needed { layer.transforms.resize(needed, 0); }

    let mut visited = vec![false; needed];
    let mut stack = vec![(sc, sr)];
    visited[sidx] = true;
    let mut changed = false;
    while let Some((c, r)) = stack.pop() {
        let idx = r * cols + c;
        layer.data[idx] = target_tile;
        if dst_tx != 0 || !layer.transforms.is_empty() {
            if layer.transforms.len() < needed { layer.transforms.resize(needed, 0); }
            layer.transforms[idx] = dst_tx;
        }
        changed = true;
        for (nc, nr, valid) in [
            (c.wrapping_sub(1), r, c > 0), (c + 1, r, c + 1 < cols),
            (c, r.wrapping_sub(1), r > 0), (c, r + 1, r + 1 < rows),
        ] {
            if !valid { continue; }
            let nidx = nr * cols + nc;
            if visited[nidx] { continue; }
            let ntx = layer.transforms.get(nidx).copied().unwrap_or(0);
            if layer.data[nidx] == src_tile && ntx == src_tx {
                visited[nidx] = true;
                stack.push((nc, nr));
            }
        }
    }
    changed
}

/// Samples `(tile_id, flip_x, flip_y, rot_90)` at `(col, row)`, returning `None` if empty or OOB.
pub fn eyedrop_cell(map: &TilemapData, layer_idx: usize, col: isize, row: isize) -> Option<(u32, bool, bool, u8)> {
    if !map.in_bounds(col, row) || layer_idx >= map.layers.len() { return None; }
    let idx = (row as usize) * map.cols + (col as usize);
    let layer = &map.layers[layer_idx];
    let tid = layer.data.get(idx).copied().unwrap_or(0);
    if tid == 0 { return None; }
    let (fx, fy, rot) = unpack_tile_transform(layer.transforms.get(idx).copied().unwrap_or(0));
    Some((tid, fx, fy, rot))
}

pub fn resize_tilemap(map: &mut TilemapData, new_cols: usize, new_rows: usize) -> bool {
    map.resize(new_cols.clamp(1, 512), new_rows.clamp(1, 512))
}
