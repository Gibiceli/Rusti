use crate::project_io::compute_folder_signature;
use crate::sound_convert::import_audio_file;
use crate::sound_editor::SoundEditorEvent;
use crate::sound_io;
use crate::sound_tree::SoundTreeAction;
use crate::RustiEditorApp;
use eframe::egui::Ui;
use rusti_player::sounds::SoundAsset;
use rusti_player::NodeKind;

impl RustiEditorApp {
    pub fn handle_sound_tree_action(&mut self, act: SoundTreeAction) {
        match act {
            SoundTreeAction::SelectSound(key) => {
                self.selected_sound_key = Some(key);
                self.selected_node_id = None;
                self.sync_active_script(false);
            }
            SoundTreeAction::CreateGlobalSound => {
                let asset = SoundAsset {
                    key: "sonido".to_string(),
                    file: String::new(),
                    folder: "sfx".to_string(),
                    volume: 1.0,
                    pitch: 1.0,
                    looping: false,
                    object: None,
                };
                match sound_io::add_sound_asset(&self.project_path, asset) {
                    Ok(created) => {
                        self.selected_sound_key = Some(created.key.clone());
                        self.selected_node_id = None;
                        let p = self.project_path.clone();
                        self.load_folder(p, &format!("Sonido creado: {}", created.key));
                    }
                    Err(e) => self.status = e,
                }
            }
            SoundTreeAction::ImportGlobalSound => {
                if let Some(src) = rfd::FileDialog::new()
                    .set_title("Importar audio (.wav, .ogg, .mp3)")
                    .add_filter("Audio", &["wav", "ogg", "mp3"])
                    .pick_file()
                {
                    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("sonido");
                    match import_audio_file(&self.project_path, &src, "sfx", Some(stem), false) {
                        Ok(imp) => {
                            let asset = SoundAsset {
                                key: stem.to_string(),
                                file: imp.rel_file,
                                folder: "sfx".to_string(),
                                volume: 1.0,
                                pitch: 1.0,
                                looping: false,
                                object: None,
                            };
                            match sound_io::add_sound_asset(&self.project_path, asset) {
                                Ok(created) => {
                                    self.selected_sound_key = Some(created.key.clone());
                                    self.selected_node_id = None;
                                    let p = self.project_path.clone();
                                    let msg = match imp.warning {
                                        Some(w) => format!("Importado '{}'. ⚠ {}", created.key, w),
                                        None => format!("Importado '{}'", created.key),
                                    };
                                    self.load_folder(p, &msg);
                                }
                                Err(e) => self.status = e,
                            }
                        }
                        Err(e) => self.status = e,
                    }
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
            .unwrap_or_else(|| SoundAsset {
                key: key.clone(),
                file: String::new(),
                folder: "sfx".to_string(),
                volume: 1.0,
                pitch: 1.0,
                looping: false,
                object: owner.clone(),
            });

        let sounds_snap = self.viewport.engine.project.sounds.clone();
        let objects_snap = self.viewport.engine.project.objects.clone();
        let evt = self.sound_editor.show(
            ui,
            &self.project_path,
            &asset,
            owner.as_deref(),
            &sounds_snap,
            &objects_snap,
        );
        if let Some(ev) = evt {
            match ev {
                SoundEditorEvent::Saved { old_key, new_key, status } => {
                    if self.selected_sound_key.as_deref().is_some_and(|k| k.eq_ignore_ascii_case(&old_key)) {
                        self.selected_sound_key = Some(new_key);
                    }
                    self.last_sig = compute_folder_signature(&self.project_path);
                    let p = self.project_path.clone();
                    self.load_folder(p, &status);
                }
                SoundEditorEvent::Deleted { key: del_key, status } => {
                    if self.selected_sound_key.as_deref().is_some_and(|k| k.eq_ignore_ascii_case(&del_key)) {
                        self.selected_sound_key = None;
                    }
                    self.last_sig = compute_folder_signature(&self.project_path);
                    let p = self.project_path.clone();
                    self.load_folder(p, &status);
                }
            }
        }
        true
    }
}

