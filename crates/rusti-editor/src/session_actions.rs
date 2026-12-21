use crate::project_io::{compute_folder_signature, pick_rusti_folder};
use crate::theme::{apply_theme, ACCENT_PLAY, ACCENT_SAGE, ACCENT_STOP};
use crate::unsaved_session::{
    cleanup_temp_project, save_unsaved_project_to, show_unsaved_leave_modal, LeaveChoice,
    PendingLeaveAction,
};
use crate::{RustiEditorApp, RUSTI_EDITOR_VERSION};
use eframe::egui::{self, Color32, RichText, Rounding};

impl RustiEditorApp {
    pub fn window_title_text(&self) -> String {
        let name = if self.is_unsaved {
            "Sin título (no guardado)".to_string()
        } else {
            self.viewport.engine.project.name.clone()
        };
        format!("Rusti — {} {} (OpenGL Glow)", name, RUSTI_EDITOR_VERSION)
    }

    pub fn is_unsaved_dirty(&self) -> bool {
        self.is_unsaved && compute_folder_signature(&self.project_path) != self.unsaved_initial_sig
    }

    pub fn save_project_interactive(&mut self, ctx: &egui::Context) -> bool {
        if !self.is_unsaved {
            self.status = "Proyecto guardado en disco automáticamente".to_string();
            return true;
        }
        let Some(parent) = rfd::FileDialog::new()
            .set_title("Guardar proyecto como (elige carpeta destino)")
            .pick_folder()
        else {
            return false;
        };
        let target = parent;
        let old_temp = self.project_path.clone();
        match save_unsaved_project_to(&old_temp, &target) {
            Ok(name) => {
                self.is_unsaved = false;
                self.unsaved_initial_sig = 0;
                self.load_folder(target, &format!("Proyecto guardado: {}", name));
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
        if self.is_unsaved_dirty() {
            self.pending_leave = Some(action);
        } else {
            self.execute_leave_action(ctx, action, true);
        }
    }

    fn execute_leave_action(&mut self, ctx: &egui::Context, action: PendingLeaveAction, cleanup: bool) {
        if cleanup && self.is_unsaved {
            cleanup_temp_project(&self.project_path);
        }
        match action {
            PendingLeaveAction::CloseWindow => {
                self.allow_close = true;
                self.is_unsaved = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            PendingLeaveAction::OpenFolder(dir) => {
                self.is_unsaved = false;
                self.load_folder(dir, "Proyecto cargado");
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title_text()));
            }
            PendingLeaveAction::NewProject(dir) => {
                self.is_unsaved = false;
                self.load_folder(dir, "Proyecto nuevo creado");
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title_text()));
            }
        }
    }

    pub fn handle_unsaved_close_and_modal(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.is_unsaved_dirty() && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending_leave = Some(PendingLeaveAction::CloseWindow);
        }
        if let Some(choice) = show_unsaved_leave_modal(ctx, &self.pending_leave) {
            let pending = self.pending_leave.take();
            match (choice, pending) {
                (LeaveChoice::Cancel, _) => {}
                (LeaveChoice::Discard, Some(act)) => self.execute_leave_action(ctx, act, true),
                (LeaveChoice::Save, Some(act)) => {
                    if self.save_project_interactive(ctx) {
                        self.execute_leave_action(ctx, act, false);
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
                let title_name = if self.is_unsaved { "Sin título (no guardado)" } else { self.viewport.engine.project.name.as_str() };
                ui.label(RichText::new(format!("🦀 Rusti — {}", title_name)).strong().size(14.0).color(ACCENT_SAGE));
                ui.label(RichText::new(RUSTI_EDITOR_VERSION).small().weak());
                ui.separator();
                if ui.button("Nuevo").clicked() { self.new_project_modal.open_near(&self.project_path); }
                if ui.button("Abrir").clicked() {
                    if let Some(dir) = pick_rusti_folder() {
                        self.request_leave_action(ctx, PendingLeaveAction::OpenFolder(dir));
                    }
                }
                let save_lbl = if self.is_unsaved { "Guardar como..." } else { "Guardar" };
                if ui.button(save_lbl).clicked() { self.save_project_interactive(ctx); }
                if ui.button("Proyecto").clicked() {
                    self.project_modal.open_with(self.viewport.engine.stage_w.round() as u32, self.viewport.engine.stage_h.round() as u32);
                }
                self.show_edit_menu(ui);
                if ui.button(self.theme.label()).clicked() { self.theme = self.theme.next(); apply_theme(ctx, self.theme); }
                ui.separator();
                let is_playing = self.viewport.playing;
                let play_btn = egui::Button::new(RichText::new(if is_playing { "■ Stop" } else { "▶ Play" }).strong().color(Color32::WHITE))
                    .fill(if is_playing { ACCENT_STOP } else { ACCENT_PLAY }).rounding(Rounding::same(5.0));
                if ui.add(play_btn).clicked() {
                    if is_playing { self.viewport.stop(); self.status = "Detenido".into(); }
                    else { self.viewport.engine.audio.prewarm(); self.viewport.start(); self.status = "Ejecutando en viewport".into(); }
                }
                if ui.button("▶ Externo (F5)").clicked() { self.launch_external(false); }
                if ui.small_button("↻").on_hover_text("Recompilar rusti-player").clicked() { self.launch_external(true); }
                if ui.button("Exportar").clicked() { self.exporter.open_for_project(&self.viewport.engine.project.name, &self.project_path); }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(&self.status).small().weak());
                });
            });
        });
    }
}
