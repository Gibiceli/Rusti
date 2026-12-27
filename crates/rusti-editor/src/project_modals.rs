use crate::project_create::{
    aspect_summary, clamp_resolution, MAX_STAGE_DIM, MIN_STAGE_DIM, RESOLUTION_PRESETS,
};
use crate::work_session::NewProjectSpec;
use eframe::egui::{self, Color32, DragValue, RichText, Ui};
use std::path::Path;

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

fn show_smooth_filter_picker(ui: &mut Ui, smooth_textures: &mut bool) {
    ui.label(RichText::new("Filtro de texturas / Antialiasing:").strong());
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        if ui.selectable_label(!*smooth_textures, "Pixel Perfect (Nítido)").clicked() {
            *smooth_textures = false;
        }
        if ui.selectable_label(*smooth_textures, "Suavizado / Antialiasing").clicked() {
            *smooth_textures = true;
        }
    });
    let hint = if *smooth_textures {
        "GL_LINEAR · Suaviza bordes al escalar (ideal para arte HD / SVG)."
    } else {
        "GL_NEAREST · Píxeles nítidos sin desenfoque (ideal para pixel art)."
    };
    ui.label(RichText::new(hint).small().weak());
}

pub struct NewProjectModal {
    pub open: bool,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub smooth_textures: bool,
    pub create_initial_object: bool,
    pub error: Option<String>,
}

impl Default for NewProjectModal {
    fn default() -> Self {
        Self {
            open: false,
            name: "Sin título".to_string(),
            width: 1280,
            height: 720,
            smooth_textures: false,
            create_initial_object: true,
            error: None,
        }
    }
}

impl NewProjectModal {
    pub fn open_new(&mut self) {
        self.open = true;
        self.error = None;
        if self.name.trim().is_empty() {
            self.name = "Sin título".to_string();
        }
    }

    /// Muestra el modal `Nuevo proyecto`. Devuelve la spec para crear en `work_dir` sin tocar disco real.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<NewProjectSpec> {
        if !self.open {
            return None;
        }
        let mut created: Option<NewProjectSpec> = None;
        let mut close_now = false;
        let mut confirm = false;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            close_now = true;
        }

        let modal = egui::Modal::new(egui::Id::new("rusti_new_project_modal"))
            .backdrop_color(Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(RichText::new("Nuevo proyecto Rusti").strong().size(15.0));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Nombre:");
                    ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
                });
                ui.label(RichText::new("Se creará en sesión temporal hasta que uses Guardar / Guardar como...").small().weak());
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                show_resolution_picker(ui, &mut self.width, &mut self.height);
                ui.add_space(6.0);
                show_smooth_filter_picker(ui, &mut self.smooth_textures);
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
                            confirm = true;
                        }
                    });
                });
            });

        if confirm {
            let name = if self.name.trim().is_empty() { "Sin título".into() } else { self.name.trim().to_string() };
            let (w, h) = clamp_resolution(self.width, self.height);
            created = Some(NewProjectSpec {
                name, width: w, height: h,
                smooth_textures: self.smooth_textures,
                create_initial_object: self.create_initial_object,
            });
            close_now = true;
        }
        if close_now || modal.should_close() {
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
    pub smooth_textures: bool,
    pub error: Option<String>,
}

impl ProjectSettingsModal {
    pub fn open_with(&mut self, current_w: u32, current_h: u32, current_smooth: bool) {
        let (w, h) = clamp_resolution(current_w, current_h);
        self.width = w;
        self.height = h;
        self.smooth_textures = current_smooth;
        self.error = None;
        self.open = true;
    }

    /// Muestra el modal `Proyecto` (resolución y filtro editables en cualquier momento sin sobrescribir disco).
    /// Devuelve `Some((w, h, smooth_textures))` cuando se aplicó en memoria.
    pub fn show(&mut self, ctx: &egui::Context, _project_root: &Path) -> Option<(u32, u32, bool)> {
        if !self.open {
            return None;
        }
        let mut applied: Option<(u32, u32, bool)> = None;
        let mut close_now = false;
        let mut confirm = false;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            close_now = true;
        }

        let modal = egui::Modal::new(egui::Id::new("rusti_project_settings_modal"))
            .backdrop_color(Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(390.0);
                ui.label(RichText::new("Configuración del proyecto").strong().size(15.0));
                ui.add_space(8.0);
                show_resolution_picker(ui, &mut self.width, &mut self.height);
                ui.add_space(8.0);
                show_smooth_filter_picker(ui, &mut self.smooth_textures);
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
                            confirm = true;
                        }
                    });
                });
            });

        if confirm {
            let (w, h) = clamp_resolution(self.width, self.height);
            applied = Some((w, h, self.smooth_textures));
            close_now = true;
        }
        if close_now || modal.should_close() {
            self.open = false;
            self.error = None;
        }
        applied
    }
}

