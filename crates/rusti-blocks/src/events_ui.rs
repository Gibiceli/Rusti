use crate::catalog::BlockShape;
use crate::shapes;
use egui::{Align2, Color32, Context, FontId, RichText, Sense, Stroke, Ui, Vec2};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventAction {
    Create { name: String },
    Rename { old_name: String, new_name: String },
    Delete { name: String },
}

#[derive(Debug, Clone)]
pub enum EventModal {
    Create { name: String },
    Rename { old_name: String, input: String },
    ConfirmDelete { name: String },
}

#[derive(Debug, Clone, Default)]
pub struct EventsUiState {
    pub modal: Option<EventModal>,
    pub pending_action: Option<EventAction>,
}

/// Sección de gestión de eventos al inicio de la categoría `Eventos` en la paleta.
pub fn show_events_palette_section(
    ui: &mut Ui,
    state: &mut EventsUiState,
    events: &[String],
) {
    if ui.button("+ Crear evento").clicked() {
        state.modal = Some(EventModal::Create { name: String::new() });
    }
    if events.is_empty() {
        ui.add_space(2.0);
        ui.label(RichText::new("Sin eventos aún.").small().weak());
    } else {
        ui.add_space(4.0);
        let fill = Color32::from_rgb(255, 191, 0);
        let stroke = Stroke::new(1.1_f32, Color32::from_rgb(204, 153, 0));
        let font = FontId::proportional(10.5);
        for name in events {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let g = ui.painter().layout_no_wrap(name.clone(), font.clone(), Color32::WHITE);
                let pill_w = (g.size().x + 20.0).clamp(64.0, 168.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(pill_w, 22.0), Sense::click());
                shapes::draw_block_shape(ui.painter(), rect, BlockShape::Reporter, 0.88, fill, stroke);
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, name, font.clone(), Color32::from_rgb(40, 30, 0));
                resp.context_menu(|ui| {
                    ui.label(RichText::new(name).strong());
                    ui.separator();
                    if ui.button("Renombrar").clicked() {
                        state.modal = Some(EventModal::Rename { old_name: name.clone(), input: name.clone() });
                        ui.close_menu();
                    }
                    if ui.button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95))).clicked() {
                        state.modal = Some(EventModal::ConfirmDelete { name: name.clone() });
                        ui.close_menu();
                    }
                });
                if ui.small_button("Ren").on_hover_text("Renombrar evento (propaga a scripts)").clicked() {
                    state.modal = Some(EventModal::Rename { old_name: name.clone(), input: name.clone() });
                }
                if ui
                    .small_button(RichText::new("x").color(Color32::from_rgb(235, 110, 110)))
                    .on_hover_text("Eliminar evento")
                    .clicked()
                {
                    state.modal = Some(EventModal::ConfirmDelete { name: name.clone() });
                }
            });
            ui.add_space(2.0);
        }
    }
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);
}

pub fn show_event_modal(ctx: &Context, state: &mut EventsUiState) {
    let Some(modal) = state.modal.as_mut() else { return };
    let mut close = false;
    let title = match modal {
        EventModal::Create { .. } => "Nuevo evento",
        EventModal::Rename { .. } => "Renombrar evento",
        EventModal::ConfirmDelete { .. } => "Eliminar evento",
    };

    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| match modal {
            EventModal::Create { name } => {
                ui.label("Nombre del evento:");
                let ed = ui.text_edit_singleline(name);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if (ui.button("Crear").clicked() || enter) && !name.trim().is_empty() {
                        state.pending_action = Some(EventAction::Create { name: name.trim().to_string() });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() { close = true; }
                });
            }
            EventModal::Rename { old_name, input } => {
                ui.label(format!("Nuevo nombre para '{}':", old_name));
                ui.label(RichText::new("Se actualizará en todos los scripts del proyecto.").small().weak());
                let ed = ui.text_edit_singleline(input);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if (ui.button("Guardar").clicked() || enter) && !input.trim().is_empty() {
                        state.pending_action = Some(EventAction::Rename {
                            old_name: old_name.clone(),
                            new_name: input.trim().to_string(),
                        });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() { close = true; }
                });
            }
            EventModal::ConfirmDelete { name } => {
                ui.label(format!("¿Eliminar el evento '{}' de la lista del proyecto?", name));
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95))).clicked() {
                        state.pending_action = Some(EventAction::Delete { name: name.clone() });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() { close = true; }
                });
            }
        });
    if close {
        state.modal = None;
    }
}

