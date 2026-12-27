//! Bridge methods connecting `RustiEditorApp` to tilemap modals, auto-save, and `HistoryScope::Tilemap`.

use crate::history::{HistoryScope, HistorySnapshot};
use crate::tilemap_io;
use crate::tilemap_modal::{show_delete_tilemap_modal, show_new_tilemap_modal, TilemapDeleteOutcome};
use crate::tilemap_ops::TileTool;
use crate::{room_io, RustiEditorApp};
use eframe::egui;
use rusti_player::rooms::RoomLayerKind;

impl RustiEditorApp {
    pub(crate) fn active_room_tilemap_name(&self) -> Option<String> {
        let active_name = self.room_editor.active_room_name.as_deref()?;
        let room = self
            .viewport
            .engine
            .project
            .rooms
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(active_name))?;
        match room.layers.get(self.room_editor.selected_layer)?.kind {
            RoomLayerKind::Tilemap { ref tilemap, .. } => {
                let n = tilemap.trim();
                if n.is_empty() {
                    return None;
                }
                self.viewport
                    .engine
                    .project
                    .tilemaps
                    .iter()
                    .find(|t| t.name.eq_ignore_ascii_case(n))
                    .map(|t| t.name.clone())
            }
            _ => None,
        }
    }

    pub(crate) fn apply_tilemap_undo_or_redo(
        &mut self,
        ctx: &egui::Context,
        tm_name: &str,
        is_undo: bool,
    ) {
        let Some(ti) = self
            .viewport
            .engine
            .project
            .tilemaps
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(tm_name))
        else {
            return;
        };
        let scope = HistoryScope::Tilemap(self.viewport.engine.project.tilemaps[ti].name.clone());
        let cur = HistorySnapshot::Tilemap(self.viewport.engine.project.tilemaps[ti].clone());
        let target = if is_undo {
            self.history.undo(&scope, cur)
        } else {
            self.history.redo(&scope, cur)
        };
        let Some(HistorySnapshot::Tilemap(prev)) = target else { return };
        self.viewport.engine.project.tilemaps[ti] = prev.clone();
        self.room_editor.tilemap.cancel_gesture();
        self.room_editor.tilemap.sync_resize_fields(&prev);
        let _ = tilemap_io::save_tilemap(&self.project_path, &prev);
        self.dirty_state.dirty = true;
        self.sync_rooms_dropdown_and_engine();
        let verb = if is_undo { "Deshecho" } else { "Rehecho" };
        self.status = format!("{}: Tilemap ({}) (sin guardar)", verb, prev.name);
        ctx.request_repaint();
    }

    pub(crate) fn show_tilemap_modals_if_pending(&mut self, ctx: &egui::Context) {
        if self.pending_leave.is_some() {
            return;
        }
        if self.room_editor.tilemap.new_modal.open {
            let existing = self.viewport.engine.project.tilemaps.clone();
            if let Some(spec) = show_new_tilemap_modal(
                ctx,
                &mut self.room_editor.tilemap.new_modal,
                &self.project_path,
                &existing,
                false,
            ) {
                match tilemap_io::create_tilemap(
                    &self.project_path,
                    &mut self.viewport.engine.project,
                    &spec.name,
                    spec.tile_size,
                    spec.cols,
                    spec.rows,
                    spec.tileset_rel,
                ) {
                    Ok(created) => {
                        if let Some(active) = self.room_editor.active_room_name.clone() {
                            if let Some(ri) = self
                                .viewport
                                .engine
                                .project
                                .rooms
                                .iter()
                                .position(|r| r.name.eq_ignore_ascii_case(&active))
                            {
                                let li = self.room_editor.selected_layer;
                                let is_tm = self.viewport.engine.project.rooms[ri]
                                    .layers
                                    .get(li)
                                    .is_some_and(|l| matches!(l.kind, RoomLayerKind::Tilemap { .. }));
                                if is_tm {
                                    let before = self.viewport.engine.project.rooms[ri].clone();
                                    if let Some(layer) = self.viewport.engine.project.rooms[ri].layers.get_mut(li) {
                                        if let RoomLayerKind::Tilemap { tilemap, .. } = &mut layer.kind {
                                            *tilemap = created.clone();
                                        }
                                    }
                                    let after = self.viewport.engine.project.rooms[ri].clone();
                                    self.history.record(
                                        HistoryScope::Room(after.name.clone()),
                                        HistorySnapshot::Room(before),
                                        &HistorySnapshot::Room(after.clone()),
                                    );
                                    let _ = room_io::save_room(&self.project_path, &after);
                                }
                            }
                        }
                        self.room_editor.tilemap.tool = TileTool::Brush;
                        self.dirty_state.dirty = true;
                        self.sync_rooms_dropdown_and_engine();
                        self.status = format!("Tilemap creado: {} (sin guardar)", created);
                    }
                    Err(e) => self.status = e,
                }
            }
            return;
        }
        if let Some(name) = self.room_editor.tilemap.pending_delete_tm.clone() {
            match show_delete_tilemap_modal(ctx, &name, false) {
                TilemapDeleteOutcome::Pending => {}
                TilemapDeleteOutcome::Cancel => self.room_editor.tilemap.pending_delete_tm = None,
                TilemapDeleteOutcome::Confirm => {
                    self.room_editor.tilemap.pending_delete_tm = None;
                    match tilemap_io::delete_tilemap(&self.project_path, &mut self.viewport.engine.project, &name) {
                        Ok(()) => {
                            let _ = self.flush_all_rooms_to_work_dir();
                            self.dirty_state.dirty = true;
                            self.sync_rooms_dropdown_and_engine();
                            self.status = format!("Tilemap eliminado: {} (sin guardar)", name);
                        }
                        Err(e) => self.status = e,
                    }
                }
            }
        }
    }
}

