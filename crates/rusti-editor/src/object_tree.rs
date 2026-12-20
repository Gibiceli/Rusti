use crate::folder_io::{
    collect_all_folders, folder_leaf_name, is_same_or_descendant, normalize_folder_path,
    parent_folder,
};
use crate::object_modals::{
    show_folder_context_menu, show_object_context_menu, show_object_modal, ObjectModal,
};
use crate::theme::ACCENT_SAGE;
use crate::tree_dnd::{DragPayload, TreeDndState};
use crate::tree_preview::{
    paint_chevron, paint_folder_icon, show_object_hover_card, show_thumbnail,
};
use eframe::egui::{self, Color32, Rect, RichText, Rounding, Stroke, TextureHandle, Ui, Vec2};
use rusti_player::project::SpriteDef;
use std::collections::{BTreeMap, HashSet};

pub enum ObjectAction {
    Select(usize),
    CreateObject { name: String, folder: String },
    RenameObject { old_name: String, new_name: String },
    DuplicateObject { source_name: String },
    DeleteObject { name: String },
    MoveToFolder { name: String, folder: String },
    ReorderObject { name: String, delta: isize },
    DropObjectRelative { name: String, target: String, before: bool },
    CreateFolder { path: String },
    RenameFolder { old_path: String, new_name: String },
    DuplicateFolder { path: String },
    DeleteFolder { path: String },
    MoveFolderInto { path: String, target_parent: String },
    ReorderFolder { path: String, delta: isize },
    DropFolderRelative { path: String, target: String, before: bool },
}

#[derive(Default)]
pub struct ObjectTreeState {
    pub collapsed: HashSet<String>,
    pub folders_order: Vec<String>,
    pub search_query: String,
    focus_search: bool,
    modal: Option<ObjectModal>,
    dnd: TreeDndState,
}

impl ObjectTreeState {
    pub fn show<'a, F>(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        objects: &[SpriteDef],
        selected_idx: usize,
        tex_lookup: F,
    ) -> Option<ObjectAction>
    where
        F: Fn(usize) -> Option<&'a TextureHandle>,
    {
        let mut action: Option<ObjectAction> = None;
        self.dnd.begin_frame();

        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            self.focus_search = true;
        }

        ui.add_space(6.0);
        ui.strong("Objetos (.rusti)");
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if ui.button("+ Objeto").clicked() {
                self.modal = Some(ObjectModal::CreateObject { name: "NuevoObjeto".into(), folder: String::new() });
            }
            if ui.button("+ Carpeta").clicked() {
                self.modal = Some(ObjectModal::CreateFolder { name: String::new(), parent: String::new() });
            }
        });
        ui.add_space(3.0);

        let search_id = ui.make_persistent_id("tree_search_input");
        let mut first_match: Option<usize> = None;
        ui.horizontal(|ui| {
            let te = egui::TextEdit::singleline(&mut self.search_query)
                .id(search_id)
                .hint_text("Buscar (Ctrl+K)...")
                .desired_width((ui.available_width() - 26.0).max(80.0));
            let resp = ui.add(te);
            if self.focus_search { resp.request_focus(); self.focus_search = false; }
            if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.search_query.clear(); resp.surrender_focus();
            }
            if !self.search_query.is_empty() && ui.small_button("x").clicked() { self.search_query.clear(); }
        });
        ui.separator();

        let query = self.search_query.trim().to_lowercase();
        let all_folders = collect_all_folders(&self.folders_order, objects);

        let mut stage_indices = Vec::new();
        let mut root_objects = Vec::new();
        let mut folder_objects: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, obj) in objects.iter().enumerate() {
            if obj.is_stage {
                stage_indices.push(idx);
            } else {
                let norm = normalize_folder_path(&obj.folder);
                if norm.is_empty() {
                    root_objects.push(idx);
                } else {
                    folder_objects.entry(norm).or_default().push(idx);
                }
            }
        }
        let non_stage: Vec<usize> = objects
            .iter()
            .enumerate()
            .filter(|(_, o)| !o.is_stage)
            .map(|(i, _)| i)
            .collect();

        let mut children_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for f in &all_folders {
            children_map.entry(parent_folder(f)).or_default().push(f.clone());
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            for idx in stage_indices {
                let obj = &objects[idx];
                if !query.is_empty() && !obj.name.to_lowercase().contains(&query) {
                    continue;
                }
                if first_match.is_none() {
                    first_match = Some(idx);
                }
                let resp = ui.horizontal(|ui| {
                    show_thumbnail(ui, 18.0, tex_lookup(idx), true);
                    let lbl = ui.selectable_label(selected_idx == idx, &obj.name);
                    lbl.on_hover_ui(|ui| show_object_hover_card(ui, obj, tex_lookup(idx)))
                });
                if resp.inner.clicked() {
                    action = Some(ObjectAction::Select(idx));
                }
            }

            ui.add_space(2.0);
            ui.separator();

            for &idx in &root_objects {
                let obj = &objects[idx];
                if !query.is_empty() && !obj.name.to_lowercase().contains(&query) {
                    continue;
                }
                if first_match.is_none() {
                    first_match = Some(idx);
                }
                self.show_object_row(
                    ui, objects, idx, selected_idx, &non_stage, &all_folders,
                    &query, tex_lookup(idx), &mut action,
                );
            }

            let top_folders = children_map.get("").cloned().unwrap_or_default();
            for folder in top_folders {
                self.show_folder_branch(
                    ui, &folder, objects, selected_idx, &non_stage, &all_folders,
                    &children_map, &folder_objects, &query, &tex_lookup, &mut first_match,
                    &mut action,
                );
            }

            // Drop zone at bottom to move items back to root
            let (root_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 28.0),
                egui::Sense::hover(),
            );
            self.dnd.evaluate_root_zone(ui, ui.painter(), root_rect);
        });

        if !query.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some(idx) = first_match {
                action = Some(ObjectAction::Select(idx));
            }
        }

        if let Some(drop_act) = self.dnd.finish_frame(ui) {
            action = Some(drop_act);
        }

        show_object_modal(ctx, &mut self.modal, &all_folders, &mut action);
        action
    }

    #[allow(clippy::too_many_arguments)]
    fn show_folder_branch<'a, F>(
        &mut self,
        ui: &mut Ui,
        folder: &str,
        objects: &[SpriteDef],
        selected_idx: usize,
        non_stage: &[usize],
        all_folders: &[String],
        children_map: &BTreeMap<String, Vec<String>>,
        folder_objects: &BTreeMap<String, Vec<usize>>,
        query: &str,
        tex_lookup: &F,
        first_match: &mut Option<usize>,
        action: &mut Option<ObjectAction>,
    ) where
        F: Fn(usize) -> Option<&'a TextureHandle>,
    {
        let obj_count = objects
            .iter()
            .filter(|o| !o.is_stage && is_same_or_descendant(&o.folder, folder))
            .count();
        let folder_matches = !query.is_empty() && folder_leaf_name(folder).to_lowercase().contains(query);
        let descendant_match = !query.is_empty()
            && objects.iter().any(|o| {
                !o.is_stage
                    && is_same_or_descendant(&o.folder, folder)
                    && o.name.to_lowercase().contains(query)
            });
        if !query.is_empty() && !folder_matches && !descendant_match {
            return;
        }

        let is_expanded = if !query.is_empty() && descendant_match {
            true
        } else {
            !self.collapsed.contains(folder)
        };
        let parent = parent_folder(folder);
        let siblings = children_map.get(&parent).map(|v| v.as_slice()).unwrap_or(&[]);
        let s_pos = siblings.iter().position(|f| f == folder);
        let can_up = s_pos.map(|p| p > 0).unwrap_or(false);
        let can_down = s_pos.map(|p| p + 1 < siblings.len()).unwrap_or(false);

        let (row_rect, row_resp) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 22.0),
            egui::Sense::click_and_drag(),
        );
        let painter = ui.painter();
        if folder_matches {
            painter.rect_filled(row_rect, Rounding::same(3.0), Color32::from_rgba_unmultiplied(112, 178, 146, 52));
        } else if row_resp.hovered() {
            painter.rect_filled(row_rect, Rounding::same(3.0), Color32::from_white_alpha(14));
        }
        let chev_rect = Rect::from_min_size(row_rect.min + Vec2::new(2.0, 4.0), Vec2::splat(14.0));
        let ico_rect = Rect::from_min_size(row_rect.min + Vec2::new(18.0, 3.0), Vec2::splat(16.0));
        paint_chevron(painter, chev_rect, is_expanded, Color32::from_gray(190));
        paint_folder_icon(painter, ico_rect, is_expanded, Color32::from_rgb(218, 178, 102));
        let text_pos = row_rect.min + Vec2::new(38.0, 3.0);
        painter.text(
            text_pos,
            egui::Align2::LEFT_TOP,
            format!("{} ({})", folder_leaf_name(folder), obj_count),
            egui::FontId::proportional(13.0),
            ui.visuals().strong_text_color(),
        );

        if row_resp.clicked() {
            if is_expanded {
                self.collapsed.insert(folder.to_string());
            } else {
                self.collapsed.remove(folder);
            }
        }
        self.dnd.track_drag_source(&row_resp, DragPayload::Folder(folder.to_string()));
        self.dnd.evaluate_folder_row(ui, painter, row_rect, folder);

        row_resp.context_menu(|ui| {
            show_folder_context_menu(
                ui, folder, obj_count, can_up, can_down, &mut self.modal, action,
            );
        });

        if is_expanded {
            ui.indent(format!("fld_{}", folder), |ui| {
                let subs = children_map.get(folder).cloned().unwrap_or_default();
                for sub in subs {
                    self.show_folder_branch(
                        ui, &sub, objects, selected_idx, non_stage, all_folders,
                        children_map, folder_objects, query, tex_lookup, first_match, action,
                    );
                }
                if let Some(items) = folder_objects.get(folder) {
                    for &idx in items {
                        let obj = &objects[idx];
                        if !query.is_empty() && !folder_matches && !obj.name.to_lowercase().contains(query) {
                            continue;
                        }
                        if first_match.is_none() {
                            *first_match = Some(idx);
                        }
                        self.show_object_row(
                            ui, objects, idx, selected_idx, non_stage, all_folders,
                            query, tex_lookup(idx), action,
                        );
                    }
                }
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn show_object_row(
        &mut self,
        ui: &mut Ui,
        objects: &[SpriteDef],
        idx: usize,
        selected_idx: usize,
        non_stage: &[usize],
        all_folders: &[String],
        query: &str,
        tex: Option<&TextureHandle>,
        action: &mut Option<ObjectAction>,
    ) {
        let obj = &objects[idx];
        let is_match = !query.is_empty() && obj.name.to_lowercase().contains(query);
        let pos = non_stage.iter().position(|&i| i == idx);
        let can_up = pos.map(|p| p > 0).unwrap_or(false);
        let can_down = pos.map(|p| p + 1 < non_stage.len()).unwrap_or(false);

        let inner = ui.horizontal(|ui| {
            show_thumbnail(ui, 18.0, tex, false);
            let label = RichText::new(&obj.name).color(if is_match {
                ACCENT_SAGE
            } else {
                ui.visuals().text_color()
            });
            ui.selectable_label(selected_idx == idx, label)
        });
        let row_rect = inner.response.rect;
        let lbl_resp = inner.inner.interact(egui::Sense::drag());
        if is_match {
            ui.painter().rect_stroke(row_rect, Rounding::same(3.0), Stroke::new(1.0_f32, ACCENT_SAGE));
        }
        if lbl_resp.clicked() { *action = Some(ObjectAction::Select(idx)); }
        self.dnd.track_drag_source(&lbl_resp, DragPayload::Object(obj.name.clone()));
        self.dnd.evaluate_object_row(ui, ui.painter(), row_rect, &obj.name);
        let lbl_resp = lbl_resp.on_hover_ui(|ui| show_object_hover_card(ui, obj, tex));

        lbl_resp.context_menu(|ui| {
            show_object_context_menu(
                ui, &obj.name, &obj.folder, can_up, can_down, all_folders, &mut self.modal, action,
            );
        });
    }
}
