//! Room CRUD operations isolated inside `work_dir` (never touches `saved_path`).

use crate::object_io::{read_manifest, sanitize_name, write_manifest};
use rusti_player::rooms::{save_room_to_folder, RoomDef, RoomLayer, RoomLayerKind};
use rusti_player::RustiProject;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

/// Returns a safe room filename stem stripped of forbidden path characters.
pub fn sanitize_room_name(raw: &str) -> String {
    let clean = sanitize_name(raw).replace(' ', "_");
    let filtered: String = clean
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
        .collect();
    filtered.trim_matches(['_', '-']).to_string()
}

pub fn unique_room_name(rooms: &[RoomDef], base: &str) -> String {
    let stem = sanitize_room_name(base);
    let stem = if stem.is_empty() { "room_1".to_string() } else { stem };
    if !rooms.iter().any(|r| r.name.eq_ignore_ascii_case(&stem)) {
        return stem;
    }
    // Strip trailing _digits so `room_1` -> `room_2` cleanly.
    let prefix = if let Some((left, right)) = stem.rsplit_once('_') {
        if !left.is_empty() && right.chars().all(|c| c.is_ascii_digit()) {
            format!("{}_", left)
        } else {
            format!("{}_", stem)
        }
    } else {
        format!("{}_", stem)
    };
    let mut n = 1usize;
    loop {
        let cand = format!("{}{}", prefix, n);
        if !rooms.iter().any(|r| r.name.eq_ignore_ascii_case(&cand)) {
            return cand;
        }
        n += 1;
    }
}

/// Ordered room names matching `roomsOrder` first, then any remaining loaded rooms.
pub fn collect_room_names(project: &RustiProject) -> Vec<String> {
    let mut out = Vec::with_capacity(project.rooms.len());
    for wanted in &project.rooms_order {
        if let Some(r) = project.rooms.iter().find(|r| r.name.eq_ignore_ascii_case(wanted)) {
            if !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&r.name)) {
                out.push(r.name.clone());
            }
        }
    }
    for r in &project.rooms {
        if !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&r.name)) {
            out.push(r.name.clone());
        }
    }
    out
}

/// Updates only `roomsOrder` and `initialRoom` inside `work_dir/project.rusti.json`.
pub fn sync_rooms_manifest(
    work_dir: &Path,
    rooms_order: &[String],
    initial_room: Option<&str>,
) -> Result<(), String> {
    let mut manifest = read_manifest(work_dir)?;
    let map = manifest
        .as_object_mut()
        .ok_or_else(|| "project.rusti.json debe ser un objeto".to_string())?;
    map.insert("roomsOrder".to_string(), json!(rooms_order));
    match initial_room.map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => {
            map.insert("initialRoom".to_string(), json!(name));
        }
        None => {
            map.remove("initialRoom");
        }
    }
    write_manifest(work_dir, &manifest)
}

/// Default room with 2 ready-to-use layers: `Fondo` (depth -100, behind) and `Instancias` (depth 0).
pub fn default_room_def(name: String, width: u32, height: u32) -> RoomDef {
    RoomDef {
        name,
        width: width.clamp(160, 32768),
        height: height.clamp(160, 32768),
        background_color: Some([31, 41, 37, 255]),
        clamp_camera: false,
        layers: vec![
            RoomLayer {
                name: "Fondo".to_string(),
                depth: -100,
                visible: true,
                kind: RoomLayerKind::Background {
                    color: Some([31, 41, 37, 255]),
                    image: None,
                    parallax_x: 1.0,
                    parallax_y: 1.0,
                    tile_x: false,
                    tile_y: false,
                    offset_x: 0.0,
                    offset_y: 0.0,
                },
            },
            RoomLayer {
                name: "Instancias".to_string(),
                depth: 0,
                visible: true,
                kind: RoomLayerKind::Instances { items: Vec::new() },
            },
        ],
    }
}

pub fn save_room(work_dir: &Path, room: &RoomDef) -> Result<PathBuf, String> {
    save_room_to_folder(work_dir, room)
}

pub fn create_room(
    work_dir: &Path,
    project: &mut RustiProject,
    requested_base: &str,
) -> Result<String, String> {
    let name = unique_room_name(&project.rooms, requested_base);
    let room = default_room_def(name.clone(), project.settings.stage_width, project.settings.stage_height);
    save_room_to_folder(work_dir, &room)?;
    project.rooms.push(room);
    project.rooms_order = project.rooms.iter().map(|r| r.name.clone()).collect();
    if project.initial_room.as_deref().is_none_or(|s| {
        s.trim().is_empty() || !project.rooms.iter().any(|r| r.name.eq_ignore_ascii_case(s))
    }) {
        project.initial_room = Some(name.clone());
    }
    sync_rooms_manifest(work_dir, &project.rooms_order, project.initial_room.as_deref())?;
    Ok(name)
}

pub fn duplicate_room(
    work_dir: &Path,
    project: &mut RustiProject,
    source_name: &str,
) -> Result<String, String> {
    let pos = project
        .rooms
        .iter()
        .position(|r| r.name.eq_ignore_ascii_case(source_name))
        .ok_or_else(|| format!("No existe la escena '{}'", source_name))?;
    let mut copy = project.rooms[pos].clone();
    let new_name = unique_room_name(&project.rooms, &format!("{}_copia", copy.name));
    copy.name = new_name.clone();
    save_room_to_folder(work_dir, &copy)?;
    project.rooms.insert(pos + 1, copy);
    project.rooms_order = project.rooms.iter().map(|r| r.name.clone()).collect();
    sync_rooms_manifest(work_dir, &project.rooms_order, project.initial_room.as_deref())?;
    Ok(new_name)
}

pub fn rename_room(
    work_dir: &Path,
    project: &mut RustiProject,
    old_name: &str,
    new_raw: &str,
) -> Result<String, String> {
    let pos = project
        .rooms
        .iter()
        .position(|r| r.name.eq_ignore_ascii_case(old_name))
        .ok_or_else(|| format!("No existe la escena '{}'", old_name))?;
    let clean = sanitize_room_name(new_raw);
    if clean.is_empty() {
        return Err("Nombre de escena inválido".to_string());
    }
    if project.rooms.iter().enumerate().any(|(i, r)| i != pos && r.name.eq_ignore_ascii_case(&clean)) {
        return Err(format!("Ya existe una escena llamada '{}'", clean));
    }
    let old_file = work_dir.join("rooms").join(format!("{}.room.json", project.rooms[pos].name));
    let old_actual = project.rooms[pos].name.clone();
    project.rooms[pos].name = clean.clone();
    save_room_to_folder(work_dir, &project.rooms[pos])?;
    if old_file.is_file() && !old_actual.eq_ignore_ascii_case(&clean) {
        let _ = fs::remove_file(&old_file);
    }
    project.rooms_order = project.rooms.iter().map(|r| r.name.clone()).collect();
    if project.initial_room.as_deref().is_some_and(|i| i.eq_ignore_ascii_case(&old_actual)) {
        project.initial_room = Some(clean.clone());
    }
    sync_rooms_manifest(work_dir, &project.rooms_order, project.initial_room.as_deref())?;
    Ok(clean)
}

pub fn delete_room(
    work_dir: &Path,
    project: &mut RustiProject,
    name: &str,
) -> Result<Option<String>, String> {
    let pos = project
        .rooms
        .iter()
        .position(|r| r.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("No existe la escena '{}'", name))?;
    let removed = project.rooms.remove(pos);
    let file = work_dir.join("rooms").join(format!("{}.room.json", removed.name));
    if file.is_file() {
        let _ = fs::remove_file(&file);
    }
    project.rooms_order = project.rooms.iter().map(|r| r.name.clone()).collect();
    if project.initial_room.as_deref().is_some_and(|i| i.eq_ignore_ascii_case(&removed.name)) {
        project.initial_room = project.rooms.first().map(|r| r.name.clone());
    }
    sync_rooms_manifest(work_dir, &project.rooms_order, project.initial_room.as_deref())?;
    let next = if project.rooms.is_empty() {
        None
    } else {
        Some(project.rooms[pos.min(project.rooms.len() - 1)].name.clone())
    };
    Ok(next)
}

pub fn reorder_room(
    work_dir: &Path,
    project: &mut RustiProject,
    name: &str,
    delta: isize,
) -> Result<bool, String> {
    let Some(pos) = project.rooms.iter().position(|r| r.name.eq_ignore_ascii_case(name)) else {
        return Ok(false);
    };
    let target = pos as isize + delta;
    if target < 0 || target as usize >= project.rooms.len() {
        return Ok(false);
    }
    project.rooms.swap(pos, target as usize);
    project.rooms_order = project.rooms.iter().map(|r| r.name.clone()).collect();
    sync_rooms_manifest(work_dir, &project.rooms_order, project.initial_room.as_deref())?;
    Ok(true)
}

pub fn set_initial_room(
    work_dir: &Path,
    project: &mut RustiProject,
    name: &str,
) -> Result<(), String> {
    let Some(actual) = project.rooms.iter().find(|r| r.name.eq_ignore_ascii_case(name)).map(|r| r.name.clone()) else {
        return Err(format!("No existe la escena '{}'", name));
    };
    project.initial_room = Some(actual);
    sync_rooms_manifest(work_dir, &project.rooms_order, project.initial_room.as_deref())
}

/// Copies a PNG/SVG background image into `work_dir/backgrounds/` and returns `"backgrounds/<file>"`.
pub fn import_background_image(work_dir: &Path, src_path: &Path) -> Result<String, String> {
    if !src_path.is_file() {
        return Err(format!("No existe el archivo '{}'", src_path.display()));
    }
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "png" | "svg") {
        return Err("Solo se admiten imágenes PNG o SVG para fondos".to_string());
    }
    let bg_dir = work_dir.join("backgrounds");
    fs::create_dir_all(&bg_dir).map_err(|e| format!("Error creando backgrounds/: {}", e))?;
    let stem = sanitize_room_name(src_path.file_stem().and_then(|s| s.to_str()).unwrap_or("fondo"));
    let stem = if stem.is_empty() { "fondo".to_string() } else { stem };
    let mut file_name = format!("{}.{}", stem, ext);
    let mut n = 2usize;
    while bg_dir.join(&file_name).exists() {
        file_name = format!("{}_{}.{}", stem, n, ext);
        n += 1;
    }
    fs::copy(src_path, bg_dir.join(&file_name))
        .map_err(|e| format!("Error copiando fondo: {}", e))?;
    Ok(format!("backgrounds/{}", file_name))
}

/// Layer depth ranking matching `rusti_player::room_render::build_room_draw_order`.
pub fn layer_kind_rank(kind: &RoomLayerKind) -> u8 {
    match kind {
        RoomLayerKind::Background { .. } => 0,
        RoomLayerKind::Tilemap { .. } => 1,
        RoomLayerKind::Assets { .. } => 2,
        RoomLayerKind::Instances { .. } => 3,
    }
}

/// Unique layer name inside a room.
pub fn unique_layer_name(layers: &[RoomLayer], base: &str) -> String {
    if !layers.iter().any(|l| l.name.eq_ignore_ascii_case(base)) {
        return base.to_string();
    }
    let mut n = 2usize;
    loop {
        let cand = format!("{}_{}", base, n);
        if !layers.iter().any(|l| l.name.eq_ignore_ascii_case(&cand)) {
            return cand;
        }
        n += 1;
    }
}

/// Sorts layer indices from BACK to FRONT (exact draw order of `rusti-player`).
pub fn layer_indices_back_to_front(layers: &[RoomLayer]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..layers.len()).collect();
    idx.sort_by_key(|&i| (layers[i].depth, layer_kind_rank(&layers[i].kind), i));
    idx
}

