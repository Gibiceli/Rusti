use rusti_player::project::SpriteDef;
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::UNIX_EPOCH;

pub fn pick_rusti_folder() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Abrir carpeta de proyecto Rusti")
        .pick_folder()
}

/// Fast folder signature (mtime + file length) to detect external edits from `rusti-mcp`.
pub fn compute_folder_signature(folder: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut hash_file = |p: &Path, label: &str| {
        if let Ok(meta) = fs::metadata(p) {
            label.hash(&mut hasher);
            meta.len().hash(&mut hasher);
            if let Ok(m) = meta.modified() {
                if let Ok(d) = m.duration_since(UNIX_EPOCH) {
                    d.as_nanos().hash(&mut hasher);
                }
            }
        }
    };

    hash_file(&folder.join("project.rusti.json"), "manifest");
    let objects_root = folder.join("objects");
    if let Ok(entries) = fs::read_dir(&objects_root) {
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for d in dirs {
            let name = d.file_name().and_then(|n| n.to_str()).unwrap_or("");
            hash_file(&d.join("object.json"), &format!("{}/obj", name));
            hash_file(&d.join("blocks.json"), &format!("{}/blk", name));
        }
    }
    hasher.finish()
}

/// Persists Inspector changes back into `objects/<Name>/object.json` while preserving all other fields.
pub fn save_sprite_inspector_to_disk(project_root: &Path, sprite: &SpriteDef) -> Result<(), String> {
    let objects_root = project_root.join("objects");
    let target_dir = find_object_dir(&objects_root, &sprite.name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", sprite.name))?;
    let obj_path = target_dir.join("object.json");
    let raw = fs::read_to_string(&obj_path)
        .map_err(|e| format!("Error leyendo {}: {}", obj_path.display(), e))?;
    let mut val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("JSON inválido en {}: {}", obj_path.display(), e))?;

    let map = val
        .as_object_mut()
        .ok_or_else(|| "object.json debe ser un objeto".to_string())?;
    map.insert("x".to_string(), json!(sprite.x));
    map.insert("y".to_string(), json!(sprite.y));
    map.insert("size".to_string(), json!(sprite.size));
    map.insert("direction".to_string(), json!(sprite.direction));
    map.insert("visible".to_string(), json!(sprite.visible));
    map.insert("folder".to_string(), json!(sprite.folder));
    map.insert(
        "hitbox".to_string(),
        serde_json::to_value(&sprite.hitbox).map_err(|e| e.to_string())?,
    );

    let pretty = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
    fs::write(&obj_path, pretty).map_err(|e| format!("Error guardando {}: {}", obj_path.display(), e))
}

/// Persists `sprite.blocks` back into `objects/<Name>/blocks.json` while preserving extra fields per block (e.g. `x`, `y`).
pub fn save_blocks_to_disk(project_root: &Path, sprite: &SpriteDef) -> Result<(), String> {
    let objects_root = project_root.join("objects");
    let target_dir = find_object_dir(&objects_root, &sprite.name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", sprite.name))?;
    let blk_path = target_dir.join("blocks.json");

    let existing: serde_json::Map<String, Value> = fs::read_to_string(&blk_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    let mut out = serde_json::Map::new();
    let mut ids: Vec<&String> = sprite.blocks.keys().collect();
    ids.sort();
    for id in ids {
        let blk = &sprite.blocks[id];
        let mut obj = existing
            .get(id)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        obj.insert("opcode".to_string(), json!(blk.opcode));
        obj.insert("next".to_string(), json!(blk.next));
        obj.insert("parent".to_string(), json!(blk.parent));
        obj.insert("inputs".to_string(), json!(blk.inputs));
        obj.insert("fields".to_string(), json!(blk.fields));
        obj.insert("shadow".to_string(), json!(blk.shadow));
        obj.insert("topLevel".to_string(), json!(blk.top_level));
        out.insert(id.clone(), Value::Object(obj));
    }

    let pretty = serde_json::to_string_pretty(&Value::Object(out)).map_err(|e| e.to_string())?;
    fs::write(&blk_path, pretty).map_err(|e| format!("Error guardando {}: {}", blk_path.display(), e))
}

fn find_object_dir(objects_root: &Path, sprite_name: &str) -> Option<PathBuf> {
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

pub fn launch_external_player(project_root: &Path, prev_child: &mut Option<Child>) -> Result<u32, String> {
    stop_external_player(prev_child);
    let candidates = [
        PathBuf::from(r"F:\Rusti-target\release\rusti-player.exe"),
        PathBuf::from(r"F:\Rusti-target\debug\rusti-player.exe"),
    ];
    let exe = candidates
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| "No se encontró rusti-player.exe. Compílalo con: cargo build -p rusti-player".to_string())?;
    let child = Command::new(&exe)
        .arg(project_root)
        .spawn()
        .map_err(|e| format!("Error iniciando rusti-player: {}", e))?;
    let pid = child.id();
    *prev_child = Some(child);
    Ok(pid)
}

pub fn stop_external_player(child_slot: &mut Option<Child>) {
    if let Some(mut c) = child_slot.take() {
        let pid = c.id();
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .output();
        }
        let _ = c.kill();
        let _ = c.wait();
    }
}

