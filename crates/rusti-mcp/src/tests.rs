use crate::block_layout::{auto_arrange_blocks, estimate_stack_size};
use crate::catalog_validate::{validate_script_map, CatalogIndex};
use crate::fs_util::write_json_atomic;
use crate::rusti_folder::{handle_folder_tool, is_rusti_folder_project};
use image::{ImageFormat, RgbaImage};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::f32::consts::TAU;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("rusti_mcp_{}_{}", tag, stamp))
}

fn write_test_png(path: &Path) { RgbaImage::from_pixel(16, 16, image::Rgba([255, 64, 180, 255])).save_with_format(path, ImageFormat::Png).unwrap(); }

fn write_test_wav(path: &Path) {
    let sr = 22_050u32;
    let n = sr / 20;
    let data_sz = n * 2;
    let mut b = Vec::with_capacity(44 + data_sz as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_sz).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&sr.to_le_bytes());
    b.extend_from_slice(&(sr * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_sz.to_le_bytes());
    for i in 0..n {
        let s = ((TAU * 440.0 * i as f32 / sr as f32).sin() * 4000.0) as i16;
        b.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(path, b).unwrap();
}

#[test]
fn catalog_exposes_new_part_blocks_and_validator_catches_errors() {
    let cat = handle_folder_tool("get_blocks_catalog", &json!({ "category": "draw" }), Path::new(".")).unwrap();
    let ops: Vec<&str> = cat["blocks"].as_array().unwrap().iter().filter_map(|b| b["opcode"].as_str()).collect();
    assert!(ops.contains(&"draw_sprite_part"));
    assert!(ops.contains(&"draw_surface_part"));

    let mut issues = Vec::new();
    validate_script_map(&json!({
        "b1": { "opcode": "opcode_inventado", "next": null, "parent": null, "inputs": {}, "fields": {}, "topLevel": true, "shadow": false }
    }), "test", &mut issues);
    assert!(issues.iter().any(|i| i["code"] == "UNKNOWN_OPCODE"));

    let mut issues2 = Vec::new();
    validate_script_map(&json!({
        "a": { "opcode": "motion_changexby", "next": "b", "parent": "b", "inputs": { "DX": [1, [4, "1"]] }, "fields": {}, "topLevel": true, "shadow": false },
        "b": { "opcode": "motion_changeyby", "next": "a", "parent": "a", "inputs": { "DY": [1, [4, "1"]] }, "fields": {}, "topLevel": false, "shadow": false }
    }), "cyc", &mut issues2);
    assert!(issues2.iter().any(|i| i["code"] == "BLOCK_CYCLE"));

    let mut issues3 = Vec::new();
    validate_script_map(&json!({
        "h": { "opcode": "event_whenflagclicked", "next": "d", "parent": null, "inputs": {}, "fields": {}, "topLevel": true, "shadow": false },
        "d": { "opcode": "draw_surface_part", "next": "d2", "parent": "h", "inputs": { "NAME": [1, [10, "fx"]], "SX": [1, [4, "0"]], "SY": [1, [4, "0"]], "SW": [1, [4, "32"]], "SH": [1, [4, "32"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "32"]], "H": [1, [4, "32"]] }, "fields": {}, "topLevel": false, "shadow": false },
        "d2": { "opcode": "draw_sprite_part", "next": null, "parent": "d", "inputs": { "SX": [1, [4, "0"]], "SY": [1, [4, "0"]], "SW": [1, [4, "16"]], "SH": [1, [4, "16"]], "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "16"]], "H": [1, [4, "16"]] }, "fields": {}, "topLevel": false, "shadow": false }
    }), "ok", &mut issues3);
    assert!(issues3.is_empty(), "esperaba 0 issues, got: {:?}", issues3);
}

#[test]
fn auto_layout_separates_stacks_strips_nested_xy_and_is_idempotent() {
    let mut blocks = json!({
        "h1": { "opcode": "event_whenflagclicked", "next": "c1", "parent": null, "inputs": {}, "fields": {}, "topLevel": true, "shadow": false, "x": 0, "y": 0 },
        "c1": { "opcode": "control_if", "next": null, "parent": "h1", "inputs": { "SUBSTACK": [2, "m1"] }, "fields": {}, "topLevel": false, "shadow": false, "x": 999, "y": 999 },
        "m1": { "opcode": "motion_changexby", "next": null, "parent": "c1", "inputs": { "DX": [1, [4, "5"]] }, "fields": {}, "topLevel": false, "shadow": false },
        "h2": { "opcode": "event_on_step", "next": "m2", "parent": null, "inputs": {}, "fields": {}, "topLevel": true, "shadow": false, "x": 0, "y": 0 },
        "m2": { "opcode": "motion_changeyby", "next": null, "parent": "h2", "inputs": { "DY": [1, [4, "2"]] }, "fields": {}, "topLevel": false, "shadow": false },
        "r1": { "opcode": "looks_alpha", "next": null, "parent": null, "inputs": {}, "fields": {}, "topLevel": true, "shadow": false, "x": 0, "y": 0 }
    });
    let cat = CatalogIndex::global();
    assert_eq!(auto_arrange_blocks(&mut blocks, cat), 3);
    let snap1 = blocks.clone();
    assert_eq!(auto_arrange_blocks(&mut blocks, cat), 3);
    assert_eq!(blocks, snap1, "auto-layout debe ser idempotente");

    let map = blocks.as_object().unwrap();
    assert!(map["c1"].get("x").is_none() && map["c1"].get("y").is_none());

    let mut rects = Vec::new();
    for id in ["h1", "h2", "r1"] {
        let mut vis = HashSet::new();
        let (w, h, top_pad) = estimate_stack_size(id, map, cat, &mut vis);
        let x = map[id]["x"].as_f64().unwrap();
        let y = map[id]["y"].as_f64().unwrap() - top_pad;
        rects.push((x, y, x + w, y + h));
    }
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            let (ax0, ay0, ax1, ay1) = rects[i];
            let (bx0, by0, bx1, by1) = rects[j];
            let overlaps = ax0 < bx1 && ax1 > bx0 && ay0 < by1 && ay1 > by0;
            assert!(!overlaps, "pilas {} {:?} y {} {:?} no deben solaparse", i, rects[i], j, rects[j]);
        }
    }
}

#[test]
fn full_v047c_project_roundtrip_and_keys_down_simulation() {
    let tmp = temp_dir("v047c");
    let ext = temp_dir("ext");
    fs::create_dir_all(&tmp).unwrap();
    fs::create_dir_all(&ext).unwrap();
    let png_src = ext.join("hero_0.png");
    let wav_src = ext.join("hit.wav");
    write_test_png(&png_src);
    write_test_wav(&wav_src);

    write_json_atomic(
        &tmp.join("project.rusti.json"),
        &json!({ "format": "rusti-project", "formatVersion": 1, "name": "PinkRef", "objectsOrder": [] }),
    ).unwrap();
    assert!(is_rusti_folder_project(&tmp));

    let upd = handle_folder_tool("update_project_settings", &json!({
        "settings": { "stageWidth": 640, "stageHeight": 480, "smoothTextures": false, "targetFps": 30 },
        "events": ["ataque_pink"]
    }), &tmp).unwrap();
    assert_eq!(upd["manifest"]["settings"]["stageWidth"], 640);
    assert_eq!(upd["manifest"]["settings"]["smoothTextures"], false);

    handle_folder_tool("upsert_object", &json!({
        "object": { "name": "Soul", "folder": "Jugador", "tags": ["player"], "spawnOnStart": true }
    }), &tmp).unwrap();
    assert!(!tmp.join("objects/Soul/costumes").exists(), "upsert_object moderno no crea costumes/ legacy");

    let imp = handle_folder_tool("import_frame", &json!({
        "object_id": "Soul", "source_path": png_src, "category": "idle", "fps": 8
    }), &tmp).unwrap();
    assert_eq!(imp["file"], "frames/hero_0.png");
    assert_eq!(imp["dimensions"], json!([16, 16]));
    let rml = handle_folder_tool("read_sprite_rml", &json!({ "object_id": "Soul" }), &tmp).unwrap();
    assert_eq!(rml["categories"][0]["name"], "idle");

    handle_folder_tool("upsert_tilemap", &json!({
        "tilemap": {
            "name": "arena", "cols": 4, "rows": 4, "tileSize": 16,
            "solidTiles": [1],
            "layers": [{ "id": "ground", "name": "Ground", "visible": true, "solid": true, "data": [1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0], "transforms": [1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0] }]
        }
    }), &tmp).unwrap();
    let tms = handle_folder_tool("list_tilemaps", &json!({}), &tmp).unwrap();
    assert_eq!(tms["tilemaps"][0]["has_transforms"], true);

    handle_folder_tool("upsert_room", &json!({
        "set_initial": true,
        "room": {
            "name": "batalla", "width": 640, "height": 480, "clampCamera": true,
            "layers": [
                { "name": "BG", "depth": 100, "visible": true, "kind": "background", "color": [0, 0, 0, 255] },
                { "name": "TM", "depth": 50, "visible": true, "kind": "tilemap", "tilemap": "arena" },
                { "name": "Insts", "depth": 0, "visible": true, "kind": "instances", "items": [{ "object": "Soul", "x": 0.0, "y": 0.0 }] }
            ]
        }
    }), &tmp).unwrap();
    assert_eq!(handle_folder_tool("list_rooms", &json!({}), &tmp).unwrap()["initialRoom"], "batalla");

    handle_folder_tool("upsert_sound", &json!({
        "key": "sfx_hit", "source_path": wav_src, "folder": "sfx", "volume": 0.8
    }), &tmp).unwrap();
    assert_eq!(handle_folder_tool("list_sounds", &json!({}), &tmp).unwrap()["sounds"].as_array().unwrap().len(), 1);

    let win_font = Path::new(r"C:\Windows\Fonts\arial.ttf");
    if win_font.is_file() {
        let f_res = handle_folder_tool("upsert_font", &json!({
            "name": "ui_test", "source_path": win_font, "size_px": 20, "smooth": false
        }), &tmp).unwrap();
        assert_eq!(f_res["name"], "ui_test");
        assert!(rusti_player::load_custom_font(&tmp, "ui_test").is_some());
    }

    // Secondary script with keyboard input -> must validate, auto-layout, sync nodes[], and react to keys_down!
    let scr = handle_folder_tool("upsert_script", &json!({
        "object_id": "Soul", "script_file": "scripts/movimiento.blocks.json", "node_name": "Movimiento",
        "blocks": {
            "hat": { "opcode": "event_on_step", "next": "ifk", "parent": null, "inputs": {}, "fields": {}, "topLevel": true, "shadow": false },
            "ifk": { "opcode": "control_if", "next": null, "parent": "hat", "inputs": { "CONDITION": [2, "k"], "SUBSTACK": [2, "mx"] }, "fields": {}, "topLevel": false, "shadow": false },
            "k": { "opcode": "sensing_keypressed", "next": null, "parent": "ifk", "inputs": { "KEY_OPTION": [1, [10, "right"]] }, "fields": {}, "topLevel": false, "shadow": false },
            "mx": { "opcode": "motion_changexby", "next": null, "parent": "ifk", "inputs": { "DX": [1, [4, "5"]] }, "fields": {}, "topLevel": false, "shadow": false }
        }
    }), &tmp).unwrap();
    assert_eq!(scr["arranged_roots"], 1);
    assert_eq!(handle_folder_tool("list_scripts", &json!({ "object_id": "Soul" }), &tmp).unwrap()["scripts"].as_array().unwrap().len(), 2);

    // Bad opcode must be rejected immediately!
    assert!(handle_folder_tool("upsert_script", &json!({
        "object_id": "Soul", "blocks": { "bad": { "opcode": "no_existe", "inputs": {} } }
    }), &tmp).is_err());

    let val: Value = handle_folder_tool("validate_project", &json!({}), &tmp).unwrap();
    assert_eq!(val["valid"], true, "issues: {:?}", val["issues"]);

    let sim_idle = handle_folder_tool("simulate_steps", &json!({ "steps": 5 }), &tmp).unwrap();
    let sim_right = handle_folder_tool("simulate_steps", &json!({ "steps": 5, "keys_down": ["right"] }), &tmp).unwrap();
    assert_eq!(sim_idle["sprites"][0]["x"], 0.0);
    assert!(sim_right["sprites"][0]["x"].as_f64().unwrap() > 10.0, "keys_down debe mover al alma: {:?}", sim_right);

    let hits = handle_folder_tool("search_project", &json!({ "query": "movimiento" }), &tmp).unwrap();
    assert!(hits["count"].as_u64().unwrap() >= 1);

    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::remove_dir_all(&ext);
}

#[test]
fn mcp_validates_v048_ui_and_pen_canvas_blocks() {
    let tmp = temp_dir("v048_mcp");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    fs::write(tmp.join("project.rusti.json"), json!({
        "format": "rusti-project", "name": "V048Mcp", "objectsOrder": ["UI"],
        "extensions": ["pen_canvas"],
        "settings": { "stageWidth": 640, "stageHeight": 360 }
    }).to_string()).unwrap();
    handle_folder_tool("upsert_object", &json!({ "object": { "name": "UI", "spawnOnStart": true } }), &tmp).unwrap();
    handle_folder_tool("upsert_script", &json!({
        "object_id": "UI",
        "script_file": "scripts/ui_pen.blocks.json",
        "node_name": "UiPen",
        "blocks": {
            "h": { "opcode": "event_on_draw_gui", "next": "rr", "topLevel": true },
            "rr": { "opcode": "draw_roundrect", "next": "va", "parent": "h", "inputs": {
                "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [1, [4, "120"]], "H": [1, [4, "48"]],
                "RADIUS": [1, [4, "10"]], "THICKNESS": [1, [4, "2"]], "COLOR": [1, [10, "#0FBD8C"]], "FILLED": [1, [10, "sí"]]
            } },
            "va": { "opcode": "looks_set_text_valign", "next": "sh", "parent": "rr", "inputs": { "VALIGN": [1, [10, "middle"]] } },
            "sh": { "opcode": "looks_set_text_shadow", "next": "ln", "parent": "va", "inputs": {
                "DX": [1, [4, "2"]], "DY": [1, [4, "-2"]], "COLOR": [1, [10, "#000000"]], "ALPHA": [1, [4, "60"]]
            } },
            "ln": { "opcode": "vec_draw_line_ex", "next": "pd", "parent": "sh", "inputs": {
                "X1": [1, [4, "0"]], "Y1": [1, [4, "0"]], "X2": [1, [4, "40"]], "Y2": [1, [4, "0"]],
                "THICKNESS": [1, [4, "4"]], "COLOR": [1, [10, "#FFFFFF"]], "ALPHA": [1, [4, "100"]]
            } },
            "pd": { "opcode": "pen_down", "next": "pu", "parent": "ln", "inputs": {} },
            "pu": { "opcode": "pen_up", "parent": "pd", "inputs": {} },
            "h2": { "opcode": "event_on_step", "next": "st", "topLevel": true },
            "st": { "opcode": "data_setvariableto", "parent": "h2", "fields": { "VARIABLE": ["hit", "hit"] }, "inputs": { "VALUE": [2, "pt"] } },
            "pt": { "opcode": "sensing_point_in_rect", "parent": "st", "inputs": {
                "PX": [2, "gx"], "PY": [2, "gy"], "X": [1, [4, "0"]], "Y": [1, [4, "0"]], "W": [2, "gw"], "H": [2, "gh"]
            } },
            "gx": { "opcode": "sensing_gui_mouse_x", "parent": "pt", "inputs": {} },
            "gy": { "opcode": "sensing_gui_mouse_y", "parent": "pt", "inputs": {} },
            "gw": { "opcode": "sensing_gui_width", "parent": "pt", "inputs": {} },
            "gh": { "opcode": "sensing_gui_height", "parent": "pt", "inputs": {} }
        }
    }), &tmp).unwrap();
    let val = handle_folder_tool("validate_project", &json!({}), &tmp).unwrap();
    assert_eq!(val["valid"], true, "issues: {:?}", val["issues"]);
    let cat = handle_folder_tool("get_blocks_catalog", &json!({ "category": "pen_canvas" }), &tmp).unwrap();
    assert_eq!(cat["blocks"].as_array().unwrap().len(), 14);
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn mcp_validate_project_accepts_comments_in_blocks_json() {
    let tmp = temp_dir("v049a_comments_mcp");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("objects/Hero")).unwrap();
    fs::write(tmp.join("project.rusti.json"), json!({
        "format": "rusti-project", "name": "V049aMcp", "objectsOrder": ["Hero"]
    }).to_string()).unwrap();
    fs::write(tmp.join("objects/Hero/object.json"), json!({
        "name": "Hero", "isStage": false, "spawnOnStart": true,
        "nodes": [{ "id": "script_main", "kind": "script", "name": "Script", "file": "blocks.json" }]
    }).to_string()).unwrap();
    fs::write(tmp.join("objects/Hero/blocks.json"), json!({
        "h": { "opcode": "event_whenflagclicked", "topLevel": true },
        "comments": {
            "cmt_1": { "id": "cmt_1", "block_id": "h", "text": "Inicio", "x": 220.0, "y": 10.0, "width": 220.0, "height": 110.0, "minimized": false, "color": "#EAB308" },
            "cmt_2": { "id": "cmt_2", "text": "Nota libre", "x": 40.0, "y": 160.0, "width": 220.0, "height": 110.0, "minimized": true, "color": "#3B82F6" }
        }
    }).to_string()).unwrap();
    let val = handle_folder_tool("validate_project", &json!({}), &tmp).unwrap();
    assert_eq!(val["valid"], true, "issues: {:?}", val["issues"]);
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn mcp_validates_all_v049_opcodes_and_comments() {
    let tmp = temp_dir("v049e_mcp");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("objects/Mod")).unwrap();
    fs::write(tmp.join("project.rusti.json"), json!({
        "format": "rusti-project", "name": "V049eMcp", "objectsOrder": ["Mod"],
        "extensions": ["sys_files", "json_data", "atlas_xml"]
    }).to_string()).unwrap();
    let cat = crate::catalog_validate::CatalogIndex::global();
    let expected = [
        "sensing_text_input_start", "sensing_text_input_stop", "sensing_text_input_set_text",
        "sensing_text_input_set_block_keys", "sensing_text_input_text", "sensing_text_input_active",
        "sensing_text_input_submitted", "sensing_typed_chars",
        "operator_ease", "operator_damp", "operator_remap", "operator_wrap",
        "sound_load_external", "sound_unload_external",
        "json_parse", "json_free", "json_get", "json_len", "json_has", "json_keys", "json_set", "json_stringify",
        "atlas_load", "atlas_load_rml", "atlas_load_image", "atlas_draw", "atlas_draw_part",
        "atlas_frame_count", "atlas_anim_names", "atlas_is_loaded", "atlas_unload",
    ];
    for op in expected { assert!(cat.get(op).is_some(), "falta opcode {}", op); }
    assert_eq!(handle_folder_tool("get_blocks_catalog", &json!({ "category": "json_data" }), &tmp).unwrap()["blocks"].as_array().unwrap().len(), 8);
    assert_eq!(handle_folder_tool("get_blocks_catalog", &json!({ "category": "atlas_xml" }), &tmp).unwrap()["blocks"].as_array().unwrap().len(), 9);
    assert_eq!(handle_folder_tool("get_blocks_catalog", &json!({ "category": "sys_files" }), &tmp).unwrap()["blocks"].as_array().unwrap().len(), 11);
    fs::write(tmp.join("objects/Mod/object.json"), json!({ "name": "Mod", "nodes": [{ "id": "s", "kind": "script", "name": "S", "file": "blocks.json" }] }).to_string()).unwrap();
    fs::write(tmp.join("objects/Mod/blocks.json"), json!({
        "h": { "opcode": "event_whenflagclicked", "next": "j", "topLevel": true },
        "j": { "opcode": "json_parse", "next": "a", "parent": "h", "inputs": { "ID": [1, [10, "c"]], "TEXT": [1, [10, "{}"]] } },
        "a": { "opcode": "atlas_load", "next": "t", "parent": "j", "inputs": { "KEY": [1, [10, "k"]], "PNG_PATH": [1, [10, "a.png"]], "XML_PATH": [1, [10, "a.xml"]] } },
        "t": { "opcode": "sensing_text_input_start", "next": "s", "parent": "a", "inputs": { "TEXT": [1, [10, "hola"]] } },
        "s": { "opcode": "sound_load_external", "next": "e", "parent": "t", "inputs": { "KEY": [1, [10, "m"]], "PATH": [1, [10, "m.wav"]], "MODE": [1, [10, "stream"]] } },
        "e": { "opcode": "data_setvariableto", "parent": "s", "fields": { "VARIABLE": ["x", "x"] }, "inputs": { "VALUE": [2, "ez"] } },
        "ez": { "opcode": "operator_ease", "parent": "e", "inputs": { "CURVE": [1, [10, "quadOut"]], "T": [1, [4, "0.5"]] } },
        "comments": { "cmt_1": { "id": "cmt_1", "block_id": "h", "text": "Demo v0.4.9e", "x": 200.0, "y": 0.0, "width": 220.0, "height": 110.0, "minimized": false, "color": "#10B981" } }
    }).to_string()).unwrap();
    let val = handle_folder_tool("validate_project", &json!({}), &tmp).unwrap();
    assert_eq!(val["valid"], true, "issues: {:?}", val["issues"]);
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn mcp_validates_v0410_debug_engine_gui_zoom_and_debug_mode() {
    let tmp = temp_dir("v0410_mcp");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("objects/Cam")).unwrap();
    fs::write(tmp.join("project.rusti.json"), json!({ "format": "rusti-project", "name": "V0410Mcp", "objectsOrder": ["Cam"], "extensions": ["debug_engine"] }).to_string()).unwrap();
    let upd = handle_folder_tool("update_project_settings", &json!({ "settings": { "stageWidth": 1280, "stageHeight": 720, "vsync": true, "debugMode": true } }), &tmp).unwrap();
    assert_eq!(upd["manifest"]["settings"]["debugMode"], true);
    let cat = crate::catalog_validate::CatalogIndex::global();
    for op in [
        "camera_set_gui_zoom", "camera_get_gui_zoom", "engine_is_vsync", "engine_is_debug_mode",
        "engine_set_debug_keys", "engine_set_perf_hud", "engine_is_perf_hud", "engine_set_show_hitboxes",
        "engine_is_show_hitboxes", "engine_set_collisions_enabled", "engine_is_collisions_enabled",
        "engine_real_fps", "engine_frame_ms", "engine_vm_ms", "engine_render_ms", "engine_draw_calls", "engine_instance_count",
    ] { assert!(cat.get(op).is_some(), "falta opcode {}", op); }
    assert_eq!(handle_folder_tool("get_blocks_catalog", &json!({ "category": "debug_engine" }), &tmp).unwrap()["blocks"].as_array().unwrap().len(), 28);
    for op in [
        "sound_set_master_volume", "sound_get_master_volume", "sound_set_muted", "sound_is_muted",
        "fx_set_adjust_color", "fx_set_rim_light", "fx_set_outline", "fx_set_hsv", "fx_set_grayscale",
        "fx_set_mosaic", "fx_set_wiggle", "fx_set_mask", "fx_set_custom_shader", "fx_set_shader_param",
        "fx_clear", "fx_has_effect",
        "screenfx_set_color", "screenfx_set_grayscale", "screenfx_set_blur", "screenfx_set_vignette",
        "screenfx_set_mosaic", "screenfx_set_chromatic", "screenfx_set_tint", "screenfx_set_rain",
        "screenfx_set_rain_ex", "screenfx_set_rain_mask", "screenfx_set_wet_lens",
        "screenfx_set_wipe", "screenfx_clear", "screenfx_is_active", "screenfx_get_blur",
        "light_set_ambient", "light_set_point", "light_set_cone", "light_remove", "light_clear",
        "light_count", "light_is_active",
    ] { assert!(cat.get(op).is_some(), "falta opcode {}", op); }
    assert_eq!(handle_folder_tool("get_blocks_catalog", &json!({ "category": "sprite_fx" }), &tmp).unwrap()["blocks"].as_array().unwrap().len(), 12);
    assert_eq!(handle_folder_tool("get_blocks_catalog", &json!({ "category": "screen_fx" }), &tmp).unwrap()["blocks"].as_array().unwrap().len(), 15);
    assert_eq!(handle_folder_tool("get_blocks_catalog", &json!({ "category": "lighting_2d" }), &tmp).unwrap()["blocks"].as_array().unwrap().len(), 7);
    let _ = fs::remove_dir_all(&tmp);
}

