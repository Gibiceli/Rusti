use crate::object_io::find_object_dir;
use rusti_player::project::SpriteDef;
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
pub use crate::external_player::stop_external_player;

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
    let rooms_root = folder.join("rooms");
    if rooms_root.is_dir() {
        if let Ok(entries) = fs::read_dir(&rooms_root) {
            let mut rfiles: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
            rfiles.sort();
            for rf in rfiles {
                hash_file(&rf, &format!("room/{}", rf.file_name().and_then(|n| n.to_str()).unwrap_or("")));
            }
        }
    }
    let tilemaps_root = folder.join("tilemaps");
    if tilemaps_root.is_dir() {
        if let Ok(entries) = fs::read_dir(&tilemaps_root) {
            let mut tfiles: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
            tfiles.sort();
            for tf in tfiles {
                hash_file(&tf, &format!("tilemap/{}", tf.file_name().and_then(|n| n.to_str()).unwrap_or("")));
            }
        }
    }
    let fonts_root = folder.join("fonts");
    if fonts_root.is_dir() {
        if let Ok(entries) = fs::read_dir(&fonts_root) {
            let mut ffiles: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
            ffiles.sort();
            for ff in ffiles {
                hash_file(&ff, &format!("font/{}", ff.file_name().and_then(|n| n.to_str()).unwrap_or("")));
            }
        }
    }
    let sounds_root = folder.join("sounds");
    if sounds_root.is_dir() {
        let mut stack = vec![sounds_root];
        while let Some(dir) = stack.pop() {
            if let Ok(entries) = fs::read_dir(&dir) {
                let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
                paths.sort();
                for p in paths {
                    if p.is_dir() { stack.push(p); } else { hash_file(&p, &p.to_string_lossy()); }
                }
            }
        }
    }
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
            hash_file(&d.join("sprite.rml"), &format!("{}/rml", name));
            hash_file(&d.join("blocks.json"), &format!("{}/blk", name));
            let sdir = d.join("scripts");
            if let Ok(sentries) = fs::read_dir(&sdir) {
                let mut sfiles: Vec<PathBuf> = sentries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
                sfiles.sort();
                for sf in sfiles {
                    let sname = sf.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    hash_file(&sf, &format!("{}/scr/{}", name, sname));
                }
            }
            for sub in ["frames", "costumes"] {
                let adir = d.join(sub);
                if let Ok(aentries) = fs::read_dir(&adir) {
                    let mut afiles: Vec<PathBuf> = aentries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
                    afiles.sort();
                    for af in afiles {
                        let aname = af.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        hash_file(&af, &format!("{}/{}/{}", name, sub, aname));
                    }
                }
            }
        }
    }
    hasher.finish()
}

/// Persists Inspector changes back into `objects/<Name>/object.json` while preserving all other fields.
#[allow(dead_code)]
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
    map.insert("spawnOnStart".to_string(), json!(sprite.spawn_on_start));
    map.insert("tags".to_string(), json!(sprite.tags));
    map.insert(
        "hitbox".to_string(),
        serde_json::to_value(&sprite.hitbox).map_err(|e| e.to_string())?,
    );
    if !sprite.hitboxes.is_empty() || map.contains_key("hitboxes") {
        map.insert(
            "hitboxes".to_string(),
            serde_json::to_value(&sprite.hitboxes).map_err(|e| e.to_string())?,
        );
    }
    if map.contains_key("nodes") {
        if let Ok(mut nodes) = serde_json::from_value::<Vec<rusti_player::NodeDef>>(map["nodes"].clone()) {
            let extra_ids: std::collections::HashSet<&str> = sprite
                .hitboxes
                .iter()
                .filter_map(|h| h.node_id.as_deref())
                .collect();
            let has_primary_hb = nodes
                .iter()
                .any(|n| n.kind == rusti_player::NodeKind::Hitbox && !extra_ids.contains(n.id.as_str()));
            if sprite.hitbox.shape != "none" && !has_primary_hb && !sprite.is_stage {
                nodes.push(rusti_player::NodeDef {
                    id: "hitbox_main".to_string(),
                    kind: rusti_player::NodeKind::Hitbox,
                    name: "Hitbox".to_string(),
                    file: None,
                });
                map.insert("nodes".to_string(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
            } else if sprite.hitbox.shape == "none" && has_primary_hb {
                nodes.retain(|n| n.kind != rusti_player::NodeKind::Hitbox || extra_ids.contains(n.id.as_str()));
                map.insert("nodes".to_string(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
            }
        }
    }

    let pretty = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
    fs::write(&obj_path, pretty).map_err(|e| format!("Error guardando {}: {}", obj_path.display(), e))
}

pub struct ActionOutcome {
    pub message: String,
    pub select_object: Option<String>,
    pub select_node: Option<String>,
}

impl ActionOutcome {
    fn new(message: String, select_object: Option<String>, select_node: Option<String>) -> Self {
        Self { message, select_object, select_node }
    }
}

pub fn execute_object_action(
    project_root: &Path,
    objects: &[SpriteDef],
    folders_order: &[String],
    action: crate::object_tree::ObjectAction,
) -> Result<ActionOutcome, String> {
    use crate::{folder_io, nodes_io, object_io, object_tree::ObjectAction};
    let existing: Vec<String> = objects.iter().map(|o| o.name.clone()).collect();
    let stages: Vec<String> = objects.iter().filter(|o| o.is_stage).map(|o| o.name.clone()).collect();
    match action {
        ObjectAction::Select(_) | ObjectAction::SelectNode { .. } => unreachable!(),
        ObjectAction::CreateObject { name, folder } => {
            if !folder.trim().is_empty() {
                let _ = folder_io::create_folder(project_root, &folder)?;
            }
            let created = object_io::create_object(project_root, &name, &folder, &existing)?;
            Ok(ActionOutcome::new(format!("Creado: {}", created), Some(created), None))
        }
        ObjectAction::RenameObject { old_name, new_name } => {
            let renamed = object_io::rename_object(project_root, &old_name, &new_name, &existing)?;
            Ok(ActionOutcome::new(format!("Renombrado: {}", renamed), Some(renamed), None))
        }
        ObjectAction::DuplicateObject { source_name } => {
            let dup = object_io::duplicate_object(project_root, &source_name, &existing)?;
            Ok(ActionOutcome::new(format!("Duplicado: {}", dup), Some(dup), None))
        }
        ObjectAction::DeleteObject { name } => {
            if stages.contains(&name) {
                return Err("No se puede eliminar Stage".to_string());
            }
            object_io::delete_object(project_root, &name)?;
            Ok(ActionOutcome::new(format!("Eliminado: {}", name), None, None))
        }
        ObjectAction::MoveToFolder { name, folder } => {
            let norm = folder_io::normalize_folder_path(&folder);
            if !norm.is_empty() {
                let _ = folder_io::create_folder(project_root, &norm)?;
            }
            object_io::set_object_folder(project_root, &name, &norm)?;
            let label = if norm.is_empty() { "(Raíz)".to_string() } else { norm };
            Ok(ActionOutcome::new(format!("{} -> {}", name, label), Some(name), None))
        }
        ObjectAction::ReorderObject { name, delta } => {
            if let Some(next) = object_io::reorder_object_in_list(&existing, &name, delta, &stages) {
                object_io::save_objects_order(project_root, &next)?;
                Ok(ActionOutcome::new(format!("Orden actualizado: {}", name), Some(name), None))
            } else {
                Ok(ActionOutcome::new("Sin cambio de orden".to_string(), Some(name), None))
            }
        }
        ObjectAction::DropObjectRelative { name, target, before } => {
            if stages.contains(&target) {
                return Ok(ActionOutcome::new("Sin cambio de orden".to_string(), Some(name), None));
            }
            let target_folder = objects
                .iter()
                .find(|o| o.name == target)
                .map(|o| folder_io::normalize_folder_path(&o.folder))
                .unwrap_or_default();
            object_io::set_object_folder(project_root, &name, &target_folder)?;
            if let Some(next) = folder_io::move_item_relative(&existing, &name, &target, before) {
                object_io::save_objects_order(project_root, &next)?;
            }
            Ok(ActionOutcome::new(format!("Reordenado: {}", name), Some(name), None))
        }
        ObjectAction::CreateFolder { path } => {
            let created = folder_io::create_folder(project_root, &path)?;
            Ok(ActionOutcome::new(format!("Carpeta creada: {}", created), None, None))
        }
        ObjectAction::RenameFolder { old_path, new_name } => {
            let renamed = folder_io::rename_folder(project_root, objects, &old_path, &new_name)?;
            Ok(ActionOutcome::new(format!("Carpeta renombrada: {}", renamed), None, None))
        }
        ObjectAction::DuplicateFolder { path } => {
            let dup = folder_io::duplicate_folder(project_root, objects, &path)?;
            Ok(ActionOutcome::new(format!("Carpeta duplicada: {}", dup), None, None))
        }
        ObjectAction::DeleteFolder { path } => {
            folder_io::delete_folder(project_root, objects, &path)?;
            Ok(ActionOutcome::new(format!("Carpeta eliminada: {}", path), None, None))
        }
        ObjectAction::MoveFolderInto { path, target_parent } => {
            let moved = folder_io::move_folder_into(project_root, objects, &path, &target_parent)?;
            Ok(ActionOutcome::new(format!("Carpeta movida: {}", moved), None, None))
        }
        ObjectAction::ReorderFolder { path, delta } => {
            if let Some(next) = folder_io::reorder_folder_in_list(folders_order, &path, delta) {
                folder_io::save_folders_order(project_root, &next)?;
                Ok(ActionOutcome::new(format!("Orden carpeta actualizado: {}", path), None, None))
            } else {
                Ok(ActionOutcome::new("Sin cambio de orden".to_string(), None, None))
            }
        }
        ObjectAction::DropFolderRelative { path, target, before } => {
            if let Some(next) = folder_io::move_item_relative(folders_order, &path, &target, before) {
                folder_io::save_folders_order(project_root, &next)?;
                Ok(ActionOutcome::new(format!("Carpeta reordenada: {}", path), None, None))
            } else {
                Ok(ActionOutcome::new("Sin cambio de orden".to_string(), None, None))
            }
        }
        ObjectAction::AddNode { object_name, kind } => {
            let node = nodes_io::add_node(project_root, &object_name, kind)?;
            Ok(ActionOutcome::new(
                format!("Nodo '{}' añadido a {}", node.name, object_name),
                Some(object_name),
                Some(node.id),
            ))
        }
        ObjectAction::RenameNode { object_name, node_id, new_name } => {
            let renamed = nodes_io::rename_node(project_root, &object_name, &node_id, &new_name)?;
            Ok(ActionOutcome::new(
                format!("Nodo renombrado: {}", renamed),
                Some(object_name),
                Some(node_id),
            ))
        }
        ObjectAction::DuplicateNode { object_name, node_id } => {
            let dup = nodes_io::duplicate_script_node(project_root, &object_name, &node_id)?;
            Ok(ActionOutcome::new(
                format!("Script duplicado: {}", dup.name),
                Some(object_name),
                Some(dup.id),
            ))
        }
        ObjectAction::DeleteNode { object_name, node_id } => {
            let removed = nodes_io::delete_node(project_root, &object_name, &node_id)?;
            Ok(ActionOutcome::new(
                format!("Nodo eliminado: {}", removed),
                Some(object_name),
                None,
            ))
        }
    }
}

pub fn empty_fallback_project(root: &PathBuf) -> rusti_player::RustiProject {
    rusti_player::RustiProject {
        name: "Sin proyecto".to_string(),
        root_path: root.clone(),
        settings: Default::default(),
        extensions: Vec::new(),
        events: Vec::new(),
        sounds: Vec::new(),
        objects: Vec::new(),
        tilemaps: Vec::new(),
        rooms_order: Vec::new(),
        initial_room: None,
        rooms: Vec::new(),
    }
}

pub fn parse_args() -> (Option<PathBuf>, bool) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    crate::unsaved_session::parse_cli_args(&args)
}

