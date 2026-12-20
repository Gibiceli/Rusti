use crate::project::{HitboxConfig, TilemapData};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldBounds {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitboxWorld {
    pub shape: HitboxShape,
    pub cx: f32,
    pub cy: f32,
    pub hw: f32,
    pub hh: f32,
    pub radius: f32,
    pub bounds: WorldBounds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitboxShape {
    Box,
    Circle,
    Capsule,
    PixelPerfect,
}

pub fn parse_hitbox_shape(shape: &str) -> Option<HitboxShape> {
    match shape {
        "box" => Some(HitboxShape::Box),
        "circle" => Some(HitboxShape::Circle),
        "capsule" => Some(HitboxShape::Capsule),
        "pixel_perfect" => Some(HitboxShape::PixelPerfect),
        _ => None,
    }
}

pub fn get_hitbox_world(x: f32, y: f32, size_pct: f32, hb: &HitboxConfig) -> Option<HitboxWorld> {
    let shape = parse_hitbox_shape(&hb.shape)?;
    let scale = (size_pct / 100.0).max(0.01);
    let cx = x + hb.offset_x * scale;
    let cy = y + hb.offset_y * scale;
    let (hw, hh, radius) = match shape {
        HitboxShape::Circle => {
            let r = (hb.radius.max(1.0)) * scale;
            (r, r, r)
        }
        HitboxShape::Box | HitboxShape::Capsule | HitboxShape::PixelPerfect => {
            let hw = (hb.width.max(2.0) * 0.5) * scale;
            let hh = (hb.height.max(2.0) * 0.5) * scale;
            let r = hw.min(hh);
            (hw, hh, r)
        }
    };
    Some(HitboxWorld {
        shape,
        cx,
        cy,
        hw,
        hh,
        radius,
        bounds: WorldBounds {
            left: cx - hw,
            right: cx + hw,
            top: cy + hh,
            bottom: cy - hh,
        },
    })
}

pub fn get_hitbox_bounds(x: f32, y: f32, size_pct: f32, hb: &HitboxConfig) -> Option<WorldBounds> {
    get_hitbox_world(x, y, size_pct, hb).map(|w| w.bounds)
}

fn bounds_overlap(a: WorldBounds, b: WorldBounds) -> bool {
    a.left <= b.right && a.right >= b.left && a.bottom <= b.top && a.top >= b.bottom
}

fn circle_intersects_aabb(cx: f32, cy: f32, r: f32, b: WorldBounds) -> bool {
    let closest_x = cx.clamp(b.left, b.right);
    let closest_y = cy.clamp(b.bottom, b.top);
    let dx = cx - closest_x;
    let dy = cy - closest_y;
    (dx * dx + dy * dy) <= (r * r)
}

fn capsule_intersects_circle(cap: HitboxWorld, cx: f32, cy: f32, cr: f32) -> bool {
    let (ax, ay, bx, by, cap_r) = if cap.hh >= cap.hw {
        let r = cap.hw;
        let seg = (cap.hh - r).max(0.0);
        (cap.cx, cap.cy - seg, cap.cx, cap.cy + seg, r)
    } else {
        let r = cap.hh;
        let seg = (cap.hw - r).max(0.0);
        (cap.cx - seg, cap.cy, cap.cx + seg, cap.cy, r)
    };
    let abx = bx - ax;
    let aby = by - ay;
    let ab_len_sq = abx * abx + aby * aby;
    let t = if ab_len_sq > 0.0001 {
        (((cx - ax) * abx + (cy - ay) * aby) / ab_len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let px = ax + abx * t;
    let py = ay + aby * t;
    let dx = cx - px;
    let dy = cy - py;
    let sum_r = cap_r + cr;
    (dx * dx + dy * dy) <= (sum_r * sum_r)
}

pub fn hitboxes_intersect(a: HitboxWorld, b: HitboxWorld) -> bool {
    if !bounds_overlap(a.bounds, b.bounds) {
        return false;
    }
    match (a.shape, b.shape) {
        (HitboxShape::Circle, HitboxShape::Circle) => {
            let dx = a.cx - b.cx;
            let dy = a.cy - b.cy;
            let sum_r = a.radius + b.radius;
            (dx * dx + dy * dy) <= (sum_r * sum_r)
        }
        (HitboxShape::Circle, HitboxShape::Box | HitboxShape::PixelPerfect) => {
            circle_intersects_aabb(a.cx, a.cy, a.radius, b.bounds)
        }
        (HitboxShape::Box | HitboxShape::PixelPerfect, HitboxShape::Circle) => {
            circle_intersects_aabb(b.cx, b.cy, b.radius, a.bounds)
        }
        (HitboxShape::Capsule, HitboxShape::Circle) => {
            capsule_intersects_circle(a, b.cx, b.cy, b.radius)
        }
        (HitboxShape::Circle, HitboxShape::Capsule) => {
            capsule_intersects_circle(b, a.cx, a.cy, a.radius)
        }
        _ => true,
    }
}

pub fn is_touching_edge(
    x: f32,
    y: f32,
    size_pct: f32,
    hb: &HitboxConfig,
    stage_w: f32,
    stage_h: f32,
) -> bool {
    let Some(bounds) = get_hitbox_bounds(x, y, size_pct, hb) else {
        return false;
    };
    let half_w = stage_w * 0.5;
    let half_h = stage_h * 0.5;
    bounds.left <= -half_w
        || bounds.right >= half_w
        || bounds.bottom <= -half_h
        || bounds.top >= half_h
}

pub fn bounce_off_edge(
    x: f32,
    y: f32,
    direction_deg: f32,
    size_pct: f32,
    hb: &HitboxConfig,
    stage_w: f32,
    stage_h: f32,
) -> Option<(f32, f32, f32)> {
    let bounds = get_hitbox_bounds(x, y, size_pct, hb)?;
    let half_w = stage_w * 0.5;
    let half_h = stage_h * 0.5;

    let dist_left = bounds.left + half_w;
    let dist_right = half_w - bounds.right;
    let dist_top = half_h - bounds.top;
    let dist_bottom = bounds.bottom + half_h;

    if dist_left > 0.0 && dist_right > 0.0 && dist_top > 0.0 && dist_bottom > 0.0 {
        return None;
    }

    // Scratch direction: 0 = up, 90 = right, 180 = down, -90 = left
    let rad = (90.0 - direction_deg).to_radians();
    let mut dx = rad.cos();
    let mut dy = -rad.sin();

    let mut new_x = x;
    let mut new_y = y;

    if dist_left < 0.0 {
        dx = dx.abs();
        new_x += -dist_left;
    } else if dist_right < 0.0 {
        dx = -dx.abs();
        new_x -= -dist_right;
    }

    if dist_top < 0.0 {
        dy = dy.abs();
        new_y -= -dist_top;
    } else if dist_bottom < 0.0 {
        dy = -dy.abs();
        new_y += -dist_bottom;
    }

    let new_dir = if dx.abs() > 1e-6 || dy.abs() > 1e-6 {
        let angle = (-dy).atan2(dx).to_degrees();
        let mut scratch = 90.0 - angle;
        while scratch > 180.0 {
            scratch -= 360.0;
        }
        while scratch <= -180.0 {
            scratch += 360.0;
        }
        scratch
    } else {
        direction_deg
    };

    Some((new_x, new_y, new_dir))
}

pub fn world_to_tile(x: f32, y: f32, map: &TilemapData) -> (isize, isize) {
    let cols = map.cols.max(1) as f32;
    let rows = map.rows.max(1) as f32;
    let ts = map.tile_size.max(4.0);
    let origin_x = -(cols * ts) * 0.5;
    let origin_y = (rows * ts) * 0.5;
    let col = ((x - origin_x) / ts).floor() as isize;
    let row = ((origin_y - y) / ts).floor() as isize;
    (col, row)
}

pub fn tile_to_world(col: isize, row: isize, map: &TilemapData) -> (f32, f32) {
    let cols = map.cols.max(1) as f32;
    let rows = map.rows.max(1) as f32;
    let ts = map.tile_size.max(4.0);
    let origin_x = -(cols * ts) * 0.5;
    let origin_y = (rows * ts) * 0.5;
    (
        origin_x + ((col as f32) + 0.5) * ts,
        origin_y - ((row as f32) + 0.5) * ts,
    )
}

pub fn is_tile_cell_solid(map: &TilemapData, col: isize, row: isize) -> bool {
    if !map.in_bounds(col, row) {
        return false;
    }
    let idx = (row as usize) * map.cols + (col as usize);
    for layer in &map.layers {
        if !layer.visible {
            continue;
        }
        let tile_id = layer.data.get(idx).copied().unwrap_or(0);
        if tile_id == 0 {
            continue;
        }
        if layer.solid {
            return true;
        }
        if let Some(entry) = map.palette_entry(tile_id) {
            if entry.solid {
                return true;
            }
        }
    }
    false
}

pub fn is_point_solid(x: f32, y: f32, map: &TilemapData) -> bool {
    let (col, row) = world_to_tile(x, y, map);
    is_tile_cell_solid(map, col, row)
}

pub fn is_hitbox_touching_solid(
    x: f32,
    y: f32,
    size_pct: f32,
    hb: &HitboxConfig,
    map: &TilemapData,
) -> bool {
    let Some(hw) = get_hitbox_world(x, y, size_pct, hb) else {
        return false;
    };
    let eps = 0.01;
    let (c_min, r_min) = world_to_tile(hw.bounds.left + eps, hw.bounds.top - eps, map);
    let (c_max, r_max) = world_to_tile(hw.bounds.right - eps, hw.bounds.bottom + eps, map);

    let half_ts = map.tile_size.max(4.0) * 0.5;
    for r in r_min.max(0)..=r_max.min(map.rows.saturating_sub(1) as isize) {
        for c in c_min.max(0)..=c_max.min(map.cols.saturating_sub(1) as isize) {
            if !is_tile_cell_solid(map, c, r) {
                continue;
            }
            let (tx, ty) = tile_to_world(c, r, map);
            let tile_hb = HitboxWorld {
                shape: HitboxShape::Box,
                cx: tx,
                cy: ty,
                hw: half_ts,
                hh: half_ts,
                radius: half_ts,
                bounds: WorldBounds {
                    left: tx - half_ts,
                    right: tx + half_ts,
                    top: ty + half_ts,
                    bottom: ty - half_ts,
                },
            };
            if hitboxes_intersect(hw, tile_hb) {
                return true;
            }
        }
    }
    false
}

