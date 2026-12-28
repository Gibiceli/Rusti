//! Bridge connecting `RustiEditorApp` to the Room Editor, left tabs, modal, and `HistoryScope::Room`.

use crate::history::{HistoryScope, HistorySnapshot};
use crate::room_editor::show_room_editor;
use crate::room_io;
use crate::room_modal::{show_room_delete_modal, RoomModalOutcome, RoomModalTarget};
use crate::room_panel::{show_left_panel_tabs, LeftPanelTab, RoomListAction};
use crate::{custom_blocks_io, events_io, variables_io, RustiEditorApp};
use eframe::egui::{self, Ui};

impl RustiEditorApp {
    pub(crate) fn is_room_editor_open(&self) -> bool {
        self.room_editor
            .active_room_name
            .as_deref()
            .is_some_and(|n| self.viewport.engine.project.rooms.iter().any(|r| r.name.eq_ignore_ascii_case(n)))
    }

    pub(crate) fn sync_rooms_dropdown_and_engine(&mut self) {
        self.blocks_canvas.available_rooms = room_io::collect_room_names(&self.viewport.engine.project);
        if !self.viewport.playing {
            self.viewport.engine.reset();
        }
    }

    pub(crate) fn flush_all_rooms_to_work_dir(&self) -> Result<(), String> {
        for room in &self.viewport.engine.project.rooms {
            room_io::save_room(&self.project_path, room)?;
        }
        crate::tilemap_io::flush_all_tilemaps(&self.project_path, &self.viewport.engine.project.tilemaps)?;
        if !self.viewport.engine.project.rooms.is_empty() || self.viewport.engine.project.initial_room.is_some() {
            room_io::sync_rooms_manifest(
                &self.project_path,
                &self.viewport.engine.project.rooms_order,
                self.viewport.engine.project.initial_room.as_deref(),
            )?;
        }
        Ok(())
    }

    pub(crate) fn apply_room_undo_or_redo(&mut self, ctx: &egui::Context, room_name: &str, is_undo: bool) {
        let Some(ri) = self.viewport.engine.project.rooms.iter().position(|r| r.name.eq_ignore_ascii_case(room_name)) else {
            return;
        };
        let scope = HistoryScope::Room(self.viewport.engine.project.rooms[ri].name.clone());
        let cur = HistorySnapshot::Room(self.viewport.engine.project.rooms[ri].clone());
        let target = if is_undo { self.history.undo(&scope, cur) } else { self.history.redo(&scope, cur) };
        let Some(HistorySnapshot::Room(prev)) = target else { return };
        self.viewport.engine.project.rooms[ri] = prev.clone();
        self.room_editor.pending_before = None;
        self.room_editor.dragging_item = None;
        self.room_editor.sync_bounds(&prev);
        let _ = room_io::save_room(&self.project_path, &prev);
        self.dirty_state.mark_room_dirty(&prev.name);
        self.sync_rooms_dropdown_and_engine();
        let verb = if is_undo { "Deshecho" } else { "Rehecho" };
        self.status = format!("{}: Escena ({}) (sin guardar)", verb, prev.name);
        ctx.request_repaint();
    }

    pub(crate) fn show_left_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("rusti_objects_panel")
            .resizable(true).default_width(240.0).min_width(180.0).max_width(360.0)
            .show(ctx, |ui| {
                let snd_h = if self.bottom_tab == crate::font_panel::BottomLeftTab::Sounds && self.sound_tree.section_collapsed && self.object_tree.search_query.trim().is_empty() { 64.0 } else { 206.0 };
                let top_h = (ui.available_height() - snd_h).max(140.0);
                let (obj_count, room_count) = (
                    self.viewport.engine.project.objects.len(),
                    self.viewport.engine.project.rooms.len(),
                );
                ui.allocate_ui(egui::Vec2::new(ui.available_width(), top_h), |ui| {
                    show_left_panel_tabs(ui, &mut self.left_tab, obj_count, room_count);
                    match self.left_tab {
                        LeftPanelTab::Objects => {
                            let act = self.object_tree.show(
                                ctx, ui, &self.viewport.engine.project.objects,
                                self.selected_idx, self.selected_node_id.as_deref(),
                                |si| self.tree_thumbs.get(si),
                            );
                            if let Some(a) = act {
                                self.flush_active_draw_and_reload(Some(ctx));
                                self.room_editor.close();
                                self.apply_object_action(a);
                            }
                        }
                        LeftPanelTab::Rooms => {
                            let init_r = self.viewport.engine.project.initial_room.clone();
                            let active_r = self.room_editor.active_room_name.clone();
                            let act = self.room_panel.show(
                                ui,
                                &self.viewport.engine.project.rooms,
                                init_r.as_deref(),
                                active_r.as_deref(),
                            );
                            if let Some(ra) = act {
                                self.handle_room_list_action(ctx, ra);
                            }
                        }
                    }
                });
                self.show_bottom_left_panel(ui);
            });
    }

    pub(crate) fn handle_room_list_action(&mut self, ctx: &egui::Context, action: RoomListAction) {
        // Rule 6: always flush an active Sprite -> Draw session before entering or creating a room.
        self.flush_active_draw_and_reload(Some(ctx));
        self.selected_sound_key = None;
        match action {
            RoomListAction::Create => {
                match room_io::create_room(&self.project_path, &mut self.viewport.engine.project, "room_1") {
                    Ok(name) => {
                        let r_ref = self.viewport.engine.project.rooms.iter().find(|r| r.name == name).cloned();
                        self.room_editor.open_room(name.clone(), r_ref.as_ref());
                        self.left_tab = LeftPanelTab::Rooms;
                        self.dirty_state.dirty = true;
                        self.sync_rooms_dropdown_and_engine();
                        self.status = format!("Escena creada: {} (sin guardar)", name);
                    }
                    Err(e) => self.status = e,
                }
            }
            RoomListAction::Select(name) => {
                let r_ref = self.viewport.engine.project.rooms.iter().find(|r| r.name.eq_ignore_ascii_case(&name)).cloned();
                if let Some(r) = r_ref {
                    self.room_editor.open_room(r.name.clone(), Some(&r));
                    self.status = format!("Editando escena: {}", r.name);
                }
            }
            RoomListAction::SetInitial(name) => {
                match room_io::set_initial_room(&self.project_path, &mut self.viewport.engine.project, &name) {
                    Ok(()) => {
                        self.dirty_state.dirty = true;
                        self.sync_rooms_dropdown_and_engine();
                        self.status = format!("Escena inicial: {} (sin guardar)", name);
                    }
                    Err(e) => self.status = e,
                }
            }
            RoomListAction::Rename { old_name, new_name } => {
                match room_io::rename_room(&self.project_path, &mut self.viewport.engine.project, &old_name, &new_name) {
                    Ok(clean) => {
                        if self.room_editor.active_room_name.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&old_name)) {
                            self.room_editor.active_room_name = Some(clean.clone());
                        }
                        self.dirty_state.dirty = true;
                        self.sync_rooms_dropdown_and_engine();
                        self.status = format!("Escena renombrada: {} (sin guardar)", clean);
                    }
                    Err(e) => self.status = e,
                }
            }
            RoomListAction::Duplicate(name) => {
                match room_io::duplicate_room(&self.project_path, &mut self.viewport.engine.project, &name) {
                    Ok(dup) => {
                        let r_ref = self.viewport.engine.project.rooms.iter().find(|r| r.name == dup).cloned();
                        self.room_editor.open_room(dup.clone(), r_ref.as_ref());
                        self.dirty_state.dirty = true;
                        self.sync_rooms_dropdown_and_engine();
                        self.status = format!("Escena duplicada: {} (sin guardar)", dup);
                    }
                    Err(e) => self.status = e,
                }
            }
            RoomListAction::MoveUp(ref name) | RoomListAction::MoveDown(ref name) => {
                let delta = if matches!(action, RoomListAction::MoveUp(_)) { -1 } else { 1 };
                match room_io::reorder_room(&self.project_path, &mut self.viewport.engine.project, &name, delta) {
                    Ok(true) => {
                        self.dirty_state.dirty = true;
                        self.sync_rooms_dropdown_and_engine();
                        self.status = format!("Orden de escenas actualizado (sin guardar)");
                    }
                    Ok(false) => {}
                    Err(e) => self.status = e,
                }
            }
            RoomListAction::RequestDelete(name) => {
                self.room_editor.pending_modal = Some(RoomModalTarget::Room(name));
            }
        }
    }

    pub(crate) fn show_room_editor_frame(&mut self, ui: &mut Ui) {
        let Some(active_name) = self.room_editor.active_room_name.clone() else { return };
        let Some(ri) = self.viewport.engine.project.rooms.iter().position(|r| r.name.eq_ignore_ascii_case(&active_name)) else {
            self.room_editor.close();
            return;
        };
        let mut room = self.viewport.engine.project.rooms[ri].clone();
        let mut tilemaps = std::mem::take(&mut self.viewport.engine.project.tilemaps);
        let is_initial = self.viewport.engine.project.initial_room.as_deref().is_some_and(|i| i.eq_ignore_ascii_case(&room.name));
        let default_smooth = self.viewport.engine.smooth_textures_runtime;
        let suspend = self.pending_leave.is_some();
        let out = show_room_editor(
            ui, &self.project_path, &mut self.room_editor, &mut room, is_initial,
            &self.viewport.engine.project, &mut tilemaps, &self.viewport.engine.templates, default_smooth, suspend,
        );
        self.viewport.engine.project.tilemaps = tilemaps;
        self.viewport.engine.project.rooms[ri] = room.clone();
        if out.open_new_tilemap {
            self.room_editor.tilemap.new_modal.open_for_room(room.width, room.height, &self.viewport.engine.project.tilemaps);
        }
        if let Some(del_name) = out.delete_tilemap { self.room_editor.tilemap.pending_delete_tm = Some(del_name); }
        if out.tilemap_commit {
            if let Some((tm_name, before_tm)) = out.before_tilemap {
                if let Some(cur_tm) = self.viewport.engine.project.tilemaps.iter().find(|t| t.name.eq_ignore_ascii_case(&tm_name)).cloned() {
                    let sc = HistoryScope::Tilemap(cur_tm.name.clone());
                    self.history.record(sc.clone(), HistorySnapshot::Tilemap(before_tm), &HistorySnapshot::Tilemap(cur_tm.clone()));
                    self.pending_edits.scope_override = Some(sc);
                    if let Err(e) = crate::tilemap_io::save_tilemap(&self.project_path, &cur_tm) { self.status = e; }
                }
            }
        }
        if out.tilemap_changed || out.tilemap_commit {
            self.dirty_state.dirty = true;
            if out.tilemap_commit || !self.room_editor.tilemap.stroke_active { self.sync_rooms_dropdown_and_engine(); }
        }
        if out.set_as_initial {
            if let Err(e) = room_io::set_initial_room(&self.project_path, &mut self.viewport.engine.project, &room.name) { self.status = e; }
            else { self.dirty_state.dirty = true; self.sync_rooms_dropdown_and_engine(); self.status = format!("Escena inicial: {} (sin guardar)", room.name); }
        }
        if out.commit {
            if let Some(before) = out.before_room {
                let sc = HistoryScope::Room(room.name.clone());
                self.history.record(sc.clone(), HistorySnapshot::Room(before), &HistorySnapshot::Room(room.clone()));
                self.pending_edits.scope_override = Some(sc);
            }
        }
        if out.changed || out.commit {
            self.dirty_state.mark_room_dirty(&room.name);
            if out.commit || (self.room_editor.dragging_item.is_none() && self.room_editor.pending_before.is_none()) {
                if let Err(e) = room_io::save_room(&self.project_path, &room) { self.status = e; }
                self.sync_rooms_dropdown_and_engine();
            }
            if let Some(msg) = out.status { self.status = format!("{} (sin guardar)", msg); }
        } else if let Some(msg) = out.status { self.status = msg; }
    }

    pub(crate) fn show_room_delete_modal_if_pending(&mut self, ctx: &egui::Context) {
        if self.pending_leave.is_some() {
            return;
        }
        let Some(target) = self.room_editor.pending_modal.clone() else { return };
        match show_room_delete_modal(ctx, &target, false) {
            RoomModalOutcome::Pending => {}
            RoomModalOutcome::Cancel => self.room_editor.pending_modal = None,
            RoomModalOutcome::Confirm => {
                self.room_editor.pending_modal = None;
                match target {
                    RoomModalTarget::Room(name) => {
                        match room_io::delete_room(&self.project_path, &mut self.viewport.engine.project, &name) {
                            Ok(next) => {
                                if self.room_editor.active_room_name.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&name)) {
                                    match next {
                                        Some(nn) => {
                                            let r_ref = self.viewport.engine.project.rooms.iter().find(|r| r.name == nn).cloned();
                                            self.room_editor.open_room(nn, r_ref.as_ref());
                                        }
                                        None => self.room_editor.close(),
                                    }
                                }
                                self.dirty_state.dirty = true;
                                self.sync_rooms_dropdown_and_engine();
                                self.status = format!("Escena eliminada: {} (sin guardar)", name);
                            }
                            Err(e) => self.status = e,
                        }
                    }
                    RoomModalTarget::Layer { room: rname, idx, name: lname } => {
                        if let Some(ri) = self.viewport.engine.project.rooms.iter().position(|r| r.name.eq_ignore_ascii_case(&rname)) {
                            if idx < self.viewport.engine.project.rooms[ri].layers.len() {
                                let before = self.viewport.engine.project.rooms[ri].clone();
                                self.viewport.engine.project.rooms[ri].layers.remove(idx);
                                let after = self.viewport.engine.project.rooms[ri].clone();
                                self.history.record(HistoryScope::Room(after.name.clone()), HistorySnapshot::Room(before), &HistorySnapshot::Room(after.clone()));
                                self.room_editor.selected_item = None;
                                self.room_editor.sync_bounds(&after);
                                let _ = room_io::save_room(&self.project_path, &after);
                                self.dirty_state.dirty = true;
                                self.sync_rooms_dropdown_and_engine();
                                self.status = format!("Capa eliminada: {} (sin guardar)", lname);
                            }
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn dispatch_pending_block_actions(&mut self) {
        if let Some(vact) = self.blocks_canvas.take_variable_action() {
            if let Err(e) = self.flush_memory_to_work_dir() { self.status = e; }
            else { match variables_io::apply_variable_action(&self.project_path, &self.viewport.engine.project.objects, self.selected_idx, vact) {
                Ok(msg) => { self.dirty_state.dirty = true; let p = self.project_path.clone(); self.load_folder(p, &format!("{} (sin guardar)", msg)); }
                Err(e) => self.status = e,
            } }
        } else if let Some(eact) = self.blocks_canvas.take_event_action() {
            if let Err(e) = self.flush_memory_to_work_dir() { self.status = e; }
            else { match events_io::apply_event_action(&self.project_path, &self.viewport.engine.project.objects, eact) {
                Ok(msg) => { self.dirty_state.dirty = true; let p = self.project_path.clone(); self.load_folder(p, &format!("{} (sin guardar)", msg)); }
                Err(e) => self.status = e,
            } }
        } else if let Some(cact) = self.blocks_canvas.take_custom_block_action() {
            if let Some(obj_name) = self.viewport.engine.project.objects.get(self.selected_idx).map(|o| o.name.clone()) {
                if let Err(e) = self.flush_memory_to_work_dir() { self.status = e; }
                else { match custom_blocks_io::apply_custom_block_action(&self.project_path, &obj_name, self.active_script_file.as_deref(), &mut self.active_script_blocks, &mut self.blocks_canvas.dropped_positions, &mut self.blocks_canvas.z_order, &mut self.blocks_canvas.selected_block_id, cact) {
                    Ok(msg) => { self.dirty_state.dirty = true; self.refresh_selected_merged_blocks(); self.blocks_canvas.available_custom_blocks = custom_blocks_io::collect_custom_blocks_for_object(&self.viewport.engine.project.objects[self.selected_idx]); self.blocks_canvas.layout_cache.invalidate(); self.status = format!("{} (sin guardar)", msg); }
                    Err(e) => self.status = e,
                } }
            }
        }
    }
}

