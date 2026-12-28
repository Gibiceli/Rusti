//! Unified GameMaker-style hitbox scaling anchored to each sprite's pivot.
//!
//! `size_pct`, `scale_x`, `scale_y`, and `left-right` direction flip all scale
//! BOTH the rendered sprite and its collision mask(s) relative to the pivot,
//! so hitboxes never drift out of alignment when resizing or flipping instances.

use crate::instances::Instance;
use crate::physics::{
    self, HitboxShape, HitboxWorld, WorldBounds,
};
use crate::project::{HitboxConfig, NamedHitbox, TilemapData};

/// Computes a hitbox's world bounds/shape applying `size_pct`, `scale_x`, `scale_y`, and `flip_x_lr`.
/// Negative `scale_x`/`scale_y` (or `flip_x_lr`) mirror the hitbox offset across the pivot exactly
/// like `compute_sprite_quad` mirrors the drawn sprite.
pub fn get_hitbox_world_scaled(
    x: f32,
    y: f32,
    size_pct: f32,
    scale_x: f32,
    scale_y: f32,
    flip_x_lr: bool,
    hb: &HitboxConfig,
) -> Option<HitboxWorld> {
    let shape = physics::parse_hitbox_shape(&hb.shape)?;
    let base = (size_pct / 100.0).max(0.01);
    let sx_in = if scale_x.is_finite() && scale_x.abs() > 1e-4 { scale_x } else { 1.0 };
    let sy_in = if scale_y.is_finite() && scale_y.abs() > 1e-4 { scale_y } else { 1.0 };
    let eff_sx = base * sx_in * if flip_x_lr { -1.0 } else { 1.0 };
    let eff_sy = base * sy_in;
    let abs_sx = eff_sx.abs().max(0.01);
    let abs_sy = eff_sy.abs().max(0.01);

    let cx = x + hb.offset_x * eff_sx;
    let cy = y + hb.offset_y * eff_sy;
    let (hw, hh, radius) = match shape {
        HitboxShape::Circle => {
            let r = hb.radius.max(1.0) * abs_sx.max(abs_sy);
            (r, r, r)
        }
        HitboxShape::Box | HitboxShape::Capsule | HitboxShape::PixelPerfect => {
            let hw = (hb.width.max(2.0) * 0.5) * abs_sx;
            let hh = (hb.height.max(2.0) * 0.5) * abs_sy;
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

/// Computes all enabled hitboxes of an instance in world space using its full visual transform.
pub fn active_hitboxes_world_scaled(
    x: f32,
    y: f32,
    size_pct: f32,
    scale_x: f32,
    scale_y: f32,
    flip_x_lr: bool,
    primary: &HitboxConfig,
    primary_enabled: bool,
    extras: &[NamedHitbox],
) -> Vec<(String, bool, bool, HitboxWorld)> {
    let mut out = Vec::new();
    if primary_enabled {
        if let Some(hw) = get_hitbox_world_scaled(x, y, size_pct, scale_x, scale_y, flip_x_lr, primary) {
            out.push(("hurtbox".to_string(), true, primary.is_trigger, hw));
        }
    }
    for nh in extras {
        if nh.enabled {
            if let Some(hw) = get_hitbox_world_scaled(x, y, size_pct, scale_x, scale_y, flip_x_lr, &nh.config) {
                out.push((nh.name.clone(), false, nh.config.is_trigger, hw));
            }
        }
    }
    out
}

/// Looks up one enabled hitbox by name using the instance's full visual transform.
pub fn named_hitbox_world_scaled(
    x: f32,
    y: f32,
    size_pct: f32,
    scale_x: f32,
    scale_y: f32,
    flip_x_lr: bool,
    primary: &HitboxConfig,
    primary_enabled: bool,
    extras: &[NamedHitbox],
    name: &str,
) -> Option<HitboxWorld> {
    let trimmed = name.trim();
    if let Some(nh) = extras.iter().find(|h| h.name.eq_ignore_ascii_case(trimmed)) {
        return if nh.enabled {
            get_hitbox_world_scaled(x, y, size_pct, scale_x, scale_y, flip_x_lr, &nh.config)
        } else {
            None
        };
    }
    if physics::is_primary_hitbox_alias(trimmed) && primary_enabled {
        return get_hitbox_world_scaled(x, y, size_pct, scale_x, scale_y, flip_x_lr, primary);
    }
    None
}

/// Tests if a single hitbox (with full scale/flip) intersects any solid cell of `map`.
pub fn is_hitbox_touching_solid_scaled(
    x: f32,
    y: f32,
    size_pct: f32,
    scale_x: f32,
    scale_y: f32,
    flip_x_lr: bool,
    hb: &HitboxConfig,
    map: &TilemapData,
) -> bool {
    let Some(hw) = get_hitbox_world_scaled(x, y, size_pct, scale_x, scale_y, flip_x_lr, hb) else {
        return false;
    };
    let eps = 0.01;
    let (c_min, r_min) = physics::world_to_tile(hw.bounds.left + eps, hw.bounds.top - eps, map);
    let (c_max, r_max) = physics::world_to_tile(hw.bounds.right - eps, hw.bounds.bottom + eps, map);
    let half_ts = map.tile_size.max(4.0) * 0.5;
    for r in r_min.max(0)..=r_max.min(map.rows.saturating_sub(1) as isize) {
        for c in c_min.max(0)..=c_max.min(map.cols.saturating_sub(1) as isize) {
            if !physics::is_tile_cell_solid(map, c, r) {
                continue;
            }
            let (tx, ty) = physics::tile_to_world(c, r, map);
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
            if physics::hitboxes_intersect(hw, tile_hb) {
                return true;
            }
        }
    }
    false
}

/// Tests if any enabled hitbox of an instance (with full scale/flip) intersects any solid cell of `map`.
pub fn is_any_hitbox_touching_solid_scaled(
    x: f32,
    y: f32,
    size_pct: f32,
    scale_x: f32,
    scale_y: f32,
    flip_x_lr: bool,
    primary: &HitboxConfig,
    primary_enabled: bool,
    extras: &[NamedHitbox],
    map: &TilemapData,
) -> bool {
    if primary_enabled
        && is_hitbox_touching_solid_scaled(x, y, size_pct, scale_x, scale_y, flip_x_lr, primary, map)
    {
        return true;
    }
    extras.iter().any(|nh| {
        nh.enabled
            && is_hitbox_touching_solid_scaled(x, y, size_pct, scale_x, scale_y, flip_x_lr, &nh.config, map)
    })
}

/// Returns all enabled hitboxes for `inst` in world space with `size_pct`, `scale_x`, `scale_y`, and flip applied.
#[inline]
pub fn instance_active_hitboxes_world(inst: &Instance) -> Vec<(String, bool, bool, HitboxWorld)> {
    let hb = physics::effective_hitbox_for_instance(inst);
    active_hitboxes_world_scaled(
        inst.x, inst.y, inst.size_pct, inst.scale_x, inst.scale_y, inst.flip_x_lr(),
        &hb, inst.hitbox_enabled, &inst.hitboxes,
    )
}

/// Returns the enabled named hitbox (or primary alias) for `inst` with full scale/flip applied.
#[inline]
pub fn instance_named_hitbox_world(inst: &Instance, name: &str) -> Option<HitboxWorld> {
    let hb = physics::effective_hitbox_for_instance(inst);
    named_hitbox_world_scaled(
        inst.x, inst.y, inst.size_pct, inst.scale_x, inst.scale_y, inst.flip_x_lr(),
        &hb, inst.hitbox_enabled, &inst.hitboxes, name,
    )
}

/// Returns the enabled primary hitbox for `inst` with full scale/flip applied.
#[inline]
pub fn instance_primary_hitbox_world(inst: &Instance) -> Option<HitboxWorld> {
    if !inst.hitbox_enabled {
        return None;
    }
    let hb = physics::effective_hitbox_for_instance(inst);
    get_hitbox_world_scaled(
        inst.x, inst.y, inst.size_pct, inst.scale_x, inst.scale_y, inst.flip_x_lr(), &hb,
    )
}

