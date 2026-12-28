//! Regression tests for `v0.4.7h`: unified GameMaker-style hitbox scaling/flip and long rooms.

use crate::physics_scale::get_hitbox_world_scaled;
use crate::project_types::HitboxConfig;
use crate::rooms::{load_rooms_from_folder, save_room_to_folder, RoomDef};
use crate::vm_visuals::compute_sprite_quad_fast;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn v047h_hitbox_scales_and_flips_1_to_1_with_sprite_pivot() {
    // 32x32 sprite with bottom-left pivot (0, 32): image spans [0..32] X and [0..32] Y up.
    let hb = HitboxConfig {
        shape: "box".into(),
        width: 32.0,
        height: 32.0,
        radius: 16.0,
        offset_x: 16.0,
        offset_y: 16.0,
        is_trigger: false,
        debug_visible: false,
    };

    // Case 1: scaleX=1.5, scaleY=1.5 (room override / looks_set_scale_xy)
    let hw = get_hitbox_world_scaled(10.0, 20.0, 100.0, 1.5, 1.5, false, &hb).unwrap();
    let q = compute_sprite_quad_fast(32.0, 32.0, 0.0, 32.0, 100.0, 1.5, 1.5, false, 10.0, -20.0, 0.0, 1.0, 1.0);
    assert!((hw.bounds.left - q[0].0).abs() < 1e-3);
    assert!((hw.bounds.right - q[1].0).abs() < 1e-3);
    assert!((hw.bounds.left - 10.0).abs() < 1e-3);
    assert!((hw.bounds.right - 58.0).abs() < 1e-3);
    assert!((hw.bounds.bottom - 20.0).abs() < 1e-3);
    assert!((hw.bounds.top - 68.0).abs() < 1e-3);

    // Case 2: negative scale_x mirrors hitbox across pivot identically to sprite quad
    let hwf = get_hitbox_world_scaled(10.0, 20.0, 100.0, -1.0, 1.0, false, &hb).unwrap();
    let qf = compute_sprite_quad_fast(32.0, 32.0, 0.0, 32.0, 100.0, -1.0, 1.0, false, 10.0, -20.0, 0.0, 1.0, 1.0);
    let qf_min_x = qf.iter().map(|v| v.0).fold(f32::INFINITY, f32::min);
    let qf_max_x = qf.iter().map(|v| v.0).fold(f32::NEG_INFINITY, f32::max);
    assert!((hwf.bounds.left - qf_min_x).abs() < 1e-3);
    assert!((hwf.bounds.right - qf_max_x).abs() < 1e-3);
    assert!((hwf.bounds.left - (-22.0)).abs() < 1e-3);
    assert!((hwf.bounds.right - 10.0).abs() < 1e-3);

    // Case 3: size_pct=200 combines with scale_x=1.5, scale_y=0.5, flip_x_lr=true
    let hwc = get_hitbox_world_scaled(0.0, 0.0, 200.0, 1.5, 0.5, true, &hb).unwrap();
    assert!((hwc.bounds.left - (-96.0)).abs() < 1e-3);
    assert!((hwc.bounds.right - 0.0).abs() < 1e-3);
    assert!((hwc.bounds.bottom - 0.0).abs() < 1e-3);
    assert!((hwc.bounds.top - 32.0).abs() < 1e-3);

    // Case 4: circle hitbox scales uniformly with max(|sx|, |sy|)
    let chb = HitboxConfig { shape: "circle".into(), radius: 10.0, offset_x: 5.0, offset_y: -4.0, ..Default::default() };
    let chw = get_hitbox_world_scaled(0.0, 0.0, 100.0, 2.0, 2.0, false, &chb).unwrap();
    assert!((chw.radius - 20.0).abs() < 1e-3);
    assert!((chw.cx - 10.0).abs() < 1e-3);
    assert!((chw.cy - (-8.0)).abs() < 1e-3);
}

#[test]
fn v047h_long_room_dimensions_exceed_4096_without_clamping() {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("rusti_v047h_room_{}", nanos));
    let _ = fs::remove_dir_all(&dir);
    let room = RoomDef { name: "largo".into(), width: 16000, height: 2048, ..RoomDef::default() };
    save_room_to_folder(&dir, &room).unwrap();
    let loaded = load_rooms_from_folder(&dir, &[]).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].width, 16000);
    assert_eq!(loaded[0].height, 2048);
    let _ = fs::remove_dir_all(&dir);
}

