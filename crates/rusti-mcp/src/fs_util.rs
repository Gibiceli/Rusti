//! Atomic file helpers and safe path utilities for live `rusti-mcp` edits.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn is_rusti_folder_project(root: &Path) -> bool {
    root.join("project.rusti.json").is_file()
}

pub fn read_json(path: &Path) -> Result<Value, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Error leyendo {}: {}", path.display(), e))?;
    serde_json::from_str(&raw)
        .map_err(|e| format!("JSON inválido en {}: {}", path.display(), e))
}

/// Writes bytes atomically via sibling temp file + rename (retries briefly for Windows live-reload readers).
pub fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| format!("Error creando directorio {}: {}", parent.display(), e))?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(".{}.rusti_tmp_{}_{}_{}", fname, std::process::id(), stamp, seq));
    fs::write(&tmp, bytes).map_err(|e| format!("Error escribiendo temporal {}: {}", tmp.display(), e))?;
    let mut last_err = None;
    for attempt in 0..4 {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 3 {
                    thread::sleep(Duration::from_millis(12));
                }
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(format!(
        "Error reemplazando {}: {}",
        path.display(),
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

pub fn write_text_atomic(path: &Path, text: &str) -> Result<(), String> {
    write_bytes_atomic(path, text.as_bytes())
}

pub fn write_json_atomic(path: &Path, val: &Value) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(val)
        .map_err(|e| format!("Error serializando JSON: {}", e))?;
    write_text_atomic(path, &raw)
}

pub fn sanitize_name(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (ch as u32) < 32 {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim().trim_end_matches(&['.', ' '][..]);
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn sanitize_folder_name(raw: &str) -> String {
    sanitize_name(raw, "Sprite")
}

/// Rejects path traversal (`..`), absolute paths, and drive prefixes.
pub fn is_safe_rel_path(rel: &str) -> bool {
    let norm = rel.trim().replace('\\', "/");
    if norm.is_empty() || norm.starts_with('/') || norm.contains(':') || norm.contains('\0') {
        return false;
    }
    norm.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

pub fn list_object_dirs(root: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let manifest = read_json(&root.join("project.rusti.json"))?;
    let objects_root = root.join("objects");
    let mut dirs = Vec::new();
    let mut seen = std::collections::HashSet::new();

    if let Some(order) = manifest.get("objectsOrder").and_then(|v| v.as_array()) {
        for item in order {
            if let Some(name) = item.as_str() {
                let p = objects_root.join(name);
                if p.is_dir() && seen.insert(name.to_lowercase()) {
                    dirs.push((name.to_string(), p));
                }
            }
        }
    }

    if objects_root.is_dir() {
        let mut extra = Vec::new();
        for entry in fs::read_dir(&objects_root)
            .map_err(|e| format!("Error leyendo objects/: {}", e))?
            .flatten()
        {
            let path = entry.path();
            if path.is_dir() && path.join("object.json").is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if seen.insert(name.to_lowercase()) {
                        extra.push((name.to_string(), path));
                    }
                }
            }
        }
        extra.sort_by(|a, b| a.0.cmp(&b.0));
        dirs.extend(extra);
    }

    Ok(dirs)
}

pub fn find_object_dir(root: &Path, object_id: &str) -> Result<(String, PathBuf), String> {
    let target_lower = object_id.trim().to_lowercase();
    for (folder_name, dir) in list_object_dirs(root)? {
        if folder_name.to_lowercase() == target_lower {
            return Ok((folder_name, dir));
        }
        let obj_path = dir.join("object.json");
        if obj_path.is_file() {
            if let Ok(obj) = read_json(&obj_path) {
                if let Some(name) = obj.get("name").and_then(|v| v.as_str()) {
                    if name.to_lowercase() == target_lower {
                        return Ok((folder_name, dir));
                    }
                }
            }
        }
    }
    Err(format!("Objeto '{}' no encontrado en objects/", object_id))
}

pub fn upsert_manifest_order(manifest: &mut Value, key: &str, item: &str) {
    let Some(map) = manifest.as_object_mut() else { return };
    let arr = map
        .entry(key.to_string())
        .or_insert_with(|| json!([]))
        .as_array_mut();
    if let Some(list) = arr {
        if !list.iter().any(|x| x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(item))) {
            list.push(json!(item));
        }
    }
}

pub fn remove_manifest_order(manifest: &mut Value, key: &str, item: &str) {
    if let Some(list) = manifest.as_object_mut().and_then(|m| m.get_mut(key)).and_then(Value::as_array_mut) {
        list.retain(|x| !x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(item)));
    }
}

pub fn normalize_script_file(raw: Option<&str>) -> Result<String, String> {
    let trimmed = raw.unwrap_or("blocks.json").trim().replace('\\', "/");
    if trimmed.is_empty() || trimmed == "blocks.json" {
        return Ok("blocks.json".to_string());
    }
    let rel = if trimmed.contains('/') {
        trimmed
    } else if trimmed.to_lowercase().ends_with(".blocks.json") {
        format!("scripts/{}", trimmed)
    } else {
        let stem = trimmed.strip_suffix(".json").unwrap_or(&trimmed);
        format!("scripts/{}.blocks.json", sanitize_name(stem, "script"))
    };
    if !is_safe_rel_path(&rel) || !rel.to_lowercase().ends_with(".json") {
        return Err(format!("Ruta de script inválida '{}'", rel));
    }
    Ok(rel)
}

pub fn list_object_script_files(obj_dir: &Path) -> Vec<String> {
    let mut out = std::collections::BTreeSet::new();
    if obj_dir.join("blocks.json").is_file() {
        out.insert("blocks.json".to_string());
    }
    let sdir = obj_dir.join("scripts");
    if sdir.is_dir() {
        if let Ok(entries) = fs::read_dir(&sdir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_file() {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if name.to_lowercase().ends_with(".blocks.json") {
                            out.insert(format!("scripts/{}", name));
                        }
                    }
                }
            }
        }
    }
    if let Ok(obj) = read_json(&obj_dir.join("object.json")) {
        if let Some(nodes) = obj.get("nodes").and_then(Value::as_array) {
            for n in nodes {
                if n.get("kind").and_then(Value::as_str) == Some("script") {
                    if let Some(f) = n.get("file").and_then(Value::as_str) {
                        let norm = f.replace('\\', "/");
                        if is_safe_rel_path(&norm) && obj_dir.join(&norm).is_file() {
                            out.insert(norm);
                        }
                    }
                }
            }
        }
    }
    out.into_iter().collect()
}

