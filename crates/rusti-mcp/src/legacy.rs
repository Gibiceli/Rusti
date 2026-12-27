//! Legacy non-folder (`rusti_core::Project`) MCP handler kept isolated from modern `.rusti` folder mode.

use rusti_core::{search_project, validate_project, ObjectDef, Project, ScriptFile};
use rusti_runtime::{InputState, RuntimeWorld};
use serde_json::{json, Value};
use std::path::Path;

pub fn handle_legacy_tool(name: &str, args: &Value, project_path: &Path) -> Result<Value, String> {
    match name {
        "project_info" => {
            let project = Project::load(project_path).map_err(|e| e.to_string())?;
            Ok(json!({
                "root": project.root,
                "manifest": project.manifest,
                "scene_count": project.scenes.len(),
                "object_count": project.objects.len(),
                "script_count": project.scripts.len(),
            }))
        }
        "list_scenes" => {
            let project = Project::load(project_path).map_err(|e| e.to_string())?;
            let scenes: Vec<&rusti_core::Scene> = project.scenes.values().collect();
            Ok(json!({ "scenes": scenes }))
        }
        "list_objects" => {
            let project = Project::load(project_path).map_err(|e| e.to_string())?;
            let folder_filter = args.get("folder").and_then(Value::as_str);
            let objects: Vec<Value> = project
                .objects
                .values()
                .filter(|o| folder_filter.is_none_or(|f| o.folder.as_deref() == Some(f)))
                .map(|o| json!({
                    "id": o.id, "name": o.name, "folder": o.folder, "parent": o.parent,
                    "visible": o.visible, "z_index": o.z_index,
                    "x": o.transform.x, "y": o.transform.y,
                    "has_script": project.scripts.contains_key(&o.id),
                }))
                .collect();
            Ok(json!({ "objects": objects }))
        }
        "search_project" => {
            let project = Project::load(project_path).map_err(|e| e.to_string())?;
            let query = args.get("query").and_then(Value::as_str).unwrap_or("");
            let hits = search_project(&project, query);
            Ok(json!({ "query": query, "count": hits.len(), "hits": hits }))
        }
        "read_object" => {
            let project = Project::load(project_path).map_err(|e| e.to_string())?;
            let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
            let obj = project.objects.get(object_id).ok_or_else(|| format!("Object '{}' not found", object_id))?;
            serde_json::to_value(obj).map_err(|e| e.to_string())
        }
        "read_script" => {
            let project = Project::load(project_path).map_err(|e| e.to_string())?;
            let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
            let script = project.scripts.get(object_id).cloned().unwrap_or_else(|| ScriptFile::empty(object_id));
            serde_json::to_value(&script).map_err(|e| e.to_string())
        }
        "upsert_object" => {
            let mut project = Project::load(project_path).map_err(|e| e.to_string())?;
            let obj_val = args.get("object").cloned().ok_or("Missing required argument: object")?;
            let obj: ObjectDef = serde_json::from_value(obj_val).map_err(|e| e.to_string())?;
            let obj_id = obj.id.clone();
            project.objects.insert(obj_id.clone(), obj);
            if let Some(scene_id) = args.get("scene_id").and_then(Value::as_str) {
                if let Some(scene) = project.scenes.get_mut(scene_id) {
                    if !scene.objects.contains(&obj_id) { scene.objects.push(obj_id.clone()); }
                }
            }
            project.save().map_err(|e| e.to_string())?;
            Ok(json!({ "status": "saved", "object_id": obj_id }))
        }
        "delete_object" => {
            let mut project = Project::load(project_path).map_err(|e| e.to_string())?;
            let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
            let removed = project.remove_object(object_id);
            project.save().map_err(|e| e.to_string())?;
            Ok(json!({ "removed": removed, "object_id": object_id }))
        }
        "upsert_script" => {
            let mut project = Project::load(project_path).map_err(|e| e.to_string())?;
            let script_val = args.get("script").cloned().ok_or("Missing required argument: script")?;
            let script: ScriptFile = serde_json::from_value(script_val).map_err(|e| e.to_string())?;
            let object_id = script.object_id.clone();
            project.scripts.insert(object_id.clone(), script);
            project.save().map_err(|e| e.to_string())?;
            Ok(json!({ "status": "saved", "object_id": object_id }))
        }
        "validate_project" => {
            let project = Project::load(project_path).map_err(|e| e.to_string())?;
            let issues = validate_project(&project);
            Ok(json!({
                "valid": issues.iter().all(|i| i.severity != rusti_core::Severity::Error),
                "issue_count": issues.len(),
                "issues": issues
            }))
        }
        "simulate_steps" => {
            let project = Project::load(project_path).map_err(|e| e.to_string())?;
            let steps = args.get("steps").and_then(Value::as_u64).unwrap_or(60).min(6000) as usize;
            let dt = args.get("dt").and_then(Value::as_f64).unwrap_or(1.0 / 60.0) as f32;
            let mut input = InputState::default();
            if let Some(keys) = args.get("keys_down").and_then(Value::as_array) {
                for k in keys {
                    if let Some(s) = k.as_str() { input.keys_down.insert(s.to_lowercase()); }
                }
            }
            let mut world = RuntimeWorld::from_project(&project);
            world.start(&project);
            for _ in 0..steps { world.step(&project, &input, dt); }
            let states: Vec<Value> = world.objects.values().map(|o| json!({
                "id": o.id, "x": o.transform.x, "y": o.transform.y,
                "rotation": o.transform.rotation, "visible": o.visible, "variables": o.variables
            })).collect();
            Ok(json!({
                "scene": world.active_scene_id, "steps": steps, "timer": world.timer,
                "globals": world.globals, "objects": states, "logs": world.logs
            }))
        }
        other => Err(format!("Unknown tool: {}", other)),
    }
}

