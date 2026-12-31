use rusti_player::costume::load_costume_image;
use rusti_player::costume_metrics::costume_world_metrics;
use rusti_player::physics::{get_hitbox_world, hitboxes_intersect};
use rusti_player::{HitboxConfig, RustiEngine};
use serde_json::json;
use std::path::PathBuf;

struct TempDemo(PathBuf);
impl Drop for TempDemo { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

fn build_temp_v019_project(tag: &str) -> TempDemo {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("rusti_v019c_{}_{}", tag, nanos));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["tilemaps", "objects/Stage", "objects/Player/scripts", "objects/Player/costumes", "objects/Meta/costumes", "objects/Trampa/costumes"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let (cols, rows) = (15usize, 11usize);
    let mut grid = vec![0u32; cols * rows];
    for r in 0..rows { grid[r * cols] = 1; grid[r * cols + (cols - 1)] = 1; }
    for c in 0..cols { grid[c] = 1; grid[(rows - 1) * cols + c] = 1; }
    grid[5 * cols + 5] = 2; // crystal at col 5, row 5 -> world (-64, 0)
    let tilemap = json!({
        "name": "arena", "tileSize": 32, "cols": cols, "rows": rows,
        "palette": [
            { "id": 0, "name": "air", "solid": false },
            { "id": 1, "name": "wall", "color": "#4a5d54", "solid": true },
            { "id": 2, "name": "crystal", "color": "#38bdf8", "solid": false }
        ],
        "layers": [{ "id": "ground", "name": "ground", "visible": true, "solid": false, "data": grid }]
    });
    std::fs::write(root.join("tilemaps/arena.tilemap.json"), serde_json::to_string(&tilemap).unwrap()).unwrap();
    std::fs::write(root.join("project.rusti.json"), serde_json::to_string(&json!({
        "format": "rusti-project", "name": "SelfV019c", "objectsOrder": ["Stage", "Player", "Meta", "Trampa"],
        "settings": { "stageWidth": 480, "stageHeight": 360 }
    })).unwrap()).unwrap();
    std::fs::write(root.join("objects/Stage/object.json"), r#"{"name":"Stage","isStage":true,"variables":{"v_p":["puntos",0]}}"#).unwrap();
    std::fs::write(root.join("objects/Stage/blocks.json"), "{}").unwrap();

    // Edge-to-edge SVGs (zero invisible margin)
    std::fs::write(root.join("objects/Player/costumes/p.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28" viewBox="0 0 28 28"><rect width="28" height="28" fill="#3b82f6"/></svg>"##).unwrap();
    std::fs::write(root.join("objects/Meta/costumes/m.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="36" height="36" viewBox="0 0 36 36"><rect width="36" height="36" fill="#22c55e"/></svg>"##).unwrap();
    std::fs::write(root.join("objects/Trampa/costumes/t.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="36" height="22" viewBox="0 0 36 22"><rect width="36" height="22" fill="#ef4444"/></svg>"##).unwrap();

    std::fs::write(root.join("objects/Player/object.json"), serde_json::to_string(&json!({
        "name": "Player", "isStage": false, "x": -110.0, "y": 0.0, "size": 100.0, "currentCostume": 0,
        "hitbox": { "shape": "box", "width": 28.0, "height": 28.0, "offsetX": 0.0, "offsetY": 0.0 },
        "costumes": [{ "name": "p", "dataFormat": "svg", "file": "costumes/p.svg", "bitmapResolution": 1, "rotationCenterX": 14.0, "rotationCenterY": 14.0 }],
        "nodes": [
            { "id": "s1", "kind": "script", "name": "Movimiento", "file": "blocks.json" },
            { "id": "s2", "kind": "script", "name": "Colisiones", "file": "scripts/script_2.blocks.json" },
            { "id": "c1", "kind": "costume", "name": "Disfraz" },
            { "id": "h1", "kind": "hitbox", "name": "Hitbox" }
        ]
    })).unwrap()).unwrap();
    std::fs::write(root.join("objects/Meta/object.json"), serde_json::to_string(&json!({
        "name": "Meta", "isStage": false, "x": 160.0, "y": 64.0, "size": 100.0, "currentCostume": 0,
        "hitbox": { "shape": "circle", "radius": 18.0, "offsetX": 0.0, "offsetY": 0.0 },
        "costumes": [{ "name": "m", "dataFormat": "svg", "file": "costumes/m.svg", "bitmapResolution": 1, "rotationCenterX": 18.0, "rotationCenterY": 18.0 }]
    })).unwrap()).unwrap();
    std::fs::write(root.join("objects/Meta/blocks.json"), "{}").unwrap();
    std::fs::write(root.join("objects/Trampa/object.json"), serde_json::to_string(&json!({
        "name": "Trampa", "isStage": false, "x": 0.0, "y": -64.0, "size": 100.0, "currentCostume": 0,
        "hitbox": { "shape": "capsule", "width": 36.0, "height": 22.0, "offsetX": 0.0, "offsetY": 0.0 },
        "costumes": [{ "name": "t", "dataFormat": "svg", "file": "costumes/t.svg", "bitmapResolution": 1, "rotationCenterX": 18.0, "rotationCenterY": 11.0 }]
    })).unwrap()).unwrap();
    std::fs::write(root.join("objects/Trampa/blocks.json"), "{}").unwrap();

    // Script 1: Movimiento (d right / a left with solid tile collision)
    let mov_blocks = json!({
        "h_mov": { "opcode": "event_whenflagclicked", "next": "lp_m", "topLevel": true },
        "lp_m": { "opcode": "control_forever", "parent": "h_mov", "inputs": { "SUBSTACK": [2, "if_d"] } },
        "if_d": { "opcode": "control_if", "parent": "lp_m", "next": "if_a", "inputs": { "CONDITION": [2, "k_d"], "SUBSTACK": [2, "mv_r"] } },
        "k_d": { "opcode": "sensing_keypressed", "parent": "if_d", "inputs": { "KEY_OPTION": [1, [10, "d"]] } },
        "mv_r": { "opcode": "motion_move_and_collide", "parent": "if_d", "inputs": { "DX": [2, "sp_r"], "DY": [1, [4, "0"]], "TARGET": [1, [10, "solid"]] } },
        "sp_r": { "opcode": "rustiTime_speedWithDt", "parent": "mv_r", "inputs": { "PX_SEG": [1, [4, "180"]] } },
        "if_a": { "opcode": "control_if", "parent": "if_d", "inputs": { "CONDITION": [2, "k_a"], "SUBSTACK": [2, "mv_l"] } },
        "k_a": { "opcode": "sensing_keypressed", "parent": "if_a", "inputs": { "KEY_OPTION": [1, [10, "a"]] } },
        "mv_l": { "opcode": "motion_move_and_collide", "parent": "if_a", "inputs": { "DX": [2, "neg_l"], "DY": [1, [4, "0"]], "TARGET": [1, [10, "solid"]] } },
        "neg_l": { "opcode": "operator_subtract", "parent": "mv_l", "inputs": { "NUM1": [1, [4, "0"]], "NUM2": [2, "sp_l"] } },
        "sp_l": { "opcode": "rustiTime_speedWithDt", "parent": "neg_l", "inputs": { "PX_SEG": [1, [4, "180"]] } }
    });
    std::fs::write(root.join("objects/Player/blocks.json"), serde_json::to_string(&mov_blocks).unwrap()).unwrap();

    // Script 2: Colisiones (crystal, Meta, Trampa)
    let col_blocks = json!({
        "h_col": { "opcode": "event_whenflagclicked", "next": "lp_c", "topLevel": true },
        "lp_c": { "opcode": "control_forever", "parent": "h_col", "inputs": { "SUBSTACK": [2, "if_cr"] } },
        "if_cr": { "opcode": "control_if", "parent": "lp_c", "next": "if_meta", "inputs": { "CONDITION": [2, "eq_cr"], "SUBSTACK": [2, "clr_cr"] } },
        "eq_cr": { "opcode": "operator_equals", "parent": "if_cr", "inputs": { "OPERAND1": [2, "gt_cr"], "OPERAND2": [1, [4, "2"]] } },
        "gt_cr": { "opcode": "rustiTilemap_getTileAtXY", "parent": "eq_cr", "inputs": { "X": [2, "px_cr"], "Y": [2, "py_cr"], "LAYER": [1, [10, "ground"]] } },
        "px_cr": { "opcode": "motion_xposition", "parent": "gt_cr" },
        "py_cr": { "opcode": "motion_yposition", "parent": "gt_cr" },
        "clr_cr": { "opcode": "rustiTilemap_clearTile", "parent": "if_cr", "next": "add_10", "inputs": { "COL": [1, [4, "5"]], "ROW": [1, [4, "5"]], "LAYER": [1, [10, "ground"]] } },
        "add_10": { "opcode": "data_changevariableby", "parent": "clr_cr", "fields": { "VARIABLE": ["puntos", null] }, "inputs": { "VALUE": [1, [4, "10"]] } },
        "if_meta": { "opcode": "control_if", "parent": "if_cr", "next": "if_tr", "inputs": { "CONDITION": [2, "t_meta"], "SUBSTACK": [2, "add_50"] } },
        "t_meta": { "opcode": "sensing_touchingobject", "parent": "if_meta", "inputs": { "TOUCHINGOBJECTMENU": [1, [10, "Meta"]] } },
        "add_50": { "opcode": "data_changevariableby", "parent": "if_meta", "next": "tp_m", "fields": { "VARIABLE": ["puntos", null] }, "inputs": { "VALUE": [1, [4, "50"]] } },
        "tp_m": { "opcode": "motion_gotoxy", "parent": "add_50", "inputs": { "X": [1, [4, "-110"]], "Y": [1, [4, "0"]] } },
        "if_tr": { "opcode": "control_if", "parent": "if_meta", "inputs": { "CONDITION": [2, "t_tr"], "SUBSTACK": [2, "rst_0"] } },
        "t_tr": { "opcode": "sensing_touchingobject", "parent": "if_tr", "inputs": { "TOUCHINGOBJECTMENU": [1, [10, "Trampa"]] } },
        "rst_0": { "opcode": "data_setvariableto", "parent": "if_tr", "next": "tp_t", "fields": { "VARIABLE": ["puntos", null] }, "inputs": { "VALUE": [1, [4, "0"]] } },
        "tp_t": { "opcode": "motion_gotoxy", "parent": "rst_0", "inputs": { "X": [1, [4, "-110"]], "Y": [1, [4, "0"]] } }
    });
    std::fs::write(root.join("objects/Player/scripts/script_2.blocks.json"), serde_json::to_string(&col_blocks).unwrap()).unwrap();
    TempDemo(root)
}

fn hb_box(w: f32, h: f32, ox: f32, oy: f32) -> HitboxConfig {
    HitboxConfig { shape: "box".into(), width: w, height: h, offset_x: ox, offset_y: oy, ..Default::default() }
}

fn hb_circle(r: f32, ox: f32, oy: f32) -> HitboxConfig {
    HitboxConfig { shape: "circle".into(), radius: r, offset_x: ox, offset_y: oy, ..Default::default() }
}

fn hb_capsule(w: f32, h: f32, ox: f32, oy: f32) -> HitboxConfig {
    HitboxConfig { shape: "capsule".into(), width: w, height: h, offset_x: ox, offset_y: oy, ..Default::default() }
}

#[test]
fn physics_boundary_plus_minus_1px_for_box_circle_capsule_with_offset_and_scale() {
    // 1. Box vs Box with offset and size_pct = 150% vs 50%
    // Box A at (10, 20), size 150%, w=20, h=12, offset=(4, -6) -> center=(16, 11), hw=15, hh=9 -> right=31
    // Box B size 50%, w=24, h=16, offset=(-4, 2) -> scale=0.5, center=(x-2, y+1), hw=6, hh=4 -> left=x-8
    // Exact touch on X when x - 8 == 31 => x == 39.0
    let a_box = get_hitbox_world(10.0, 20.0, 150.0, &hb_box(20.0, 12.0, 4.0, -6.0)).unwrap();
    let b_out = get_hitbox_world(40.0, 10.0, 50.0, &hb_box(24.0, 16.0, -4.0, 2.0)).unwrap();
    let b_in = get_hitbox_world(38.0, 10.0, 50.0, &hb_box(24.0, 16.0, -4.0, 2.0)).unwrap();
    assert!(!hitboxes_intersect(a_box, b_out), "Box +1px outside must not collide");
    assert!(hitboxes_intersect(a_box, b_in), "Box -1px inside must collide");

    // 2. Circle vs Circle with offset and size_pct = 125% vs 80%
    // Circle A at (0, 0), size 125%, r=16, offset=(8, -4) -> center=(10, -5), r=20
    // Circle B at (x, -5), size 80%, r=15, offset=(-5, 0) -> center=(x-4, -5), r=12
    // Sum of radii = 32; exact touch on right when (x - 4) - 10 == 32 => x == 46.0
    let a_cir = get_hitbox_world(0.0, 0.0, 125.0, &hb_circle(16.0, 8.0, -4.0)).unwrap();
    let c_out = get_hitbox_world(47.0, -5.0, 80.0, &hb_circle(15.0, -5.0, 0.0)).unwrap();
    let c_in = get_hitbox_world(45.0, -5.0, 80.0, &hb_circle(15.0, -5.0, 0.0)).unwrap();
    assert!(!hitboxes_intersect(a_cir, c_out), "Circle +1px outside must not collide");
    assert!(hitboxes_intersect(a_cir, c_in), "Circle -1px inside must collide");

    // 3. Horizontal Capsule vs Box (both straight side, semicircular endcap, and diagonal AABB corner)
    // Capsule at (0, 0), size 150%, w=40, h=20, offset=(2, 4) -> center=(3, 6), hw=30, hh=15, r=15, seg=[-12..18] at y=6
    let cap_h = get_hitbox_world(0.0, 0.0, 150.0, &hb_capsule(40.0, 20.0, 2.0, 4.0)).unwrap();
    // Box size 100%, w=20, h=20 -> hw=10, hh=10. Right tip of capsule is 3 + 30 = 33. Touch at box.x = 43.
    let bh_out = get_hitbox_world(44.0, 6.0, 100.0, &hb_box(20.0, 20.0, 0.0, 0.0)).unwrap();
    let bh_in = get_hitbox_world(42.0, 6.0, 100.0, &hb_box(20.0, 20.0, 0.0, 0.0)).unwrap();
    assert!(!hitboxes_intersect(cap_h, bh_out), "Horizontal capsule endcap +1px outside must be false");
    assert!(hitboxes_intersect(cap_h, bh_in), "Horizontal capsule endcap -1px inside must be true");

    // Diagonal point inside Capsule's AABB bounding box but 1px outside its semicircular cap (r=15 around (18, 6)):
    // Corner of box (left, bottom) placed at distance 16.0 (> 15.0) at 45 deg from (18, 6), while still < (33, 21) AABB!
    let diag = 16.0 / std::f32::consts::SQRT_2; // ~11.3137 < 15.0 (so AABB overlaps by ~3.7px!)
    let box_corner_out = get_hitbox_world(18.0 + diag + 10.0, 6.0 + diag + 10.0, 100.0, &hb_box(20.0, 20.0, 0.0, 0.0)).unwrap();
    let diag_in = 14.0 / std::f32::consts::SQRT_2;
    let box_corner_in = get_hitbox_world(18.0 + diag_in + 10.0, 6.0 + diag_in + 10.0, 100.0, &hb_box(20.0, 20.0, 0.0, 0.0)).unwrap();
    assert!(!hitboxes_intersect(cap_h, box_corner_out), "Capsule rounded corner +1px outside must NOT collide via AABB");
    assert!(hitboxes_intersect(cap_h, box_corner_in), "Capsule rounded corner -1px inside must collide");

    // 4. Vertical Capsule vs Circle with offset and scale
    // Vertical capsule at (0, 0), size 200%, w=10, h=24, offset=(-3, 5) -> center=(-6, 10), hw=10, hh=24, top=34
    let cap_v = get_hitbox_world(0.0, 0.0, 200.0, &hb_capsule(10.0, 24.0, -3.0, 5.0)).unwrap();
    // Circle r=8 at 100% -> touch above top tip (34) when cy = 34 + 8 = 42
    let cv_out = get_hitbox_world(-6.0, 43.0, 100.0, &hb_circle(8.0, 0.0, 0.0)).unwrap();
    let cv_in = get_hitbox_world(-6.0, 41.0, 100.0, &hb_circle(8.0, 0.0, 0.0)).unwrap();
    assert!(!hitboxes_intersect(cap_v, cv_out), "Vertical capsule +1px outside must be false");
    assert!(hitboxes_intersect(cap_v, cv_in), "Vertical capsule -1px inside must be true");
}

#[test]
fn visual_physical_parity_demo_test_v019() {
    let demo = build_temp_v019_project("parity");
    let eng = RustiEngine::load_from_folder(&demo.0).expect("self-contained v019 carga");
    for name in ["Player", "Meta", "Trampa"] {
        let idx = eng.project.objects.iter().position(|o| o.name == name).unwrap();
        let def = &eng.project.objects[idx];
        let sp = &eng.sprites[idx];
        let cref = &def.costumes[0];
        let img = load_costume_image(&cref.full_path, &cref.data_format);
        let (ww, wh, px, py) = costume_world_metrics(cref, Some((img.width as f32, img.height as f32)));
        let hw = get_hitbox_world(sp.x, sp.y, sp.size, &sp.hitbox).expect("hitbox activa");

        // 1:1 parity between rendered sprite rectangle and physical hitbox world bounds
        let scale = sp.size / 100.0;
        let vis_left = sp.x - px * scale;
        let vis_right = sp.x + (ww - px) * scale;
        let vis_top = sp.y + py * scale;
        let vis_bottom = sp.y - (wh - py) * scale;
        assert!((hw.bounds.left - vis_left).abs() < 0.01, "{name} left mismatch");
        assert!((hw.bounds.right - vis_right).abs() < 0.01, "{name} right mismatch");
        assert!((hw.bounds.top - vis_top).abs() < 0.01, "{name} top mismatch");
        assert!((hw.bounds.bottom - vis_bottom).abs() < 0.01, "{name} bottom mismatch");

        // Verify rasterized texture has no invisible empty margins at edges (<= 1 texel border)
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (img.width, 0usize, img.height, 0usize);
        for y in 0..img.height {
            for x in 0..img.width {
                if img.rgba[(y * img.width + x) * 4 + 3] > 32 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(min_x <= 1 && min_y <= 1, "{name} SVG has leading invisible margin: ({min_x}, {min_y})");
        assert!(
            max_x + 2 >= img.width && max_y + 2 >= img.height,
            "{name} SVG has trailing invisible margin: ({max_x}/{}, {max_y}/{})",
            img.width,
            img.height
        );
    }
}

#[test]
fn full_simulation_demo_test_v019_both_scripts_active() {
    let demo = build_temp_v019_project("sim");
    let mut eng = RustiEngine::load_from_folder(&demo.0).expect("self-contained v019 carga");
    let stage_idx = eng.sprites.iter().position(|s| s.is_stage).unwrap();
    let player_idx = eng.sprites.iter().position(|s| s.name == "Player").unwrap();
    let meta_idx = eng.sprites.iter().position(|s| s.name == "Meta").unwrap();
    let trampa_idx = eng.sprites.iter().position(|s| s.name == "Trampa").unwrap();

    // Verify multi-script loader merged both Movimiento and Colisiones into Player
    let hat_count = eng.project.objects[player_idx]
        .blocks
        .values()
        .filter(|b| b.top_level && b.opcode == "event_whenflagclicked")
        .count();
    assert_eq!(hat_count, 2, "Player must have both Movimiento and Colisiones green-flag hats");

    eng.start_green_flag();
    eng.step(1.0 / 60.0);
    assert_eq!((eng.sprites[player_idx].x, eng.sprites[player_idx].y), (-110.0, 0.0));
    let get_pts = |e: &RustiEngine| -> f64 {
        let v = &e.sprites[stage_idx].variables["puntos"];
        v.as_f64().or_else(|| v.as_str()?.parse::<f64>().ok()).unwrap_or(-1.0)
    };
    assert_eq!(get_pts(&eng), 0.0);

    // 1. Move Player right over crystal at col 5, row 5 (world center x = -64, y = 0)
    assert_eq!(eng.tilemaps[0].get_tile("ground", 5, 5), 2);
    eng.input.set_key("d", true);
    for _ in 0..25 {
        eng.step(1.0 / 60.0);
    }
    eng.input.set_key("d", false);
    assert_eq!(eng.tilemaps[0].get_tile("ground", 5, 5), 0, "Crystal must be cleared");
    assert_eq!(get_pts(&eng), 10.0, "Crystal must add +10 to puntos");

    // 2. Place Player 2 px outside Meta (Meta at (160, 64) r=18; Player hw=14 -> exact left touch at x=128)
    let (mx, my) = (eng.sprites[meta_idx].x, eng.sprites[meta_idx].y);
    eng.sprites[player_idx].x = mx - 18.0 - 14.0 - 2.0; // 126.0 (2 px gap)
    eng.sprites[player_idx].y = my;
    eng.step(1.0 / 60.0);
    assert!((eng.sprites[player_idx].x - 126.0).abs() < 0.01, "2 px outside Meta must NOT teleport");
    assert_eq!(get_pts(&eng), 10.0);

    // 3. Enter Meta -> +50 puntos and teleport to (-110, 0)
    eng.sprites[player_idx].x = mx - 18.0 - 14.0 + 1.0; // 129.0 (1 px overlap)
    eng.sprites[player_idx].y = my;
    eng.step(1.0 / 60.0);
    assert_eq!(get_pts(&eng), 60.0, "Entering Meta must add +50 to puntos");
    assert_eq!((eng.sprites[player_idx].x, eng.sprites[player_idx].y), (-110.0, 0.0));

    // 4. Place Player 2 px outside Trampa (Trampa at (0, -64) capsule hw=18, hh=11; Player hw=14, hh=14)
    let (tx, ty) = (eng.sprites[trampa_idx].x, eng.sprites[trampa_idx].y);
    eng.sprites[player_idx].x = tx - 18.0 - 14.0 - 2.0; // -34.0 (2 px gap horizontally)
    eng.sprites[player_idx].y = ty;
    eng.step(1.0 / 60.0);
    assert!((eng.sprites[player_idx].x + 34.0).abs() < 0.01, "2 px outside Trampa (X) must NOT teleport");
    assert_eq!(get_pts(&eng), 60.0);

    eng.sprites[player_idx].x = tx;
    eng.sprites[player_idx].y = ty + 11.0 + 14.0 + 2.0; // -37.0 (2 px gap vertically)
    eng.step(1.0 / 60.0);
    assert!((eng.sprites[player_idx].y + 37.0).abs() < 0.01, "2 px outside Trampa (Y) must NOT teleport");
    assert_eq!(get_pts(&eng), 60.0);

    // 5. Enter Trampa -> reset puntos to 0 and teleport to (-110, 0)
    eng.sprites[player_idx].x = tx - 18.0 - 14.0 + 1.0; // -31.0 (1 px overlap)
    eng.sprites[player_idx].y = ty;
    eng.step(1.0 / 60.0);
    assert_eq!(get_pts(&eng), 0.0, "Entering Trampa must reset puntos to 0");
    assert_eq!((eng.sprites[player_idx].x, eng.sprites[player_idx].y), (-110.0, 0.0));

    // 6. Collide against solid wall (left border wall at col 0 has right face x = -208; Player hw=14 -> min x >= -194)
    eng.input.set_key("a", true);
    for _ in 0..120 {
        eng.step(1.0 / 60.0);
    }
    eng.input.set_key("a", false);
    assert!(
        eng.sprites[player_idx].x >= -194.0 - 0.01 && eng.sprites[player_idx].x < -185.0,
        "Solid wall must block Player cleanly at border -194, got x={}",
        eng.sprites[player_idx].x
    );
}

#[cfg(feature = "gui")]
#[test]
fn player_hitbox_toggle_renders_all_active_hitboxes() {
    use eframe::egui;
    use rusti_player::renderer::RustiPlayerApp;

    let demo = build_temp_v019_project("hb");
    let eng = RustiEngine::load_from_folder(&demo.0).unwrap();
    let mut app = RustiPlayerApp::new(eng, Some(60), false);
    let ctx = egui::Context::default();

    let out_off = ctx.run(egui::RawInput::default(), |ctx| app.render_frame(ctx));
    assert!(!app.show_all_hitboxes);

    let key_h = || {
        let mut inp = egui::RawInput::default();
        inp.events.push(egui::Event::Key {
            key: egui::Key::H,
            physical_key: Some(egui::Key::H),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        inp
    };
    // v0.4.10: with debugMode == false, H must not hijack gameplay.
    let _ = ctx.run(key_h(), |ctx| app.render_frame(ctx));
    assert!(!app.show_all_hitboxes, "Key H must stay inactive when debugMode == false");

    app.engine.debug_keys_enabled = true;
    let out_on = ctx.run(key_h(), |ctx| app.render_frame(ctx));
    assert!(app.show_all_hitboxes, "Key H must toggle show_all_hitboxes ON when debug keys enabled");
    assert!(
        out_on.shapes.len() >= out_off.shapes.len() + 9,
        "Hitboxes ON must emit mesh + halo + stroke + center dot for Player, Meta and Trampa ({} vs {})",
        out_on.shapes.len(),
        out_off.shapes.len()
    );
}

