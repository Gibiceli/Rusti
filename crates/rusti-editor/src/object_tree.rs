use crate::object_modals::{show_object_modal, ObjectModal};
use eframe::egui::{self, Color32, RichText, Ui};
use rusti_player::project::SpriteDef;
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub enum ObjectAction {
    Select(usize),
    CreateObject { name: String, folder: String },
    RenameObject { old_name: String, new_name: String },
    DuplicateObject { source_name: String },
    DeleteObject { name: String },
    MoveToFolder { name: String, folder: String },
    ReorderObject { name: String, delta: isize },
}

#[derive(Default)]
pub struct ObjectTreeState {
    collapsed: HashSet<String>,
    extra_folders: BTreeSet<String>,
    modal: Option<ObjectModal>,
}

impl ObjectTreeState {
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        objects: &[SpriteDef],
        selected_idx: usize,
    ) -> Option<ObjectAction> {
        let mut action: Option<ObjectAction> = None;

        ui.add_space(4.0);
        ui.strong("Objetos (.rusti)");
        ui.horizontal(|ui| {
            if ui.small_button("+ Objeto").clicked() {
                self.modal = Some(ObjectModal::CreateObject {
                    name: "NuevoObjeto".to_string(),
                    folder: String::new(),
                });
            }
            if ui.small_button("+ Carpeta").clicked() {
                self.modal = Some(ObjectModal::CreateFolder {
                    name: String::new(),
                });
            }
        });
        ui.separator();

        let mut folder_names: BTreeSet<String> = self.extra_folders.clone();
        let mut stage_indices: Vec<usize> = Vec::new();
        let mut root_indices: Vec<usize> = Vec::new();
        let mut grouped: BTreeMap<String, Vec<usize>> = BTreeMap::new();

        for (idx, obj) in objects.iter().enumerate() {
            if obj.is_stage {
                stage_indices.push(idx);
            } else if obj.folder.trim().is_empty() {
                root_indices.push(idx);
            } else {
                let f = obj.folder.trim().to_string();
                folder_names.insert(f.clone());
                grouped.entry(f).or_default().push(idx);
            }
        }
        let all_folders: Vec<String> = folder_names.into_iter().collect();
        let non_stage_indices: Vec<usize> = objects
            .iter()
            .enumerate()
            .filter(|(_, o)| !o.is_stage)
            .map(|(i, _)| i)
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for idx in stage_indices {
                let obj = &objects[idx];
                let resp = ui.selectable_label(selected_idx == idx, format!("🖼 {}", obj.name));
                if resp.clicked() {
                    action = Some(ObjectAction::Select(idx));
                }
                resp.context_menu(|ui| {
                    ui.label(RichText::new("Stage (no editable)").small().weak());
                });
            }

            if !root_indices.is_empty() || !all_folders.is_empty() {
                ui.add_space(2.0);
                ui.separator();
            }

            for idx in root_indices {
                self.show_object_row(
                    ui,
                    objects,
                    idx,
                    selected_idx,
                    &non_stage_indices,
                    &all_folders,
                    &mut action,
                );
            }

            for folder in &all_folders {
                let is_collapsed = self.collapsed.contains(folder);
                let items = grouped.get(folder).map(|v| v.as_slice()).unwrap_or(&[]);
                let arrow = if is_collapsed { "▸" } else { "▾" };
                let header_label = format!("{} 📁 {} ({})", arrow, folder, items.len());
                let resp = ui.horizontal(|ui| {
                    let btn = ui.add(
                        egui::Label::new(RichText::new(header_label).strong())
                            .sense(egui::Sense::click()),
                    );
                    if btn.clicked() {
                        if is_collapsed {
                            self.collapsed.remove(folder);
                        } else {
                            self.collapsed.insert(folder.clone());
                        }
                    }
                    btn
                });
                resp.inner.context_menu(|ui| {
                    if ui.button("+ Nuevo objeto aquí").clicked() {
                        self.modal = Some(ObjectModal::CreateObject {
                            name: "NuevoObjeto".to_string(),
                            folder: folder.clone(),
                        });
                        ui.close_menu();
                    }
                    if items.is_empty() && ui.button("Quitar carpeta vacía").clicked() {
                        self.extra_folders.remove(folder);
                        self.collapsed.remove(folder);
                        ui.close_menu();
                    }
                });

                if !is_collapsed {
                    ui.indent(format!("folder_{}", folder), |ui| {
                        if items.is_empty() {
                            ui.label(RichText::new("(vacía)").small().weak());
                        } else {
                            for &idx in items {
                                self.show_object_row(
                                    ui,
                                    objects,
                                    idx,
                                    selected_idx,
                                    &non_stage_indices,
                                    &all_folders,
                                    &mut action,
                                );
                            }
                        }
                    });
                }
            }
        });

        show_object_modal(
            ctx,
            &mut self.modal,
            &mut self.extra_folders,
            &mut self.collapsed,
            &all_folders,
            &mut action,
        );
        action
    }

    #[allow(clippy::too_many_arguments)]
    fn show_object_row(
        &mut self,
        ui: &mut Ui,
        objects: &[SpriteDef],
        idx: usize,
        selected_idx: usize,
        non_stage_indices: &[usize],
        all_folders: &[String],
        action: &mut Option<ObjectAction>,
    ) {
        let obj = &objects[idx];
        let pos = non_stage_indices.iter().position(|&i| i == idx);
        let can_up = pos.map(|p| p > 0).unwrap_or(false);
        let can_down = pos.map(|p| p + 1 < non_stage_indices.len()).unwrap_or(false);

        let row = ui.selectable_label(selected_idx == idx, format!("● {}", obj.name));
        if row.clicked() {
            *action = Some(ObjectAction::Select(idx));
        }

        row.context_menu(|ui| {
            ui.label(RichText::new(&obj.name).strong());
            ui.separator();
            if ui.button("✏ Renombrar").clicked() {
                self.modal = Some(ObjectModal::RenameObject {
                    old_name: obj.name.clone(),
                    input: obj.name.clone(),
                });
                ui.close_menu();
            }
            if ui.button("📋 Duplicar").clicked() {
                *action = Some(ObjectAction::DuplicateObject {
                    source_name: obj.name.clone(),
                });
                ui.close_menu();
            }
            ui.menu_button("📁 Mover a carpeta", |ui| {
                if ui.selectable_label(obj.folder.is_empty(), "(Raíz)").clicked() {
                    *action = Some(ObjectAction::MoveToFolder {
                        name: obj.name.clone(),
                        folder: String::new(),
                    });
                    ui.close_menu();
                }
                for f in all_folders {
                    if ui.selectable_label(&obj.folder == f, f).clicked() {
                        *action = Some(ObjectAction::MoveToFolder {
                            name: obj.name.clone(),
                            folder: f.clone(),
                        });
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("Otra carpeta...").clicked() {
                    self.modal = Some(ObjectModal::MoveToFolder {
                        name: obj.name.clone(),
                        target: obj.folder.clone(),
                    });
                    ui.close_menu();
                }
            });
            ui.separator();
            if ui.add_enabled(can_up, egui::Button::new("⬆ Subir orden")).clicked() {
                *action = Some(ObjectAction::ReorderObject {
                    name: obj.name.clone(),
                    delta: -1,
                });
                ui.close_menu();
            }
            if ui.add_enabled(can_down, egui::Button::new("⬇ Bajar orden")).clicked() {
                *action = Some(ObjectAction::ReorderObject {
                    name: obj.name.clone(),
                    delta: 1,
                });
                ui.close_menu();
            }
            ui.separator();
            if ui
                .button(RichText::new("🗑 Eliminar").color(Color32::from_rgb(235, 95, 95)))
                .clicked()
            {
                self.modal = Some(ObjectModal::ConfirmDelete {
                    name: obj.name.clone(),
                });
                ui.close_menu();
            }
        });
    }
}
