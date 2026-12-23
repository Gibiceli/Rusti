#[cfg(test)]
use crate::exporter_fs::copy_project_dir_filtered;
#[cfg(test)]
use crate::object_io::{read_manifest, write_manifest};
use eframe::egui::{self, Color32, RichText};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum PendingLeaveAction {
    CloseWindow,
    OpenFolder(PathBuf),
    NewProject(crate::work_session::NewProjectSpec),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaveChoice {
    Save,
    Discard,
    Cancel,
}

/// Parsea argumentos CLI sin elegir un proyecto demo por defecto.
pub fn parse_cli_args(args: &[String]) -> (Option<PathBuf>, bool) {
    let mut folder: Option<PathBuf> = None;
    let mut windowed = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                if let Some(v) = args.get(i + 1) {
                    folder = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            "--windowed" => windowed = true,
            other if !other.starts_with("--") => folder = Some(PathBuf::from(other)),
            _ => {}
        }
        i += 1;
    }
    (folder, windowed)
}

#[cfg(test)]
pub fn unsaved_temp_path(pid: u32) -> PathBuf {
    std::env::temp_dir().join(format!("rusti_unsaved_{}", pid))
}

pub fn write_untitled_project_in_dir(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        let _ = fs::remove_dir_all(dir);
    }
    let stage_costumes = dir.join("objects/Stage/costumes");
    fs::create_dir_all(&stage_costumes).map_err(|e| format!("Error creando sesión temporal: {}", e))?;
    fs::create_dir_all(dir.join("sounds")).map_err(|e| format!("Error creando sounds temporal: {}", e))?;
    fs::create_dir_all(dir.join("tilemaps")).map_err(|e| format!("Error creando tilemaps temporal: {}", e))?;

    let (w, h) = (1280u32, 720u32);
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n  <rect width=\"{w}\" height=\"{h}\" fill=\"#1f2925\"/>\n</svg>\n"
    );
    fs::write(stage_costumes.join("backdrop.svg"), svg).map_err(|e| e.to_string())?;
    let stage_obj = json!({
        "name": "Stage", "isStage": true, "folder": "", "spawnOnStart": true, "tags": [],
        "x": 0, "y": 0, "size": 100, "direction": 90, "visible": true, "layerOrder": 0,
        "currentCostume": 0, "rotationStyle": "all around", "variables": {},
        "hitbox": { "shape": "none", "width": w, "height": h, "radius": 32, "offsetX": 0, "offsetY": 0, "isTrigger": false, "debugVisible": false },
        "costumes": [{ "name": "fondo1", "dataFormat": "svg", "file": "costumes/backdrop.svg", "rotationCenterX": w / 2, "rotationCenterY": h / 2 }],
        "sounds": []
    });
    fs::write(dir.join("objects/Stage/object.json"), serde_json::to_string_pretty(&stage_obj).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    fs::write(dir.join("objects/Stage/blocks.json"), "{}\n").map_err(|e| e.to_string())?;
    let manifest = json!({
        "format": "rusti-project", "formatVersion": 1, "name": "Sin título",
        "extensions": [], "foldersOrder": [], "monitors": [], "objectsOrder": ["Stage"],
        "sounds": [],
        "settings": { "fpsMode": "delta_time", "targetFps": 60, "stageWidth": w, "stageHeight": h }
    });
    fs::write(dir.join("project.rusti.json"), serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Crea un proyecto temporal limpio ("Sin título") dentro de `TEMP`/`TMP`.
#[cfg(test)]
pub fn create_unsaved_temp_project(pid: u32) -> Result<PathBuf, String> {
    let dir = unsaved_temp_path(pid);
    write_untitled_project_in_dir(&dir)?;
    Ok(dir)
}

/// Copia la sesión temporal a `dest_dir`, actualiza `name` al nombre de carpeta y elimina el temporal.
#[cfg(test)]
pub fn save_unsaved_project_to(temp_dir: &Path, dest_dir: &Path) -> Result<String, String> {
    if temp_dir == dest_dir {
        return Err("Elige una carpeta distinta al directorio temporal".to_string());
    }
    copy_project_dir_filtered(temp_dir, dest_dir)?;
    let display_name = dest_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("ProyectoRusti")
        .to_string();
    let mut manifest = read_manifest(dest_dir)?;
    if let Some(map) = manifest.as_object_mut() {
        map.insert("name".to_string(), json!(display_name));
    }
    write_manifest(dest_dir, &manifest)?;
    cleanup_temp_project(temp_dir);
    Ok(display_name)
}

#[cfg(test)]
pub fn cleanup_temp_project(temp_dir: &Path) {
    if temp_dir.exists() {
        let _ = fs::remove_dir_all(temp_dir);
    }
}

pub fn show_unsaved_leave_modal(ctx: &egui::Context, pending: &Option<PendingLeaveAction>) -> Option<LeaveChoice> {
    if pending.is_none() {
        return None;
    }
    let mut choice = None;
    egui::Window::new("Cambios sin guardar")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.label("Tienes cambios sin guardar. ¿Qué deseas hacer?");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Guardar").strong()).clicked() { choice = Some(LeaveChoice::Save); }
                if ui.button(RichText::new("Descartar cambios").color(Color32::from_rgb(235, 105, 105))).clicked() {
                    choice = Some(LeaveChoice::Discard);
                }
                if ui.button("Cancelar").clicked() { choice = Some(LeaveChoice::Cancel); }
            });
        });
    choice
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusti_player::RustiProject;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn cli_without_path_never_selects_demo_project() {
        let (p, win) = parse_cli_args(&[]);
        assert!(p.is_none());
        assert!(!win);

        let (p2, win2) = parse_cli_args(&["--windowed".into()]);
        assert!(p2.is_none());
        assert!(win2);

        let (p3, _) = parse_cli_args(&["mi_juego".into()]);
        assert_eq!(p3, Some(PathBuf::from("mi_juego")));
    }

    #[test]
    fn unsaved_session_creates_saves_and_cleans_temp_dir() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let fake_pid = (nanos % 900_000_000) as u32 + 100_000;
        let temp = create_unsaved_temp_project(fake_pid).unwrap();
        assert!(temp.join("project.rusti.json").is_file());
        let loaded = RustiProject::load_from_folder(&temp).unwrap();
        assert_eq!(loaded.name, "Sin título");
        assert_eq!(loaded.objects.len(), 1);
        assert!(loaded.objects[0].is_stage);

        let dest = std::env::temp_dir().join(format!("rusti_saved_dest_{}", nanos));
        let saved_name = save_unsaved_project_to(&temp, &dest).unwrap();
        assert!(!temp.exists(), "temp dir must be removed after saving");
        let reloaded = RustiProject::load_from_folder(&dest).unwrap();
        assert_eq!(reloaded.name, saved_name);

        cleanup_temp_project(&dest);
        assert!(!dest.exists());
    }
}

