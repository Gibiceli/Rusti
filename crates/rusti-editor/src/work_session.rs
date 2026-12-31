use crate::object_io::{read_manifest, write_manifest};
use crate::project_create::create_new_project_full;
use crate::unsaved_session::write_untitled_project_in_dir;
use serde_json::json;
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static WORK_SEQ: AtomicU64 = AtomicU64::new(1);

/// Spec returned by `NewProjectModal` so nothing is created until unsaved changes are confirmed.
#[derive(Debug, Clone)]
pub struct NewProjectSpec {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub smooth_textures: bool,
    pub create_initial_object: bool,
    pub debug_mode: bool,
}

/// Isolated temporary working folder (`work_dir`) decoupled from the user's real `saved_path`.
#[derive(Debug)]
pub struct WorkSession {
    pub work_dir: PathBuf,
    pub saved_path: Option<PathBuf>,
}

pub fn allocate_work_dir() -> PathBuf {
    let seq = WORK_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("rusti_work_{}_{}", std::process::id(), seq))
}

/// Returns true for `.git`, any hidden dot-file/dot-folder, and generated workspace directories.
pub fn should_skip_entry(name: &str, is_dir: bool) -> bool {
    if name.starts_with('.') {
        return true;
    }
    is_dir && matches!(name.to_ascii_lowercase().as_str(), "exports" | "target" | "node_modules")
}

/// Synchronizes `src` -> `dst` exactly for non-ignored entries (copying updates and removing deletions).
/// Existing `.git`, hidden entries, `exports`, `target`, and `node_modules` inside `dst` are never deleted.
pub fn sync_dir_exact(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Err(format!("La carpeta '{}' no existe", src.display()));
    }
    fs::create_dir_all(dst).map_err(|e| format!("Error creando '{}': {}", dst.display(), e))?;
    let canon_dst = fs::canonicalize(dst).ok();
    let mut kept: HashSet<OsString> = HashSet::new();

    for entry in fs::read_dir(src).map_err(|e| format!("Error leyendo '{}': {}", src.display(), e))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let is_dir = path.is_dir();
        if should_skip_entry(&name_str, is_dir) {
            continue;
        }
        if is_dir {
            if let (Some(cd), Ok(cp)) = (&canon_dst, fs::canonicalize(&path)) {
                if cp == *cd || cd.starts_with(&cp) {
                    continue;
                }
            }
            kept.insert(name.clone());
            sync_dir_exact(&path, &dst.join(&name))?;
        } else if path.is_file() {
            kept.insert(name.clone());
            fs::copy(&path, dst.join(&name))
                .map_err(|e| format!("Error copiando '{}': {}", path.display(), e))?;
        }
    }

    for entry in fs::read_dir(dst).map_err(|e| format!("Error leyendo '{}': {}", dst.display(), e))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let is_dir = path.is_dir();
        if should_skip_entry(&name_str, is_dir) || kept.contains(&name) {
            continue;
        }
        if is_dir {
            fs::remove_dir_all(&path)
                .map_err(|e| format!("Error eliminando carpeta obsoleta '{}': {}", path.display(), e))?;
        } else {
            fs::remove_file(&path)
                .map_err(|e| format!("Error eliminando archivo obsoleto '{}': {}", path.display(), e))?;
        }
    }
    Ok(())
}

impl WorkSession {
    pub fn new_untitled() -> Result<Self, String> {
        let work_dir = allocate_work_dir();
        write_untitled_project_in_dir(&work_dir)?;
        Ok(Self { work_dir, saved_path: None })
    }

    pub fn new_from_spec(spec: &NewProjectSpec) -> Result<Self, String> {
        let work_dir = allocate_work_dir();
        let stage_parent = allocate_work_dir();
        let res: Result<(), String> = (|| {
            let created = create_new_project_full(
                &stage_parent,
                &spec.name,
                spec.width,
                spec.height,
                spec.create_initial_object,
                spec.smooth_textures,
                spec.debug_mode,
            )?;
            sync_dir_exact(&created, &work_dir)?;
            Ok(())
        })();
        let _ = fs::remove_dir_all(&stage_parent);
        res?;
        Ok(Self { work_dir, saved_path: None })
    }

    pub fn open_saved(saved_dir: &Path) -> Result<Self, String> {
        let work_dir = allocate_work_dir();
        if work_dir.exists() {
            let _ = fs::remove_dir_all(&work_dir);
        }
        sync_dir_exact(saved_dir, &work_dir)?;
        Ok(Self { work_dir, saved_path: Some(saved_dir.to_path_buf()) })
    }

    pub fn is_unsaved_location(&self) -> bool {
        self.saved_path.is_none()
    }

    #[allow(dead_code)]
    pub fn reload_from_saved(&self) -> Result<(), String> {
        let Some(ref saved) = self.saved_path else { return Ok(()) };
        sync_dir_exact(saved, &self.work_dir)
    }

    pub fn save_to_current(&self) -> Result<(), String> {
        let saved = self
            .saved_path
            .as_ref()
            .ok_or_else(|| "Sin ruta guardada; usa Guardar como...".to_string())?;
        if !saved.is_dir() {
            return Err(format!("La carpeta de destino '{}' no existe o no es accesible", saved.display()));
        }
        sync_dir_exact(&self.work_dir, saved)
    }

    pub fn save_as(&mut self, dest_dir: &Path) -> Result<String, String> {
        if dest_dir == self.work_dir {
            return Err("Elige una carpeta distinta al directorio temporal de trabajo".to_string());
        }
        let display_name = dest_dir
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("ProyectoRusti")
            .to_string();
        let mut manifest = read_manifest(&self.work_dir)?;
        if let Some(map) = manifest.as_object_mut() {
            map.insert("name".to_string(), json!(display_name));
        }
        // Sync destination FIRST so a failed/read-only `dest_dir` never mutates `work_dir/project.rusti.json`.
        sync_dir_exact(&self.work_dir, dest_dir)?;
        write_manifest(dest_dir, &manifest)?;
        let _ = write_manifest(&self.work_dir, &manifest);
        self.saved_path = Some(dest_dir.to_path_buf());
        Ok(display_name)
    }

    pub fn replace_with(&mut self, next: WorkSession) {
        let old = std::mem::replace(&mut self.work_dir, next.work_dir);
        self.saved_path = next.saved_path;
        if old != self.work_dir && old.exists() {
            let _ = fs::remove_dir_all(old);
        }
    }

    pub fn cleanup(&mut self) {
        if self.work_dir.exists() {
            let _ = fs::remove_dir_all(&self.work_dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes_io;
    use rusti_player::{NodeKind, RustiProject};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_saved_fixture(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("rusti_ws_saved_{}_{}", tag, nanos));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".git/objects")).unwrap();
        fs::write(dir.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::create_dir_all(dir.join("objects/Hero/costumes")).unwrap();
        fs::write(
            dir.join("project.rusti.json"),
            r#"{"format":"rusti-project","name":"Original","objectsOrder":["Hero"],"settings":{"stageWidth":1280,"stageHeight":720}}"#,
        ).unwrap();
        fs::write(
            dir.join("objects/Hero/object.json"),
            r#"{"name":"Hero","isStage":false,"x":10,"y":20,"costumes":[{"name":"c1","dataFormat":"svg","file":"costumes/c1.svg","rotationCenterX":16,"rotationCenterY":16}],"nodes":[{"id":"script_main","kind":"script","name":"Script","file":"blocks.json"}]}"#,
        ).unwrap();
        fs::write(dir.join("objects/Hero/blocks.json"), "{}").unwrap();
        fs::write(dir.join("objects/Hero/costumes/c1.svg"), "<svg/>").unwrap();
        fs::write(dir.join("objects/Hero/costumes/old.svg"), "<svg/>").unwrap();
        dir
    }

    #[test]
    fn work_session_isolates_edits_discard_save_and_save_as() {
        let saved_dir = make_saved_fixture("cycle");
        let orig_obj = fs::read_to_string(saved_dir.join("objects/Hero/object.json")).unwrap();

        // 1. Open saved project -> hidden .git is NOT copied into work_dir.
        let mut ws = WorkSession::open_saved(&saved_dir).unwrap();
        assert_eq!(ws.saved_path.as_deref(), Some(saved_dir.as_path()));
        assert!(!ws.work_dir.join(".git").exists());

        // Modify + add Hitbox node inside work_dir -> saved_dir stays 100% untouched.
        nodes_io::add_node(&ws.work_dir, "Hero", NodeKind::Hitbox).unwrap();
        fs::remove_file(ws.work_dir.join("objects/Hero/costumes/old.svg")).unwrap();
        assert_eq!(fs::read_to_string(saved_dir.join("objects/Hero/object.json")).unwrap(), orig_obj);
        assert!(saved_dir.join("objects/Hero/costumes/old.svg").is_file());

        // 2. Simulate Discard -> work_dir deleted, saved_dir untouched.
        let discarded_dir = ws.work_dir.clone();
        ws.cleanup();
        assert!(!discarded_dir.exists());
        assert_eq!(fs::read_to_string(saved_dir.join("objects/Hero/object.json")).unwrap(), orig_obj);
        assert!(saved_dir.join("objects/Hero/costumes/old.svg").is_file());

        // 3. Reopen, edit & delete stale file, then Save -> saved_dir updated exactly and .git preserved.
        let mut ws2 = WorkSession::open_saved(&saved_dir).unwrap();
        nodes_io::add_node(&ws2.work_dir, "Hero", NodeKind::Hitbox).unwrap();
        fs::remove_file(ws2.work_dir.join("objects/Hero/costumes/old.svg")).unwrap();
        ws2.save_to_current().unwrap();
        let reloaded = RustiProject::load_from_folder(&saved_dir).unwrap();
        assert!(reloaded.objects[0].nodes.iter().any(|n| n.kind == NodeKind::Hitbox));
        assert!(!saved_dir.join("objects/Hero/costumes/old.svg").exists(), "deleted file must be removed on save");
        assert!(saved_dir.join(".git/HEAD").is_file(), ".git must be preserved on save");
        let saved_after_first = fs::read_to_string(saved_dir.join("objects/Hero/object.json")).unwrap();

        // 4. Save As -> creates new destination, updates saved_path, leaves previous saved_dir untouched.
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let new_dir = std::env::temp_dir().join(format!("rusti_ws_saveas_{}", nanos));
        nodes_io::add_node(&ws2.work_dir, "Hero", NodeKind::Script).unwrap();
        let new_name = ws2.save_as(&new_dir).unwrap();
        assert_eq!(ws2.saved_path.as_deref(), Some(new_dir.as_path()));
        let new_proj = RustiProject::load_from_folder(&new_dir).unwrap();
        assert_eq!(new_proj.name, new_name);
        assert!(new_proj.objects[0].nodes.iter().any(|n| n.kind == NodeKind::Script));
        assert_eq!(fs::read_to_string(saved_dir.join("objects/Hero/object.json")).unwrap(), saved_after_first);

        ws2.cleanup();
        let _ = fs::remove_dir_all(&saved_dir);
        let _ = fs::remove_dir_all(&new_dir);
    }
}

