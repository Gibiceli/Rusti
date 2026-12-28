use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const MIN_STAGE_DIM: u32 = 160;
pub const MAX_STAGE_DIM: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolutionPreset {
    pub group: &'static str,
    pub label: &'static str,
    pub width: u32,
    pub height: u32,
}

pub const RESOLUTION_PRESETS: &[ResolutionPreset] = &[
    ResolutionPreset { group: "Horizontal", label: "1280×720", width: 1280, height: 720 },
    ResolutionPreset { group: "Horizontal", label: "640×480", width: 640, height: 480 },
    ResolutionPreset { group: "Vertical", label: "720×1280", width: 720, height: 1280 },
    ResolutionPreset { group: "Vertical", label: "480×800", width: 480, height: 800 },
    ResolutionPreset { group: "Cuadrado", label: "640×640", width: 640, height: 640 },
];

pub fn clamp_resolution(width: u32, height: u32) -> (u32, u32) {
    (
        width.clamp(MIN_STAGE_DIM, MAX_STAGE_DIM),
        height.clamp(MIN_STAGE_DIM, MAX_STAGE_DIM),
    )
}

pub fn aspect_summary(width: u32, height: u32) -> String {
    let (w, h) = clamp_resolution(width, height);
    let orient = if w > h {
        "Horizontal"
    } else if h > w {
        "Vertical"
    } else {
        "Cuadrado"
    };
    let g = gcd(w, h).max(1);
    format!("{}×{} · {}:{} · {}", w, h, w / g, h / g, orient)
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a
}

pub fn sanitize_project_folder_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "NuevoProyecto".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Crea una estructura `.rusti` válida en `<parent_dir>/<nombre_limpio>`.
#[cfg(test)]
pub fn create_new_project(
    parent_dir: &Path, project_name: &str, width: u32, height: u32, create_initial_object: bool,
) -> Result<PathBuf, String> {
    create_new_project_with_settings(parent_dir, project_name, width, height, create_initial_object, true)
}

/// Crea una estructura `.rusti` válida incluyendo `settings.smoothTextures`.
pub fn create_new_project_with_settings(
    parent_dir: &Path, project_name: &str, width: u32, height: u32,
    create_initial_object: bool, smooth_textures: bool,
) -> Result<PathBuf, String> {
    let display_name = {
        let t = project_name.trim();
        if t.is_empty() { "NuevoProyecto" } else { t }
    };
    let folder_name = sanitize_project_folder_name(display_name);
    let (w, h) = clamp_resolution(width, height);

    if !parent_dir.exists() {
        fs::create_dir_all(parent_dir)
            .map_err(|e| format!("No se pudo crear carpeta destino '{}': {}", parent_dir.display(), e))?;
    }
    let proj_dir = parent_dir.join(&folder_name);
    if proj_dir.join("project.rusti.json").is_file() {
        return Err(format!("Ya existe un proyecto en '{}'", proj_dir.display()));
    }

    let objects_dir = proj_dir.join("objects");
    let stage_costumes = objects_dir.join("Stage").join("costumes");
    fs::create_dir_all(&stage_costumes)
        .map_err(|e| format!("Error creando Stage: {}", e))?;
    fs::create_dir_all(proj_dir.join("tilemaps"))
        .map_err(|e| format!("Error creando tilemaps: {}", e))?;

    let stage_svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n  <rect width=\"{w}\" height=\"{h}\" fill=\"#1f2925\"/>\n</svg>\n"
    );
    fs::write(stage_costumes.join("backdrop.svg"), stage_svg)
        .map_err(|e| format!("Error escribiendo fondo: {}", e))?;

    let stage_obj = json!({
        "name": "Stage",
        "isStage": true,
        "folder": "",
        "spawnOnStart": true,
        "tags": [],
        "x": 0,
        "y": 0,
        "size": 100,
        "direction": 90,
        "visible": true,
        "layerOrder": 0,
        "currentCostume": 0,
        "rotationStyle": "all around",
        "variables": {},
        "hitbox": { "shape": "none", "width": w, "height": h, "radius": 32, "offsetX": 0, "offsetY": 0, "isTrigger": false, "debugVisible": false },
        "costumes": [{
            "name": "fondo1",
            "dataFormat": "svg",
            "file": "costumes/backdrop.svg",
            "rotationCenterX": w / 2,
            "rotationCenterY": h / 2
        }],
        "sounds": []
    });
    fs::write(
        objects_dir.join("Stage").join("object.json"),
        serde_json::to_string_pretty(&stage_obj).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("Error guardando Stage/object.json: {}", e))?;
    fs::write(objects_dir.join("Stage").join("blocks.json"), "{}\n")
        .map_err(|e| format!("Error guardando Stage/blocks.json: {}", e))?;

    let mut objects_order = vec!["Stage".to_string()];
    if create_initial_object {
        create_starter_player(&objects_dir)?;
        objects_order.push("Jugador".to_string());
    }

    let manifest = json!({
        "format": "rusti-project",
        "formatVersion": 1,
        "name": display_name,
        "meta": {
            "agent": "Rusti",
            "semver": "3.0.0",
            "vm": "0.2.0"
        },
        "extensions": [],
        "foldersOrder": [],
        "monitors": [],
        "objectsOrder": objects_order,
        "settings": {
            "fpsMode": "delta_time",
            "targetFps": 60,
            "stageWidth": w,
            "stageHeight": h,
            "smoothTextures": smooth_textures,
            "vsync": false,
            "renderScale": 1.0,
            "antialiasingStrength": 1.0,
            "fullscreen": false
        }
    });
    fs::write(
        proj_dir.join("project.rusti.json"),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("Error guardando project.rusti.json: {}", e))?;

    Ok(proj_dir)
}

fn create_starter_player(objects_dir: &Path) -> Result<(), String> {
    let dir = objects_dir.join("Jugador");
    let costumes_dir = dir.join("costumes");
    fs::create_dir_all(&costumes_dir)
        .map_err(|e| format!("Error creando Jugador: {}", e))?;
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\" viewBox=\"0 0 64 64\">\n  <rect x=\"6\" y=\"6\" width=\"52\" height=\"52\" rx=\"12\" fill=\"#5c8d76\" stroke=\"#e8f0eb\" stroke-width=\"3\"/>\n  <circle cx=\"23\" cy=\"27\" r=\"4\" fill=\"#141917\"/>\n  <circle cx=\"41\" cy=\"27\" r=\"4\" fill=\"#141917\"/>\n</svg>\n";
    fs::write(costumes_dir.join("sprite.svg"), svg)
        .map_err(|e| format!("Error escribiendo sprite inicial: {}", e))?;
    let obj = json!({
        "name": "Jugador",
        "isStage": false,
        "folder": "",
        "spawnOnStart": true,
        "tags": [],
        "x": 0,
        "y": 0,
        "size": 100,
        "direction": 90,
        "visible": true,
        "layerOrder": 1,
        "currentCostume": 0,
        "rotationStyle": "all around",
        "variables": {},
        "hitbox": { "shape": "box", "width": 52, "height": 52, "radius": 26, "offsetX": 0, "offsetY": 0, "isTrigger": false, "debugVisible": false },
        "costumes": [{
            "name": "sprite",
            "dataFormat": "svg",
            "file": "costumes/sprite.svg",
            "rotationCenterX": 32,
            "rotationCenterY": 32
        }],
        "sounds": [],
        "nodes": [
            { "id": "costume_main", "kind": "costume", "name": "Disfraz" },
            { "id": "hitbox_main", "kind": "hitbox", "name": "Hitbox" },
            { "id": "script_main", "kind": "script", "name": "Script", "file": "blocks.json" }
        ]
    });
    fs::write(
        dir.join("object.json"),
        serde_json::to_string_pretty(&obj).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("Error guardando Jugador/object.json: {}", e))?;
    fs::write(dir.join("blocks.json"), "{}\n")
        .map_err(|e| format!("Error guardando Jugador/blocks.json: {}", e))?;
    Ok(())
}

/// Actualiza `settings.stageWidth` y `settings.stageHeight` en `project.rusti.json` preservando el resto.
#[cfg(test)]
pub fn update_project_resolution(project_root: &Path, width: u32, height: u32) -> Result<(u32, u32), String> {
    let manifest_path = project_root.join("project.rusti.json");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("No se pudo leer '{}': {}", manifest_path.display(), e))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("JSON inválido en '{}': {}", manifest_path.display(), e))?;
    let smooth = val.get("settings").and_then(|s| s.get("smoothTextures")).and_then(Value::as_bool).unwrap_or(true);
    let (w, h, _) = update_project_settings(project_root, width, height, smooth)?;
    Ok((w, h))
}

/// Actualiza `stageWidth`, `stageHeight` y `smoothTextures` en `project.rusti.json` preservando el resto.
#[cfg(test)]
pub fn update_project_settings(
    project_root: &Path, width: u32, height: u32, smooth_textures: bool,
) -> Result<(u32, u32, bool), String> {
    let manifest_path = project_root.join("project.rusti.json");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("No se pudo leer '{}': {}", manifest_path.display(), e))?;
    let mut val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("JSON inválido en '{}': {}", manifest_path.display(), e))?;
    let (w, h) = clamp_resolution(width, height);
    let root = val.as_object_mut().ok_or_else(|| "project.rusti.json debe ser un objeto".to_string())?;
    let settings = root.entry("settings".to_string()).or_insert_with(|| json!({ "fpsMode": "delta_time", "targetFps": 60 }));
    let smap = settings.as_object_mut().ok_or_else(|| "settings debe ser un objeto".to_string())?;
    smap.insert("stageWidth".to_string(), json!(w));
    smap.insert("stageHeight".to_string(), json!(h));
    smap.insert("smoothTextures".to_string(), json!(smooth_textures));
    fs::write(&manifest_path, serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Error guardando '{}': {}", manifest_path.display(), e))?;
    Ok((w, h, smooth_textures))
}

/// Persists all editable `ProjectSettings` fields in `project.rusti.json` while preserving unknown keys.
pub fn update_project_settings_full(
    project_root: &Path,
    next: &rusti_player::project_types::ProjectSettings,
) -> Result<(), String> {
    let manifest_path = project_root.join("project.rusti.json");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("No se pudo leer '{}': {}", manifest_path.display(), e))?;
    let mut val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("JSON inválido en '{}': {}", manifest_path.display(), e))?;
    let (w, h) = clamp_resolution(next.stage_width, next.stage_height);
    let target_fps = if next.target_fps == 0 { 0 } else { next.target_fps.clamp(10, 240) };
    let render_scale = if next.render_scale.is_finite() { next.render_scale.clamp(0.25, 1.0) } else { 1.0 };
    let aa_strength = if next.antialiasing_strength.is_finite() { next.antialiasing_strength.clamp(0.0, 1.0) } else { 1.0 };
    let root = val.as_object_mut().ok_or_else(|| "project.rusti.json debe ser un objeto".to_string())?;
    let settings = root.entry("settings".to_string()).or_insert_with(|| json!({}));
    let smap = settings.as_object_mut().ok_or_else(|| "settings debe ser un objeto".to_string())?;
    smap.insert("fpsMode".to_string(), json!(next.fps_mode));
    smap.insert("targetFps".to_string(), json!(target_fps));
    smap.insert("stageWidth".to_string(), json!(w));
    smap.insert("stageHeight".to_string(), json!(h));
    smap.insert("smoothTextures".to_string(), json!(next.smooth_textures));
    smap.insert("vsync".to_string(), json!(next.vsync));
    smap.insert("renderScale".to_string(), json!(render_scale));
    smap.insert("antialiasingStrength".to_string(), json!(aa_strength));
    smap.insert("fullscreen".to_string(), json!(next.fullscreen));
    fs::write(&manifest_path, serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Error guardando '{}': {}", manifest_path.display(), e))?;
    Ok(())
}

/// Persists active extension IDs in `project.rusti.json["extensions"]`.
pub fn update_project_extensions(project_root: &Path, extensions: &[String]) -> Result<(), String> {
    let manifest_path = project_root.join("project.rusti.json");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("No se pudo leer '{}': {}", manifest_path.display(), e))?;
    let mut val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("JSON inválido en '{}': {}", manifest_path.display(), e))?;
    let root = val.as_object_mut().ok_or_else(|| "project.rusti.json debe ser un objeto".to_string())?;
    root.insert("extensions".to_string(), json!(extensions));
    fs::write(&manifest_path, serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Error guardando '{}': {}", manifest_path.display(), e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusti_player::{RustiEngine, RustiProject};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_parent(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("rusti_new_proj_{}_{}", tag, nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn creates_vertical_project_persists_resolution_and_loads_cleanly() {
        let parent = temp_parent("vertical");
        let created = create_new_project(&parent, "JuegoVertical", 480, 800, true).unwrap();
        let manifest_raw = fs::read_to_string(created.join("project.rusti.json")).unwrap();
        let manifest: Value = serde_json::from_str(&manifest_raw).unwrap();
        assert_eq!(manifest["format"], "rusti-project");
        assert_eq!(manifest["settings"]["stageWidth"], 480);
        assert_eq!(manifest["settings"]["stageHeight"], 800);

        let proj = RustiProject::load_from_folder(&created).unwrap();
        assert_eq!(proj.settings.stage_width, 480);
        assert_eq!(proj.settings.stage_height, 800);
        assert_eq!(proj.objects.len(), 2);

        let eng = RustiEngine::from_project(proj);
        assert_eq!(eng.stage_w, 480.0);
        assert_eq!(eng.stage_h, 800.0);

        let (nw, nh) = update_project_resolution(&created, 1280, 720).unwrap();
        assert_eq!((nw, nh), (1280, 720));
        let reloaded = RustiProject::load_from_folder(&created).unwrap();
        assert_eq!(reloaded.settings.stage_width, 1280);
        assert_eq!(reloaded.settings.stage_height, 720);
        assert_eq!(reloaded.settings.fps_mode, "delta_time");
        assert_eq!(reloaded.settings.target_fps, 60);

        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn legacy_projects_without_stage_resolution_keep_default_480x360() {
        let parent = temp_parent("legacy");
        let legacy = parent.join("old");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(
            legacy.join("project.rusti.json"),
            r#"{"format":"rusti-project","name":"Old","objectsOrder":[],"settings":{"fpsMode":"delta_time","targetFps":60}}"#,
        )
        .unwrap();
        let proj = RustiProject::load_from_folder(&legacy).unwrap();
        assert_eq!(proj.settings.stage_width, 480);
        assert_eq!(proj.settings.stage_height, 360);
        let eng = RustiEngine::from_project(proj);
        assert_eq!((eng.stage_w, eng.stage_h), (480.0, 360.0));

        let no_settings = parent.join("no_settings");
        fs::create_dir_all(&no_settings).unwrap();
        fs::write(
            no_settings.join("project.rusti.json"),
            r#"{"format":"rusti-project","name":"VeryOld","objectsOrder":[]}"#,
        )
        .unwrap();
        let proj2 = RustiProject::load_from_folder(&no_settings).unwrap();
        assert_eq!((proj2.settings.stage_width, proj2.settings.stage_height), (480, 360));
        let eng2 = RustiEngine::from_project(proj2);
        assert_eq!((eng2.stage_w, eng2.stage_h), (480.0, 360.0));

        let _ = fs::remove_dir_all(&parent);
    }
}
