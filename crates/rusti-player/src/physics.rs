use crate::project::{HitboxConfig, NamedHitbox, TilemapData};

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
            let r = hb.radius.max(1.0) * scale;
            (r, r, r)
        }
        HitboxShape::Box | HitboxShape::Capsule | HitboxShape::PixelPerfect => {
            let hw = (hb.width.max(2.0) * 0.5) * scale;
            let hh = (hb.height.max(2.0) * 0.5) * scale;
            (hw, hh, hw.min(hh))
        }
    };
    Some(HitboxWorld {
        shape,
        cx,
        cy,
        hw,
        hh,
        radius,
        bounds: WorldBounds { left: cx - hw, right: cx + hw, top: cy + hh, bottom: cy - hh },
    })
}

pub fn get_hitbox_bounds(x: f32, y: f32, size_pct: f32, hb: &HitboxConfig) -> Option<WorldBounds> {
    get_hitbox_world(x, y, size_pct, hb).map(|w| w.bounds)
}

fn bounds_overlap(a: WorldBounds, b: WorldBounds) -> bool {
    a.left <= b.right && a.right >= b.left && a.bottom <= b.top && a.top >= b.bottom
}

fn interval_gap(l1: f32, r1: f32, l2: f32, r2: f32) -> f32 {
    (l2 - r1).max(l1 - r2).max(0.0)
}

fn minkowski_core(h: HitboxWorld) -> (WorldBounds, f32) {
    match h.shape {
        HitboxShape::Box | HitboxShape::PixelPerfect => (h.bounds, 0.0),
        HitboxShape::Circle => (
            WorldBounds { left: h.cx, right: h.cx, top: h.cy, bottom: h.cy },
            h.radius,
        ),
        HitboxShape::Capsule => {
            if h.hh >= h.hw {
                let r = h.hw;
                let seg = (h.hh - r).max(0.0);
                (WorldBounds { left: h.cx, right: h.cx, top: h.cy + seg, bottom: h.cy - seg }, r)
            } else {
                let r = h.hh;
                let seg = (h.hw - r).max(0.0);
                (WorldBounds { left: h.cx - seg, right: h.cx + seg, top: h.cy, bottom: h.cy }, r)
            }
        }
    }
}

pub fn hitboxes_intersect(a: HitboxWorld, b: HitboxWorld) -> bool {
    if !bounds_overlap(a.bounds, b.bounds) {
        return false;
    }
    let (ca, ra) = minkowski_core(a);
    let (cb, rb) = minkowski_core(b);
    let dx = interval_gap(ca.left, ca.right, cb.left, cb.right);
    let dy = interval_gap(ca.bottom, ca.top, cb.bottom, cb.top);
    let sum_r = ra + rb;
    (dx * dx + dy * dy) <= (sum_r * sum_r)
}

/// Returns world-space outline vertices (clockwise after `world_to_screen`) for debug rendering.
pub fn hitbox_world_outline(hw: HitboxWorld) -> Vec<(f32, f32)> {
    match hw.shape {
        HitboxShape::Box | HitboxShape::PixelPerfect => vec![
            (hw.bounds.left, hw.bounds.top),
            (hw.bounds.right, hw.bounds.top),
            (hw.bounds.right, hw.bounds.bottom),
            (hw.bounds.left, hw.bounds.bottom),
        ],
        HitboxShape::Circle => (0..32)
            .map(|k| {
                let a = (k as f32 / 32.0) * std::f32::consts::TAU;
                (hw.cx + a.cos() * hw.radius, hw.cy - a.sin() * hw.radius)
            })
            .collect(),
        HitboxShape::Capsule => {
            let mut pts = Vec::with_capacity(34);
            if hw.hh >= hw.hw {
                let r = hw.hw;
                let seg = (hw.hh - r).max(0.0);
                for k in 0..=16 {
                    let a = std::f32::consts::PI - (k as f32 / 16.0) * std::f32::consts::PI;
                    pts.push((hw.cx + a.cos() * r, hw.cy + seg + a.sin() * r));
                }
                for k in 0..=16 {
                    let a = -(k as f32 / 16.0) * std::f32::consts::PI;
                    pts.push((hw.cx + a.cos() * r, hw.cy - seg + a.sin() * r));
                }
            } else {
                let r = hw.hh;
                let seg = (hw.hw - r).max(0.0);
                for k in 0..=16 {
                    let a = std::f32::consts::FRAC_PI_2 - (k as f32 / 16.0) * std::f32::consts::PI;
                    pts.push((hw.cx + seg + a.cos() * r, hw.cy + a.sin() * r));
                }
                for k in 0..=16 {
                    let a = -std::f32::consts::FRAC_PI_2 - (k as f32 / 16.0) * std::f32::consts::PI;
                    pts.push((hw.cx - seg + a.cos() * r, hw.cy + a.sin() * r));
                }
            }
            pts
        }
    }
}

pub fn is_touching_edge(
    x: f32, y: f32, size_pct: f32, hb: &HitboxConfig, stage_w: f32, stage_h: f32,
) -> bool {
    let Some(b) = get_hitbox_bounds(x, y, size_pct, hb) else { return false };
    let (hw, hh) = (stage_w * 0.5, stage_h * 0.5);
    b.left <= -hw || b.right >= hw || b.bottom <= -hh || b.top >= hh
}

pub fn bounce_off_edge(
    x: f32, y: f32, direction_deg: f32, size_pct: f32, hb: &HitboxConfig, stage_w: f32, stage_h: f32,
) -> Option<(f32, f32, f32)> {
    let bounds = get_hitbox_bounds(x, y, size_pct, hb)?;
    let (half_w, half_h) = (stage_w * 0.5, stage_h * 0.5);
    let (dist_left, dist_right) = (bounds.left + half_w, half_w - bounds.right);
    let (dist_top, dist_bottom) = (half_h - bounds.top, bounds.bottom + half_h);
    if dist_left > 0.0 && dist_right > 0.0 && dist_top > 0.0 && dist_bottom > 0.0 {
        return None;
    }
    let rad = (90.0 - direction_deg).to_radians();
    let (mut dx, mut dy) = (rad.cos(), -rad.sin());
    let (mut new_x, mut new_y) = (x, y);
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
        let mut scratch = 90.0 - (-dy).atan2(dx).to_degrees();
        while scratch > 180.0 { scratch -= 360.0; }
        while scratch <= -180.0 { scratch += 360.0; }
        scratch
    } else {
        direction_deg
    };
    Some((new_x, new_y, new_dir))
}

pub fn world_to_tile(x: f32, y: f32, map: &TilemapData) -> (isize, isize) {
    let (cols, rows, ts) = (map.cols.max(1) as f32, map.rows.max(1) as f32, map.tile_size.max(4.0));
    let (origin_x, origin_y) = (-(cols * ts) * 0.5, (rows * ts) * 0.5);
    (((x - origin_x) / ts).floor() as isize, ((origin_y - y) / ts).floor() as isize)
}

pub fn tile_to_world(col: isize, row: isize, map: &TilemapData) -> (f32, f32) {
    let (cols, rows, ts) = (map.cols.max(1) as f32, map.rows.max(1) as f32, map.tile_size.max(4.0));
    let (origin_x, origin_y) = (-(cols * ts) * 0.5, (rows * ts) * 0.5);
    (origin_x + ((col as f32) + 0.5) * ts, origin_y - ((row as f32) + 0.5) * ts)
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
        if layer.solid || map.palette_entry(tile_id).is_some_and(|e| e.solid) {
            return true;
        }
    }
    false
}

pub fn is_point_solid(x: f32, y: f32, map: &TilemapData) -> bool {
    let (col, row) = world_to_tile(x, y, map);
    is_tile_cell_solid(map, col, row)
}

pub fn is_hitbox_touching_solid(
    x: f32, y: f32, size_pct: f32, hb: &HitboxConfig, map: &TilemapData,
) -> bool {
    let Some(hw) = get_hitbox_world(x, y, size_pct, hb) else { return false };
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

pub fn is_primary_hitbox_alias(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    matches!(n.as_str(), "" | "principal" | "hurtbox" | "main" | "default" | "hitbox")
}

/// Returns all enabled hitboxes in world space: `(name, is_primary, is_trigger, world)`.
pub fn active_hitboxes_world(
    x: f32, y: f32, size_pct: f32,
    primary: &HitboxConfig, primary_enabled: bool,
    extras: &[NamedHitbox],
) -> Vec<(String, bool, bool, HitboxWorld)> {
    let mut out = Vec::new();
    if primary_enabled {
        if let Some(hw) = get_hitbox_world(x, y, size_pct, primary) {
            out.push(("hurtbox".to_string(), true, primary.is_trigger, hw));
        }
    }
    for nh in extras {
        if nh.enabled {
            if let Some(hw) = get_hitbox_world(x, y, size_pct, &nh.config) {
                out.push((nh.name.clone(), false, nh.config.is_trigger, hw));
            }
        }
    }
    out
}

/// Looks up a single enabled hitbox by name (checking extras first, then primary aliases).
pub fn named_hitbox_world(
    x: f32, y: f32, size_pct: f32,
    primary: &HitboxConfig, primary_enabled: bool,
    extras: &[NamedHitbox], name: &str,
) -> Option<HitboxWorld> {
    let trimmed = name.trim();
    if let Some(nh) = extras.iter().find(|h| h.name.eq_ignore_ascii_case(trimmed)) {
        return if nh.enabled { get_hitbox_world(x, y, size_pct, &nh.config) } else { None };
    }
    if is_primary_hitbox_alias(trimmed) && primary_enabled {
        return get_hitbox_world(x, y, size_pct, primary);
    }
    None
}

pub fn is_any_hitbox_touching_solid(
    x: f32, y: f32, size_pct: f32,
    primary: &HitboxConfig, primary_enabled: bool,
    extras: &[NamedHitbox], map: &TilemapData,
) -> bool {
    if primary_enabled && is_hitbox_touching_solid(x, y, size_pct, primary, map) {
        return true;
    }
    extras.iter().any(|nh| nh.enabled && is_hitbox_touching_solid(x, y, size_pct, &nh.config, map))
}

/// Returns the instance's primary hitbox adjusted to `logical_size` when an atlas frame is active.
#[inline]
pub fn effective_hitbox_for_instance<'a>(
    inst: &'a crate::instances::Instance,
) -> std::borrow::Cow<'a, HitboxConfig> {
    crate::animation::effective_hitbox_for_frame(&inst.hitbox, inst.anim.active_atlas_frame)
}
