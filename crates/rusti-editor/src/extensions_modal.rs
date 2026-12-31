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
        id: "pen_canvas",
        name: "Lápiz y Vectorial",
        description: "Lápiz persistente estilo PenguinMod sobre Surface GPU (0 VRAM si no se usa, seguimiento automático, sellado y depth) + 6 primitivas vectoriales (línea con grosor, triángulo, quad, Bézier, arco/anillo y polígono).",
        blocks_count: 14,
        platforms: "Win · Linux · macOS · Android",
        accent: Color32::from_rgb(15, 189, 140),
        available: true,
    },
    ExtensionCatalogItem {
        id: "sys_files",
        name: "Archivos / Sistema",
        description: "Explorador nativo para elegir uno o varios archivos, carpetas o rutas de guardado con filtros, lectura/escritura segura de texto/JSON y carga dinámica de audio externo (mods/).",
        blocks_count: 11,
        platforms: "Win · Linux · macOS* · Android (SAF plan)",
        accent: Color32::from_rgb(47, 133, 90),
        available: true,
    },
    ExtensionCatalogItem {
        id: "debug_engine",
        name: "Debug / Motor",
        description: "Controla en vivo FPS, pantalla completa, resolución interna, antialiasing, VSync, tiempo, atajos debug (F3/H), panel F3, hitboxes, colisiones y telemetría (FPS/ms/DC/instancias).",
        blocks_count: 28,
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
        id: "json_data",
        name: "JSON / Datos",
        description: "Parsea un archivo o texto JSON una sola vez en memoria (0 re-parseo por frame) y consulta/modifica rutas anidadas con puntos e índices (ej. notes.normal.0.t, timeChanges.0.bpm).",
        blocks_count: 8,
        platforms: "Win · Linux · macOS · Android",
        accent: Color32::from_rgb(217, 119, 6),
        available: true,
    },
    ExtensionCatalogItem {
        id: "atlas_xml",
        name: "Atlas XML / Sprites",
        description: "Carga en vivo atlas Sparrow (.png + .xml con rotated/frameX/Y), sprites .rml externos o imágenes sueltas desde mods/ usando 1 sola textura GPU (1 Draw Call).",
        blocks_count: 9,
        platforms: "Win · Linux · macOS · Android",
        accent: Color32::from_rgb(14, 165, 233),
        available: true,
    },
    ExtensionCatalogItem {
        id: "sprite_fx",
        name: "Shaders de Sprite (FX)",
        description: "Efectos GLSL por sprite estilo FNF: AdjustColor (HSBC), RimLight/DropShadow (con soporte de atlas), Outline, HSV, Grayscale, Mosaic, Wiggle, Mask y shader GLSL custom.",
        blocks_count: 12,
        platforms: "Win · Linux · macOS · Android",
        accent: Color32::from_rgb(147, 51, 234),
        available: true,
    },
    ExtensionCatalogItem {
        id: "screen_fx",
        name: "Efectos de Pantalla (Post-FX)",
        description: "Shader OpenGL opcional de cámara en FBO (HSBC, grayscale, blur, viñeta, mosaic, aberración cromática, tint, lluvia refractiva FNF con máscara uMask, pantalla mojada/humedad reactiva a luz y wipe). 0 coste en reposo.",
        blocks_count: 15,
        platforms: "Win · Linux · macOS · Android",
        accent: Color32::from_rgb(107, 70, 193),
        available: true,
    },
    ExtensionCatalogItem {
        id: "lighting_2d",
        name: "Iluminación 2D",
        description: "Oscurecimiento/color ambiental + luces puntuales y conos direccionales (hasta 64 en estado, 16 activas en GPU) compuestos en Multiply sin oscurecer la capa Draw GUI.",
        blocks_count: 7,
        platforms: "Win · Linux · macOS · Android",
        accent: Color32::from_rgb(245, 158, 11),
        available: true,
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
];

const MODAL_WIDTH: f32 = 640.0;
const ACTION_COL_WIDTH: f32 = 98.0;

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

        let total_avail = EXTENSION_CATALOG.iter().filter(|i| i.available).count();
        let active_count = EXTENSION_CATALOG
            .iter()
            .filter(|i| i.available && active_extensions.iter().any(|e| e.eq_ignore_ascii_case(i.id)))
            .count();

        let modal = egui::Modal::new(egui::Id::new("rusti_extensions_catalog_modal"))
            .backdrop_color(Color32::from_black_alpha(155))
            .show(ctx, |ui| {
                ui.set_width(MODAL_WIDTH);
                ui.set_max_width(MODAL_WIDTH);

                // Cabecera fija
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Catálogo de Extensiones").strong().size(16.0));
                    let badge_col = if active_count > 0 {
                        Color32::from_rgb(15, 189, 140)
                    } else {
                        Color32::from_rgb(150, 165, 158)
                    };
                    egui::Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(badge_col.r(), badge_col.g(), badge_col.b(), 34))
                        .stroke(Stroke::new(1.0_f32, badge_col))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new(format!("{}/{} activas", active_count, total_avail)).small().strong().color(badge_col));
                        });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cerrar").clicked() {
                            close_now = true;
                        }
                    });
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new("Activa solo los módulos que necesita tu proyecto. Desactivar una extensión oculta sus bloques sin borrar los que ya usaste en scripts.")
                        .small()
                        .weak(),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // Lista con scroll acotada para 1366x768
                let scroll_max_h = (ctx.screen_rect().height() - 250.0).clamp(240.0, 430.0);
                egui::ScrollArea::vertical()
                    .id_salt("rusti_ext_catalog_scroll")
                    .max_height(scroll_max_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let inner_w = (ui.available_width() - 6.0).max(280.0);
                        ui.label(RichText::new("Disponibles").small().strong().color(Color32::from_rgb(186, 204, 195)));
                        ui.add_space(4.0);
                        for item in EXTENSION_CATALOG.iter().filter(|i| i.available) {
                            if let Some(ev) = draw_extension_card(ui, inner_w, item, active_extensions) {
                                changed = Some(ev);
                            }
                            ui.add_space(6.0);
                        }

                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(RichText::new("Próximamente (Fase 2)").small().strong().weak());
                        ui.add_space(4.0);
                        for item in EXTENSION_CATALOG.iter().filter(|i| !i.available) {
                            draw_extension_card(ui, inner_w, item, active_extensions);
                            ui.add_space(6.0);
                        }
                    });

                // Pie fijo separado
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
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

fn draw_extension_card(
    ui: &mut egui::Ui,
    row_w: f32,
    item: &ExtensionCatalogItem,
    active_extensions: &mut Vec<String>,
) -> Option<(String, bool)> {
    let is_active = active_extensions.iter().any(|e| e.eq_ignore_ascii_case(item.id));
    let border = if is_active {
        item.accent
    } else if item.available {
        Color32::from_rgb(56, 68, 62)
    } else {
        Color32::from_rgb(44, 52, 48)
    };
    let fill = if item.available {
        Color32::from_rgb(24, 30, 28)
    } else {
        Color32::from_rgb(20, 24, 23)
    };
    let mut changed = None;

    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.2_f32, border))
        .rounding(Rounding::same(8.0))
        .inner_margin(10.0)
        .show(ui, |ui| {
            let avail_w = (row_w - 22.0).max(260.0);
            ui.set_min_width(avail_w);
            ui.set_max_width(avail_w);
            let text_max_w = (avail_w - 116.0).max(160.0);

            ui.horizontal(|ui| {
                // Barra lateral de acento + columna izquierda de texto con salto de línea limpio
                ui.allocate_ui_with_layout(
                    egui::vec2(text_max_w, 0.0),
                    egui::Layout::left_to_right(egui::Align::TOP),
                    |ui| {
                        ui.set_max_width(text_max_w);
                        let (bar, _) = ui.allocate_exact_size(egui::vec2(6.0, 44.0), egui::Sense::hover());
                        ui.painter().rect_filled(bar, Rounding::same(3.0), item.accent);
                        ui.add_space(6.0);
                        let body_w = (text_max_w - 14.0).max(140.0);
                        ui.vertical(|ui| {
                            ui.set_max_width(body_w);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(item.name).strong().size(13.5));
                                if item.available {
                                    ui.label(RichText::new(format!("{} bloques", item.blocks_count)).small().weak());
                                }
                                if is_active {
                                    egui::Frame::none()
                                        .fill(Color32::from_rgba_unmultiplied(item.accent.r(), item.accent.g(), item.accent.b(), 40))
                                        .stroke(Stroke::new(0.8_f32, item.accent))
                                        .rounding(Rounding::same(4.0))
                                        .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new("ACTIVA").small().strong().color(item.accent));
                                        });
                                }
                            });
                            ui.add(egui::Label::new(RichText::new(item.description).small()).wrap());
                            ui.add(egui::Label::new(RichText::new(format!("SO: {}", item.platforms)).small().weak()).wrap());
                        });
                    },
                );

                // Separación y columna derecha fija para el botón de acción
                let spacer = (ui.available_width() - ACTION_COL_WIDTH).max(8.0);
                ui.add_space(spacer);
                ui.allocate_ui_with_layout(
                    egui::vec2(ACTION_COL_WIDTH, 32.0),
                    egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                    |ui| {
                        let btn_size = egui::vec2(ACTION_COL_WIDTH - 4.0, 28.0);
                        if !item.available {
                            ui.add_enabled(false, egui::Button::new("Pronto").min_size(btn_size));
                        } else if is_active {
                            let clicked = ui.scope(|ui| {
                                let w = &mut ui.visuals_mut().widgets;
                                w.inactive.bg_fill = Color32::from_rgb(38, 44, 42);
                                w.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(108, 120, 114));
                                w.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(232, 238, 235));
                                w.hovered.bg_fill = Color32::from_rgb(138, 42, 52);
                                w.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(218, 92, 102));
                                w.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
                                w.active.bg_fill = Color32::from_rgb(112, 32, 42);
                                ui.add(
                                    egui::Button::new(RichText::new("Desactivar").strong())
                                        .rounding(Rounding::same(5.0))
                                        .min_size(btn_size),
                                ).clicked()
                            }).inner;
                            if clicked {
                                active_extensions.retain(|e| !e.eq_ignore_ascii_case(item.id));
                                changed = Some((item.id.to_string(), false));
                            }
                        } else {
                            let btn = egui::Button::new(RichText::new("Activar").strong().color(Color32::WHITE))
                                .fill(item.accent)
                                .rounding(Rounding::same(5.0))
                                .min_size(btn_size);
                            if ui.add(btn).clicked() {
                                active_extensions.push(item.id.to_string());
                                changed = Some((item.id.to_string(), true));
                            }
                        }
                    },
                );
            });
        });

    changed
}
