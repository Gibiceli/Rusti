use crate::folder_io::folder_leaf_name;
use crate::object_nodes::show_add_node_menu;
use crate::object_tree::ObjectAction;
use eframe::egui::{self, Color32, RichText};
use rusti_player::project::SpriteDef;

pub enum ObjectModal {
    CreateObject { name: String, folder: String },
    CreateFolder { name: String, parent: String },
    RenameObject { old_name: String, input: String },
    MoveToFolder { name: String, target: String },
    ConfirmDelete { name: String },
    RenameFolder { old_path: String, input: String },
    ConfirmDeleteFolder { path: String, object_count: usize },
}

pub fn show_object_modal(
    ctx: &egui::Context,
    modal_slot: &mut Option<ObjectModal>,
    all_folders: &[String],
    action: &mut Option<ObjectAction>,
) {
    let Some(modal) = modal_slot.as_mut() else {
        return;
    };
    let mut close = false;
    let title = match modal {
        ObjectModal::CreateObject { .. } => "Nuevo objeto",
        ObjectModal::CreateFolder { parent, .. } if parent.is_empty() => "Nueva carpeta",
        ObjectModal::CreateFolder { .. } => "Nueva subcarpeta",
        ObjectModal::RenameObject { .. } => "Renombrar objeto",
        ObjectModal::MoveToFolder { .. } => "Mover a carpeta",
        ObjectModal::ConfirmDelete { .. } => "Eliminar objeto",
        ObjectModal::RenameFolder { .. } => "Renombrar carpeta",
        ObjectModal::ConfirmDeleteFolder { .. } => "Eliminar carpeta",
    };

    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| match modal {
            ObjectModal::CreateObject { name, folder } => {
                ui.label("Nombre:");
                let ed = ui.text_edit_singleline(name);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.label("Carpeta (opcional):");
                let selected = if folder.is_empty() {
                    "(Raíz)".to_string()
                } else {
                    folder.clone()
                };
                egui::ComboBox::from_id_salt("new_obj_folder")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(folder, String::new(), "(Raíz)");
                        for f in all_folders {
                            ui.selectable_value(folder, f.clone(), f);
                        }
                    });
                ui.horizontal(|ui| {
                    if (ui.button("Crear").clicked() || enter) && !name.trim().is_empty() {
                        *action = Some(ObjectAction::CreateObject {
                            name: name.clone(),
                            folder: folder.clone(),
                        });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
            ObjectModal::CreateFolder { name, parent } => {
                if !parent.is_empty() {
                    ui.label(RichText::new(format!("Dentro de: {}", parent)).small().weak());
                }
                ui.label("Nombre de la carpeta:");
                let ed = ui.text_edit_singleline(name);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if (ui.button("Crear").clicked() || enter) && !name.trim().is_empty() {
                        let full = if parent.is_empty() {
                            name.trim().to_string()
                        } else {
                            format!("{}/{}", parent, name.trim())
                        };
                        *action = Some(ObjectAction::CreateFolder { path: full });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
            ObjectModal::RenameObject { old_name, input } => {
                ui.label(format!("Nuevo nombre para '{}':", old_name));
                let ed = ui.text_edit_singleline(input);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if (ui.button("Guardar").clicked() || enter) && !input.trim().is_empty() {
                        *action = Some(ObjectAction::RenameObject {
                            old_name: old_name.clone(),
                            new_name: input.clone(),
                        });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
            ObjectModal::MoveToFolder { name, target } => {
                ui.label(format!("Carpeta para '{}' (ej. Enemigos/Jefes):", name));
                let ed = ui.text_edit_singleline(target);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if ui.button("Mover").clicked() || enter {
                        *action = Some(ObjectAction::MoveToFolder {
                            name: name.clone(),
                            folder: target.trim().to_string(),
                        });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
            ObjectModal::ConfirmDelete { name } => {
                ui.label(format!(
                    "¿Eliminar permanentemente '{}' y su carpeta en disco?",
                    name
                ));
                ui.horizontal(|ui| {
                    let del = ui.button(
                        RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95)),
                    );
                    if del.clicked() {
                        *action = Some(ObjectAction::DeleteObject { name: name.clone() });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
            ObjectModal::RenameFolder { old_path, input } => {
                ui.label(format!(
                    "Nuevo nombre para '{}':",
                    folder_leaf_name(old_path)
                ));
                let ed = ui.text_edit_singleline(input);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if (ui.button("Guardar").clicked() || enter) && !input.trim().is_empty() {
                        *action = Some(ObjectAction::RenameFolder {
                            old_path: old_path.clone(),
                            new_name: input.clone(),
                        });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
            ObjectModal::ConfirmDeleteFolder { path, object_count } => {
                let msg = if *object_count == 0 {
                    format!("¿Eliminar la carpeta vacía '{}'?", path)
                } else {
                    format!(
                        "¿Eliminar '{}' junto con sus {} objeto(s) y subcarpetas?",
                        path, object_count
                    )
                };
                ui.label(msg);
                ui.horizontal(|ui| {
                    let del = ui.button(
                        RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95)),
                    );
                    if del.clicked() {
                        *action = Some(ObjectAction::DeleteFolder { path: path.clone() });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
        });

    if close {
        *modal_slot = None;
    }
}

pub fn show_folder_context_menu(
    ui: &mut egui::Ui,
    folder: &str,
    obj_count: usize,
    can_up: bool,
    can_down: bool,
    modal_slot: &mut Option<ObjectModal>,
    action: &mut Option<ObjectAction>,
) {
    ui.label(RichText::new(folder).strong());
    ui.separator();
    if ui.button("+ Nuevo objeto aquí").clicked() {
        *modal_slot = Some(ObjectModal::CreateObject {
            name: "NuevoObjeto".into(),
            folder: folder.into(),
        });
        ui.close_menu();
    }
    if ui.button("+ Nueva subcarpeta").clicked() {
        *modal_slot = Some(ObjectModal::CreateFolder {
            name: String::new(),
            parent: folder.into(),
        });
        ui.close_menu();
    }
    ui.separator();
    if ui.button("Renombrar").clicked() {
        *modal_slot = Some(ObjectModal::RenameFolder {
            old_path: folder.into(),
            input: folder_leaf_name(folder).into(),
        });
        ui.close_menu();
    }
    if ui.button("Duplicar").clicked() {
        *action = Some(ObjectAction::DuplicateFolder { path: folder.into() });
        ui.close_menu();
    }
    if ui.add_enabled(can_up, egui::Button::new("Subir orden")).clicked() {
        *action = Some(ObjectAction::ReorderFolder { path: folder.into(), delta: -1 });
        ui.close_menu();
    }
    if ui.add_enabled(can_down, egui::Button::new("Bajar orden")).clicked() {
        *action = Some(ObjectAction::ReorderFolder { path: folder.into(), delta: 1 });
        ui.close_menu();
    }
    ui.separator();
    if ui.button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95))).clicked() {
        *modal_slot = Some(ObjectModal::ConfirmDeleteFolder {
            path: folder.into(),
            object_count: obj_count,
        });
        ui.close_menu();
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_object_context_menu(
    ui: &mut egui::Ui,
    obj: &SpriteDef,
    can_up: bool,
    can_down: bool,
    all_folders: &[String],
    modal_slot: &mut Option<ObjectModal>,
    action: &mut Option<ObjectAction>,
) {
    let obj_name = obj.name.as_str();
    let obj_folder = obj.folder.as_str();
    ui.label(RichText::new(obj_name).strong());
    ui.separator();
    ui.menu_button("+ Añadir nodo", |ui| {
        show_add_node_menu(ui, obj, action);
    });
    if obj.is_stage {
        return;
    }
    ui.separator();
    if ui.button("Renombrar").clicked() {
        *modal_slot = Some(ObjectModal::RenameObject {
            old_name: obj_name.into(),
            input: obj_name.into(),
        });
        ui.close_menu();
    }
    if ui.button("Duplicar").clicked() {
        *action = Some(ObjectAction::DuplicateObject { source_name: obj_name.into() });
        ui.close_menu();
    }
    ui.menu_button("Mover a carpeta", |ui| {
        if ui.selectable_label(obj_folder.is_empty(), "(Raíz)").clicked() {
            *action = Some(ObjectAction::MoveToFolder { name: obj_name.into(), folder: String::new() });
            ui.close_menu();
        }
        for f in all_folders {
            if ui.selectable_label(obj_folder == f, f).clicked() {
                *action = Some(ObjectAction::MoveToFolder { name: obj_name.into(), folder: f.clone() });
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.button("Otra carpeta...").clicked() {
            *modal_slot = Some(ObjectModal::MoveToFolder { name: obj_name.into(), target: obj_folder.into() });
            ui.close_menu();
        }
    });
    ui.separator();
    if ui.add_enabled(can_up, egui::Button::new("Subir orden")).clicked() {
        *action = Some(ObjectAction::ReorderObject { name: obj_name.into(), delta: -1 });
        ui.close_menu();
    }
    if ui.add_enabled(can_down, egui::Button::new("Bajar orden")).clicked() {
        *action = Some(ObjectAction::ReorderObject { name: obj_name.into(), delta: 1 });
        ui.close_menu();
    }
    ui.separator();
    if ui.button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95))).clicked() {
        *modal_slot = Some(ObjectModal::ConfirmDelete { name: obj_name.into() });
        ui.close_menu();
    }
}
