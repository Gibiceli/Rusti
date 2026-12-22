use crate::instances::Instance;
use crate::physics::{self, HitboxShape, HitboxWorld, WorldBounds};
use crate::project::TilemapData;
use std::collections::HashMap;

pub const SLIDE_EPS: f32 = 1e-3;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RaycastHit {
    pub hit_x: f32,
    pub hit_y: f32,
    pub distance: f32,
    pub hit_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveCollideResult {
    pub x: f32,
    pub y: f32,
    pub collided_x: bool,
    pub collided_y: bool,
    pub collided: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetFilter {
    SolidsAndTiles,
    TilemapOnly,
    TagOrObject,
}

fn parse_target_filter(raw: &str) -> TargetFilter {
    match raw.trim().to_lowercase().as_str() {
        "tilemap" | "tiles" | "mapa" => TargetFilter::TilemapOnly,
        "" | "solid" | "solido" | "sólido" | "solids" | "solidos" | "sólidos" => {
            TargetFilter::SolidsAndTiles
        }
        _ => TargetFilter::TagOrObject,
    }
}

fn is_solid_tag(inst: &Instance) -> bool {
    inst.has_tag("solid") || inst.has_tag("solido") || inst.has_tag("sólido")
}

fn instance_matches_filter(inst: &Instance, target: &str, filter: TargetFilter) -> bool {
    match filter {
        TargetFilter::TilemapOnly => false,
        TargetFilter::SolidsAndTiles => is_solid_tag(inst),
        TargetFilter::TagOrObject => {
            inst.has_tag(target) || inst.template_name.eq_ignore_ascii_case(target.trim())
        }
    }
}

fn collect_solid_hitboxes(
    inst_id: u64,
    items: &HashMap<u64, Instance>,
    target: &str,
    filter: TargetFilter,
) -> Vec<(u64, HitboxWorld)> {
    if filter == TargetFilter::TilemapOnly {
        return Vec::new();
    }
    let mut out = Vec::new();
    for other in items.values() {
        if other.id == inst_id || other.is_stage || !other.visible {
            continue;
        }
        if !instance_matches_filter(other, target, filter) {
            continue;
        }
        let hb_other = physics::effective_hitbox_for_instance(other);
        for (_, _, is_trigger, hw) in physics::active_hitboxes_world(
            other.x, other.y, other.size_pct, &hb_other, other.hitbox_enabled, &other.hitboxes,
        ) {
            if !is_trigger {
                out.push((other.id, hw));
            }
        }
    }
    out
}

fn tile_hitbox(c: isize, r: isize, map: &TilemapData) -> HitboxWorld {
    let half_ts = map.tile_size.max(4.0) * 0.5;
    let (tx, ty) = physics::tile_to_world(c, r, map);
    HitboxWorld {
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
    }
}

fn collect_tile_hitboxes_in_bounds(bounds: WorldBounds, map: &TilemapData) -> Vec<HitboxWorld> {
    let (c_min, r_min) = physics::world_to_tile(bounds.left + SLIDE_EPS, bounds.top - SLIDE_EPS, map);
    let (c_max, r_max) = physics::world_to_tile(bounds.right - SLIDE_EPS, bounds.bottom + SLIDE_EPS, map);
    let mut out = Vec::new();
    for r in r_min.max(0)..=r_max.min(map.rows.saturating_sub(1) as isize) {
        for c in c_min.max(0)..=c_max.min(map.cols.saturating_sub(1) as isize) {
            if physics::is_tile_cell_solid(map, c, r) {
                out.push(tile_hitbox(c, r, map));
            }
        }
    }
    out
}

fn interval_gap(l1: f32, r1: f32, l2: f32, r2: f32) -> f32 {
    (l2 - r1).max(l1 - r2).max(0.0)
}

fn hitboxes_overlap_strict(a: HitboxWorld, b: HitboxWorld) -> bool {
    let (ab, bb) = (a.bounds, b.bounds);
    if ab.left >= bb.right - SLIDE_EPS
        || ab.right <= bb.left + SLIDE_EPS
        || ab.bottom >= bb.top - SLIDE_EPS
        || ab.top <= bb.bottom + SLIDE_EPS
    {
        return false;
    }
    let core = |h: HitboxWorld| -> (WorldBounds, f32) {
        match h.shape {
            HitboxShape::Box | HitboxShape::PixelPerfect => (h.bounds, 0.0),
            HitboxShape::Circle => (
                WorldBounds { left: h.cx, right: h.cx, top: h.cy, bottom: h.cy },
                h.radius,
            ),
            HitboxShape::Capsule => {
                if h.hh >= h.hw {
                    let r = h.hw;
                    let s = (h.hh - r).max(0.0);
                    (WorldBounds { left: h.cx, right: h.cx, top: h.cy + s, bottom: h.cy - s }, r)
                } else {
                    let r = h.hh;
                    let s = (h.hw - r).max(0.0);
                    (WorldBounds { left: h.cx - s, right: h.cx + s, top: h.cy, bottom: h.cy }, r)
                }
            }
        }
    };
    let (ca, ra) = core(a);
    let (cb, rb) = core(b);
    let sum_r = ra + rb;
    if sum_r <= 0.0 {
        return true;
    }
    let dx = interval_gap(ca.left, ca.right, cb.left, cb.right);
    let dy = interval_gap(ca.bottom, ca.top, cb.bottom, cb.top);
    let eff = (sum_r - SLIDE_EPS).max(0.0);
    dx * dx + dy * dy < eff * eff
}

fn shift_hitbox(hw: HitboxWorld, dx: f32, dy: f32) -> HitboxWorld {
    HitboxWorld {
        cx: hw.cx + dx,
        cy: hw.cy + dy,
        bounds: WorldBounds {
            left: hw.bounds.left + dx,
            right: hw.bounds.right + dx,
            top: hw.bounds.top + dy,
            bottom: hw.bounds.bottom + dy,
        },
        ..hw
    }
}

fn swept_axis_clamp(cur: HitboxWorld, delta: f32, is_x: bool, solid: HitboxWorld) -> Option<f32> {
    let is_box = |h: HitboxWorld| matches!(h.shape, HitboxShape::Box | HitboxShape::PixelPerfect);
    let (cb, sb) = (cur.bounds, solid.bounds);
    if is_box(cur) && is_box(solid) {
        return if is_x {
            if cb.bottom >= sb.top - SLIDE_EPS || cb.top <= sb.bottom + SLIDE_EPS {
                return None;
            }
            if delta > 0.0 && sb.left >= cb.right - SLIDE_EPS && cb.right + delta > sb.left {
                Some((sb.left - cb.right).max(0.0))
            } else if delta < 0.0 && sb.right <= cb.left + SLIDE_EPS && cb.left + delta < sb.right {
                Some((sb.right - cb.left).min(0.0))
            } else {
                None
            }
        } else {
            if cb.left >= sb.right - SLIDE_EPS || cb.right <= sb.left + SLIDE_EPS {
                return None;
            }
            if delta > 0.0 && sb.bottom >= cb.top - SLIDE_EPS && cb.top + delta > sb.bottom {
                Some((sb.bottom - cb.top).max(0.0))
            } else if delta < 0.0 && sb.top <= cb.bottom + SLIDE_EPS && cb.bottom + delta < sb.top {
                Some((sb.top - cb.bottom).min(0.0))
            } else {
                None
            }
        };
    }

    // Swept binary search for curved shapes (circle/capsule).
    let (dx, dy) = if is_x { (delta, 0.0) } else { (0.0, delta) };
    let moved = shift_hitbox(cur, dx, dy);
    if hitboxes_overlap_strict(cur, solid) || !hitboxes_overlap_strict(moved, solid) {
        return None;
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..20 {
        let mid = 0.5 * (lo + hi);
        if hitboxes_overlap_strict(shift_hitbox(cur, dx * mid, dy * mid), solid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Some(delta * lo)
}

fn resolve_axis(
    cur: HitboxWorld,
    delta: f32,
    is_x: bool,
    solids: &[HitboxWorld],
    map: Option<&TilemapData>,
) -> (f32, bool) {
    if delta.abs() < 1e-7 {
        return (0.0, false);
    }
    let (dx, dy) = if is_x { (delta, 0.0) } else { (0.0, delta) };
    let swept = WorldBounds {
        left: cur.bounds.left.min(cur.bounds.left + dx),
        right: cur.bounds.right.max(cur.bounds.right + dx),
        bottom: cur.bounds.bottom.min(cur.bounds.bottom + dy),
        top: cur.bounds.top.max(cur.bounds.top + dy),
    };
    let tiles = map.map(|m| collect_tile_hitboxes_in_bounds(swept, m)).unwrap_or_default();
    let mut best = delta;
    let mut hit = false;
    for solid in solids.iter().chain(tiles.iter()) {
        if let Some(allowed) = swept_axis_clamp(cur, delta, is_x, *solid) {
            if delta > 0.0 {
                if allowed <= best {
                    best = allowed;
                    hit = true;
                }
            } else if allowed >= best {
                best = allowed;
                hit = true;
            }
        }
    }
    (best, hit)
}

/// Moves an instance by `(dx, dy)` resolving X first then Y for crisp wall sliding.
pub fn move_and_collide(
    inst_id: u64,
    dx: f32,
    dy: f32,
    target: &str,
    items: &HashMap<u64, Instance>,
    map: Option<&TilemapData>,
) -> MoveCollideResult {
    let Some(sp) = items.get(&inst_id) else {
        return MoveCollideResult { x: 0.0, y: 0.0, collided_x: false, collided_y: false, collided: false };
    };
    let primary = if sp.hitbox_enabled {
        let hb = physics::effective_hitbox_for_instance(sp);
        physics::get_hitbox_world(sp.x, sp.y, sp.size_pct, &hb)
    } else {
        None
    };
    let Some(hw) = primary else {
        return MoveCollideResult {
            x: sp.x + dx,
            y: sp.y + dy,
            collided_x: false,
            collided_y: false,
            collided: false,
        };
    };
    let filter = parse_target_filter(target);
    let check_map = if filter != TargetFilter::TagOrObject { map } else { None };
    let solids: Vec<HitboxWorld> = collect_solid_hitboxes(inst_id, items, target, filter)
        .into_iter()
        .map(|(_, h)| h)
        .collect();
    let (mx, hit_x) = resolve_axis(hw, dx, true, &solids, check_map);
    let hw_after_x = shift_hitbox(hw, mx, 0.0);
    let (my, hit_y) = resolve_axis(hw_after_x, dy, false, &solids, check_map);
    MoveCollideResult {
        x: sp.x + mx,
        y: sp.y + my,
        collided_x: hit_x,
        collided_y: hit_y,
        collided: hit_x || hit_y,
    }
}

/// Returns true if any active hitbox of `inst_id` intersects any active hitbox of an alive instance with `tag`.
pub fn is_touching_group(inst_id: u64, tag: &str, items: &HashMap<u64, Instance>) -> bool {
    let t = tag.trim();
    if t.is_empty() {
        return false;
    }
    let Some(sp) = items.get(&inst_id) else { return false };
    let hb_sp = physics::effective_hitbox_for_instance(sp);
    let mine = physics::active_hitboxes_world(
        sp.x, sp.y, sp.size_pct, &hb_sp, sp.hitbox_enabled, &sp.hitboxes,
    );
    if mine.is_empty() {
        return false;
    }
    for other in items.values() {
        if other.id == inst_id || other.is_stage || !other.has_tag(t) {
            continue;
        }
        let hb_other = physics::effective_hitbox_for_instance(other);
        let others = physics::active_hitboxes_world(
            other.x, other.y, other.size_pct, &hb_other, other.hitbox_enabled, &other.hitboxes,
        );
        if mine.iter().any(|(_, _, _, a)| others.iter().any(|(_, _, _, b)| physics::hitboxes_intersect(*a, *b))) {
            return true;
        }
    }
    false
}

