use crate::project_create::{
    aspect_summary, clamp_resolution, create_new_project, update_project_resolution,
    MAX_STAGE_DIM, MIN_STAGE_DIM, RESOLUTION_PRESETS,
};
use eframe::egui::{self, Color32, DragValue, RichText, Ui};
use std::path::{Path, PathBuf};

fn show_resolution_picker(ui: &mut Ui, width: &mut u32, height: &mut u32) {
    ui.label(RichText::new("Resolución lógica del escenario:").strong());
    ui.add_space(2.0);
    for group in ["Horizontal", "Vertical", "Cuadrado"] {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}:", group)).small().weak());
            for preset in RESOLUTION_PRESETS.iter().filter(|p| p.group == group) {
                let selected = *width == preset.width && *height == preset.height;
                if ui.selectable_label(selected, preset.label).clicked() {
                    *width = preset.width;
                    *height = preset.height;
                }
            }
        });
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Personalizada:").small().weak());
        ui.label("Ancho");
        ui.add(DragValue::new(width).range(MIN_STAGE_DIM..=MAX_STAGE_DIM).speed(8.0));
        ui.label("× Alto");
        ui.add(DragValue::new(height).range(MIN_STAGE_DIM..=MAX_STAGE_DIM).speed(8.0));
    });
    ui.label(RichText::new(aspect_summary(*width, *height)).small().weak());
}

pub struct NewProjectModal {
    pub open: bool,
    pub name: String,
    pub parent_dir: String,
    pub width: u32,
    pub height: u32,
    pub create_initial_object: bool,
    pub error: Option<String>,
}

impl Default for NewProjectModal {
    fn default() -> Self {
        Self {
            open: false,
            name: "MiProyecto".to_string(),
            parent_dir: String::new(),
            width: 1280,
            height: 720,
            create_initial_object: true,
            error: None,
        }
    }
}

impl NewProjectModal {
    pub fn open_near(&mut self, current_project: &Path) {
        self.open = true;
        self.error = None;
        if self.parent_dir.is_empty() {
            let parent = current_project.parent().unwrap_or_else(|| Path::new("."));
            self.parent_dir = parent.display().to_string();
        }
        if self.name.trim().is_empty() {
            self.name = "MiProyecto".to_string();
        }
    }

    /// Muestra el modal `Nuevo proyecto`. Devuelve la ruta creada si se confirmó con éxito.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        if !self.open {
            return None;
        }
        let mut created: Option<PathBuf> = None;
        let mut keep_open = self.open;
        let mut close_now = false;

        egui::Window::new("Nuevo proyecto Rusti")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(420.0)
            .open(&mut keep_open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Nombre:");
                    ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Carpeta destino:");
                    ui.add(egui::TextEdit::singleline(&mut self.parent_dir).desired_width(240.0));
                    if ui.button("Elegir...").clicked() {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_title("Elegir carpeta destino")
                            .pick_folder()
                        {
                            self.parent_dir = dir.display().to_string();
                        }
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                show_resolution_picker(ui, &mut self.width, &mut self.height);
                ui.add_space(6.0);
                ui.checkbox(&mut self.create_initial_object, "Crear objeto inicial (Jugador)");
                if let Some(err) = &self.error {
                    ui.add_space(4.0);
                    ui.colored_label(Color32::from_rgb(235, 110, 110), err);
                }
                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        close_now = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(RichText::new("Crear y abrir").strong()).clicked() {
                            let parent = if self.parent_dir.trim().is_empty() {
                                PathBuf::from(".")
                            } else {
                                PathBuf::from(self.parent_dir.trim())
                            };
                            match create_new_project(
                                &parent,
                                &self.name,
                                self.width,
                                self.height,
                                self.create_initial_object,
                            ) {
                                Ok(path) => {
                                    created = Some(path);
                                    close_now = true;
                                }
                                Err(e) => self.error = Some(e),
                            }
                        }
                    });
                });
            });

        if close_now || !keep_open {
            self.open = false;
            self.error = None;
        }
        created
    }
}

#[derive(Default)]
pub struct ProjectSettingsModal {
    pub open: bool,
    pub width: u32,
    pub height: u32,
    pub error: Option<String>,
}

impl ProjectSettingsModal {
    pub fn open_with(&mut self, current_w: u32, current_h: u32) {
        let (w, h) = clamp_resolution(current_w, current_h);
        self.width = w;
        self.height = h;
        self.error = None;
        self.open = true;
    }

    /// Muestra el modal `Proyecto` (resolución editable en cualquier momento).
    /// Devuelve `Some((w, h))` cuando se aplicó y guardó en `project.rusti.json`.
    pub fn show(&mut self, ctx: &egui::Context, project_root: &Path) -> Option<(u32, u32)> {
        if !self.open {
            return None;
        }
        let mut applied: Option<(u32, u32)> = None;
        let mut keep_open = self.open;
        let mut close_now = false;

        egui::Window::new("Configuración del proyecto")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(390.0)
            .open(&mut keep_open)
            .show(ctx, |ui| {
                show_resolution_picker(ui, &mut self.width, &mut self.height);
                if let Some(err) = &self.error {
                    ui.add_space(4.0);
                    ui.colored_label(Color32::from_rgb(235, 110, 110), err);
                }
                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        close_now = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(RichText::new("Aplicar").strong()).clicked() {
                            match update_project_resolution(project_root, self.width, self.height) {
                                Ok(res) => {
                                    applied = Some(res);
                                    close_now = true;
                                }
                                Err(e) => self.error = Some(e),
                            }
                        }
                    });
                });
            });

        if close_now || !keep_open {
            self.open = false;
            self.error = None;
        }
        applied
    }
}

