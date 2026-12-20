use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const PLACEHOLDER_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">
  <rect x="6" y="6" width="52" height="52" rx="12" fill="#4f9d7b" stroke="#1f3a2e" stroke-width="3"/>
  <circle cx="24" cy="28" r="4" fill="#ffffff"/>
  <circle cx="40" cy="28" r="4" fill="#ffffff"/>
  <path d="M22 40 Q32 48 42 40" fill="none" stroke="#ffffff" stroke-width="3" stroke-linecap="round"/>
</svg>
"##;

pub fn sanitize_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let cleaned: String = trimmed
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    cleaned.trim().to_string()
}

pub fn unique_object_name(existing: &[String], base: &str) -> String {
    let clean = sanitize_name(base);
    let stem = if clean.is_empty() {
        "Objeto".to_string()
    } else {
        clean
    };
    if !existing.iter().any(|n| n.eq_ignore_ascii_case(&stem)) {
        return stem;
    }
    let mut i = 2usize;
    loop {
        let candidate = format!("{}_{}", stem, i);
        if !existing.iter().any(|n| n.eq_ignore_ascii_case(&candidate)) {
            return candidate;
        }
        i += 1;
    }
}

pub fn find_object_dir(objects_root: &Path, sprite_name: &str) -> Option<PathBuf> {
    let direct = objects_root.join(sprite_name);
    if direct.join("object.json").is_file() {
        return Some(direct);
    }
    let entries = fs::read_dir(objects_root).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        let obj_path = p.join("object.json");
        if obj_path.is_file() {
            if let Ok(raw) = fs::read_to_string(&obj_path) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if v.get("name")
                        .and_then(|n| n.as_str())
                        .map(|n| n.eq_ignore_ascii_case(sprite_name))
                        .unwrap_or(false)
                    {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

pub(crate) fn read_manifest(project_root: &Path) -> Result<Value, String> {
    let path = project_root.join("project.rusti.json");
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("Error leyendo project.rusti.json: {}", e))?;
    serde_json::from_str(&raw).map_err(|e| format!("JSON inválido en project.rusti.json: {}", e))
}

pub(crate) fn write_manifest(project_root: &Path, val: &Value) -> Result<(), String> {
    let path = project_root.join("project.rusti.json");
    let pretty = serde_json::to_string_pretty(val).map_err(|e| e.to_string())?;
    fs::write(&path, pretty).map_err(|e| format!("Error guardando project.rusti.json: {}", e))
}

pub(crate) fn read_objects_order(manifest: &Value) -> Vec<String> {
    manifest
        .get("objectsOrder")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn save_objects_order(project_root: &Path, order: &[String]) -> Result<(), String> {
    let mut manifest = read_manifest(project_root)?;
    let map = manifest
        .as_object_mut()
        .ok_or_else(|| "project.rusti.json debe ser un objeto".to_string())?;
    map.insert("objectsOrder".to_string(), json!(order));
    write_manifest(project_root, &manifest)
}

pub fn create_object(
    project_root: &Path,
    requested_name: &str,
    folder: &str,
    existing_names: &[String],
) -> Result<String, String> {
    let name = unique_object_name(existing_names, requested_name);
    let obj_dir = project_root.join("objects").join(&name);
    let costumes_dir = obj_dir.join("costumes");
    let sounds_dir = obj_dir.join("sounds");
    fs::create_dir_all(&costumes_dir).map_err(|e| format!("Error creando carpeta: {}", e))?;
    fs::create_dir_all(&sounds_dir).map_err(|e| format!("Error creando sounds/: {}", e))?;

    fs::write(costumes_dir.join("costume1.svg"), PLACEHOLDER_SVG)
        .map_err(|e| format!("Error creando disfraz SVG: {}", e))?;

    let mut manifest = read_manifest(project_root)?;
    let mut order = read_objects_order(&manifest);
    let layer_order = order.len() as i32;

    let obj_json = json!({
        "name": name, "isStage": false, "folder": folder.trim(),
        "x": 0.0, "y": 0.0, "size": 100.0, "direction": 90.0, "visible": true,
        "draggable": false, "rotationStyle": "all around", "currentCostume": 0,
        "layerOrder": layer_order, "volume": 100,
        "hitbox": {
            "shape": "box", "width": 52.0, "height": 52.0, "radius": 26.0,
            "offsetX": 0.0, "offsetY": 0.0, "isTrigger": false, "debugVisible": false
        },
        "variables": {}, "lists": {}, "broadcasts": {}, "sounds": [], "tags": [],
        "costumes": [{
            "name": "costume1", "dataFormat": "svg", "file": "costumes/costume1.svg",
            "bitmapResolution": 1, "rotationCenterX": 32, "rotationCenterY": 32
        }]
    });
    let pretty = serde_json::to_string_pretty(&obj_json).map_err(|e| e.to_string())?;
    fs::write(obj_dir.join("object.json"), pretty)
        .map_err(|e| format!("Error guardando object.json: {}", e))?;
    fs::write(obj_dir.join("blocks.json"), "{}\n")
        .map_err(|e| format!("Error guardando blocks.json: {}", e))?;

    if !order.iter().any(|n| n == &name) {
        order.push(name.clone());
    }
    if let Some(map) = manifest.as_object_mut() {
        map.insert("objectsOrder".to_string(), json!(order));
    }
    write_manifest(project_root, &manifest)?;
    Ok(name)
}

pub fn rename_object(
    project_root: &Path,
    old_name: &str,
    requested_new_name: &str,
    existing_names: &[String],
) -> Result<String, String> {
    let clean = sanitize_name(requested_new_name);
    if clean.is_empty() {
        return Err("El nombre no puede estar vacío".to_string());
    }
    if clean == old_name {
        return Ok(clean);
    }
    if existing_names
        .iter()
        .any(|n| n != old_name && n.eq_ignore_ascii_case(&clean))
    {
        return Err(format!("Ya existe un objeto llamado '{}'", clean));
    }

    let objects_root = project_root.join("objects");
    let old_dir = find_object_dir(&objects_root, old_name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", old_name))?;
    let new_dir = objects_root.join(&clean);
    if old_dir != new_dir {
        if new_dir.exists() {
            return Err(format!("Ya existe la carpeta 'objects/{}'", clean));
        }
        fs::rename(&old_dir, &new_dir)
            .map_err(|e| format!("Error renombrando carpeta: {}", e))?;
    }

    let obj_path = new_dir.join("object.json");
    let raw = fs::read_to_string(&obj_path).map_err(|e| format!("Error leyendo object.json: {}", e))?;
    let mut val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
    if let Some(map) = val.as_object_mut() {
        map.insert("name".to_string(), json!(clean));
    }
    fs::write(&obj_path, serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Error guardando object.json: {}", e))?;

    let mut manifest = read_manifest(project_root)?;
    let mut order = read_objects_order(&manifest);
    for item in &mut order {
        if item == old_name {
            *item = clean.clone();
        }
    }
    if let Some(map) = manifest.as_object_mut() {
        map.insert("objectsOrder".to_string(), json!(order));
    }
    write_manifest(project_root, &manifest)?;
    Ok(clean)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Error creando '{}': {}", dst.display(), e))?;
    for entry in fs::read_dir(src).map_err(|e| format!("Error leyendo '{}': {}", src.display(), e))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            fs::copy(&path, &target)
                .map_err(|e| format!("Error copiando '{}': {}", path.display(), e))?;
        }
    }
    Ok(())
}

pub fn duplicate_object(
    project_root: &Path,
    source_name: &str,
    existing_names: &[String],
) -> Result<String, String> {
    let objects_root = project_root.join("objects");
    let src_dir = find_object_dir(&objects_root, source_name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", source_name))?;
    let new_name = unique_object_name(existing_names, &format!("{}_copia", source_name));
    let dst_dir = objects_root.join(&new_name);
    copy_dir_recursive(&src_dir, &dst_dir)?;

    let obj_path = dst_dir.join("object.json");
    let raw = fs::read_to_string(&obj_path).map_err(|e| format!("Error leyendo object.json: {}", e))?;
    let mut val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
    if let Some(map) = val.as_object_mut() {
        map.insert("name".to_string(), json!(new_name));
        map.insert("isStage".to_string(), json!(false));
        let x = map.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
        map.insert("x".to_string(), json!(x + 24.0));
    }
    fs::write(&obj_path, serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Error guardando object.json: {}", e))?;

    let mut manifest = read_manifest(project_root)?;
    let mut order = read_objects_order(&manifest);
    if let Some(pos) = order.iter().position(|n| n == source_name) {
        order.insert(pos + 1, new_name.clone());
    } else {
        order.push(new_name.clone());
    }
    if let Some(map) = manifest.as_object_mut() {
        map.insert("objectsOrder".to_string(), json!(order));
    }
    write_manifest(project_root, &manifest)?;
    Ok(new_name)
}

pub fn delete_object(project_root: &Path, name: &str) -> Result<(), String> {
    let objects_root = project_root.join("objects");
    if let Some(dir) = find_object_dir(&objects_root, name) {
        fs::remove_dir_all(&dir).map_err(|e| format!("Error eliminando '{}': {}", name, e))?;
    }
    let mut manifest = read_manifest(project_root)?;
    let mut order = read_objects_order(&manifest);
    order.retain(|n| n != name);
    if let Some(map) = manifest.as_object_mut() {
        map.insert("objectsOrder".to_string(), json!(order));
    }
    write_manifest(project_root, &manifest)
}

pub fn set_object_folder(project_root: &Path, name: &str, folder: &str) -> Result<(), String> {
    let objects_root = project_root.join("objects");
    let dir = find_object_dir(&objects_root, name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", name))?;
    let obj_path = dir.join("object.json");
    let raw = fs::read_to_string(&obj_path).map_err(|e| format!("Error leyendo object.json: {}", e))?;
    let mut val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
    if let Some(map) = val.as_object_mut() {
        map.insert("folder".to_string(), json!(folder.trim()));
    }
    fs::write(&obj_path, serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Error guardando object.json: {}", e))
}

pub fn reorder_object_in_list(
    current_order: &[String],
    name: &str,
    delta: isize,
    stage_names: &[String],
) -> Option<Vec<String>> {
    let pos = current_order.iter().position(|n| n == name)?;
    let new_pos = pos as isize + delta;
    if new_pos < 0 || new_pos >= current_order.len() as isize {
        return None;
    }
    let new_pos = new_pos as usize;
    if stage_names.contains(&current_order[new_pos]) {
        return None;
    }
    let mut next = current_order.to_vec();
    next.swap(pos, new_pos);
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_name_and_reorder() {
        let names = vec!["Stage".into(), "Heroe".into(), "Heroe_2".into()];
        assert_eq!(unique_object_name(&names, "Heroe"), "Heroe_3");
        assert_eq!(unique_object_name(&names, "Enemigo"), "Enemigo");
        assert_eq!(sanitize_name("  Mi/Obj:* "), "MiObj");

        let stages = vec!["Stage".to_string()];
        assert_eq!(reorder_object_in_list(&names, "Heroe", -1, &stages), None);
        assert_eq!(
            reorder_object_in_list(&names, "Heroe", 1, &stages),
            Some(vec!["Stage".into(), "Heroe_2".into(), "Heroe".into()])
        );
    }
}
