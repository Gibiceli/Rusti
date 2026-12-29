//! MCP JSON-RPC tool definitions for Rusti v0.4.7c.

use serde_json::{json, Value};

fn tool(name: &str, desc: &str, properties: Value, required: &[&str]) -> Value {
    let mut schema = json!({ "type": "object", "properties": properties });
    if !required.is_empty() {
        schema.as_object_mut().unwrap().insert("required".to_string(), json!(required));
    }
    json!({ "name": name, "description": desc, "inputSchema": schema })
}

pub fn tool_definitions() -> Value {
    Value::Array(vec![
        tool("project_info", "Get Rusti project manifest, settings, rooms, tilemaps, sounds, fonts, objects, scripts, and engine version.",
            json!({ "project_path": { "type": "string" } }), &[]),
        tool("update_project_settings", "Update project.rusti.json atomically (name, settings, events, initialRoom, roomsOrder, foldersOrder, objectsOrder).",
            json!({
                "project_path": { "type": "string" }, "name": { "type": "string" }, "settings": { "type": "object" },
                "events": { "type": "array", "items": { "type": "string" } }, "initialRoom": { "type": ["string", "null"] },
                "roomsOrder": { "type": "array", "items": { "type": "string" } }, "foldersOrder": { "type": "array", "items": { "type": "string" } },
                "objectsOrder": { "type": "array", "items": { "type": "string" } }
            }), &[]),
        tool("get_blocks_catalog", "Return embedded assets/blocks_catalog.json categories and opcodes (optionally filtered by category).",
            json!({ "category": { "type": "string" }, "include_hidden": { "type": "boolean", "default": false } }), &[]),
        tool("list_scenes", "List rooms (modern rooms/*.room.json) or legacy scenes.",
            json!({ "project_path": { "type": "string" } }), &[]),
        tool("list_rooms", "List all rooms/*.room.json with dimensions, clampCamera, layers, and initialRoom.",
            json!({ "project_path": { "type": "string" } }), &[]),
        tool("read_room", "Read a room JSON file from rooms/<name>.room.json.",
            json!({ "project_path": { "type": "string" }, "name": { "type": "string" } }), &["name"]),
        tool("upsert_room", "Create or update rooms/<name>.room.json (4 layers: background, tilemap, assets, instances) and register in roomsOrder.",
            json!({ "project_path": { "type": "string" }, "room": { "type": "object" }, "set_initial": { "type": "boolean", "default": false } }), &["room"]),
        tool("delete_room", "Delete rooms/<name>.room.json and remove it from roomsOrder/initialRoom.",
            json!({ "project_path": { "type": "string" }, "name": { "type": "string" } }), &["name"]),
        tool("list_objects", "List all objects with folder, tags, spawnOnStart, hitbox, RML categories, nodes, and script files.",
            json!({ "project_path": { "type": "string" }, "folder": { "type": "string" } }), &[]),
        tool("read_object", "Read an object's object.json.",
            json!({ "project_path": { "type": "string" }, "object_id": { "type": "string" } }), &["object_id"]),
        tool("upsert_object", "Create or update an object in objects/<name>/object.json (modern v0.4.7c defaults) and register in objectsOrder.",
            json!({ "project_path": { "type": "string" }, "scene_id": { "type": "string" }, "object": { "type": "object" } }), &["object"]),
        tool("delete_object", "Delete an object folder and remove it from objectsOrder.",
            json!({ "project_path": { "type": "string" }, "object_id": { "type": "string" } }), &["object_id"]),
        tool("update_hitbox", "Update an object's primary or named hitbox (none, box, circle, capsule, pixel_perfect).",
            json!({
                "project_path": { "type": "string" }, "object_id": { "type": "string" },
                "name": { "type": "string", "description": "Optional named hitbox in hitboxes[]" },
                "enabled": { "type": "boolean", "default": true },
                "hitbox": {
                    "type": "object",
                    "properties": {
                        "shape": { "type": "string", "enum": ["none", "box", "circle", "capsule", "pixel_perfect"] },
                        "width": { "type": "number" }, "height": { "type": "number" }, "radius": { "type": "number" },
                        "offsetX": { "type": "number" }, "offsetY": { "type": "number" },
                        "isTrigger": { "type": "boolean" }, "debugVisible": { "type": "boolean" }
                    },
                    "required": ["shape"]
                }
            }), &["object_id", "hitbox"]),
        tool("read_sprite_rml", "Read and parse objects/<object>/sprite.rml.",
            json!({ "project_path": { "type": "string" }, "object_id": { "type": "string" } }), &["object_id"]),
        tool("upsert_sprite_rml", "Validate and write objects/<object>/sprite.rml atomically (ensuring a Sprite node exists in object.json).",
            json!({ "project_path": { "type": "string" }, "object_id": { "type": "string" }, "rml": { "type": "string" } }), &["object_id", "rml"]),
        tool("import_frame", "Copy a PNG/SVG/JPG image atomically into objects/<object>/frames/ and optionally append it to a category in sprite.rml.",
            json!({
                "project_path": { "type": "string" }, "object_id": { "type": "string" },
                "source_path": { "type": "string" }, "filename": { "type": "string" },
                "category": { "type": "string" }, "fps": { "type": "number", "default": 12 }
            }), &["object_id", "source_path"]),
        tool("list_scripts", "List blocks.json and all scripts/*.blocks.json for an object.",
            json!({ "project_path": { "type": "string" }, "object_id": { "type": "string" } }), &["object_id"]),
        tool("read_script", "Read blocks.json or scripts/<name>.blocks.json for an object.",
            json!({ "project_path": { "type": "string" }, "object_id": { "type": "string" }, "script_file": { "type": "string", "default": "blocks.json" } }), &["object_id"]),
        tool("upsert_script", "Validate strictly against blocks_catalog.json, auto-arrange root (x,y), write blocks.json or scripts/<name>.blocks.json atomically, and sync nodes[].",
            json!({
                "project_path": { "type": "string" }, "object_id": { "type": "string" },
                "script_file": { "type": "string", "default": "blocks.json" }, "node_name": { "type": "string" },
                "blocks": { "type": "object" }, "script": { "type": "object" },
                "validate": { "type": "boolean", "default": true }, "auto_layout": { "type": "boolean", "default": true }
            }), &[]),
        tool("delete_script", "Delete a secondary scripts/<name>.blocks.json file and remove its Script node from object.json.",
            json!({ "project_path": { "type": "string" }, "object_id": { "type": "string" }, "script_file": { "type": "string" } }), &["object_id", "script_file"]),
        tool("arrange_script", "Re-arrange all root block stacks of an object script into clean non-overlapping (x,y) columns.",
            json!({ "project_path": { "type": "string" }, "object_id": { "type": "string" }, "script_file": { "type": "string", "default": "blocks.json" } }), &["object_id"]),
        tool("list_tilemaps", "List tilemaps/*.tilemap.json with dimensions, tileset, solidTiles, transforms, and filled count.",
            json!({ "project_path": { "type": "string" } }), &[]),
        tool("read_tilemap", "Read tilemaps/<name>.tilemap.json.",
            json!({ "project_path": { "type": "string" }, "name": { "type": "string" } }), &["name"]),
        tool("upsert_tilemap", "Validate with TilemapData (tileset, solidTiles, transforms) and save tilemaps/<name>.tilemap.json atomically.",
            json!({ "project_path": { "type": "string" }, "tilemap": { "type": "object" } }), &["tilemap"]),
        tool("delete_tilemap", "Delete tilemaps/<name>.tilemap.json.",
            json!({ "project_path": { "type": "string" }, "name": { "type": "string" } }), &["name"]),
        tool("list_sounds", "List global sounds registered in project.rusti.json[\"sounds\"].",
            json!({ "project_path": { "type": "string" } }), &[]),
        tool("upsert_sound", "Optionally copy a .wav/.ogg/.mp3 file atomically into sounds/<folder>/ and register/update SoundAsset in project.rusti.json[\"sounds\"].",
            json!({
                "project_path": { "type": "string" }, "key": { "type": "string" }, "source_path": { "type": "string" },
                "file": { "type": "string" }, "folder": { "type": "string", "default": "" },
                "volume": { "type": "number", "default": 1.0 }, "pitch": { "type": "number", "default": 1.0 },
                "looping": { "type": "boolean", "default": false }, "object": { "type": "string" },
                "stream": { "type": "boolean" }, "bpm": { "type": "number", "default": 0.0 },
                "offset_ms": { "type": "number", "default": 0.0 }, "duration_secs": { "type": "number" }
            }), &["key"]),
        tool("delete_sound", "Unregister a sound key from project.rusti.json[\"sounds\"].",
            json!({ "project_path": { "type": "string" }, "key": { "type": "string" } }), &["key"]),
        tool("list_fonts", "List built-in default font and custom fonts in fonts/.",
            json!({ "project_path": { "type": "string" } }), &[]),
        tool("upsert_font", "Bake a .ttf/.otf font into fonts/<name>.png + .json (v2 proportional atlas) atomically.",
            json!({
                "project_path": { "type": "string" }, "name": { "type": "string" }, "source_path": { "type": "string" },
                "size_px": { "type": "number", "default": 24 }, "smooth": { "type": "boolean", "default": false }
            }), &["name", "source_path"]),
        tool("delete_font", "Delete a custom font from fonts/.",
            json!({ "project_path": { "type": "string" }, "name": { "type": "string" } }), &["name"]),
        tool("search_project", "Search objects, variables, RML categories/sensors, all scripts, rooms, tilemaps, sounds, and fonts.",
            json!({ "project_path": { "type": "string" }, "query": { "type": "string" } }), &["query"]),
        tool("validate_project", "Strictly validate project manifest, rooms, tilemaps, sounds, fonts, RML sprites/frames, and all scripts against blocks_catalog.json.",
            json!({ "project_path": { "type": "string" } }), &[]),
        tool("simulate_steps", "Run headless simulation for N frames with optional keys_down and mouse inputs, returning engine snapshot.",
            json!({
                "project_path": { "type": "string" }, "steps": { "type": "integer", "default": 60 },
                "dt": { "type": "number", "default": 0.0166667 },
                "keys_down": { "type": "array", "items": { "type": "string" } },
                "mouse_x": { "type": "number" }, "mouse_y": { "type": "number" }, "mouse_down": { "type": "boolean" }
            }), &[]),
    ])
}
