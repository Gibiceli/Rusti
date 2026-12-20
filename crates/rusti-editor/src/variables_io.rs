use crate::object_io::find_object_dir;
use rusti_blocks::variables_ui::{VariableAction, VariableItem};
use rusti_player::project::SpriteDef;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub fn collect_variables_for_object(objects: &[SpriteDef], selected_idx: usize) -> Vec<VariableItem> {
    let mut out = Vec::new();
    if let Some(stage) = objects.iter().find(|o| o.is_stage) {
        let mut names: Vec<&String> = stage.variables.keys().collect();
        names.sort();
        for n in names {
            out.push(VariableItem { name: n.clone(), is_global: true });
        }
    }
    if let Some(obj) = objects.get(selected_idx) {
        if !obj.is_stage {
            let mut names: Vec<&String> = obj.variables.keys().collect();
            names.sort();
            for n in names {
                if !out.iter().any(|v| v.name == *n) {
                    out.push(VariableItem { name: n.clone(), is_global: false });
                }
            }
        }
    }
    out
}

fn target_object_name(objects: &[SpriteDef], selected_idx: usize, is_global: bool) -> Result<String, String> {
    if is_global {
        objects
            .iter()
            .find(|o| o.is_stage)
            .or_else(|| objects.get(selected_idx))
            .map(|o| o.name.clone())
            .ok_or_else(|| "No se encontró Stage".to_string())
    } else {
        objects
            .get(selected_idx)
            .map(|o| o.name.clone())
            .ok_or_else(|| "No hay objeto seleccionado".to_string())
    }
}

fn rename_variable_in_blocks_file(path: &Path, old_name: &str, new_name: &str) {
    let Ok(raw) = fs::read_to_string(path) else { return };
    let Ok(mut val) = serde_json::from_str::<Value>(&raw) else { return };
    let mut changed = false;
    if let Some(map) = val.as_object_mut() {
        for blk in map.values_mut() {
            if let Some(fields) = blk.get_mut("fields").and_then(|v| v.as_object_mut()) {
                if let Some(arr) = fields.get_mut("VARIABLE").and_then(|v| v.as_array_mut()) {
                    if arr.first().and_then(|v| v.as_str()) == Some(old_name) {
                        arr[0] = json!(new_name);
                        changed = true;
                    }
                }
            }
        }
    }
    if changed {
        if let Ok(pretty) = serde_json::to_string_pretty(&val) {
            let _ = fs::write(path, pretty);
        }
    }
}

fn rename_variable_in_object_scripts(obj_dir: &Path, old_name: &str, new_name: &str) {
    rename_variable_in_blocks_file(&obj_dir.join("blocks.json"), old_name, new_name);
    let scripts_dir = obj_dir.join("scripts");
    if let Ok(entries) = fs::read_dir(&scripts_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                rename_variable_in_blocks_file(&p, old_name, new_name);
            }
        }
    }
}

pub fn apply_variable_action(
    project_root: &Path,
    objects: &[SpriteDef],
    selected_idx: usize,
    action: VariableAction,
) -> Result<String, String> {
    let objects_root = project_root.join("objects");
    match action {
        VariableAction::Create { name, is_global } => {
            let clean = name.trim();
            if clean.is_empty() {
                return Err("El nombre de la variable no puede estar vacío".to_string());
            }
            let target = target_object_name(objects, selected_idx, is_global)?;
            let dir = find_object_dir(&objects_root, &target)
                .ok_or_else(|| format!("No se encontró carpeta para '{}'", target))?;
            let obj_path = dir.join("object.json");
            let raw = fs::read_to_string(&obj_path).map_err(|e| format!("Error leyendo object.json: {}", e))?;
            let mut val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
            let vars = val
                .as_object_mut()
                .ok_or_else(|| "object.json inválido".to_string())?
                .entry("variables")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .ok_or_else(|| "variables debe ser un objeto".to_string())?;
            if vars.values().any(|v| v.as_array().and_then(|a| a.first()).and_then(|s| s.as_str()).is_some_and(|s| s.eq_ignore_ascii_case(clean))) {
                return Err(format!("Ya existe la variable '{}'", clean));
            }
            let slug: String = clean.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
            let mut key = format!("var_{}", slug);
            let mut n = 2usize;
            while vars.contains_key(&key) {
                key = format!("var_{}_{}", slug, n);
                n += 1;
            }
            vars.insert(key, json!([clean, 0]));
            let pretty = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
            fs::write(&obj_path, pretty).map_err(|e| format!("Error guardando object.json: {}", e))?;
            Ok(format!("Variable creada: {}", clean))
        }
        VariableAction::Rename { old_name, new_name, is_global } => {
            let clean = new_name.trim();
            if clean.is_empty() {
                return Err("El nombre no puede estar vacío".to_string());
            }
            let target = target_object_name(objects, selected_idx, is_global)?;
            let dir = find_object_dir(&objects_root, &target)
                .ok_or_else(|| format!("No se encontró carpeta para '{}'", target))?;
            let obj_path = dir.join("object.json");
            let raw = fs::read_to_string(&obj_path).map_err(|e| format!("Error leyendo object.json: {}", e))?;
            let mut val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
            let vars = val
                .as_object_mut()
                .and_then(|m| m.get_mut("variables"))
                .and_then(|v| v.as_object_mut())
                .ok_or_else(|| "No hay variables en object.json".to_string())?;
            let mut found = false;
            for entry in vars.values_mut() {
                if let Some(arr) = entry.as_array_mut() {
                    if arr.first().and_then(|v| v.as_str()) == Some(old_name.as_str()) {
                        arr[0] = json!(clean);
                        found = true;
                    }
                }
            }
            if !found {
                return Err(format!("Variable '{}' no encontrada", old_name));
            }
            let pretty = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
            fs::write(&obj_path, pretty).map_err(|e| format!("Error guardando object.json: {}", e))?;
            if is_global {
                for obj in objects {
                    if let Some(d) = find_object_dir(&objects_root, &obj.name) {
                        rename_variable_in_object_scripts(&d, &old_name, clean);
                    }
                }
            } else {
                rename_variable_in_object_scripts(&dir, &old_name, clean);
            }
            Ok(format!("Variable renombrada: {} -> {}", old_name, clean))
        }
        VariableAction::Delete { name, is_global } => {
            let target = target_object_name(objects, selected_idx, is_global)?;
            let dir = find_object_dir(&objects_root, &target)
                .ok_or_else(|| format!("No se encontró carpeta para '{}'", target))?;
            let obj_path = dir.join("object.json");
            let raw = fs::read_to_string(&obj_path).map_err(|e| format!("Error leyendo object.json: {}", e))?;
            let mut val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
            if let Some(vars) = val.as_object_mut().and_then(|m| m.get_mut("variables")).and_then(|v| v.as_object_mut()) {
                vars.retain(|_, v| v.as_array().and_then(|a| a.first()).and_then(|s| s.as_str()) != Some(name.as_str()));
            }
            let pretty = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
            fs::write(&obj_path, pretty).map_err(|e| format!("Error guardando object.json: {}", e))?;
            Ok(format!("Variable eliminada: {}", name))
        }
    }
}

