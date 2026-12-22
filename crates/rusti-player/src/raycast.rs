use crate::instances::Instance;
use crate::physics::{self, HitboxShape, HitboxWorld, WorldBounds};
use crate::physics_ext::RaycastHit;
use crate::project::TilemapData;
use std::collections::HashMap;

fn segment_interval_bounds(x1: f32, y1: f32, dx: f32, dy: f32, b: WorldBounds) -> Option<(f32, f32)> {
    let (mut tmin, mut tmax) = (0.0f32, 1.0f32);
    if dx.abs() < 1e-8 {
        if x1 < b.left || x1 > b.right {
            return None;
        }
    } else {
        let (mut t1, mut t2) = ((b.left - x1) / dx, (b.right - x1) / dx);
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        tmin = tmin.max(t1);
        tmax = tmax.min(t2);
        if tmin > tmax {
            return None;
        }
    }
    if dy.abs() < 1e-8 {
        if y1 < b.bottom || y1 > b.top {
            return None;
        }
    } else {
        let (mut t1, mut t2) = ((b.bottom - y1) / dy, (b.top - y1) / dy);
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        tmin = tmin.max(t1);
        tmax = tmax.min(t2);
        if tmin > tmax {
            return None;
        }
    }
    Some((tmin, tmax))
}

fn segment_hit_circle(x1: f32, y1: f32, dx: f32, dy: f32, cx: f32, cy: f32, r: f32) -> Option<f32> {
    let (fx, fy) = (x1 - cx, y1 - cy);
    let c = fx * fx + fy * fy - r * r;
    if c <= 0.0 {
        return Some(0.0);
    }
    let a = dx * dx + dy * dy;
    if a < 1e-12 {
        return None;
    }
    let b = 2.0 * (fx * dx + fy * dy);
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()) / (2.0 * a);
    (0.0..=1.0).contains(&t).then_some(t)
}

pub fn segment_hit_hitbox(x1: f32, y1: f32, x2: f32, y2: f32, hw: HitboxWorld) -> Option<f32> {
    let (dx, dy) = (x2 - x1, y2 - y1);
    match hw.shape {
        HitboxShape::Box | HitboxShape::PixelPerfect => {
            segment_interval_bounds(x1, y1, dx, dy, hw.bounds).map(|(t, _)| t)
        }
        HitboxShape::Circle => segment_hit_circle(x1, y1, dx, dy, hw.cx, hw.cy, hw.radius),
        HitboxShape::Capsule => {
            let (rect, c1, c2, r) = if hw.hh >= hw.hw {
                let r = hw.hw;
                let s = (hw.hh - r).max(0.0);
                (
                    WorldBounds { left: hw.cx - r, right: hw.cx + r, top: hw.cy + s, bottom: hw.cy - s },
                    (hw.cx, hw.cy + s),
                    (hw.cx, hw.cy - s),
                    r,
                )
            } else {
                let r = hw.hh;
                let s = (hw.hw - r).max(0.0);
                (
                    WorldBounds { left: hw.cx - s, right: hw.cx + s, top: hw.cy + r, bottom: hw.cy - r },
                    (hw.cx - s, hw.cy),
                    (hw.cx + s, hw.cy),
                    r,
                )
            };
            [
                segment_interval_bounds(x1, y1, dx, dy, rect).map(|(t, _)| t),
                segment_hit_circle(x1, y1, dx, dy, c1.0, c1.1, r),
                segment_hit_circle(x1, y1, dx, dy, c2.0, c2.1, r),
            ]
            .into_iter()
            .flatten()
            .reduce(f32::min)
        }
    }
}

pub fn raycast_tilemap(x1: f32, y1: f32, x2: f32, y2: f32, map: &TilemapData) -> Option<RaycastHit> {
    let ts = map.tile_size.max(4.0);
    let (cols, rows) = (map.cols.max(1) as f32, map.rows.max(1) as f32);
    let (ox, oy) = (-(cols * ts) * 0.5, (rows * ts) * 0.5);
    let map_bounds = WorldBounds { left: ox, right: ox + cols * ts, top: oy, bottom: oy - rows * ts };
    let (dx, dy) = (x2 - x1, y2 - y1);
    let (t_enter, t_exit) = segment_interval_bounds(x1, y1, dx, dy, map_bounds)?;
    let len = (dx * dx + dy * dy).sqrt();

    let (mut col, mut row) = physics::world_to_tile(x1 + dx * t_enter, y1 + dy * t_enter, map);
    col = col.clamp(0, map.cols.saturating_sub(1) as isize);
    row = row.clamp(0, map.rows.saturating_sub(1) as isize);
    if physics::is_tile_cell_solid(map, col, row) {
        return Some(RaycastHit {
            hit_x: x1 + dx * t_enter,
            hit_y: y1 + dy * t_enter,
            distance: t_enter * len,
            hit_id: 0,
        });
    }

    let step_c: isize = if dx > 1e-8 { 1 } else if dx < -1e-8 { -1 } else { 0 };
    let step_r: isize = if dy < -1e-8 { 1 } else if dy > 1e-8 { -1 } else { 0 };
    let t_delta_x = if step_c != 0 { (ts / dx).abs() } else { f32::INFINITY };
    let t_delta_y = if step_r != 0 { (ts / dy).abs() } else { f32::INFINITY };
    let mut t_max_x = if step_c != 0 {
        let edge_x = ox + (if step_c > 0 { col + 1 } else { col }) as f32 * ts;
        (edge_x - x1) / dx
    } else {
        f32::INFINITY
    };
    let mut t_max_y = if step_r != 0 {
        let edge_y = oy - (if step_r > 0 { row + 1 } else { row }) as f32 * ts;
        (edge_y - y1) / dy
    } else {
        f32::INFINITY
    };

    let limit = (map.cols + map.rows + 4).max(16);
    for _ in 0..limit {
        let t = if t_max_x <= t_max_y {
            let cur_t = t_max_x;
            t_max_x += t_delta_x;
            col += step_c;
            cur_t
        } else {
            let cur_t = t_max_y;
            t_max_y += t_delta_y;
            row += step_r;
            cur_t
        };
        if t > t_exit + 1e-6 || t > 1.0 + 1e-6 || !map.in_bounds(col, row) {
            break;
        }
        if physics::is_tile_cell_solid(map, col, row) {
            let tc = t.clamp(0.0, 1.0);
            return Some(RaycastHit {
                hit_x: x1 + dx * tc,
                hit_y: y1 + dy * tc,
                distance: tc * len,
                hit_id: 0,
            });
        }
    }
    None
}

/// Casts segment `(x1, y1) -> (x2, y2)` against instances with `tag` or solid tilemap cells.
pub fn collision_line(
    self_id: u64,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    target: &str,
    items: &HashMap<u64, Instance>,
    map: Option<&TilemapData>,
) -> Option<RaycastHit> {
    let t_low = target.trim().to_lowercase();
    let is_tile_only = matches!(t_low.as_str(), "tilemap" | "tiles" | "mapa");
    let is_solid = matches!(t_low.as_str(), "" | "solid" | "solido" | "sólido" | "solids" | "solidos" | "sólidos");
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = (dx * dx + dy * dy).sqrt();
    let mut best: Option<(f32, u64)> = None;

    if is_tile_only || is_solid {
        if let Some(m) = map {
            if let Some(hit) = raycast_tilemap(x1, y1, x2, y2, m) {
                let t = if len > 1e-6 { hit.distance / len } else { 0.0 };
                best = Some((t, 0));
            }
        }
    }

    if !is_tile_only {
        for other in items.values() {
            if other.id == self_id || other.is_stage {
                continue;
            }
            let matches = if is_solid {
                other.has_tag("solid") || other.has_tag("solido") || other.has_tag("sólido")
            } else {
                other.has_tag(target)
            };
            if !matches {
                continue;
            }
            let hb_other = physics::effective_hitbox_for_instance(other);
            let hbs = physics::active_hitboxes_world(
                other.x, other.y, other.size_pct, &hb_other, other.hitbox_enabled, &other.hitboxes,
            );
            for (_, _, is_trigger, hw) in hbs {
                if is_solid && is_trigger {
                    continue;
                }
                if let Some(t) = segment_hit_hitbox(x1, y1, x2, y2, hw) {
                    if best.is_none_or(|(bt, bid)| t < bt || ((t - bt).abs() < 1e-6 && other.id < bid)) {
                        best = Some((t, other.id));
                    }
                }
            }
        }
    }

    best.map(|(t, hit_id)| RaycastHit {
        hit_x: x1 + dx * t,
        hit_y: y1 + dy * t,
        distance: t * len,
        hit_id,
    })
}

