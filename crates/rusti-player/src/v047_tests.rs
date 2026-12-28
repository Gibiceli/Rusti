//! Strict headless tests for v0.4.7 tilemap transforms, tileset UV batching, and room collision parity.

use crate::physics;
use crate::project::{HitboxConfig, ProjectSettings, RustiProject, SpriteDef, TileLayer, TilePaletteEntry, TilemapData};
use crate::renderer_batch::{BatchList, BatchTextureKey, BATCH_VERTEX_FLOATS};
use crate::room_render::RoomView;
use crate::rooms::{RoomDef, RoomLayer, RoomLayerKind};
use crate::tilemap::{pack_tile_transform, unpack_tile_transform};
use crate::tilemap_render::{push_tilemap_layer_to_batch, tile_cell_uv_bounds, tile_cell_uv_corners, tileset_grid_dims};
use crate::vm::RustiEngine;
use std::collections::HashMap;
use std::path::Path;

fn approx_uv(a: [(f32, f32); 4], b: [(f32, f32); 4]) {
    for i in 0..4 {
        assert!((a[i].0 - b[i].0).abs() < 1e-5 && (a[i].1 - b[i].1).abs() < 1e-5, "corner {i}: got {:?}, expected {:?}", a, b);
    }
}

#[test]
fn legacy_tilemap_json_without_transforms_loads_cleanly() {
    let legacy = r##"{
        "name": "nivel_legacy",
        "tileSize": 32,
        "cols": 2,
        "rows": 2,
        "palette": [
            { "id": 0, "name": "Air", "solid": false },
            { "id": 1, "name": "Rock", "color": "#4a5d54", "solid": true }
        ],
        "layers": [
            { "id": "colision", "name": "Colisión", "visible": true, "solid": false, "data": [1, 0, 0, 1] }
        ]
    }"##;
    let tm: TilemapData = serde_json::from_str(legacy).expect("legacy json");
    assert_eq!(tm.name, "nivel_legacy");
    assert!(tm.tileset.is_none());
    assert!(tm.solid_tiles.is_empty());
    assert!(tm.layers[0].transforms.is_empty());
    assert_eq!(tm.get_transform("colision", 0, 0), 0);
    assert!(tm.is_tile_id_solid(1));
    assert!(!tm.is_tile_id_solid(0));
}

#[test]
fn tilemap_transforms_and_solid_tiles_round_trip_json() {
    let mut tm = TilemapData {
        name: "nivel_tx".into(),
        tile_size: 16.0,
        cols: 4,
        rows: 2,
        palette: Vec::new(),
        layers: vec![TileLayer {
            id: "tiles".into(),
            name: "Tiles".into(),
            visible: true,
            solid: false,
            data: vec![0; 8],
            transforms: Vec::new(),
        }],
        tileset: Some("tilemaps/terrain.png".into()),
        solid_tiles: Vec::new(),
    };
    let fx_rot = pack_tile_transform(true, false, 1);
    let fy_rot2 = pack_tile_transform(false, true, 2);
    let rot3 = pack_tile_transform(false, false, 3);
    assert_eq!(unpack_tile_transform(fx_rot), (true, false, 1));
    assert_eq!(unpack_tile_transform(fy_rot2), (false, true, 2));
    assert_eq!(unpack_tile_transform(rot3), (false, false, 3));

    assert!(tm.set_tile_with_transform("tiles", 0, 0, 1, fx_rot));
    assert!(tm.set_tile_with_transform("tiles", 2, 1, 3, fy_rot2));
    assert!(tm.set_tile_with_transform("tiles", 3, 0, 2, rot3));
    tm.set_tile_id_solid(2, true);
    tm.set_tile_id_solid(5, true);

    let json = serde_json::to_string_pretty(&tm).unwrap();
    let loaded: TilemapData = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, tm);
    assert_eq!(loaded.get_tile("tiles", 0, 0), 1);
    assert_eq!(loaded.get_transform("tiles", 0, 0), fx_rot);
    assert_eq!(loaded.get_transform("tiles", 2, 1), fy_rot2);
    assert_eq!(loaded.get_transform("tiles", 3, 0), rot3);
    assert!(loaded.is_tile_id_solid(2));
    assert!(loaded.is_tile_id_solid(5));
    assert!(!loaded.is_tile_id_solid(1));
}

#[test]
fn uv_transforms_and_single_draw_call_batching() {
    assert_eq!(tileset_grid_dims(64.0, 32.0, 16.0), (4, 2));
    let (u0, v0, u1, v1) = tile_cell_uv_bounds(2, 64.0, 32.0, 16.0).unwrap();
    approx_uv([(u0, v0), (u1, v0), (u1, v1), (u0, v1)], [(0.25, 0.0), (0.5, 0.0), (0.5, 0.5), (0.25, 0.5)]);
    assert!(tile_cell_uv_bounds(0, 64.0, 32.0, 16.0).is_none());
    assert!(tile_cell_uv_bounds(9, 64.0, 32.0, 16.0).is_none());

    let id = pack_tile_transform(false, false, 0);
    let fx = pack_tile_transform(true, false, 0);
    let fy = pack_tile_transform(false, true, 0);
    let r1 = pack_tile_transform(false, false, 1);
    let r2 = pack_tile_transform(false, false, 2);
    let r3 = pack_tile_transform(false, false, 3);
    let fx_r1 = pack_tile_transform(true, false, 1);

    approx_uv(tile_cell_uv_corners(0.0, 0.0, 1.0, 1.0, id), [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
    approx_uv(tile_cell_uv_corners(0.0, 0.0, 1.0, 1.0, fx), [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]);
    approx_uv(tile_cell_uv_corners(0.0, 0.0, 1.0, 1.0, fy), [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)]);
    // 90° CW: screen TR samples source TL; screen BR samples source TR.
    approx_uv(tile_cell_uv_corners(0.0, 0.0, 1.0, 1.0, r1), [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]);
    approx_uv(tile_cell_uv_corners(0.0, 0.0, 1.0, 1.0, r2), [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]);
    approx_uv(tile_cell_uv_corners(0.0, 0.0, 1.0, 1.0, r3), [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]);
    // Flip X then 90° CW: source TL moves to TR then BR, so screen BR samples source TL (0,0).
    let uv_fx_r1 = tile_cell_uv_corners(0.0, 0.0, 1.0, 1.0, fx_r1);
    assert_eq!(uv_fx_r1[2], (0.0, 0.0));

    let mut tm = TilemapData {
        name: "batched".into(),
        tile_size: 16.0,
        cols: 3,
        rows: 1,
        palette: Vec::new(),
        layers: vec![TileLayer {
            id: "tiles".into(),
            name: "Tiles".into(),
            visible: true,
            solid: false,
            data: vec![1, 1, 2],
            transforms: vec![id, fx, r1],
        }],
        tileset: Some("tilemaps/sheet.png".into()),
        solid_tiles: Vec::new(),
    };
    let mut sizes = HashMap::new();
    sizes.insert("tilemaps/sheet.png".to_string(), (32.0, 16.0));
    let view = RoomView { cam_x: 0.0, cam_y: 0.0, cam_dir_deg: 0.0, cam_scale: 1.0, center_x: 240.0, center_y: 180.0, base_scale: 1.0 };
    let mut batch = BatchList::new();
    let emitted = push_tilemap_layer_to_batch(&mut batch, &tm, 0.0, 0.0, Some(&sizes), view);
    assert_eq!(emitted, 3);
    assert_eq!(batch.draw_calls(), 1, "all tiles from the same tileset must merge into 1 draw call");
    assert_eq!(batch.batches[0].key, BatchTextureKey::Tilemap("tilemaps/sheet.png".into()));
    // First tile TL UV = (0,0); second tile (flip_x) TL UV = (0.5, 0).
    let v0_u = batch.vertices[2];
    let v6_u = batch.vertices[6 * BATCH_VERTEX_FLOATS + 2];
    assert!((v0_u - 0.0).abs() < 1e-5);
    assert!((v6_u - 0.5).abs() < 1e-5);

    // Resize preserves existing cells and transforms.
    assert!(tm.resize(4, 2));
    assert_eq!(tm.get_tile("tiles", 1, 0), 1);
    assert_eq!(tm.get_transform("tiles", 1, 0), fx);
    assert_eq!(tm.get_tile("tiles", 2, 0), 2);
    assert_eq!(tm.get_tile("tiles", 3, 1), 0);
}

#[test]
fn solid_tiles_collision_parity_with_room_offset() {
    let mut tm = TilemapData {
        name: "col_map".into(),
        tile_size: 32.0,
        cols: 4,
        rows: 4,
        palette: vec![TilePaletteEntry { id: 1, name: "Fallback".into(), color: Some("#334455".into()), solid: false }],
        layers: vec![TileLayer {
            id: "tiles".into(),
            name: "Tiles".into(),
            visible: true,
            solid: false,
            data: vec![0; 16],
            transforms: Vec::new(),
        }],
        tileset: Some("tilemaps/sheet.png".into()),
        solid_tiles: vec![3],
    };
    tm.set_tile_with_transform("tiles", 1, 1, 3, pack_tile_transform(true, false, 2));
    let (ox, oy) = (48.0_f32, -24.0_f32);
    let room = RoomDef {
        name: "r1".into(),
        width: 480,
        height: 360,
        background_color: None,
        clamp_camera: false,
        layers: vec![
            RoomLayer {
                name: "TM".into(),
                depth: 0,
                visible: true,
                kind: RoomLayerKind::Tilemap { tilemap: "col_map".into(), offset_x: ox, offset_y: oy },
            },
            RoomLayer {
                name: "Inst".into(),
                depth: 10,
                visible: true,
                kind: RoomLayerKind::Instances {
                    items: vec![crate::rooms::RoomInstanceDef {
                        object: "Hero".into(), x: 0.0, y: 0.0, scale_x: None, scale_y: None, rotation: None, visible: None,
                    }],
                },
            },
        ],
    };
    let sprite = SpriteDef {
        name: "Hero".into(), is_stage: false, folder: String::new(), spawn_on_start: true, tags: Vec::new(),
        hitbox: HitboxConfig { shape: "box".into(), width: 16.0, height: 16.0, ..Default::default() },
        hitboxes: Vec::new(), x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(), costumes: Vec::new(),
        animations: Vec::new(), rml_sprite: None, category_defs: Vec::new(), blocks: HashMap::new(), nodes: Vec::new(),
    };
    let proj = RustiProject {
        name: "P".into(), root_path: Path::new(".").to_path_buf(), settings: ProjectSettings::default(),
        extensions: Vec::new(), events: Vec::new(), sounds: Vec::new(), objects: vec![sprite], tilemaps: vec![tm],
        rooms_order: vec!["r1".into()], initial_room: Some("r1".into()), rooms: vec![room],
    };
    let mut eng = RustiEngine::from_project(proj);
    eng.start_green_flag();
    let (active_tm, aox, aoy) = eng.active_room_tilemaps()[0];
    assert_eq!((aox, aoy), (ox, oy));
    let (cell_wx, cell_wy) = physics::tile_to_world(1, 1, active_tm);
    let (world_x, world_y) = (cell_wx + ox, cell_wy + oy);
    let hb = &eng.sprites[0].hitbox;

    // Exact center collides; un-offset raw cell center does not.
    assert!(physics::is_hitbox_touching_solid(world_x - aox, world_y - aoy, 100.0, hb, active_tm));
    assert!(!physics::is_hitbox_touching_solid(cell_wx - aox, cell_wy - aoy, 100.0, hb, active_tm));
    // Boundary check: tile half=16, hitbox half=8 -> touches at +24, clears at +25.
    assert!(physics::is_hitbox_touching_solid(world_x + 23.0 - aox, world_y - aoy, 100.0, hb, active_tm));
    assert!(!physics::is_hitbox_touching_solid(world_x + 25.0 - aox, world_y - aoy, 100.0, hb, active_tm));

    // Disabling solid flag clears the collision immediately.
    eng.tilemaps[0].set_tile_id_solid(3, false);
    assert!(!physics::is_hitbox_touching_solid(world_x - aox, world_y - aoy, 100.0, &eng.sprites[0].hitbox, &eng.tilemaps[0]));
}

