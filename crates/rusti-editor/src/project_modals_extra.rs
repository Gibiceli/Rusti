//! Modals for Recent Projects, Outdated-Version Warning, and Auto-Save Configuration.

use crate::editor_prefs::{format_relative_age, EditorPrefs, MAX_AUTOSAVE_COUNT, MAX_AUTOSAVE_SECS, MIN_AUTOSAVE_COUNT, MIN_AUTOSAVE_SECS};
use crate::project_compat::VersionCheck;
use crate::sprite_studio_theme::{BG_PANEL, CARD_BG, CARD_BORDER, CARD_HOVER_BG, DANGER, AMBER, TEXT, TEXT_MUTED};
use eframe::egui::{self, Color32, DragValue, RichText, Rounding, Stroke, Vec2};
use std::path::{Path, PathBuf};

pub enum RecentAction {
    Open(PathBuf),
    BrowseFolder,
    Remove(String),
    PruneMissing,
}

#[derive(Default)]
pub struct RecentProjectsModal {
    pub open: bool,
}

impl RecentProjectsModal {
    pub fn show(&mut self, ctx: &egui::Context, prefs: &EditorPrefs) -> Option<RecentAction> {
        if !self.open { return None; }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.open = false;
            return None;
        }
        let mut action = None;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("rusti_recent_projects_modal"))
            .backdrop_color(Color32::from_black_alpha(160))
            .show(ctx, |ui| {
                ui.set_width(540.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Proyectos recientes").strong().size(16.0).color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(RichText::new("Examinar carpeta...").strong().color(Color32::WHITE))
                            .clicked()
                        {
                            action = Some(RecentAction::BrowseFolder);
                            close = true;
                        }
                    });
                });
                ui.label(RichText::new("Elige un proyecto reciente o busca otra carpeta en el equipo.").small().color(TEXT_MUTED));
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);
                if prefs.recent_projects.is_empty() {
                    ui.add_space(16.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Aún no has abierto proyectos recientes.").color(TEXT_MUTED));
                        ui.label(RichText::new("Usa «Examinar carpeta...» para abrir tu primer proyecto.").small().weak());
                    });
                    ui.add_space(16.0);
                } else {
                    egui::ScrollArea::vertical().max_height(310.0).show(ui, |ui| {
                        for item in &prefs.recent_projects {
                            let exists = Path::new(&item.path).join("project.rusti.json").is_file();
                            let card = egui::Frame::none()
                                .fill(if exists { CARD_BG } else { Color32::from_rgb(38, 28, 30) })
                                .stroke(Stroke::new(1.0_f32, CARD_BORDER))
                                .rounding(Rounding::same(6.0))
                                .inner_margin(egui::Margin::symmetric(10.0, 8.0));
                            let resp = card.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(&item.name).strong().color(if exists { TEXT } else { TEXT_MUTED }));
                                            let vcol = if item.version == "legacy" { AMBER } else { crate::theme::ACCENT_SAGE };
                                            let vtxt = if item.version == "legacy" { "versión antigua".into() } else { item.version.clone() };
                                            ui.label(RichText::new(vtxt).small().color(vcol));
                                            if !exists {
                                                ui.label(RichText::new("(no encontrada)").small().color(DANGER));
                                            }
                                        });
                                        ui.label(RichText::new(&item.path).small().color(TEXT_MUTED));
                                        ui.label(RichText::new(format!("Última apertura: {}", format_relative_age(item.last_opened_unix))).small().weak());
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("Quitar").clicked() {
                                            action = Some(RecentAction::Remove(item.path.clone()));
                                        }
                                        if exists && ui.add(egui::Button::new(RichText::new("Abrir").color(Color32::WHITE)).fill(Color32::from_rgb(59, 130, 246)).rounding(Rounding::same(4.0))).clicked() {
                                            action = Some(RecentAction::Open(PathBuf::from(&item.path)));
                                            close = true;
                                        }
                                    });
                                });
                            });
                            if exists && resp.response.hovered() {
                                ui.painter().rect_stroke(resp.response.rect, Rounding::same(6.0), Stroke::new(1.0_f32, CARD_HOVER_BG));
                            }
                            ui.add_space(4.0);
                        }
                    });
                }
                ui.add_space(6.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if !prefs.recent_projects.is_empty() && ui.button("Limpiar inexistentes").clicked() {
                        action = Some(RecentAction::PruneMissing);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancelar").clicked() { close = true; }
                    });
                });
            });
        if close || modal.should_close() { self.open = false; }
        action
    }
}

#[derive(Debug, Clone)]
pub struct PendingOldVersion {
    pub path: PathBuf,
    pub name: String,
    pub check: VersionCheck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OldVersionChoice {
    Cancel,
    RepairAndOpen,
    OpenAnyway,
}

#[derive(Default)]
pub struct OldVersionModal {
    pub pending: Option<PendingOldVersion>,
}

impl OldVersionModal {
    pub fn show(&mut self, ctx: &egui::Context) -> Option<(PathBuf, String, OldVersionChoice)> {
        let info = self.pending.as_ref()?.clone();
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.pending = None;
            return Some((info.path, info.name, OldVersionChoice::Cancel));
        }
        let mut choice = None;
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("rusti_oldver_backdrop"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(175));
            });
        egui::Area::new(egui::Id::new("rusti_oldver_modal"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.5_f32, AMBER))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::same(18.0))
                    .show(ui, |ui| {
                        ui.set_width(450.0);
                        let (title, body, issues) = match &info.check {
                            VersionCheck::Outdated { detected, current, issues } => {
                                let d = detected.as_deref().unwrap_or("sin versión registrada (antigua)");
                                (
                                    "Proyecto creado en una versión antigua",
                                    format!("«{}» fue guardado con {} y estás usando Rusti {}.\n¿Cómo quieres continuar?", info.name, d, current),
                                    issues.clone(),
                                )
                            }
                            VersionCheck::Newer { detected, current } => (
                                "Proyecto de una versión más nueva",
                                format!("«{}» fue guardado con {} y estás usando Rusti {}.\nPodría faltar compatibilidad con bloques nuevos.", info.name, detected, current),
                                Vec::new(),
                            ),
                            VersionCheck::Current => ("", String::new(), Vec::new()),
                        };
                        ui.label(RichText::new(title).strong().size(15.0).color(AMBER));
                        ui.add_space(6.0);
                        ui.label(RichText::new(body).color(TEXT));
                        if !issues.is_empty() {
                            ui.add_space(6.0);
                            egui::Frame::none().fill(CARD_BG).rounding(Rounding::same(5.0)).inner_margin(egui::Margin::same(8.0)).show(ui, |ui| {
                                ui.label(RichText::new("Detalles detectados:").small().strong().color(TEXT_MUTED));
                                for item in issues.iter().take(6) {
                                    ui.label(RichText::new(format!("• {}", item)).small().color(TEXT_MUTED));
                                }
                                if issues.len() > 6 {
                                    ui.label(RichText::new(format!("…y {} más", issues.len() - 6)).small().weak());
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(RichText::new("«Intentar reparar» crea primero un respaldo en la carpeta de auto-guardado.").small().weak());
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancelar").clicked() { choice = Some(OldVersionChoice::Cancel); }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Entrar de todas formas").clicked() {
                                    choice = Some(OldVersionChoice::OpenAnyway);
                                }
                                if matches!(info.check, VersionCheck::Outdated { .. })
                                    && ui.add(egui::Button::new(RichText::new("Intentar reparar").strong().color(Color32::WHITE)).fill(Color32::from_rgb(46, 134, 96)).rounding(Rounding::same(4.0))).clicked()
                                {
                                    choice = Some(OldVersionChoice::RepairAndOpen);
                                }
                            });
                        });
                    });
            });
        if let Some(c) = choice {
            self.pending = None;
            return Some((info.path, info.name, c));
        }
        None
    }
}

pub enum AutoSaveModalResult {
    Apply,
    SaveNow,
    OpenFolder,
}

#[derive(Default)]
pub struct AutoSaveSettingsModal {
    pub open: bool,
    pub enabled: bool,
    pub interval_secs: u64,
    pub max_count: usize,
    pub custom_dir: Option<PathBuf>,
}

impl AutoSaveSettingsModal {
    pub fn open_from(&mut self, prefs: &EditorPrefs) {
        self.enabled = prefs.autosave_enabled;
        self.interval_secs = prefs.autosave_interval_secs;
        self.max_count = prefs.autosave_max_count;
        self.custom_dir = prefs.autosave_dir.clone();
        self.open = true;
    }

    pub fn show(&mut self, ctx: &egui::Context, effective_dir: &Path, count: usize, last_label: &str) -> Option<AutoSaveModalResult> {
        if !self.open { return None; }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.open = false;
            return None;
        }
        let mut res = None;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("rusti_autosave_modal"))
            .backdrop_color(Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(450.0);
                ui.label(RichText::new("Auto-guardado").strong().size(15.0).color(TEXT));
                ui.add_space(6.0);
                ui.checkbox(&mut self.enabled, "Activar auto-guardado automático");
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Intervalo (segundos):");
                    ui.add(DragValue::new(&mut self.interval_secs).range(MIN_AUTOSAVE_SECS..=MAX_AUTOSAVE_SECS).speed(5.0));
                    for (lbl, secs) in [("30 s", 30u64), ("1 min", 60), ("2 min", 120), ("5 min", 300), ("10 min", 600)] {
                        if ui.selectable_label(self.interval_secs == secs, lbl).clicked() { self.interval_secs = secs; }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Cantidad máxima de copias:");
                    ui.add(DragValue::new(&mut self.max_count).range(MIN_AUTOSAVE_COUNT..=MAX_AUTOSAVE_COUNT).speed(1.0));
                    ui.label(RichText::new("(elimina las más antiguas)").small().weak());
                });
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(RichText::new("Carpeta de auto-guardado:").strong());
                ui.label(RichText::new(effective_dir.to_string_lossy()).small().monospace().color(TEXT_MUTED));
                ui.horizontal(|ui| {
                    if ui.button("Elegir carpeta...").clicked() {
                        if let Some(d) = rfd::FileDialog::new().set_title("Carpeta de auto-guardado").pick_folder() {
                            self.custom_dir = Some(d);
                        }
                    }
                    if ui.button("Usar predeterminada").clicked() { self.custom_dir = None; }
                    if ui.button("Abrir carpeta").clicked() { res = Some(AutoSaveModalResult::OpenFolder); }
                });
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Copias en carpeta: {} · Última: {}", count, last_label)).small().weak());
                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() { close = true; }
                    if ui.button("Guardar copia ahora").clicked() { res = Some(AutoSaveModalResult::SaveNow); }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(RichText::new("Aplicar").strong()).clicked() {
                            res = Some(AutoSaveModalResult::Apply);
                            close = true;
                        }
                    });
                });
            });
        if close || modal.should_close() { self.open = false; }
        res
    }
}
