use crate::object_io::{find_object_dir, read_manifest, write_manifest};
use rusti_player::project::SpriteDef;
use rusti_player::sounds::{sanitize_sound_key, SoundAsset};
use rusti_player::{NodeDef, NodeKind};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub const SOUND_OPCODES: &[&str] = &[
    "sound_play",
    "sound_play_music",
    "sound_play_loop",
    "sound_play_synced",
    "sound_stop",
    "sound_pause",
    "sound_resume",
    "sound_seek",
    "sound_set_volume",
    "sound_fade_volume",
    "sound_set_pitch",
    "sound_set_panning",
    "sound_set_bpm",
    "sound_track_position",
    "sound_track_position_ms",
    "sound_track_duration",
    "sound_track_beat",
    "sound_track_step",
    "sound_is_playing",
    "sound_is_ready",
];

pub fn collect_sound_keys(sounds: &[SoundAsset]) -> Vec<String> {
    sounds.iter().map(|s| s.key.clone()).collect()
}

pub fn unique_sound_key(existing: &[SoundAsset], desired: &str) -> String {
    let base = sanitize_sound_key(desired);
    if !existing.iter().any(|s| s.key.eq_ignore_ascii_case(&base)) {
        return base;
    }
    let mut i = 2usize;
    loop {
        let cand = format!("{}_{}", base, i);
        if !existing.iter().any(|s| s.key.eq_ignore_ascii_case(&cand)) {
            return cand;
        }
        i += 1;
    }
}

pub fn read_sounds_from_manifest(manifest: &Value) -> Vec<SoundAsset> {
    manifest
        .get("sounds")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| serde_json::from_value::<SoundAsset>(v.clone()).ok())
                .map(|s| s.clamped())
                .filter(|s| !s.key.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub fn save_sounds_list(project_root: &Path, sounds: &[SoundAsset]) -> Result<(), String> {
    let mut manifest = read_manifest(project_root)?;
    let cleaned: Vec<SoundAsset> = sounds.iter().cloned().map(|s| s.clamped()).collect();
    if let Some(map) = manifest.as_object_mut() {
        map.insert("sounds".to_string(), serde_json::to_value(&cleaned).map_err(|e| e.to_string())?);
    }
    write_manifest(project_root, &manifest)
}

pub fn add_sound_asset(project_root: &Path, mut asset: SoundAsset) -> Result<SoundAsset, String> {
    let manifest = read_manifest(project_root)?;
    let mut sounds = read_sounds_from_manifest(&manifest);
    asset.key = unique_sound_key(&sounds, &asset.key);
    asset = asset.clamped();
    sounds.push(asset.clone());
    save_sounds_list(project_root, &sounds)?;
    Ok(asset)
}

pub fn upsert_sound_asset(
    project_root: &Path,
    old_key: &str,
    mut updated: SoundAsset,
    objects: &[SpriteDef],
) -> Result<String, String> {
    let manifest = read_manifest(project_root)?;
    let mut sounds = read_sounds_from_manifest(&manifest);
    let desired = sanitize_sound_key(&updated.key);
    if !desired.eq_ignore_ascii_case(old_key)
        && sounds.iter().any(|s| !s.key.eq_ignore_ascii_case(old_key) && s.key.eq_ignore_ascii_case(&desired))
    {
        return Err(format!("Ya existe un sonido con clave '{}'", desired));
    }
    updated.key = desired.clone();
    updated = updated.clamped();
    if let Some(pos) = sounds.iter().position(|s| s.key.eq_ignore_ascii_case(old_key)) {
        sounds[pos] = updated;
    } else {
        sounds.push(updated);
    }
    save_sounds_list(project_root, &sounds)?;

    if !old_key.eq_ignore_ascii_case(&desired) {
        propagate_sound_rename(project_root, objects, old_key, &desired);
    }
    Ok(desired)
}

#[cfg(test)]
pub fn update_sound_asset(
    project_root: &Path,
    old_key: &str,
    updated: SoundAsset,
    objects: &[SpriteDef],
) -> Result<String, String> {
    let manifest = read_manifest(project_root)?;
    let sounds = read_sounds_from_manifest(&manifest);
    if !sounds.iter().any(|s| s.key.eq_ignore_ascii_case(old_key)) {
        return Err(format!("No se encontró el sonido '{}'", old_key));
    }
    upsert_sound_asset(project_root, old_key, updated, objects)
}

pub fn delete_sound_asset(project_root: &Path, key: &str, remove_file: bool) -> Result<(), String> {
    let manifest = read_manifest(project_root)?;
    let mut sounds = read_sounds_from_manifest(&manifest);
    let Some(pos) = sounds.iter().position(|s| s.key.eq_ignore_ascii_case(key)) else {
        return Err(format!("No se encontró el sonido '{}'", key));
    };
    let removed = sounds.remove(pos);
    save_sounds_list(project_root, &sounds)?;
    if remove_file && !removed.file.is_empty() {
        let still_used = sounds.iter().any(|s| s.file.eq_ignore_ascii_case(&removed.file));
        if !still_used {
            let full = crate::sound_convert::sound_full_path(project_root, &removed.file);
            if full.is_file() {
                let _ = fs::remove_file(full);
            }
        }
    }
    Ok(())
}

/// Propaga un renombre de clave de sonido a todos los bloques `sound_*` y nodos `NodeKind::Sound`.
pub fn propagate_sound_rename(project_root: &Path, objects: &[SpriteDef], old_key: &str, new_key: &str) {
    let objects_root = project_root.join("objects");
    for obj in objects {
        let Some(dir) = find_object_dir(&objects_root, &obj.name) else { continue };
        rename_sound_in_blocks_file(&dir.join("blocks.json"), old_key, new_key);
        let sdir = dir.join("scripts");
        if let Ok(entries) = fs::read_dir(&sdir) {
            for e in entries.flatten() {
                if e.path().is_file() {
                    rename_sound_in_blocks_file(&e.path(), old_key, new_key);
                }
            }
        }
        rename_sound_in_object_nodes(&dir.join("object.json"), old_key, new_key);
    }
}

fn rename_sound_in_blocks_file(path: &Path, old_key: &str, new_key: &str) {
    let Ok(raw) = fs::read_to_string(path) else { return };
    let Ok(mut val) = serde_json::from_str::<Value>(&raw) else { return };
    let mut changed = false;
    if let Some(map) = val.as_object_mut() {
        for blk in map.values_mut() {
            let op = blk.get("opcode").and_then(|v| v.as_str()).unwrap_or("");
            if !SOUND_OPCODES.contains(&op) {
                continue;
            }
            for slot in ["SOUND", "SOUND1", "SOUND2"] {
                if let Some(arr) = blk
                    .get_mut("inputs")
                    .and_then(|v| v.as_object_mut())
                    .and_then(|i| i.get_mut(slot))
                    .and_then(|v| v.as_array_mut())
                {
                    if arr.len() >= 2 {
                        if let Some(lit) = arr[1].as_array_mut() {
                            if lit.len() >= 2 && lit[1].as_str().is_some_and(|s| s.eq_ignore_ascii_case(old_key)) {
                                lit[1] = json!(new_key);
                                changed = true;
                            }
                        } else if arr[1].as_str().is_some_and(|s| s.eq_ignore_ascii_case(old_key)) {
                            arr[1] = json!(new_key);
                            changed = true;
                        }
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

fn rename_sound_in_object_nodes(obj_path: &Path, old_key: &str, new_key: &str) {
    let Ok(raw) = fs::read_to_string(obj_path) else { return };
    let Ok(mut val) = serde_json::from_str::<Value>(&raw) else { return };
    let Some(nodes_val) = val.get("nodes").cloned() else { return };
    let Ok(mut nodes) = serde_json::from_value::<Vec<NodeDef>>(nodes_val) else { return };
    let mut changed = false;
    for n in &mut nodes {
        if n.kind == NodeKind::Sound && n.sound_key().eq_ignore_ascii_case(old_key) {
            n.file = Some(new_key.to_string());
            n.name = new_key.to_string();
            changed = true;
        }
    }
    if changed {
        if let (Some(map), Ok(nv)) = (val.as_object_mut(), serde_json::to_value(&nodes)) {
            map.insert("nodes".to_string(), nv);
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                let _ = fs::write(obj_path, pretty);
            }
        }
    }
}

pub fn create_sound_node_asset(
    project_root: &Path,
    object_name: &str,
    existing_nodes: &[NodeDef],
) -> Result<NodeDef, String> {
    let base_key = rusti_player::sounds::suggest_sound_key(object_name, "sonido");
    let created = add_sound_asset(
        project_root,
        SoundAsset::new_empty(base_key, "sfx".to_string(), Some(object_name.to_string())),
    )?;
    let mut id = format!("sound_{}", created.key);
    let mut i = 2usize;
    while existing_nodes.iter().any(|n| n.id == id) {
        id = format!("sound_{}_{}", created.key, i);
        i += 1;
    }
    Ok(NodeDef { id, kind: NodeKind::Sound, name: created.key.clone(), file: Some(created.key) })
}
