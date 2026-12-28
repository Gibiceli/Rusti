//! Native Extension Catalog modal (`+` button in the block editor).
//!
//! Keeps projects uncluttered: only extensions activated in `project.rusti.json["extensions"]`
//! appear in the block category bar, palette, and Quick Add.

use eframe::egui::{self, Color32, RichText, Rounding, Stroke};

pub struct ExtensionCatalogItem {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub blocks_count: usize,
    pub platforms: &'static str,
    pub accent: Color32,
    pub available: bool,
}

pub const EXTENSION_CATALOG: &[ExtensionCatalogItem] = &[
    ExtensionCatalogItem {
        id: "sys_files",
        name: "Archivos / Sistema",
        description: "Explorador nativo para elegir uno o varios archivos, carpetas o rutas de guardado con filtros, más lectura/escritura segura de texto y JSON.",
        blocks_count: 9,
        platforms: "Win · Linux · macOS* · Android (SAF plan)",
        accent: Color32::from_rgb(47, 133, 90),
        available: true,
    },
    ExtensionCatalogItem {
        id: "debug_engine",
        name: "Debug / Motor",
        description: "Ajusta en vivo FPS fijos/ilimitados, pantalla completa, resolución interna (estilo GTA 4), pixel perfect, fuerza de antialiasing, VSync, velocidad del tiempo y perfilador F3.",
        blocks_count: 13,
        platforms: "Win · Linux · macOS · Android",
        accent: Color32::from_rgb(184, 50, 128),
        available: true,
    },
    ExtensionCatalogItem {
        id: "loading_screen",
        name: "Pantalla de Carga",
        description: "Cargador real en segundo plano (escenas, archivos JSON/texto y pasos propios) con variables en vivo (porcentaje 0–100, recurso actual, cargados y total) para dibujar tu propia pantalla de carga 100% editable.",
        blocks_count: 18,
        platforms: "Win · Linux · macOS · Android",
        accent: Color32::from_rgb(74, 85, 104),
        available: true,
    },
    ExtensionCatalogItem {
        id: "screen_fx",
        name: "Efectos de Pantalla (Post-FX)",
        description: "Shader OpenGL opcional (blur, brillo, contraste, viñeta, pixelado, aberración cromática). Inspirada en theshovelcanvaseffects.",
        blocks_count: 0,
        platforms: "Fase 2 (Próximamente)",
        accent: Color32::from_rgb(107, 70, 193),
        available: false,
    },
    ExtensionCatalogItem {
        id: "tween",
        name: "Tween / Easing",
        description: "Interpolaciones compactas (linear, quad, cubic, bounce, elastic, back). Inspirada en jgTween.",
        blocks_count: 0,
        platforms: "Fase 2 (Próximamente)",
        accent: Color32::from_rgb(49, 130, 206),
        available: false,
    },
    ExtensionCatalogItem {
        id: "pen_canvas",
        name: "Lápiz / Trazos",
        description: "Trazos persistentes sobre Surface GPU (bajar/subir lápiz, color, grosor, borrar). Inspirada en pen.",
        blocks_count: 0,
        platforms: "Fase 2 (Próximamente)",
        accent: Color32::from_rgb(0, 150, 136),
        available: false,
    },
];

#[derive(Default)]
pub struct ExtensionsModalState {
    pub open: bool,
}

impl ExtensionsModalState {
    pub fn show(&mut self, ctx: &egui::Context, active_extensions: &mut Vec<String>) -> Option<(String, bool)> {
        if !self.open {
            return None;
        }
        let mut changed: Option<(String, bool)> = None;
        let mut close_now = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));

        let modal = egui::Modal::new(egui::Id::new("rusti_extensions_catalog_modal"))
            .backdrop_color(Color32::from_black_alpha(155))
            .show(ctx, |ui| {
                ui.set_width(580.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Catálogo de Extensiones").strong().size(16.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cerrar").clicked() {
                            close_now = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("Activa solo los módulos que necesita tu proyecto. Desactivar una extensión oculta sus bloques sin borrar los que ya usaste en scripts.")
                        .small()
                        .weak(),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                egui::ScrollArea::vertical().max_height(410.0).show(ui, |ui| {
                    for item in EXTENSION_CATALOG {
                        let is_active = active_extensions.iter().any(|e| e.eq_ignore_ascii_case(item.id));
                        let border = if is_active { item.accent } else { Color32::from_rgb(56, 68, 62) };
                        egui::Frame::none()
                            .fill(Color32::from_rgb(24, 30, 28))
                            .stroke(Stroke::new(1.2_f32, border))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (dot, _) = ui.allocate_exact_size(egui::vec2(12.0, 24.0), egui::Sense::hover());
                                    ui.painter().rect_filled(dot.shrink2(egui::vec2(3.0, 0.0)), Rounding::same(3.0), item.accent);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(item.name).strong().size(13.5));
                                            if item.available {
                                                ui.label(RichText::new(format!("{} bloques", item.blocks_count)).small().weak());
                                            }
                                            if is_active {
                                                ui.label(RichText::new("ACTIVA").small().strong().color(item.accent));
                                            }
                                        });
                                        ui.label(RichText::new(item.description).small());
                                        ui.label(RichText::new(format!("SO: {}", item.platforms)).small().weak());
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if !item.available {
                                            ui.add_enabled(false, egui::Button::new("Pronto"));
                                        } else if is_active {
                                            if ui.button("Desactivar").clicked() {
                                                active_extensions.retain(|e| !e.eq_ignore_ascii_case(item.id));
                                                changed = Some((item.id.to_string(), false));
                                            }
                                        } else {
                                            let btn = egui::Button::new(RichText::new("Activar").strong().color(Color32::WHITE))
                                                .fill(item.accent)
                                                .rounding(Rounding::same(5.0));
                                            if ui.add(btn).clicked() {
                                                active_extensions.push(item.id.to_string());
                                                changed = Some((item.id.to_string(), true));
                                            }
                                        }
                                    });
                                });
                            });
                        ui.add_space(6.0);
                    }
                });
                ui.label(
                    RichText::new("* macOS: en apps sandboxed AppKit requiere dispatch en hilo principal (ver EXTENSIONS_DESIGN.md).")
                        .small()
                        .weak(),
                );
            });

        if close_now || modal.should_close() {
            self.open = false;
        }
        changed
    }
}

