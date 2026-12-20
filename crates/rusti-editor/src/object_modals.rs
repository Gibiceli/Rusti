use eframe::egui::{self, Color32, RichText};
use std::collections::BTreeSet;

use crate::object_tree::ObjectAction;

pub enum ObjectModal {
    CreateObject { name: String, folder: String },
    CreateFolder { name: String },
    RenameObject { old_name: String, input: String },
    MoveToFolder { name: String, target: String },
    ConfirmDelete { name: String },
}

pub fn show_object_modal(
    ctx: &egui::Context,
    modal_slot: &mut Option<ObjectModal>,
    extra_folders: &mut BTreeSet<String>,
    collapsed: &mut std::collections::HashSet<String>,
    all_folders: &[String],
    action: &mut Option<ObjectAction>,
) {
    let Some(modal) = modal_slot.as_mut() else {
        return;
    };
    let mut close = false;
    let title = match modal {
        ObjectModal::CreateObject { .. } => "Nuevo objeto",
        ObjectModal::CreateFolder { .. } => "Nueva carpeta",
        ObjectModal::RenameObject { .. } => "Renombrar objeto",
        ObjectModal::MoveToFolder { .. } => "Mover a carpeta",
        ObjectModal::ConfirmDelete { .. } => "Eliminar objeto",
    };

    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| match modal {
            ObjectModal::CreateObject { name, folder } => {
                ui.label("Nombre:");
                let ed = ui.text_edit_singleline(name);
                if ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    *action = Some(ObjectAction::CreateObject {
                        name: name.clone(),
                        folder: folder.clone(),
                    });
                    close = true;
                }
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
                    if ui.button("Crear").clicked() && !name.trim().is_empty() {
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
            ObjectModal::CreateFolder { name } => {
                ui.label("Nombre de la carpeta:");
                ui.text_edit_singleline(name);
                ui.horizontal(|ui| {
                    if ui.button("Crear").clicked() {
                        let clean = name.trim().to_string();
                        if !clean.is_empty() {
                            extra_folders.insert(clean.clone());
                            collapsed.remove(&clean);
                        }
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
            ObjectModal::RenameObject { old_name, input } => {
                ui.label(format!("Nuevo nombre para '{}':", old_name));
                ui.text_edit_singleline(input);
                ui.horizontal(|ui| {
                    if ui.button("Guardar").clicked() && !input.trim().is_empty() {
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
                ui.label(format!("Carpeta para '{}' (vacío = raíz):", name));
                ui.text_edit_singleline(target);
                ui.horizontal(|ui| {
                    if ui.button("Mover").clicked() {
                        let clean = target.trim().to_string();
                        if !clean.is_empty() {
                            extra_folders.insert(clean.clone());
                        }
                        *action = Some(ObjectAction::MoveToFolder {
                            name: name.clone(),
                            folder: clean,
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
        });

    if close {
        *modal_slot = None;
    }
}

