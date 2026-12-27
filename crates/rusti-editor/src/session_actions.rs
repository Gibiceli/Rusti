use crate::project_io::{compute_folder_signature, pick_rusti_folder};
use crate::theme::{apply_theme, ACCENT_PLAY, ACCENT_SAGE, ACCENT_STOP};
use crate::unsaved_session::{show_unsaved_leave_modal, LeaveChoice, PendingLeaveAction};
use crate::work_session::WorkSession;
use crate::{RustiEditorApp, RUSTI_EDITOR_VERSION};
use eframe::egui::{self, Color32, RichText, Rounding};
use std::time::{Duration, Instant};

impl RustiEditorApp {
    pub fn is_dirty_any(&self) -> bool {
        self.dirty_state.dirty
    }

    pub fn window_title_text(&self) -> String {
        let name = if self.work_session.is_unsaved_location() {
            "Sin título".to_string()
        } else {
            self.viewport.engine.project.name.clone()
        };
        let mark = if self.dirty_state.dirty { "*" } else { "" };
        format!("Rusti — {}{} {} (OpenGL Glow)", name, mark, RUSTI_EDITOR_VERSION)
    }

    pub(crate) fn flush_memory_to_work_dir(&mut self) -> Result<(), String> {
        self.dirty_state
            .flush_to_dir_and_keep_dirty(&self.project_path, &mut self.viewport.engine.project.objects)?;
        self.flush_all_rooms_to_work_dir()
    }

    pub(crate) fn poll_mcp_live_reload(&mut self) {
        if self.viewport.playing || self.dirty_state.dirty || self.last_poll.elapsed() < Duration::from_millis(1200) {
            return;
        }
        self.last_poll = Instant::now();
        let Some(saved_dir) = self.work_session.saved_path.clone() else { return };
        let sig = compute_folder_signature(&saved_dir);
        if sig != self.last_sig {
            match self.work_session.reload_from_saved() {
                Ok(()) => {
                    self.last_sig = sig;
                    let p = self.project_path.clone();
                    self.load_folder(p, "✓ Sincronizado en vivo (MCP)");
                }
                Err(e) => self.status = format!("MCP sync aviso: {}", e),
            }
        }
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
                    let _ = crate::sprite_rml_io::cleanup_orphan_rml_frames(s, &self.viewport.engine.project.objects);
                }
                self.dirty_state.dirty = false;
                self.viewport.sync_all_previews_when_stopped();
                if let Some(ref s) = self.work_session.saved_path {
                    self.last_sig = compute_folder_signature(s);
                }
                self.status = "✓ Proyecto guardado en disco".to_string();
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title_text()));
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
                let _ = crate::sprite_rml_io::cleanup_orphan_rml_frames(&target, &self.viewport.engine.project.objects);
                self.dirty_state.dirty = false;
                self.viewport.engine.project.name = name.clone();
                self.viewport.sync_all_previews_when_stopped();
                self.last_sig = compute_folder_signature(&target);
                self.status = format!("✓ Guardado como: {}", name);
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title_text()));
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
            PendingLeaveAction::OpenFolder(dir) => match WorkSession::open_saved(&dir) {
                Ok(next) => {
                    self.dirty_state.clear_and_cleanup();
                    self.work_session.replace_with(next);
                    let wp = self.work_session.work_dir.clone();
                    self.load_folder(wp, "Proyecto cargado");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title_text()));
                }
                Err(e) => self.status = e,
            },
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

    pub fn show_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("rusti_editor_top").exact_height(44.0).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let title_name = if self.work_session.is_unsaved_location() {
                    "Sin título"
                } else {
                    self.viewport.engine.project.name.as_str()
                };
                let mark = if self.dirty_state.dirty { "*" } else { "" };
                ui.label(RichText::new(format!("🦀 Rusti — {}{}", title_name, mark)).strong().size(14.0).color(ACCENT_SAGE));
                ui.label(RichText::new(RUSTI_EDITOR_VERSION).small().weak());
                ui.separator();
                if ui.button("Nuevo").clicked() { self.new_project_modal.open_new(); }
                if ui.button("Abrir").clicked() {
                    if let Some(dir) = pick_rusti_folder() {
                        self.request_leave_action(ctx, PendingLeaveAction::OpenFolder(dir));
                    }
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
                    self.project_modal.open_with(
                        self.viewport.engine.stage_w.round() as u32,
                        self.viewport.engine.stage_h.round() as u32,
                        self.viewport.engine.project.settings.smooth_textures,
                    );
                }
                self.show_edit_menu(ui);
                if ui.button(self.theme.label()).clicked() { self.theme = self.theme.next(); apply_theme(ctx, self.theme); }
                ui.separator();
                let is_playing = self.viewport.playing;
                let play_btn = egui::Button::new(RichText::new(if is_playing { "■ Stop" } else { "▶ Play" }).strong().color(Color32::WHITE))
                    .fill(if is_playing { ACCENT_STOP } else { ACCENT_PLAY }).rounding(Rounding::same(5.0));
                if ui.add(play_btn).clicked() {
                    if is_playing { self.viewport.stop(); self.status = "Detenido".into(); }
                    else { self.flush_active_draw_and_reload(Some(ctx)); self.viewport.engine.audio.prewarm(); self.viewport.start(); self.status = "Ejecutando en viewport".into(); }
                }
                if ui.button("▶ Externo (F5)").clicked() { self.flush_active_draw_and_reload(Some(ctx)); self.launch_external(false); }
                if ui.small_button("↻").on_hover_text("Recompilar rusti-player").clicked() { self.flush_active_draw_and_reload(Some(ctx)); self.launch_external(true); }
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
