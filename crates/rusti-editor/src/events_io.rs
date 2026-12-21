use crate::object_io::{find_object_dir, read_manifest, write_manifest};
use rusti_blocks::events_ui::EventAction;
use rusti_player::project::SpriteDef;
use rusti_player::RustiProject;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub fn collect_events(project: &RustiProject) -> Vec<String> {
    let mut set = BTreeSet::new();
    for ev in &project.events {
        let t = ev.trim();
        if !t.is_empty() {
            set.insert(t.to_string());
        }
    }
    for obj in &project.objects {
        for blk in obj.blocks.values() {
            if blk.opcode == "event_whenbroadcastreceived" {
                if let Some(name) = blk
                    .fields
                    .get("BROADCAST_OPTION")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                {
                    let t = name.trim();
                    if !t.is_empty() {
                        set.insert(t.to_string());
                    }
                }
            }
        }
    }
    set.into_iter().collect()
}

fn read_events_from_manifest(manifest: &Value) -> Vec<String> {
    manifest
        .get("events")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn rename_event_in_input(inputs: &mut serde_json::Map<String, Value>, key: &str, old_name: &str, new_name: &str) -> bool {
    let Some(arr) = inputs.get_mut(key).and_then(|v| v.as_array_mut()) else { return false };
    if arr.len() < 2 { return false; }
    if let Some(lit) = arr[1].as_array_mut() {
        if lit.len() >= 2 && lit[1].as_str().is_some_and(|s| s.eq_ignore_ascii_case(old_name)) {
            lit[1] = json!(new_name);
            return true;
        }
    } else if arr[1].as_str().is_some_and(|s| s.eq_ignore_ascii_case(old_name)) {
        arr[1] = json!(new_name);
        return true;
    }
    false
}

fn rename_event_in_blocks_file(path: &Path, old_name: &str, new_name: &str) {
    let Ok(raw) = fs::read_to_string(path) else { return };
    let Ok(mut val) = serde_json::from_str::<Value>(&raw) else { return };
    let mut changed = false;
    if let Some(map) = val.as_object_mut() {
        for blk in map.values_mut() {
            let op = blk.get("opcode").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if op == "event_whenbroadcastreceived" {
                if let Some(fields) = blk.get_mut("fields").and_then(|v| v.as_object_mut()) {
                    if let Some(arr) = fields.get_mut("BROADCAST_OPTION").and_then(|v| v.as_array_mut()) {
                        if arr.first().and_then(|v| v.as_str()).is_some_and(|s| s.eq_ignore_ascii_case(old_name)) {
                            arr[0] = json!(new_name);
                            changed = true;
                        }
                    }
                }
            }
            if matches!(
                op.as_str(),
                "event_broadcast"
                    | "event_broadcastandwait"
                    | "event_broadcast_data"
                    | "event_broadcast_to"
                    | "event_broadcast_wait_v2"
                    | "event_broadcast_data_wait"
            ) {
                if let Some(inputs) = blk.get_mut("inputs").and_then(|v| v.as_object_mut()) {
                    changed |= rename_event_in_input(inputs, "BROADCAST_INPUT", old_name, new_name);
                    changed |= rename_event_in_input(inputs, "EVENT", old_name, new_name);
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

fn rename_event_in_object_scripts(obj_dir: &Path, old_name: &str, new_name: &str) {
    rename_event_in_blocks_file(&obj_dir.join("blocks.json"), old_name, new_name);
    let scripts_dir = obj_dir.join("scripts");
    if let Ok(entries) = fs::read_dir(&scripts_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                rename_event_in_blocks_file(&p, old_name, new_name);
            }
        }
    }
}

pub fn apply_event_action(
    project_root: &Path,
    objects: &[SpriteDef],
    action: EventAction,
) -> Result<String, String> {
    let mut manifest = read_manifest(project_root)?;
    let mut events = read_events_from_manifest(&manifest);
    match action {
        EventAction::Create { name } => {
            let clean = name.trim();
            if clean.is_empty() {
                return Err("El nombre del evento no puede estar vacío".to_string());
            }
            if events.iter().any(|e| e.eq_ignore_ascii_case(clean)) {
                return Err(format!("Ya existe el evento '{}'", clean));
            }
            events.push(clean.to_string());
            if let Some(map) = manifest.as_object_mut() {
                map.insert("events".to_string(), json!(events));
            }
            write_manifest(project_root, &manifest)?;
            Ok(format!("Evento creado: {}", clean))
        }
        EventAction::Rename { old_name, new_name } => {
            let clean = new_name.trim();
            if clean.is_empty() {
                return Err("El nombre no puede estar vacío".to_string());
            }
            if events.iter().any(|e| !e.eq_ignore_ascii_case(&old_name) && e.eq_ignore_ascii_case(clean)) {
                return Err(format!("Ya existe el evento '{}'", clean));
            }
            let mut found = false;
            for ev in &mut events {
                if ev.eq_ignore_ascii_case(&old_name) {
                    *ev = clean.to_string();
                    found = true;
                }
            }
            if !found {
                events.push(clean.to_string());
            }
            if let Some(map) = manifest.as_object_mut() {
                map.insert("events".to_string(), json!(events));
            }
            write_manifest(project_root, &manifest)?;
            let objects_root = project_root.join("objects");
            for obj in objects {
                if let Some(d) = find_object_dir(&objects_root, &obj.name) {
                    rename_event_in_object_scripts(&d, &old_name, clean);
                }
            }
            Ok(format!("Evento renombrado: {} -> {}", old_name, clean))
        }
        EventAction::Delete { name } => {
            events.retain(|e| !e.eq_ignore_ascii_case(&name));
            if let Some(map) = manifest.as_object_mut() {
                map.insert("events".to_string(), json!(events));
            }
            write_manifest(project_root, &manifest)?;
            Ok(format!("Evento eliminado: {}", name))
        }
    }
}

