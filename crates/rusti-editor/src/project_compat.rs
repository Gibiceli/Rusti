//! Project version compatibility checker and safe backup-then-repair migration utility.

use crate::autosave::format_utc_stamp;
use crate::editor_prefs::now_unix_secs;
use crate::work_session::sync_dir_exact;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionCheck {
    Current,
    Outdated { detected: Option<String>, current: String, issues: Vec<String> },
    Newer { detected: String, current: String },
}

pub fn parse_semver_tuple(raw: &str) -> Option<(u32, u32, u32)> {
    let cleaned = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let numeric: String = cleaned.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let mut parts = numeric.split('.').filter(|s| !s.is_empty());
    let maj = parts.next()?.parse::<u32>().ok()?;
    let min = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let pat = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    Some((maj, min, pat))
}

pub fn read_project_manifest_info(project_dir: &Path) -> (String, Option<String>) {
    let fallback_name = project_dir.file_name().and_then(|n| n.to_str()).unwrap_or("Proyecto Rusti").to_string();
    let Ok(raw) = fs::read_to_string(project_dir.join("project.rusti.json")) else { return (fallback_name, None) };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else { return (fallback_name, None) };
    let name = val.get("name").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).unwrap_or(&fallback_name).to_string();
    let ver = val.get("rustiVersion").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    (name, ver)
}

pub fn inspect_project_version(project_dir: &Path, current_ver: &str) -> VersionCheck {
    let manifest_path = project_dir.join("project.rusti.json");
    let Ok(raw) = fs::read_to_string(&manifest_path) else {
        return VersionCheck::Outdated { detected: None, current: current_ver.into(), issues: vec!["No se encontró project.rusti.json".into()] };
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return VersionCheck::Outdated { detected: None, current: current_ver.into(), issues: vec!["project.rusti.json contiene JSON inválido".into()] };
    };

    let mut issues = Vec::new();
    let detected = val.get("rustiVersion").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    if detected.is_none() {
        issues.push("Falta el campo rustiVersion (proyecto creado en una versión anterior)".into());
    }
    if val.get("formatVersion").is_none() {
        issues.push("Falta formatVersion".into());
    }
    for key in ["extensions", "events", "sounds", "objectsOrder", "foldersOrder", "roomsOrder"] {
        if val.get(key).is_none() {
            issues.push(format!("Falta lista '{}'", key));
        }
    }
    if let Some(s) = val.get("settings").and_then(Value::as_object) {
        for key in ["stageWidth", "stageHeight", "fpsMode", "targetFps", "smoothTextures", "vsync", "renderScale", "antialiasingStrength", "fullscreen", "debugMode"] {
            if !s.contains_key(key) {
                issues.push(format!("Falta ajuste settings.{}", key));
            }
        }
    } else {
        issues.push("Falta objeto 'settings'".into());
    }
    let objects_dir = project_dir.join("objects");
    if let Ok(entries) = fs::read_dir(&objects_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("object.json").is_file() && !p.join("blocks.json").is_file() {
                let oname = p.file_name().and_then(|n| n.to_str()).unwrap_or("objeto");
                issues.push(format!("Falta objects/{}/blocks.json", oname));
            }
        }
    }

    let cur_t = parse_semver_tuple(current_ver);
    match (detected.as_deref().and_then(parse_semver_tuple), cur_t) {
        (Some(d), Some(c)) if d > c => VersionCheck::Newer { detected: detected.unwrap_or_default(), current: current_ver.into() },
        (Some(d), Some(c)) if d < c => VersionCheck::Outdated { detected, current: current_ver.into(), issues },
        (None, _) => VersionCheck::Outdated { detected: None, current: current_ver.into(), issues },
        _ => VersionCheck::Current,
    }
}

pub fn stamp_rusti_version_in_manifest(project_dir: &Path, current_ver: &str) -> Result<(), String> {
    let manifest_path = project_dir.join("project.rusti.json");
    let raw = fs::read_to_string(&manifest_path).map_err(|e| format!("Error leyendo '{}': {}", manifest_path.display(), e))?;
    let mut val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
    if let Some(map) = val.as_object_mut() {
        map.insert("rustiVersion".into(), json!(current_ver));
        map.entry("formatVersion").or_insert_with(|| json!(1));
    }
    let text = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
    fs::write(&manifest_path, text).map_err(|e| format!("Error escribiendo '{}': {}", manifest_path.display(), e))
}

/// Creates a safety backup inside `backup_root` first, then migrates missing fields and updates `rustiVersion`.
pub fn repair_project_folder(project_dir: &Path, backup_root: &Path, current_ver: &str) -> Result<String, String> {
    let backup_dir = backup_root.join(format!("backup_pre_repair_{}", format_utc_stamp(now_unix_secs())));
    fs::create_dir_all(backup_root).map_err(|e| format!("Error creando respaldo '{}': {}", backup_root.display(), e))?;
    sync_dir_exact(project_dir, &backup_dir)?;

    let manifest_path = project_dir.join("project.rusti.json");
    let raw = fs::read_to_string(&manifest_path).map_err(|e| format!("Error leyendo manifest: {}", e))?;
    let mut val: Value = serde_json::from_str(&raw).map_err(|e| format!("project.rusti.json inválido: {}", e))?;
    let mut fixed_count = 0usize;
    let map = val.as_object_mut().ok_or_else(|| "project.rusti.json debe ser un objeto".to_string())?;

    if map.get("format").is_none() { map.insert("format".into(), json!("rusti-project")); fixed_count += 1; }
    if map.get("formatVersion").is_none() { map.insert("formatVersion".into(), json!(1)); fixed_count += 1; }
    map.insert("rustiVersion".into(), json!(current_ver));
    fixed_count += 1;

    for key in ["extensions", "events", "sounds", "objectsOrder", "foldersOrder", "roomsOrder"] {
        if !map.contains_key(key) {
            map.insert(key.into(), json!([]));
            fixed_count += 1;
        }
    }
    let smap = map.entry("settings").or_insert_with(|| { fixed_count += 1; json!({}) });
    if let Some(so) = smap.as_object_mut() {
        let defaults: &[(&str, Value)] = &[
            ("fpsMode", json!("delta_time")),
            ("targetFps", json!(60)),
            ("stageWidth", json!(480)),
            ("stageHeight", json!(360)),
            ("smoothTextures", json!(true)),
            ("vsync", json!(false)),
            ("renderScale", json!(1.0)),
            ("antialiasingStrength", json!(1.0)),
            ("fullscreen", json!(false)),
            ("debugMode", json!(false)),
        ];
        for (k, v) in defaults {
            if !so.contains_key(*k) {
                so.insert((*k).into(), v.clone());
                fixed_count += 1;
            }
        }
    }
    let pretty = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
    fs::write(&manifest_path, pretty).map_err(|e| format!("Error guardando manifest reparado: {}", e))?;

    let objects_dir = project_dir.join("objects");
    if let Ok(entries) = fs::read_dir(&objects_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("object.json").is_file() && !p.join("blocks.json").is_file() {
                fs::write(p.join("blocks.json"), "{}\n").map_err(|e| e.to_string())?;
                fixed_count += 1;
            }
        }
    }
    Ok(format!("Proyecto reparado ({} ajuste/s). Respaldo en {}", fixed_count, backup_dir.display()))
}
