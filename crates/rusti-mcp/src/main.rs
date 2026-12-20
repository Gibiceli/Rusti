mod rusti_folder;

use rusti_core::{search_project, validate_project, ObjectDef, Project, ScriptFile};
use rusti_runtime::{InputState, RuntimeWorld};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Debug, Serialize)]
struct JsonRpcError {
    code: i32,
    message: String,
}

fn main() {
    let default_project = parse_default_project();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: JsonRpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                let resp = JsonRpcResponse {
                    jsonrpc: "2.0",
                    id: Value::Null,
                    result: None,
                    error: Some(JsonRpcError {
                        code: -32700,
                        message: format!("Parse error: {}", e),
                    }),
                };
                let _ = writeln!(out, "{}", serde_json::to_string(&resp).unwrap_or_default());
                let _ = out.flush();
                continue;
            }
        };

        // Notifications have no id and expect no response.
        let Some(id) = req.id else {
            continue;
        };

        let response = match req.method.as_str() {
            "initialize" => JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "rusti-mcp",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                })),
                error: None,
            },
            "ping" => JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({})),
                error: None,
            },
            "tools/list" => JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({ "tools": tool_definitions() })),
                error: None,
            },
            "tools/call" => {
                let name = req
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let args = req
                    .params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));

                match handle_tool(name, &args, &default_project) {
                    Ok(payload) => JsonRpcResponse {
                        jsonrpc: "2.0",
                        id,
                        result: Some(json!({
                            "content": [{
                                "type": "text",
                                "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                            }],
                            "isError": false
                        })),
                        error: None,
                    },
                    Err(msg) => JsonRpcResponse {
                        jsonrpc: "2.0",
                        id,
                        result: Some(json!({
                            "content": [{
                                "type": "text",
                                "text": msg
                            }],
                            "isError": true
                        })),
                        error: None,
                    },
                }
            }
            other => JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: None,
                error: Some(JsonRpcError {
                    code: -32601,
                    message: format!("Method not found: {}", other),
                }),
            },
        };

        let _ = writeln!(out, "{}", serde_json::to_string(&response).unwrap_or_default());
        let _ = out.flush();
    }
}

fn parse_default_project() -> PathBuf {
    let args: Vec<String> = env::args().collect();
    for i in 1..args.len() {
        if args[i] == "--project" {
            if let Some(p) = args.get(i + 1) {
                return PathBuf::from(p);
            }
        }
    }
    if let Ok(env_p) = env::var("RUSTI_PROJECT") {
        return PathBuf::from(env_p);
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn resolve_project_path(args: &Value, default_path: &PathBuf) -> PathBuf {
    args.get("project_path")
        .and_then(|v| v.as_str())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_path.clone())
}

fn handle_tool(name: &str, args: &Value, default_path: &PathBuf) -> Result<Value, String> {
    let project_path = resolve_project_path(args, default_path);

    if rusti_folder::is_rusti_folder_project(&project_path) {
        return rusti_folder::handle_folder_tool(name, args, &project_path);
    }

    match name {
        "project_info" => {
            let project = Project::load(&project_path).map_err(|e| e.to_string())?;
            Ok(json!({
                "root": project.root,
                "manifest": project.manifest,
                "scene_count": project.scenes.len(),
                "object_count": project.objects.len(),
                "script_count": project.scripts.len(),
            }))
        }
        "list_scenes" => {
            let project = Project::load(&project_path).map_err(|e| e.to_string())?;
            let scenes: Vec<&rusti_core::Scene> = project.scenes.values().collect();
            Ok(json!({ "scenes": scenes }))
        }
        "list_objects" => {
            let project = Project::load(&project_path).map_err(|e| e.to_string())?;
            let folder_filter = args.get("folder").and_then(|v| v.as_str());
            let objects: Vec<Value> = project
                .objects
                .values()
                .filter(|o| match folder_filter {
                    Some(f) => o.folder.as_deref() == Some(f),
                    None => true,
                })
                .map(|o| {
                    json!({
                        "id": o.id,
                        "name": o.name,
                        "folder": o.folder,
                        "parent": o.parent,
                        "visible": o.visible,
                        "z_index": o.z_index,
                        "x": o.transform.x,
                        "y": o.transform.y,
                        "has_script": project.scripts.contains_key(&o.id),
                    })
                })
                .collect();
            Ok(json!({ "objects": objects }))
        }
        "search_project" => {
            let project = Project::load(&project_path).map_err(|e| e.to_string())?;
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let hits = search_project(&project, query);
            Ok(json!({ "query": query, "count": hits.len(), "hits": hits }))
        }
        "read_object" => {
            let project = Project::load(&project_path).map_err(|e| e.to_string())?;
            let object_id = args
                .get("object_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required argument: object_id")?;
            let obj = project
                .objects
                .get(object_id)
                .ok_or_else(|| format!("Object '{}' not found", object_id))?;
            Ok(serde_json::to_value(obj).map_err(|e| e.to_string())?)
        }
        "read_script" => {
            let project = Project::load(&project_path).map_err(|e| e.to_string())?;
            let object_id = args
                .get("object_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required argument: object_id")?;
            let script = project
                .scripts
                .get(object_id)
                .cloned()
                .unwrap_or_else(|| ScriptFile::empty(object_id));
            Ok(serde_json::to_value(&script).map_err(|e| e.to_string())?)
        }
        "upsert_object" => {
            let mut project = Project::load(&project_path).map_err(|e| e.to_string())?;
            let obj_val = args
                .get("object")
                .cloned()
                .ok_or("Missing required argument: object")?;
            let obj: ObjectDef = serde_json::from_value(obj_val).map_err(|e| e.to_string())?;
            let obj_id = obj.id.clone();
            project.objects.insert(obj_id.clone(), obj);

            if let Some(scene_id) = args.get("scene_id").and_then(|v| v.as_str()) {
                if let Some(scene) = project.scenes.get_mut(scene_id) {
                    if !scene.objects.contains(&obj_id) {
                        scene.objects.push(obj_id.clone());
                    }
                }
            }
            project.save().map_err(|e| e.to_string())?;
            Ok(json!({ "status": "saved", "object_id": obj_id }))
        }
        "delete_object" => {
            let mut project = Project::load(&project_path).map_err(|e| e.to_string())?;
            let object_id = args
                .get("object_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required argument: object_id")?;
            let removed = project.remove_object(object_id);
            project.save().map_err(|e| e.to_string())?;
            Ok(json!({ "removed": removed, "object_id": object_id }))
        }
        "upsert_script" => {
            let mut project = Project::load(&project_path).map_err(|e| e.to_string())?;
            let script_val = args
                .get("script")
                .cloned()
                .ok_or("Missing required argument: script")?;
            let script: ScriptFile =
                serde_json::from_value(script_val).map_err(|e| e.to_string())?;
            let object_id = script.object_id.clone();
            project.scripts.insert(object_id.clone(), script);
            project.save().map_err(|e| e.to_string())?;
            Ok(json!({ "status": "saved", "object_id": object_id }))
        }
        "validate_project" => {
            let project = Project::load(&project_path).map_err(|e| e.to_string())?;
            let issues = validate_project(&project);
            Ok(json!({
                "valid": issues.iter().all(|i| i.severity != rusti_core::Severity::Error),
                "issue_count": issues.len(),
                "issues": issues
            }))
        }
        "simulate_steps" => {
            let project = Project::load(&project_path).map_err(|e| e.to_string())?;
            let steps = args
                .get("steps")
                .and_then(|v| v.as_u64())
                .unwrap_or(60)
                .min(6000) as usize;
            let dt = args.get("dt").and_then(|v| v.as_f64()).unwrap_or(1.0 / 60.0) as f32;
            let mut input = InputState::default();
            if let Some(keys) = args.get("keys_down").and_then(|v| v.as_array()) {
                for k in keys {
                    if let Some(s) = k.as_str() {
                        input.keys_down.insert(s.to_lowercase());
                    }
                }
            }

            let mut world = RuntimeWorld::from_project(&project);
            world.start(&project);
            for _ in 0..steps {
                world.step(&project, &input, dt);
            }

            let states: Vec<Value> = world
                .objects
                .values()
                .map(|o| {
                    json!({
                        "id": o.id,
                        "x": o.transform.x,
                        "y": o.transform.y,
                        "rotation": o.transform.rotation,
                        "visible": o.visible,
                        "variables": o.variables
                    })
                })
                .collect();

            Ok(json!({
                "scene": world.active_scene_id,
                "steps": steps,
                "timer": world.timer,
                "globals": world.globals,
                "objects": states,
                "logs": world.logs
            }))
        }
        other => Err(format!("Unknown tool: {}", other)),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "project_info",
            "description": "Get Rusti project manifest and counts of scenes, objects, and scripts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string", "description": "Optional path to project directory" }
                }
            }
        },
        {
            "name": "list_scenes",
            "description": "List all scenes and their ordered object IDs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" }
                }
            }
        },
        {
            "name": "list_objects",
            "description": "List all objects in the project with folder, parent, transform, and script info.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "folder": { "type": "string", "description": "Optional folder filter" }
                }
            }
        },
        {
            "name": "search_project",
            "description": "Search across scenes, objects, variables, custom blocks, and nested script blocks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "query": { "type": "string", "description": "Search query" }
                },
                "required": ["query"]
            }
        },
        {
            "name": "read_object",
            "description": "Read the full JSON definition of an object.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "object_id": { "type": "string" }
                },
                "required": ["object_id"]
            }
        },
        {
            "name": "read_script",
            "description": "Read the visual block script AST of an object.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "object_id": { "type": "string" }
                },
                "required": ["object_id"]
            }
        },
        {
            "name": "upsert_object",
            "description": "Create or update an ObjectDef and optionally add it to a scene.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "scene_id": { "type": "string", "description": "Scene to attach the object to if not already present" },
                    "object": { "type": "object", "description": "Complete ObjectDef JSON" }
                },
                "required": ["object"]
            }
        },
        {
            "name": "delete_object",
            "description": "Delete an object and its script from the project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "object_id": { "type": "string" }
                },
                "required": ["object_id"]
            }
        },
        {
            "name": "upsert_script",
            "description": "Create or replace an object's visual block script (ScriptFile JSON).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "script": { "type": "object", "description": "Complete ScriptFile JSON" }
                },
                "required": ["script"]
            }
        },
        {
            "name": "update_hitbox",
            "description": "Update an object's optional collision hitbox (none, box, circle, capsule, pixel_perfect) in a .rusti folder project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "object_id": { "type": "string" },
                    "hitbox": {
                        "type": "object",
                        "properties": {
                            "shape": { "type": "string", "enum": ["none", "box", "circle", "capsule", "pixel_perfect"] },
                            "width": { "type": "number" },
                            "height": { "type": "number" },
                            "radius": { "type": "number" },
                            "offsetX": { "type": "number" },
                            "offsetY": { "type": "number" },
                            "isTrigger": { "type": "boolean" },
                            "debugVisible": { "type": "boolean" }
                        },
                        "required": ["shape"]
                    }
                },
                "required": ["object_id", "hitbox"]
            }
        },
        {
            "name": "list_tilemaps",
            "description": "List all tilemaps inside tilemaps/*.tilemap.json with dimensions, layers, and filled tile count.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" }
                }
            }
        },
        {
            "name": "read_tilemap",
            "description": "Read a tilemap JSON file from tilemaps/<name>.tilemap.json.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "name": { "type": "string" }
                },
                "required": ["name"]
            }
        },
        {
            "name": "upsert_tilemap",
            "description": "Create or update a tilemap JSON file inside tilemaps/<name>.tilemap.json.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "tilemap": { "type": "object", "description": "Tilemap JSON with name, cols, rows, tileSize, palette, and layers" }
                },
                "required": ["tilemap"]
            }
        },
        {
            "name": "validate_project",
            "description": "Validate scenes, object references, parents, and custom blocks across the project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" }
                }
            }
        },
        {
            "name": "simulate_steps",
            "description": "Run a headless 2D simulation for N frames and return object transforms, globals, and console logs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "steps": { "type": "integer", "default": 60 },
                    "dt": { "type": "number", "default": 0.0166667 },
                    "keys_down": { "type": "array", "items": { "type": "string" } }
                }
            }
        }
    ])
}

