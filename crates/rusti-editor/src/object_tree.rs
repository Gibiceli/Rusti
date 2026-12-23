use crate::folder_io::{
    collect_all_folders, folder_leaf_name, is_same_or_descendant, normalize_folder_path,
    parent_folder,
};
use crate::object_modals::{
    show_folder_context_menu, show_object_context_menu, show_object_modal, ObjectModal,
};
use crate::object_nodes::{
    object_has_matching_node, object_matches_query, show_add_node_menu, show_node_modal,
    show_object_nodes_list, NodeModal, SearchMatch,
};
use crate::theme::ACCENT_SAGE;
use crate::tree_dnd::{DragPayload, TreeDndState};
use crate::tree_preview::{
    paint_chevron, paint_folder_icon, show_object_hover_card, show_thumbnail,
};
use eframe::egui::{self, Color32, Rect, RichText, Rounding, Stroke, TextureHandle, Ui, Vec2};
use rusti_player::project::SpriteDef;
use rusti_player::NodeKind;
use std::collections::{BTreeMap, HashSet};

pub enum ObjectAction {
    Select(usize),
    SelectNode { object_idx: usize, node_id: String },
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
    AddNode { object_name: String, kind: NodeKind },
    RenameNode { object_name: String, node_id: String, new_name: String },
    DuplicateNode { object_name: String, node_id: String },
    DeleteNode { object_name: String, node_id: String },
}

#[derive(Default)]
pub struct ObjectTreeState {
    pub collapsed: HashSet<String>,
    pub expanded_objects: HashSet<String>,
    pub folders_order: Vec<String>,
    pub search_query: String,
    focus_search: bool,
    modal: Option<ObjectModal>,
    node_modal: Option<NodeModal>,
    dnd: TreeDndState,
}

impl ObjectTreeState {
    pub fn dragging_object(&self) -> Option<&str> { self.dnd.dragging_object() }
    pub fn take_released_object(&mut self) -> Option<String> { self.dnd.released_object.take() }

    pub fn show<'a, F>(&mut self, ctx: &egui::Context, ui: &mut Ui, objects: &[SpriteDef], selected_idx: usize, selected_node_id: Option<&str>, tex_lookup: F) -> Option<ObjectAction>
    where F: Fn(usize) -> Option<&'a TextureHandle> {
        let mut action: Option<ObjectAction> = None;
        self.dnd.begin_frame();
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            self.focus_search = true;
        }

        ui.spacing_mut().text_edit_width = ui.spacing().text_edit_width.min(120.0);
        ui.add_space(6.0);
        ui.strong("Objetos (.rusti)");
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("+ Objeto").clicked() {
                self.modal = Some(ObjectModal::CreateObject { name: "NuevoObjeto".into(), folder: String::new() });
            }
            if ui.button("+ Carpeta").clicked() {
                self.modal = Some(ObjectModal::CreateFolder { name: String::new(), parent: String::new() });
            }
            if let Some(sel) = objects.get(selected_idx) {
                ui.menu_button("+ Nodo", |ui| show_add_node_menu(ui, sel, &mut action));
            }
        });
        ui.add_space(3.0);

        let search_id = ui.make_persistent_id("tree_search_input");
        let mut first_match: Option<SearchMatch> = None;
        let row_w = ui.available_width().max(60.0);
        ui.allocate_ui_with_layout(
            Vec2::new(row_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                let (clear_w, gap) = (22.0, 4.0);
                ui.spacing_mut().item_spacing.x = gap;
                ui.spacing_mut().text_edit_width = 0.0;
                let has_query = !self.search_query.is_empty();
                let input_w = (row_w - if has_query { clear_w + gap } else { 0.0 }).max(40.0);
                let inner_w = (input_w - 8.0).max(20.0);
                let focused = ui.memory(|m| m.has_focus(search_id));
                let stroke = if focused { ui.visuals().selection.stroke } else { ui.visuals().widgets.inactive.bg_stroke };
                let resp = egui::Frame::none()
                    .fill(ui.visuals().extreme_bg_color).stroke(stroke)
                    .rounding(Rounding::same(4.0)).inner_margin(egui::Margin::symmetric(4.0, 2.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::horizontal()
                            .id_salt("tree_search_scroll")
                            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                            .max_width(inner_w).auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.search_query)
                                        .id(search_id).frame(false).clip_text(false)
                                        .desired_width(inner_w).hint_text("Buscar (Ctrl+K)..."),
                                )
                            }).inner
                    }).inner;
                if self.focus_search { resp.request_focus(); self.focus_search = false; }
                if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.search_query.clear(); resp.surrender_focus();
                }
                if has_query && ui.add_sized([clear_w, 22.0], egui::Button::new("x")).clicked() {
                    self.search_query.clear();
                }
            },
        );
        ui.separator();

        let query = self.search_query.trim().to_lowercase();
        let all_folders = collect_all_folders(&self.folders_order, objects);

        let (mut stage_indices, mut root_objects) = (Vec::new(), Vec::new());
        let mut folder_objects: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, obj) in objects.iter().enumerate() {
            if obj.is_stage {
                stage_indices.push(idx);
            } else {
                let norm = normalize_folder_path(&obj.folder);
                if norm.is_empty() { root_objects.push(idx); } else { folder_objects.entry(norm).or_default().push(idx); }
            }
        }
        let non_stage: Vec<usize> = objects.iter().enumerate().filter(|(_, o)| !o.is_stage).map(|(i, _)| i).collect();
        let mut children_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for f in &all_folders { children_map.entry(parent_folder(f)).or_default().push(f.clone()); }

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for idx in stage_indices {
                if !object_matches_query(&objects[idx], &query) { continue; }
                self.show_object_row(ui, objects, idx, selected_idx, selected_node_id, &non_stage, &all_folders, &query, tex_lookup(idx), &mut first_match, &mut action);
            }
            ui.add_space(2.0);
            ui.separator();
            for &idx in &root_objects {
                if !object_matches_query(&objects[idx], &query) { continue; }
                self.show_object_row(ui, objects, idx, selected_idx, selected_node_id, &non_stage, &all_folders, &query, tex_lookup(idx), &mut first_match, &mut action);
            }
            for folder in children_map.get("").cloned().unwrap_or_default() {
                self.show_folder_branch(ui, &folder, objects, selected_idx, selected_node_id, &non_stage, &all_folders, &children_map, &folder_objects, &query, &tex_lookup, &mut first_match, &mut action);
            }
            let (root_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), egui::Sense::hover());
            self.dnd.evaluate_root_zone(ui, ui.painter(), root_rect);
        });

        if !query.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            match first_match {
                Some(SearchMatch::Node(object_idx, node_id)) => {
                    action = Some(ObjectAction::SelectNode { object_idx, node_id });
                }
                Some(SearchMatch::Object(idx)) => action = Some(ObjectAction::Select(idx)),
                None => {}
            }
        }
        if let Some(drop_act) = self.dnd.finish_frame(ui) { action = Some(drop_act); }
        show_object_modal(ctx, &mut self.modal, &all_folders, &mut action);
        show_node_modal(ctx, &mut self.node_modal, &mut action);
        action
    }

    #[allow(clippy::too_many_arguments)]
    fn show_folder_branch<'a, F>(
        &mut self, ui: &mut Ui, folder: &str, objects: &[SpriteDef], selected_idx: usize,
        selected_node_id: Option<&str>, non_stage: &[usize], all_folders: &[String],
        children_map: &BTreeMap<String, Vec<String>>, folder_objects: &BTreeMap<String, Vec<usize>>,
        query: &str, tex_lookup: &F, first_match: &mut Option<SearchMatch>,
        action: &mut Option<ObjectAction>,
    ) where F: Fn(usize) -> Option<&'a TextureHandle> {
        let obj_count = objects.iter().filter(|o| !o.is_stage && is_same_or_descendant(&o.folder, folder)).count();
        let folder_matches = !query.is_empty() && folder_leaf_name(folder).to_lowercase().contains(query);
        let descendant_match = !query.is_empty()
            && objects.iter().any(|o| !o.is_stage && is_same_or_descendant(&o.folder, folder) && object_matches_query(o, query));
        if !query.is_empty() && !folder_matches && !descendant_match { return; }

        let is_expanded = (!query.is_empty() && descendant_match) || !self.collapsed.contains(folder);
        let parent = parent_folder(folder);
        let siblings = children_map.get(&parent).map(|v| v.as_slice()).unwrap_or(&[]);
        let s_pos = siblings.iter().position(|f| f == folder);
        let can_up = s_pos.map(|p| p > 0).unwrap_or(false);
        let can_down = s_pos.map(|p| p + 1 < siblings.len()).unwrap_or(false);

        let (row_rect, row_resp) = ui.allocate_exact_size(
            Vec2::new(ui.available_width().max(40.0), 22.0),
            egui::Sense::click_and_drag(),
        );
        let painter = ui.painter();
        if folder_matches {
            painter.rect_filled(row_rect, Rounding::same(3.0), Color32::from_rgba_unmultiplied(112, 178, 146, 52));
        } else if row_resp.hovered() {
            painter.rect_filled(row_rect, Rounding::same(3.0), Color32::from_white_alpha(14));
        }
        paint_chevron(painter, Rect::from_min_size(row_rect.min + Vec2::new(2.0, 4.0), Vec2::splat(14.0)), is_expanded, Color32::from_gray(190));
        paint_folder_icon(painter, Rect::from_min_size(row_rect.min + Vec2::new(18.0, 3.0), Vec2::splat(16.0)), is_expanded, Color32::from_rgb(218, 178, 102));
        let mut job = egui::text::LayoutJob::simple_singleline(
            format!("{} ({})", folder_leaf_name(folder), obj_count),
            egui::FontId::proportional(13.0), ui.visuals().strong_text_color(),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((row_rect.width() - 42.0).max(16.0));
        let galley = ui.fonts(|f| f.layout_job(job));
        painter.with_clip_rect(row_rect.intersect(ui.clip_rect()))
            .galley(row_rect.min + Vec2::new(38.0, 3.0), galley, Color32::TRANSPARENT);

        if row_resp.clicked() {
            if is_expanded { self.collapsed.insert(folder.to_string()); } else { self.collapsed.remove(folder); }
        }
        self.dnd.track_drag_source(&row_resp, DragPayload::Folder(folder.to_string()));
        self.dnd.evaluate_folder_row(ui, painter, row_rect, folder);
        row_resp.context_menu(|ui| show_folder_context_menu(ui, folder, obj_count, can_up, can_down, &mut self.modal, action));

        if is_expanded {
            ui.indent(format!("fld_{}", folder), |ui| {
                for sub in children_map.get(folder).cloned().unwrap_or_default() {
                    self.show_folder_branch(ui, &sub, objects, selected_idx, selected_node_id, non_stage, all_folders, children_map, folder_objects, query, tex_lookup, first_match, action);
                }
                if let Some(items) = folder_objects.get(folder) {
                    for &idx in items {
                        if !query.is_empty() && !folder_matches && !object_matches_query(&objects[idx], query) { continue; }
                        self.show_object_row(ui, objects, idx, selected_idx, selected_node_id, non_stage, all_folders, query, tex_lookup(idx), first_match, action);
                    }
                }
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn show_object_row(
        &mut self, ui: &mut Ui, objects: &[SpriteDef], idx: usize, selected_idx: usize,
        selected_node_id: Option<&str>, non_stage: &[usize], all_folders: &[String], query: &str,
        tex: Option<&TextureHandle>, first_match: &mut Option<SearchMatch>,
        action: &mut Option<ObjectAction>,
    ) {
        let obj = &objects[idx];
        let name_match = !query.is_empty() && obj.name.to_lowercase().contains(query);
        let node_match = object_has_matching_node(obj, query);
        if name_match && first_match.is_none() {
            *first_match = Some(SearchMatch::Object(idx));
        }
        let is_expanded = node_match || self.expanded_objects.contains(&obj.name);
        let pos = non_stage.iter().position(|&i| i == idx);
        let can_up = pos.map(|p| p > 0).unwrap_or(false);
        let can_down = pos.map(|p| p + 1 < non_stage.len()).unwrap_or(false);

        let row_w = ui.available_width().max(40.0);
        let mut toggle_expand = false;
        let inner = ui.allocate_ui_with_layout(
            Vec2::new(row_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                let (chev_rect, chev_resp) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::click());
                paint_chevron(ui.painter(), chev_rect, is_expanded, Color32::from_gray(175));
                if chev_resp.clicked() { toggle_expand = true; }
                show_thumbnail(ui, 18.0, tex, obj.is_stage);
                let label = RichText::new(&obj.name).color(if name_match { ACCENT_SAGE } else { ui.visuals().text_color() });
                ui.selectable_label(selected_idx == idx && selected_node_id.is_none(), label)
            },
        );
        if toggle_expand {
            if is_expanded { self.expanded_objects.remove(&obj.name); } else { self.expanded_objects.insert(obj.name.clone()); }
        }
        let row_rect = inner.response.rect;
        let lbl_resp = if obj.is_stage { inner.inner } else { inner.inner.interact(egui::Sense::drag()) };
        if name_match {
            ui.painter().rect_stroke(row_rect, Rounding::same(3.0), Stroke::new(1.0_f32, ACCENT_SAGE));
        }
        if lbl_resp.clicked() { *action = Some(ObjectAction::Select(idx)); }
        if !obj.is_stage {
            self.dnd.track_drag_source(&lbl_resp, DragPayload::Object(obj.name.clone()));
            self.dnd.evaluate_object_row(ui, ui.painter(), row_rect, &obj.name);
        }
        let lbl_resp = lbl_resp.on_hover_ui(|ui| show_object_hover_card(ui, obj, tex));
        lbl_resp.context_menu(|ui| {
            show_object_context_menu(ui, obj, can_up, can_down, all_folders, &mut self.modal, action);
        });

        if is_expanded {
            show_object_nodes_list(ui, obj, idx, selected_idx, selected_node_id, query, first_match, &mut self.node_modal, action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusti_player::NodeDef;

    fn dummy_sprite(name: &str, folder: &str, is_stage: bool) -> SpriteDef {
        SpriteDef {
            name: name.to_string(), is_stage, folder: folder.to_string(),
            spawn_on_start: true, tags: vec![],
            x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true,
            layer_order: 0, current_costume: 0, rotation_style: "all around".into(),
            hitbox: Default::default(), hitboxes: vec![], costumes: vec![], animations: vec![],
            rml_sprite: None, category_defs: vec![], blocks: Default::default(),
            variables: Default::default(),
            nodes: vec![NodeDef {
                id: "s1".into(), kind: NodeKind::Script, name: "MovimientoMuyLargo_".repeat(8), file: Some("blocks.json".into()),
            }],
        }
    }

    #[test]
    fn search_long_text_and_nodes_do_not_expand_side_panel() {
        let objects = vec![
            dummy_sprite("Stage", "", true),
            dummy_sprite(&"ObjetoMuyLargo_".repeat(12), &"CarpetaMuyLarga_".repeat(8), false),
        ];
        for (start_w, query) in [(240.0_f32, "g".repeat(200)), (180.0_f32, "movimiento".into()), (180.0_f32, "g".repeat(200))] {
            let ctx = egui::Context::default();
            let mut tree = ObjectTreeState { search_query: query, ..Default::default() };
            let (mut side_rect, mut central_rect, mut min_w) = (Rect::NOTHING, Rect::NOTHING, 0.0_f32);
            for _ in 0..8 {
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1280.0, 760.0))), ..Default::default() };
                let _ = ctx.run(raw, |ctx| {
                    let sr = egui::SidePanel::left("rusti_objects_panel")
                        .resizable(true).default_width(start_w).min_width(180.0).max_width(360.0)
                        .show(ctx, |ui| {
                            tree.show(ctx, ui, &objects, 1, Some("s1"), |_| None);
                            min_w = ui.min_rect().width();
                        });
                    side_rect = sr.response.rect;
                    central_rect = egui::CentralPanel::default().show(ctx, |_| {}).response.rect;
                });
            }
            assert!(side_rect.width() <= start_w + 1.0, "panel grew from {} to {}", start_w, side_rect.width());
            assert!(min_w <= start_w, "inner min_rect {} exceeded {}", min_w, start_w);
            assert!((central_rect.left() - side_rect.right()).abs() < 1.0, "black gap: side right {} vs central left {}", side_rect.right(), central_rect.left());
        }
    }
}
