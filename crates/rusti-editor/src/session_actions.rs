use crate::project_io::compute_folder_signature;
use crate::theme::{apply_theme, ACCENT_PLAY, ACCENT_SAGE, ACCENT_STOP};
use crate::unsaved_session::{show_unsaved_leave_modal, LeaveChoice, PendingLeaveAction};
use crate::work_session::WorkSession;
use crate::{RustiEditorApp, RUSTI_EDITOR_VERSION};
use eframe::egui::{self, Color32, RichText, Rounding};

impl RustiEditorApp {
    pub fn is_dirty_any(&self) -> bool {
        self.dirty_state.dirty
    }

    pub fn window_title_text(&self) -> String {
        let name = if self.work_session.is_unsaved_location() { "Sin título" } else { self.viewport.engine.project.name.as_str() };
        format!("Rusti — {}{} {} (OpenGL Glow)", name, if self.dirty_state.dirty { "*" } else { "" }, RUSTI_EDITOR_VERSION)
    }
    pub(crate) fn flush_memory_to_work_dir(&mut self) -> Result<(), String> {
        self.dirty_state.flush_to_dir_and_keep_dirty(&self.project_path, &mut self.viewport.engine.project.objects)?;
        self.flush_all_rooms_to_work_dir()
    }

    pub fn save_project_interactive(&mut self, ctx: &egui::Context) -> bool {
        self.flush_active_draw_and_reload(Some(ctx));
        if self.work_session.saved_path.is_none() {
            return self.save_project_as_interactive(ctx);
        }
        if !self.dirty_state.dirty {
            self.status = "Sin cambios pendientes por guardar".to_string();
            return true;
        }
        if let Err(e) = self.flush_memory_to_work_dir() {
            self.status = e;
            return false;
        }
        match self.work_session.save_to_current() {
            Ok(()) => {
                if let Some(ref s) = self.work_session.saved_path {
                    let _ = crate::project_compat::stamp_rusti_version_in_manifest(s, RUSTI_EDITOR_VERSION);
                    let _ = crate::sprite_rml_io::cleanup_orphan_rml_frames(s, &self.viewport.engine.project.objects);
                    self.prefs.record_recent(s, &self.viewport.engine.project.name, RUSTI_EDITOR_VERSION);
                    let _ = crate::editor_prefs::save_prefs(&self.prefs);
                }
                self.dirty_state.clear_and_cleanup();
                self.viewport.sync_all_previews_when_stopped();
                if let Some(ref s) = self.work_session.saved_path {
                    self.last_sig = compute_folder_signature(s);
                }
                self.reload_mcp_baseline_after_save();
                self.status = "Proyecto guardado en disco".to_string();
                self.sync_window_title_if_changed(ctx);
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    pub fn save_project_as_interactive(&mut self, ctx: &egui::Context) -> bool {
        self.flush_active_draw_and_reload(Some(ctx));
        let Some(target) = rfd::FileDialog::new()
            .set_title("Guardar proyecto como (elige carpeta destino)")
            .pick_folder()
        else {
            return false;
        };
        if let Err(e) = self.flush_memory_to_work_dir() {
            self.status = e;
            return false;
        }
        match self.work_session.save_as(&target) {
            Ok(name) => {
                let _ = crate::project_compat::stamp_rusti_version_in_manifest(&target, RUSTI_EDITOR_VERSION);
                let _ = crate::sprite_rml_io::cleanup_orphan_rml_frames(&target, &self.viewport.engine.project.objects);
                self.dirty_state.clear_and_cleanup();
                self.viewport.engine.project.name = name.clone();
                self.viewport.sync_all_previews_when_stopped();
                self.last_sig = compute_folder_signature(&target);
                self.prefs.record_recent(&target, &name, RUSTI_EDITOR_VERSION);
                let _ = crate::editor_prefs::save_prefs(&self.prefs);
                self.reload_mcp_baseline_after_save();
                self.status = format!("Guardado como: {}", name);
                self.sync_window_title_if_changed(ctx);
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    pub fn request_leave_action(&mut self, ctx: &egui::Context, action: PendingLeaveAction) {
        if self.is_dirty_any() {
            self.pending_leave = Some(action);
        } else {
            self.execute_leave_action(ctx, action);
        }
    }

    fn execute_leave_action(&mut self, ctx: &egui::Context, action: PendingLeaveAction) {
        match action {
            PendingLeaveAction::CloseWindow => {
                self.dirty_state.clear_and_cleanup();
                self.work_session.cleanup();
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            PendingLeaveAction::OpenFolder(dir) => {
                let check = crate::project_compat::inspect_project_version(&dir, RUSTI_EDITOR_VERSION);
                let (name, _) = crate::project_compat::read_project_manifest_info(&dir);
                if !matches!(check, crate::project_compat::VersionCheck::Current) {
                    self.old_version_modal.pending = Some(crate::project_modals_extra::PendingOldVersion { path: dir, name, check });
                } else {
                    self.project_loader.start_open(dir, name, false, None, RUSTI_EDITOR_VERSION.into());
                }
            }
            PendingLeaveAction::NewProject(spec) => match WorkSession::new_from_spec(&spec) {
                Ok(next) => {
                    self.dirty_state.clear_and_cleanup();
                    self.work_session.replace_with(next);
                    let wp = self.work_session.work_dir.clone();
                    self.load_folder(wp, "Nuevo proyecto temporal (sin guardar)");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title_text()));
                }
                Err(e) => self.status = e,
            },
        }
    }

    pub fn intercept_close_request(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.is_dirty_any() && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending_leave = Some(PendingLeaveAction::CloseWindow);
        }
    }

    pub fn show_unsaved_leave_modal_if_pending(&mut self, ctx: &egui::Context) {
        if let Some(choice) = show_unsaved_leave_modal(ctx, &self.pending_leave) {
            let pending = self.pending_leave.take();
            match (choice, pending) {
                (LeaveChoice::Cancel, _) => {}
                (LeaveChoice::Discard, Some(act)) => self.execute_leave_action(ctx, act),
                (LeaveChoice::Save, Some(act)) => {
                    if self.save_project_interactive(ctx) {
                        self.execute_leave_action(ctx, act);
                    } else {
                        self.pending_leave = Some(act);
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn poll_autosave(&mut self) {
        if let Some(msg) = self.autosave.poll() { self.status = msg; }
        if self.autosave.is_due(self.prefs.autosave_enabled, self.prefs.autosave_interval_secs, self.dirty_state.dirty)
            && self.flush_memory_to_work_dir().is_ok()
        {
            let eff = self.prefs.effective_autosave_dir(self.work_session.saved_path.as_deref(), &self.viewport.engine.project.name);
            self.autosave.spawn_snapshot(self.work_session.work_dir.clone(), eff, self.prefs.autosave_max_count);
        }
    }

    pub(crate) fn poll_loader(&mut self, ctx: &egui::Context) {
        let Some(res) = self.project_loader.poll(ctx) else { return };
        match res {
            Ok(bundle) => {
                self.history.clear_all(); self.pending_edits.clear(); self.script_cameras.clear();
                self.active_script_cam_key = None; self.dirty_state.clear_and_cleanup();
                self.sprite_studio.tex_cache.clear(); self.tree_thumbs.clear();
                self.room_editor.close(); self.room_editor.tex_cache.clear(); self.mcp_sync.clear_backup();
                self.work_session.replace_with(bundle.work_session);
                self.project_path = self.work_session.work_dir.clone();
                self.object_tree.folders_order = bundle.folders_order;
                self.selected_idx = bundle.project.objects.iter().position(|o| !o.is_stage).unwrap_or(0);
                self.selected_node_id = None;
                if let Some(ref sp) = self.work_session.saved_path {
                    let (nm, ver) = crate::project_compat::read_project_manifest_info(sp);
                    self.prefs.record_recent(sp, &nm, ver.as_deref().unwrap_or("legacy"));
                    let _ = crate::editor_prefs::save_prefs(&self.prefs);
                    self.last_sig = compute_folder_signature(sp);
                }
                let eff = self.prefs.effective_autosave_dir(self.work_session.saved_path.as_deref(), &bundle.project.name);
                self.autosave.last_dir_checked = None; self.autosave.refresh_count(&eff);
                self.mcp_sync.reset_from_saved(self.work_session.saved_path.as_deref());
                self.sound_editor.reset_project(&self.project_path, &bundle.project.sounds);
                self.viewport.reload_project(bundle.project); self.refresh_fonts_cache();
                self.sync_active_script(true); self.status = bundle.notice;
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title_text()));
            }
            Err(e) => self.status = format!("Error abriendo proyecto: {}", e),
        }
    }

    pub(crate) fn poll_extra_modals(&mut self, ctx: &egui::Context) {
        use crate::project_modals_extra::{AutoSaveModalResult, OldVersionChoice, RecentAction};
        if let Some(act) = self.recent_modal.show(ctx, &self.prefs) {
            match act {
                RecentAction::Open(dir) => self.request_leave_action(ctx, PendingLeaveAction::OpenFolder(dir)),
                RecentAction::BrowseFolder => {
                    if let Some(dir) = crate::project_io::pick_rusti_folder() {
                        self.request_leave_action(ctx, PendingLeaveAction::OpenFolder(dir));
                    }
                }
                RecentAction::Remove(p) => { self.prefs.remove_recent(&p); let _ = crate::editor_prefs::save_prefs(&self.prefs); }
                RecentAction::PruneMissing => {
                    let n = self.prefs.prune_missing();
                    let _ = crate::editor_prefs::save_prefs(&self.prefs);
                    self.status = format!("Limpiadas {} entrada/s inexistente/s", n);
                }
            }
        }
        if let Some((path, name, choice)) = self.old_version_modal.show(ctx) {
            match choice {
                OldVersionChoice::Cancel => self.status = "Apertura cancelada".into(),
                OldVersionChoice::OpenAnyway => self.project_loader.start_open(path, name, false, None, RUSTI_EDITOR_VERSION.into()),
                OldVersionChoice::RepairAndOpen => {
                    let broot = self.prefs.effective_autosave_dir(Some(&path), &name);
                    self.project_loader.start_open(path, name, true, Some(broot), RUSTI_EDITOR_VERSION.into());
                }
            }
        }
        let eff = self.prefs.effective_autosave_dir(self.work_session.saved_path.as_deref(), &self.viewport.engine.project.name);
        if let Some(res) = self.autosave_modal.show(ctx, &eff, self.autosave.last_count, &self.autosave.last_time_label) {
            match res {
                AutoSaveModalResult::Apply => {
                    self.prefs.autosave_enabled = self.autosave_modal.enabled;
                    self.prefs.autosave_interval_secs = self.autosave_modal.interval_secs;
                    self.prefs.autosave_max_count = self.autosave_modal.max_count;
                    self.prefs.autosave_dir = self.autosave_modal.custom_dir.clone();
                    self.prefs.clamped();
                    let _ = crate::editor_prefs::save_prefs(&self.prefs);
                    let next_eff = self.prefs.effective_autosave_dir(self.work_session.saved_path.as_deref(), &self.viewport.engine.project.name);
                    self.autosave.last_dir_checked = None;
                    self.autosave.refresh_count(&next_eff);
                    self.status = format!("Auto-guardado configurado ({} s, máx. {})", self.prefs.autosave_interval_secs, self.prefs.autosave_max_count);
                }
                AutoSaveModalResult::SaveNow => {
                    if let Err(e) = self.flush_memory_to_work_dir() { self.status = e; }
                    else {
                        let target = self.autosave_modal.custom_dir.as_ref().map(|d| d.join(crate::editor_prefs::slug_project_name(&self.viewport.engine.project.name))).unwrap_or_else(|| eff.clone());
                        self.autosave.spawn_snapshot(self.work_session.work_dir.clone(), target, self.autosave_modal.max_count);
                        self.status = "Generando copia de auto-guardado...".into();
                    }
                }
                AutoSaveModalResult::OpenFolder => {
                    if let Err(e) = crate::autosave::open_folder_in_os(&eff) { self.status = e; }
                }
            }
        }
    }

    pub fn show_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("rusti_editor_top").exact_height(44.0).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let title_name = if self.work_session.is_unsaved_location() {
                    "Sin título"
                } else {
                    self.viewport.engine.project.name.as_str()
                };
                let mark = if self.dirty_state.dirty { "*" } else { "" };
                let (badge_r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(badge_r.center(), 5.5, ACCENT_SAGE);
                ui.painter().circle_filled(badge_r.center(), 2.2, Color32::from_rgb(20, 28, 24));
                ui.label(RichText::new(format!("Rusti — {}{}", title_name, mark)).strong().size(14.0).color(ACCENT_SAGE));
                ui.label(RichText::new(RUSTI_EDITOR_VERSION).small().weak());
                ui.separator();
                if ui.button("Nuevo").clicked() { self.new_project_modal.open_new(); }
                if ui.button("Abrir").on_hover_text("Abrir proyectos recientes o buscar una carpeta").clicked() {
                    self.recent_modal.open = true;
                }
                let save_lbl = if self.dirty_state.dirty { "Guardar *" } else { "Guardar" };
                let save_btn = if self.dirty_state.dirty {
                    egui::Button::new(RichText::new(save_lbl).strong().color(Color32::WHITE))
                        .fill(Color32::from_rgb(59, 130, 246)).rounding(Rounding::same(5.0))
                } else {
                    egui::Button::new(save_lbl)
                };
                if ui.add(save_btn).on_hover_text("Guardar cambios en disco (Ctrl+S)").clicked() {
                    self.save_project_interactive(ctx);
                }
                if ui.button("Guardar como...").on_hover_text("Guardar en otra carpeta (Ctrl+Shift+S)").clicked() {
                    self.save_project_as_interactive(ctx);
                }
                if ui.button("Proyecto").clicked() {
                    self.project_modal.open_with(&self.viewport.engine.project.settings);
                }
                if ui.button("Auto").on_hover_text("Configurar carpeta, tiempo y cantidad de auto-guardado").clicked() {
                    self.autosave_modal.open_from(&self.prefs);
                    let eff = self.prefs.effective_autosave_dir(self.work_session.saved_path.as_deref(), &self.viewport.engine.project.name);
                    self.autosave.last_dir_checked = None;
                    self.autosave.refresh_count(&eff);
                }
                self.show_edit_menu(ui);
                if ui.button(self.theme.label()).clicked() { self.theme = self.theme.next(); apply_theme(ctx, self.theme); }
                ui.separator();
                let is_playing = self.viewport.playing;
                let play_btn = egui::Button::new(RichText::new(if is_playing { "Stop" } else { "Play" }).strong().color(Color32::WHITE))
                    .fill(if is_playing { ACCENT_STOP } else { ACCENT_PLAY }).rounding(Rounding::same(5.0));
                if ui.add(play_btn).on_hover_text("Probar en el panel de vista previa").clicked() {
                    if is_playing { self.viewport.stop(); self.status = "Detenido".into(); }
                    else {
                        self.flush_active_draw_and_reload(Some(ctx));
                        self.sound_editor.stop_preview();
                        self.show_scene_in_studio = true;
                        self.viewport.ensure_textures(ctx);
                        self.viewport.engine.audio.prewarm();
                        self.viewport.start();
                        self.status = "Ejecutando en vista previa".into();
                    }
                }
                if ui.button("Externo (F5)").on_hover_text("Abrir juego en rusti-player").clicked() {
                    self.flush_active_draw_and_reload(Some(ctx));
                    self.launch_external(false);
                }
                let left_lbl = if self.show_left_panel { "Ocultar izq." } else { "Panel izq." };
                if ui.selectable_label(self.show_left_panel, left_lbl)
                    .on_hover_text("Mostrar u ocultar el panel izquierdo (Objetos, Escenas, Sonidos y Fuentes)")
                    .clicked()
                {
                    self.show_left_panel = !self.show_left_panel;
                }
                let prev_lbl = if self.show_scene_in_studio { "Ocultar vista" } else { "Vista previa" };
                if ui.selectable_label(self.show_scene_in_studio, prev_lbl)
                    .on_hover_text("Mostrar u ocultar el panel de vista previa e inspector (oculto por defecto para evitar lag)")
                    .clicked()
                {
                    self.show_scene_in_studio = !self.show_scene_in_studio;
                    if !self.show_scene_in_studio && self.viewport.playing {
                        self.viewport.stop();
                    }
                }
                if ui.button("Exportar").clicked() {
                    self.flush_active_draw_and_reload(Some(ctx));
                    if let Err(e) = self.flush_memory_to_work_dir() { self.status = e; }
                    else { self.exporter.open_for_project(&self.viewport.engine.project.name, &self.project_path); }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(&self.status).small().weak());
                });
            });
        });
    }
}
