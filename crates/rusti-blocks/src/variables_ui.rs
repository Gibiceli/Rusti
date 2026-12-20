use crate::catalog::BlockShape;
use crate::shapes;
use egui::{
    Align2, Color32, Context, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableItem {
    pub name: String,
    pub is_global: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VariableAction {
    Create { name: String, is_global: bool },
    Rename { old_name: String, new_name: String, is_global: bool },
    Delete { name: String, is_global: bool },
}

#[derive(Debug, Clone)]
pub enum VariableModal {
    Create { name: String, is_global: bool },
    Rename { old_name: String, input: String, is_global: bool },
    ConfirmDelete { name: String, is_global: bool },
}

#[derive(Debug, Clone, Default)]
pub struct VariablesUiState {
    pub modal: Option<VariableModal>,
    pub pending_action: Option<VariableAction>,
}

/// Muestra el botón `+ Crear variable` y las píldoras arrastrables de variables existentes
/// al inicio de la categoría `Variables` de la paleta.
pub fn show_variables_palette_section(
    ui: &mut Ui,
    state: &mut VariablesUiState,
    vars: &[VariableItem],
    is_stage: bool,
    dragging_var_name: &mut Option<String>,
) {
    if ui.button("+ Crear variable").clicked() {
        state.modal = Some(VariableModal::Create {
            name: String::new(),
            is_global: true,
        });
    }
    if vars.is_empty() {
        ui.add_space(2.0);
        ui.label(RichText::new("Sin variables aún.").small().weak());
    } else {
        ui.add_space(4.0);
        let fill = Color32::from_rgb(255, 140, 26);
        let stroke = Stroke::new(1.1_f32, Color32::from_rgb(219, 110, 0));
        let font = FontId::proportional(10.5);
        for item in vars {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let tag = if item.is_global { "G" } else { "L" };
                let label = format!("{} [{}]", item.name, tag);
                let g = ui.painter().layout_no_wrap(label.clone(), font.clone(), Color32::WHITE);
                let pill_w = (g.size().x + 20.0).clamp(64.0, 178.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(pill_w, 23.0), Sense::click_and_drag());
                shapes::draw_block_shape(ui.painter(), rect, BlockShape::Reporter, 0.9, fill, stroke);
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &label,
                    font.clone(),
                    Color32::WHITE,
                );
                if resp.drag_started() {
                    *dragging_var_name = Some(item.name.clone());
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                resp.context_menu(|ui| {
                    ui.label(RichText::new(&item.name).strong());
                    ui.separator();
                    if ui.button("Renombrar").clicked() {
                        state.modal = Some(VariableModal::Rename {
                            old_name: item.name.clone(),
                            input: item.name.clone(),
                            is_global: item.is_global,
                        });
                        ui.close_menu();
                    }
                    if ui.button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95))).clicked() {
                        state.modal = Some(VariableModal::ConfirmDelete {
                            name: item.name.clone(),
                            is_global: item.is_global,
                        });
                        ui.close_menu();
                    }
                });

                if ui.small_button("Ren").on_hover_text("Renombrar variable").clicked() {
                    state.modal = Some(VariableModal::Rename {
                        old_name: item.name.clone(),
                        input: item.name.clone(),
                        is_global: item.is_global,
                    });
                }
                if ui
                    .small_button(RichText::new("x").color(Color32::from_rgb(235, 110, 110)))
                    .on_hover_text("Eliminar variable")
                    .clicked()
                {
                    state.modal = Some(VariableModal::ConfirmDelete {
                        name: item.name.clone(),
                        is_global: item.is_global,
                    });
                }
            });
            ui.add_space(2.0);
        }
    }
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);
    let _ = is_stage;
}

pub fn show_variable_modal(ctx: &Context, state: &mut VariablesUiState, is_stage: bool) {
    let Some(modal) = state.modal.as_mut() else {
        return;
    };
    let mut close = false;
    let title = match modal {
        VariableModal::Create { .. } => "Nueva variable",
        VariableModal::Rename { .. } => "Renombrar variable",
        VariableModal::ConfirmDelete { .. } => "Eliminar variable",
    };

    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| match modal {
            VariableModal::Create { name, is_global } => {
                ui.label("Nombre de la variable:");
                let ed = ui.text_edit_singleline(name);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !is_stage {
                    ui.horizontal(|ui| {
                        ui.radio_value(is_global, true, "Global (todos los objetos)");
                        ui.radio_value(is_global, false, "Local (solo este objeto)");
                    });
                } else {
                    *is_global = true;
                }
                ui.horizontal(|ui| {
                    if (ui.button("Crear").clicked() || enter) && !name.trim().is_empty() {
                        state.pending_action = Some(VariableAction::Create {
                            name: name.trim().to_string(),
                            is_global: *is_global,
                        });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
            VariableModal::Rename { old_name, input, is_global } => {
                ui.label(format!("Nuevo nombre para '{}':", old_name));
                let ed = ui.text_edit_singleline(input);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if (ui.button("Guardar").clicked() || enter) && !input.trim().is_empty() {
                        state.pending_action = Some(VariableAction::Rename {
                            old_name: old_name.clone(),
                            new_name: input.trim().to_string(),
                            is_global: *is_global,
                        });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
            VariableModal::ConfirmDelete { name, is_global } => {
                let scope = if *is_global { "global" } else { "local" };
                ui.label(format!("¿Eliminar la variable {} '{}'?", scope, name));
                ui.horizontal(|ui| {
                    if ui
                        .button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95)))
                        .clicked()
                    {
                        state.pending_action = Some(VariableAction::Delete {
                            name: name.clone(),
                            is_global: *is_global,
                        });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
        });
    if close {
        state.modal = None;
    }
}

pub fn draw_var_drag_ghost(ctx: &Context, var_name: &str, pointer_pos: Pos2, zoom: f32) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("rusti_var_ghost"),
    ));
    let font = FontId::proportional((10.8 * zoom).clamp(9.0, 16.0));
    let g = painter.layout_no_wrap(var_name.to_string(), font.clone(), Color32::WHITE);
    let w = (g.size().x + 22.0 * zoom).max(56.0 * zoom);
    let h = (24.0 * zoom).clamp(20.0, 36.0);
    let rect = Rect::from_min_size(pointer_pos - Vec2::new(24.0, h * 0.5), Vec2::new(w, h));
    shapes::draw_block_shape(
        &painter,
        rect,
        BlockShape::Reporter,
        zoom,
        Color32::from_rgb(255, 140, 26).gamma_multiply(0.92),
        Stroke::new(1.3_f32, Color32::from_rgb(219, 110, 0)),
    );
    painter.text(rect.center(), Align2::CENTER_CENTER, var_name, font, Color32::WHITE);
}

#[allow(clippy::too_many_arguments)]
pub fn handle_var_drag_and_drop(
    ctx: &Context,
    dragging_var_name: &mut Option<String>,
    canvas_rect: Rect,
    pan: Vec2,
    zoom: f32,
    catalog: &crate::catalog::BlockCatalog,
    expr_drop: Option<&crate::reporters::SlotDropTarget>,
    blocks: &mut std::collections::HashMap<String, rusti_player::project::BlockDef>,
    dropped_positions: &mut std::collections::HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    selected_block_id: &mut Option<String>,
) -> bool {
    let Some(var_name) = dragging_var_name.clone() else { return false; };
    let pointer_pos = ctx.pointer_interact_pos().or_else(|| ctx.pointer_hover_pos());
    if let Some(pos) = pointer_pos {
        draw_var_drag_ghost(ctx, &var_name, pos, zoom);
    }
    let mut modified = false;
    if ctx.input(|i| i.pointer.any_released()) {
        if let Some(pos) = pointer_pos {
            if canvas_rect.contains(pos) {
                if let Some(spec) = catalog.get_block("data_variable") {
                    let new_id = crate::palette::instantiate_block(spec, blocks);
                    if let Some(blk) = blocks.get_mut(&new_id) {
                        blk.fields.insert("VARIABLE".to_string(), serde_json::json!([var_name, serde_json::Value::Null]));
                    }
                    let world = (pos - canvas_rect.min - pan) / zoom;
                    let world_pos = Pos2::new(world.x, world.y);
                    if let Some(ed) = expr_drop {
                        crate::reporters::apply_expr_drop(&new_id, ed, blocks, dropped_positions, z_order, world_pos);
                    } else {
                        dropped_positions.insert(new_id.clone(), world_pos);
                        crate::drag::bring_to_front(z_order, &new_id);
                    }
                    *selected_block_id = Some(new_id);
                    modified = true;
                }
            }
        }
        *dragging_var_name = None;
    }
    modified
}
