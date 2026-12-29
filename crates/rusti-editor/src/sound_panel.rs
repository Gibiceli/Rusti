use crate::sound_editor::SoundEditorEvent;
use crate::sound_io;
use crate::sound_tree::SoundTreeAction;
use crate::RustiEditorApp;
use eframe::egui::{Context, Ui};
use rusti_player::sounds::SoundAsset;
use rusti_player::NodeKind;
use std::time::Duration;

impl RustiEditorApp {
    /// Sondea en cada frame si terminó una importación global asíncrona lanzada desde el panel izquierdo.
    pub fn poll_global_sound_import(&mut self, ctx: &Context) {
        if let Some((_, _, true)) = self.sound_editor.workers.active_import_info() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        let Some(job) = self.sound_editor.workers.poll_import_global() else { return };
        match job.res {
            Ok(imp) => {
                let mut asset = SoundAsset::new_empty(
                    if job.stem.is_empty() { "sonido".to_string() } else { job.stem },
                    "sfx".to_string(),
                    None,
                );
                asset.file = imp.rel_file.clone();
                asset.duration_secs = imp.duration_secs;
                if imp.duration_secs.is_some_and(|d| d >= rusti_player::sounds::AUTO_STREAM_DURATION_SECS)
                    || asset.is_mp3()
                    || asset.is_ogg()
                {
                    asset.folder = "musica".to_string();
                }
                match sound_io::add_sound_asset(&self.project_path, asset) {
                    Ok(created) => {
                        self.dirty_state.dirty = true;
                        self.selected_sound_key = Some(created.key.clone());
                        self.selected_node_id = None;
                        let p = self.project_path.clone();
                        let msg = match imp.warning {
                            Some(w) => format!("Importado '{}' (sin guardar). [!] {}", created.key, w),
                            None => format!("Importado '{}' (sin guardar)", created.key),
                        };
                        self.load_folder(p, &msg);
                    }
                    Err(e) => self.status = e,
                }
            }
            Err(e) => self.status = e,
        }
    }

    pub fn handle_sound_tree_action(&mut self, act: SoundTreeAction) {
        match act {
            SoundTreeAction::SelectSound(key) => {
                self.selected_sound_key = Some(key);
                self.selected_node_id = None;
                self.sync_active_script(false);
            }
            SoundTreeAction::CreateGlobalSound => {
                if let Err(e) = self.flush_memory_to_work_dir() { self.status = e; return; }
                let asset = SoundAsset::new_empty("sonido".to_string(), "sfx".to_string(), None);
                match sound_io::add_sound_asset(&self.project_path, asset) {
                    Ok(created) => {
                        self.dirty_state.dirty = true;
                        self.selected_sound_key = Some(created.key.clone());
                        self.selected_node_id = None;
                        let p = self.project_path.clone();
                        self.load_folder(p, &format!("Sonido creado: {} (sin guardar)", created.key));
                    }
                    Err(e) => self.status = e,
                }
            }
            SoundTreeAction::ImportGlobalSound => {
                if self.sound_editor.workers.is_importing() {
                    self.status = "Ya hay un archivo de audio importándose...".to_string();
                    return;
                }
                if let Some(src) = rfd::FileDialog::new()
                    .set_title("Importar audio (.wav, .ogg, .mp3)")
                    .add_filter("Audio", &["wav", "ogg", "mp3"])
                    .pick_file()
                {
                    if let Err(e) = self.flush_memory_to_work_dir() { self.status = e; return; }
                    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("sonido").to_string();
                    let label = src.file_name().and_then(|n| n.to_str()).unwrap_or("audio").to_string();
                    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                    let subfolder = if ext == "mp3" || ext == "ogg" { "musica" } else { "sfx" }.to_string();
                    self.status = format!("Cargando archivo: {}...", label);
                    self.sound_editor.workers.start_import(
                        self.project_path.clone(),
                        src,
                        subfolder,
                        stem,
                        false,
                        false,
                        true,
                    );
                }
            }
        }
    }

    pub fn try_show_sound_editor(&mut self, ui: &mut Ui) -> bool {
        let selected_node = self.current_selected_node();
        let (key, owner) = if let Some(n) = selected_node.as_ref().filter(|n| n.kind == NodeKind::Sound) {
            let obj = self.viewport.engine.project.objects.get(self.selected_idx).map(|o| o.name.clone());
            (n.sound_key().to_string(), obj)
        } else if let Some(gk) = self.selected_sound_key.clone() {
            let owner = self
                .viewport
                .engine
                .project
                .sounds
                .iter()
                .find(|s| s.key.eq_ignore_ascii_case(&gk))
                .and_then(|s| s.object.clone());
            (gk, owner)
        } else {
            return false;
        };

        let asset = self
            .viewport
            .engine
            .project
            .sounds
            .iter()
            .find(|s| s.key.eq_ignore_ascii_case(&key))
            .cloned()
            .unwrap_or_else(|| SoundAsset::new_empty(key.clone(), "sfx".to_string(), owner.clone()));

        if !self.dirty_state.dirty_objects.is_empty()
            || !self.dirty_state.dirty_scripts.is_empty()
            || self.dirty_state.dirty_settings.is_some()
        {
            if let Err(e) = self.flush_memory_to_work_dir() {
                self.status = e;
            }
        }
        let objects_snap = self.viewport.engine.project.objects.clone();
        let evt = self.sound_editor.show(
            ui,
            &self.project_path,
            &asset,
            owner.as_deref(),
            &objects_snap,
        );
        if let Some(ev) = evt {
            match ev {
                SoundEditorEvent::Saved { old_key, new_key, status } => {
                    self.dirty_state.dirty = true;
                    if self.selected_sound_key.as_deref().is_some_and(|k| k.eq_ignore_ascii_case(&old_key)) {
                        self.selected_sound_key = Some(new_key);
                    }
                    let p = self.project_path.clone();
                    self.load_folder(p, &format!("{} (sin guardar)", status));
                }
                SoundEditorEvent::Deleted { key: del_key, status } => {
                    self.dirty_state.dirty = true;
                    if self.selected_sound_key.as_deref().is_some_and(|k| k.eq_ignore_ascii_case(&del_key)) {
                        self.selected_sound_key = None;
                    }
                    let p = self.project_path.clone();
                    self.load_folder(p, &format!("{} (sin guardar)", status));
                }
            }
        }
        true
    }
}
