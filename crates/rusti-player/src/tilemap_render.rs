//! Headless tileset UV slicing, transform bitmask mapping, and single-draw-call batching.

use crate::costume::parse_hex_color;
use crate::draw_2d::BlendMode;
use crate::physics;
use crate::renderer_batch::{BatchList, BatchTextureKey};
use crate::room_render::RoomView;
use crate::tilemap::{unpack_tile_transform, TilemapData};
use std::collections::HashMap;

/// Number of `(cols, rows)` complete tiles inside a tileset of logical size `(tex_w, tex_h)`.
#[inline]
pub fn tileset_grid_dims(tex_w: f32, tex_h: f32, tile_size: f32) -> (usize, usize) {
    let ts = tile_size.max(4.0);
    if !tex_w.is_finite() || !tex_h.is_finite() || tex_w < 1.0 || tex_h < 1.0 {
        return (0, 0);
    }
    let cols = ((tex_w + 0.01) / ts).floor().max(0.0) as usize;
    let rows = ((tex_h + 0.01) / ts).floor().max(0.0) as usize;
    (cols, rows)
}

/// Returns `(u0, v0, u1, v1)` for a 1-indexed `tile_id` inside a tileset image (`0 = empty`).
#[inline]
pub fn tile_cell_uv_bounds(
    tile_id: u32,
    tex_w: f32,
    tex_h: f32,
    tile_size: f32,
) -> Option<(f32, f32, f32, f32)> {
    if tile_id == 0 {
        return None;
    }
    let (sheet_cols, sheet_rows) = tileset_grid_dims(tex_w, tex_h, tile_size);
    if sheet_cols == 0 || sheet_rows == 0 {
        return None;
    }
    let idx = (tile_id - 1) as usize;
    if idx >= sheet_cols * sheet_rows {
        return None;
    }
    let sc = (idx % sheet_cols) as f32;
    let sr = (idx / sheet_cols) as f32;
    let ts = tile_size.max(4.0);
    let u0 = (sc * ts) / tex_w;
    let v0 = (sr * ts) / tex_h;
    let u1 = (((sc + 1.0) * ts) / tex_w).min(1.0);
    let v1 = (((sr + 1.0) * ts) / tex_h).min(1.0);
    Some((u0, v0, u1, v1))
}

/// Computes UV corners `[TL, TR, BR, BL]` for a cell after flip-then-clockwise-rotate transform.
/// Forward transform: `R_cw(rot_90 * 90°) * Flip(flip_x, flip_y)`.
/// Screen corner `p` samples source `Flip(R_cw⁻¹(p))`.
#[inline]
pub fn tile_cell_uv_corners(
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
    transform: u8,
) -> [(f32, f32); 4] {
    let (flip_x, flip_y, rot_90) = unpack_tile_transform(transform);
    let corners: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let mut out = [(0.0, 0.0); 4];
    for (i, &(sx, sy)) in corners.iter().enumerate() {
        let (mut rx, mut ry) = match rot_90 & 3 {
            0 => (sx, sy),
            1 => (sy, -sx),
            2 => (-sx, -sy),
            _ => (-sy, sx),
        };
        if flip_x {
            rx = -rx;
        }
        if flip_y {
            ry = -ry;
        }
        let u = if rx < 0.0 { u0 } else { u1 };
        let v = if ry < 0.0 { v0 } else { v1 };
        out[i] = (u, v);
    }
    out
}

/// Emits every visible tile of `map` into `batch` (1 single draw call per tileset texture).
/// Falls back cleanly to solid palette color quads when no tileset image is attached or loaded.
pub fn push_tilemap_layer_to_batch(
    batch: &mut BatchList,
    map: &TilemapData,
    offset_x: f32,
    offset_y: f32,
    tileset_sizes: Option<&HashMap<String, (f32, f32)>>,
    view: RoomView,
) -> usize {
    let tileset_info = map
        .tileset
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|rel| tileset_sizes.and_then(|m| m.get(rel)).map(|&sz| (rel, sz)));
    let ts_half_tex = map.tile_size * 0.5;
    let ts_half_solid = map.tile_size * 0.5 + 0.25;
    let mut emitted = 0usize;

    for tlayer in &map.layers {
        if !tlayer.visible {
            continue;
        }
        for row in 0..map.rows {
            for col in 0..map.cols {
                let idx = row * map.cols + col;
                let tile_id = tlayer.data.get(idx).copied().unwrap_or(0);
                if tile_id == 0 {
                    continue;
                }
                let tx = tlayer.transforms.get(idx).copied().unwrap_or(0);
                let (wx, wy) = physics::tile_to_world(col as isize, row as isize, map);
                let (cx, cy) = (wx + offset_x, wy + offset_y);

                if let Some((rel, (tw, th))) = tileset_info {
                    if let Some((u0, v0, u1, v1)) =
                        tile_cell_uv_bounds(tile_id, tw, th, map.tile_size)
                    {
                        let uvs = tile_cell_uv_corners(u0, v0, u1, v1, tx);
                        let p0 = view.world_to_screen(cx - ts_half_tex, cy + ts_half_tex);
                        let p1 = view.world_to_screen(cx + ts_half_tex, cy + ts_half_tex);
                        let p2 = view.world_to_screen(cx + ts_half_tex, cy - ts_half_tex);
                        let p3 = view.world_to_screen(cx - ts_half_tex, cy - ts_half_tex);
                        let quad = [
                            (p0.0, p0.1, uvs[0].0, uvs[0].1),
                            (p1.0, p1.1, uvs[1].0, uvs[1].1),
                            (p2.0, p2.1, uvs[2].0, uvs[2].1),
                            (p3.0, p3.1, uvs[3].0, uvs[3].1),
                        ];
                        batch.push_quad(
                            BatchTextureKey::Tilemap(rel.to_string()),
                            BlendMode::Normal,
                            quad,
                            [1.0, 1.0, 1.0],
                            1.0,
                            [0.0; 3],
                            0.0,
                        );
                        emitted += 1;
                        continue;
                    }
                }

                let [r, g, b, a] = map
                    .palette_entry(tile_id)
                    .and_then(|p| p.color.as_deref())
                    .and_then(parse_hex_color)
                    .unwrap_or([92, 141, 118, 255]);
                let p0 = view.world_to_screen(cx - ts_half_solid, cy + ts_half_solid);
                let p1 = view.world_to_screen(cx + ts_half_solid, cy + ts_half_solid);
                let p2 = view.world_to_screen(cx + ts_half_solid, cy - ts_half_solid);
                let p3 = view.world_to_screen(cx - ts_half_solid, cy - ts_half_solid);
                let pts = [
                    [p0.0, p0.1],
                    [p1.0, p1.1],
                    [p2.0, p2.1],
                    [p0.0, p0.1],
                    [p2.0, p2.1],
                    [p3.0, p3.1],
                ];
                batch.push_solid_triangles(
                    BlendMode::Normal,
                    &pts,
                    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0],
                    a as f32 / 255.0,
                );
                emitted += 1;
            }
        }
    }
    emitted
}

