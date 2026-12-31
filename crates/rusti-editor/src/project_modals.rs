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
        ui.horizontal_wrapped(|ui| {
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
    pub debug_mode: bool,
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
            debug_mode: false,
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
                ui.checkbox(&mut self.debug_mode, "Modo Debug en Player (panel minimalista F3, hitboxes H, controles FPS)");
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
                debug_mode: self.debug_mode,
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
    pub fps_mode: String,
    pub target_fps: u32,
    pub vsync: bool,
    pub render_scale: f32,
    pub antialiasing_strength: f32,
    pub fullscreen: bool,
    pub debug_mode: bool,
    pub error: Option<String>,
}

impl ProjectSettingsModal {
    pub fn open_with(&mut self, settings: &rusti_player::project_types::ProjectSettings) {
        let (w, h) = clamp_resolution(settings.stage_width, settings.stage_height);
        self.width = w;
        self.height = h;
        self.smooth_textures = settings.smooth_textures;
        self.fps_mode = if settings.fps_mode == "fixed" { "fixed".into() } else { "delta_time".into() };
        self.target_fps = if settings.target_fps == 0 { 0 } else { settings.target_fps.clamp(10, 240) };
        self.vsync = settings.vsync;
        self.render_scale = if settings.render_scale.is_finite() { settings.render_scale.clamp(0.25, 1.0) } else { 1.0 };
        self.antialiasing_strength = if settings.antialiasing_strength.is_finite() { settings.antialiasing_strength.clamp(0.0, 1.0) } else { 1.0 };
        self.fullscreen = settings.fullscreen;
        self.debug_mode = settings.debug_mode;
        self.error = None;
        self.open = true;
    }

    /// Muestra el modal `Proyecto` con resolución, frames fijos, VSync, escala interna, antialiasing y pantalla completa.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        _project_root: &Path,
    ) -> Option<rusti_player::project_types::ProjectSettings> {
        if !self.open {
            return None;
        }
        let mut applied = None;
        let mut close_now = false;
        let mut confirm = false;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            close_now = true;
        }

        let modal = egui::Modal::new(egui::Id::new("rusti_project_settings_modal"))
            .backdrop_color(Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(450.0);
                ui.label(RichText::new("Configuración del proyecto").strong().size(15.0));
                ui.add_space(6.0);
                show_resolution_picker(ui, &mut self.width, &mut self.height);
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(RichText::new("Frames y sincronización:").strong());
                ui.horizontal(|ui| {
                    ui.label("Modo:");
                    if ui.selectable_label(self.fps_mode == "delta_time", "Delta Time").clicked() {
                        self.fps_mode = "delta_time".into();
                    }
                    if ui.selectable_label(self.fps_mode == "fixed", "Fijo").clicked() {
                        self.fps_mode = "fixed".into();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("FPS límite:");
                    ui.add(DragValue::new(&mut self.target_fps).range(0..=240).speed(1.0));
                    for preset in [30u32, 60, 120, 144, 240, 0] {
                        let lbl = if preset == 0 { "Ilimitado".into() } else { format!("{}", preset) };
                        if ui.selectable_label(self.target_fps == preset, lbl).clicked() {
                            self.target_fps = preset;
                        }
                    }
                });
                ui.label(RichText::new("0 = ilimitado. En modo Fijo se usa para el tope de cuadros del Player.").small().weak());
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.vsync, "VSync (sincronía vertical)");
                    ui.checkbox(&mut self.fullscreen, "Iniciar en pantalla completa");
                });
                ui.checkbox(&mut self.debug_mode, "Modo Debug en Player (panel minimalista F3, hitboxes H, controles FPS)");
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                let mut rs_pct = self.render_scale * 100.0;
                ui.label(RichText::new("Resolución interna de renderizado (estilo GTA 4):").strong());
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut rs_pct, 25.0..=100.0).step_by(5.0).suffix("%"));
                    self.render_scale = (rs_pct / 100.0).clamp(0.25, 1.0);
                    let iw = ((self.width as f32) * self.render_scale).round().max(16.0) as u32;
                    let ih = ((self.height as f32) * self.render_scale).round().max(16.0) as u32;
                    ui.label(RichText::new(format!("{}×{}", iw, ih)).small().monospace().weak());
                });
                ui.label(RichText::new("Menor porcentaje = más fluidez (más borroso con suavizado o pixelado en Pixel Perfect).").small().weak());
                ui.add_space(6.0);
                let prev_smooth = self.smooth_textures;
                show_smooth_filter_picker(ui, &mut self.smooth_textures);
                if self.smooth_textures != prev_smooth {
                    if !self.smooth_textures {
                        self.antialiasing_strength = 0.0;
                    } else if self.antialiasing_strength <= 0.01 {
                        self.antialiasing_strength = 1.0;
                    }
                }
                let mut aa_pct = self.antialiasing_strength * 100.0;
                ui.horizontal(|ui| {
                    ui.label("Fuerza de antialiasing:");
                    let resp = ui.add(egui::Slider::new(&mut aa_pct, 0.0..=100.0).step_by(5.0).suffix("%"));
                    self.antialiasing_strength = (aa_pct / 100.0).clamp(0.0, 1.0);
                    if resp.changed() {
                        self.smooth_textures = self.antialiasing_strength > 0.01;
                    }
                });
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
            let target_fps = if self.target_fps == 0 { 0 } else { self.target_fps.clamp(10, 240) };
            applied = Some(rusti_player::project_types::ProjectSettings {
                fps_mode: self.fps_mode.clone(),
                target_fps,
                stage_width: w,
                stage_height: h,
                smooth_textures: self.smooth_textures,
                vsync: self.vsync,
                render_scale: self.render_scale.clamp(0.25, 1.0),
                antialiasing_strength: self.antialiasing_strength.clamp(0.0, 1.0),
                fullscreen: self.fullscreen,
                debug_mode: self.debug_mode,
            });
            close_now = true;
        }
        if close_now || modal.should_close() {
            self.open = false;
            self.error = None;
        }
        applied
    }
}

