use crate::history::{
    decode_script_snapshot, encode_script_snapshot, HistoryScope, HistorySnapshot,
    InspectorSnapshot,
};
use crate::inspector::InspectorEditResult;
use crate::nodes_io;
use crate::object_io::find_object_dir;
use crate::project_io::{compute_folder_signature, save_sprite_inspector_to_disk};
use crate::RustiEditorApp;
use eframe::egui::{TextureHandle, Ui};
use rusti_player::project::HitboxConfig;
use rusti_player::{NodeDef, NodeKind};
use std::path::PathBuf;

#[derive(Default)]
pub struct PendingEdits {
    pub scope_override: Option<HistoryScope>,
    pub script_drag_before: Option<(PathBuf, HistorySnapshot)>,
    pub hitbox_drag_before: Option<(String, HitboxConfig)>,
    pub inspector_tx_before: Option<(String, InspectorSnapshot)>,
    pub inspector_hb_before: Option<(String, HitboxConfig)>,
}

impl PendingEdits {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

impl RustiEditorApp {
    pub fn active_script_path_and_rel(&self) -> Option<(PathBuf, String, String)> {
        let obj = self.viewport.engine.project.objects.get(self.selected_idx)?;
        let node = self.current_selected_node().filter(|n| n.kind == NodeKind::Script)?;
        let rel = self.active_script_file.clone().unwrap_or_else(|| node.script_file().to_string());
        let dir = find_object_dir(&self.project_path.join("objects"), &obj.name)?;
        Some((dir.join(&rel), obj.name.clone(), rel))
    }

    pub fn active_history_scope_and_label(&self) -> Option<(HistoryScope, String)> {
        if let Some(ov) = &self.pending_edits.scope_override {
            let label = match ov {
                HistoryScope::Script(_) => self
                    .current_selected_node()
                    .map(|n| n.name)
                    .unwrap_or_else(|| "Script".to_string()),
                HistoryScope::Hitbox(name) => format!("Hitbox ({})", name),
                HistoryScope::Inspector(name) => format!("Inspector ({})", name),
            };
            return Some((ov.clone(), label));
        }
        let obj = self.viewport.engine.project.objects.get(self.selected_idx)?;
        match self.current_selected_node() {
            Some(n) if n.kind == NodeKind::Script => {
                let (path, _, _) = self.active_script_path_and_rel()?;
                Some((HistoryScope::Script(path), n.name))
            }
            Some(n) if n.kind == NodeKind::Hitbox => {
                Some((HistoryScope::Hitbox(obj.name.clone()), n.name))
            }
            _ if !obj.is_stage => Some((
                HistoryScope::Inspector(obj.name.clone()),
                format!("Inspector ({})", obj.name),
            )),
            _ => None,
        }
    }

    pub fn handle_script_canvas_frame(
        &mut self,
        ui: &mut Ui,
        obj_name: &str,
        node: &NodeDef,
        drag_obj: Option<String>,
        drop_obj: Option<String>,
    ) {
        let title = format!("Script · {} / {}", obj_name, node.name);
        let rel = self.active_script_file.clone().unwrap_or_else(|| node.script_file().to_string());
        let script_path = find_object_dir(&self.project_path.join("objects"), obj_name)
            .map(|d| d.join(&rel))
            .unwrap_or_else(|| self.project_path.join("objects").join(obj_name).join(&rel));

        let was_in_flight =
            self.blocks_canvas.active_drag.is_some() || self.blocks_canvas.inline_inputs.is_editing();
        let pre_snap = self
            .pending_edits
            .script_drag_before
            .as_ref()
            .filter(|(p, _)| p == &script_path)
            .map(|(_, s)| s.clone())
            .unwrap_or_else(|| {
                encode_script_snapshot(&self.active_script_blocks, &self.blocks_canvas.dropped_positions)
            });

        self.blocks_canvas.external_drag_object = drag_obj;
        self.blocks_canvas.external_drop_object = drop_obj;
        let modified = self.blocks_canvas.show_titled(ui, &self.catalog, &title, &mut self.active_script_blocks);
        let now_in_flight =
            self.blocks_canvas.active_drag.is_some() || self.blocks_canvas.inline_inputs.is_editing();

        if modified || now_in_flight || (ui.rect_contains_pointer(ui.max_rect()) && ui.input(|i| i.pointer.any_pressed())) {
            self.pending_edits.scope_override = None;
        }
        if now_in_flight {
            if self.pending_edits.script_drag_before.as_ref().is_none_or(|(p, _)| p != &script_path) {
                self.pending_edits.script_drag_before = Some((script_path.clone(), pre_snap));
            }
        } else {
            let before = self
                .pending_edits
                .script_drag_before
                .take()
                .filter(|(p, _)| p == &script_path)
                .map(|(_, s)| s)
                .unwrap_or(pre_snap);
            if modified || was_in_flight {
                let after = encode_script_snapshot(
                    &self.active_script_blocks,
                    &self.blocks_canvas.dropped_positions,
                );
                self.history.record(HistoryScope::Script(script_path), before, &after);
            }
        }

        if modified {
            match nodes_io::save_script_with_positions(&self.project_path, obj_name, &rel, &self.active_script_blocks, &self.blocks_canvas.dropped_positions) {
                Ok(()) => {
                    self.refresh_selected_merged_blocks();
                    self.blocks_canvas.available_custom_blocks = crate::custom_blocks_io::collect_custom_blocks_for_object(&self.viewport.engine.project.objects[self.selected_idx]);
                    self.last_sig = compute_folder_signature(&self.project_path);
                    self.status = format!("Script guardado: {} / {}", obj_name, node.name);
                }
                Err(e) => self.status = e,
            }
        }
    }

    pub fn handle_hitbox_editor_frame(
        &mut self,
        ui: &mut Ui,
        si: usize,
        node_name: &str,
        tex: Option<&TextureHandle>,
    ) {
        let obj_name = self.viewport.engine.project.objects[si].name.clone();
        let sel_nid = self.selected_node_id.clone();
        let extra_idx = sel_nid.as_deref().and_then(|nid| {
            self.viewport.engine.project.objects[si]
                .hitboxes
                .iter()
                .position(|h| h.node_id.as_deref() == Some(nid))
        });
        let saved_primary = extra_idx.map(|ei| {
            let obj = &mut self.viewport.engine.project.objects[si];
            std::mem::replace(&mut obj.hitbox, obj.hitboxes[ei].config.clone())
        });
        let pre_hb = self.viewport.engine.project.objects[si].hitbox.clone();
        let res = self.hitbox_editor.show(ui, &mut self.viewport.engine.project.objects[si], node_name, tex);
        let edited_hb = if let (Some(ei), Some(orig)) = (extra_idx, saved_primary) {
            let obj = &mut self.viewport.engine.project.objects[si];
            let new_extra = std::mem::replace(&mut obj.hitbox, orig);
            obj.hitboxes[ei].config = new_extra.clone();
            new_extra
        } else {
            self.viewport.engine.project.objects[si].hitbox.clone()
        };
        if self.hitbox_editor.is_dragging()
            && self.pending_edits.hitbox_drag_before.as_ref().is_none_or(|(n, _)| n != &obj_name)
        {
            self.pending_edits.hitbox_drag_before = Some((obj_name.clone(), pre_hb.clone()));
        }
        if res.changed {
            self.pending_edits.scope_override = None;
            let extras = self.viewport.engine.project.objects[si].hitboxes.clone();
            if extra_idx.is_none() {
                if let Some(st) = self.viewport.engine.sprites.get_mut(si) { st.hitbox = edited_hb.clone(); }
            }
            for inst in self.viewport.engine.pool.items.values_mut() {
                if inst.template_idx == si { inst.hitboxes = extras.clone(); }
            }
        }
        if res.committed {
            let before = self.pending_edits.hitbox_drag_before.take().filter(|(n, _)| n == &obj_name).map(|(_, h)| h).unwrap_or(pre_hb);
            if extra_idx.is_none() {
                let after = HistorySnapshot::Hitbox(edited_hb);
                self.history.record(HistoryScope::Hitbox(obj_name), HistorySnapshot::Hitbox(before), &after);
            }
            let def = &self.viewport.engine.project.objects[si];
            match save_sprite_inspector_to_disk(&self.project_path, def) {
                Ok(()) => { self.last_sig = compute_folder_signature(&self.project_path); self.status = format!("Hitbox guardada: {}", def.name); }
                Err(e) => self.status = e,
            }
        }
    }

    pub fn perform_undo_or_redo(&mut self, is_undo: bool) {
        let Some((scope, label)) = self.active_history_scope_and_label() else { return };
        let verb = if is_undo { "Deshecho" } else { "Rehecho" };
        match &scope {
            HistoryScope::Script(_) => {
                let Some((_, obj_name, rel)) = self.active_script_path_and_rel() else { return };
                let cur = encode_script_snapshot(&self.active_script_blocks, &self.blocks_canvas.dropped_positions);
                let target = if is_undo { self.history.undo(&scope, cur) } else { self.history.redo(&scope, cur) };
                let Some(HistorySnapshot::Script(val)) = target else { return };
                let (blocks, pos) = decode_script_snapshot(&val);
                self.active_script_blocks = blocks;
                self.blocks_canvas.dropped_positions = pos;
                self.blocks_canvas.active_drag = None;
                self.blocks_canvas.inline_inputs.cancel();
                self.blocks_canvas.context_menu = None;
                self.blocks_canvas.inspect_bubble = None;
                if self.blocks_canvas.selected_block_id.as_ref().is_some_and(|id| !self.active_script_blocks.contains_key(id)) {
                    self.blocks_canvas.selected_block_id = None;
                }
                if let Err(e) = nodes_io::save_script_with_positions(&self.project_path, &obj_name, &rel, &self.active_script_blocks, &self.blocks_canvas.dropped_positions) {
                    self.status = e;
                    return;
                }
                self.blocks_canvas.layout_cache.invalidate();
                self.refresh_selected_merged_blocks();
                self.last_sig = compute_folder_signature(&self.project_path);
                self.status = format!("{}: {}", verb, label);
            }
            HistoryScope::Hitbox(obj_name) => {
                let Some(idx) = self.viewport.engine.project.objects.iter().position(|o| &o.name == obj_name) else { return };
                let cur = HistorySnapshot::Hitbox(self.viewport.engine.project.objects[idx].hitbox.clone());
                let target = if is_undo { self.history.undo(&scope, cur) } else { self.history.redo(&scope, cur) };
                let Some(HistorySnapshot::Hitbox(hb)) = target else { return };
                self.viewport.engine.project.objects[idx].hitbox = hb.clone();
                if let Some(sp) = self.viewport.engine.sprites.get_mut(idx) {
                    sp.hitbox = hb;
                }
                match save_sprite_inspector_to_disk(&self.project_path, &self.viewport.engine.project.objects[idx]) {
                    Ok(()) => {
                        self.last_sig = compute_folder_signature(&self.project_path);
                        self.status = format!("{}: {}", verb, label);
                    }
                    Err(e) => self.status = e,
                }
            }
            HistoryScope::Inspector(obj_name) => {
                let Some(idx) = self.viewport.engine.project.objects.iter().position(|o| &o.name == obj_name) else { return };
                let cur = HistorySnapshot::Inspector(InspectorSnapshot::from_sprite(&self.viewport.engine.project.objects[idx]));
                let target = if is_undo { self.history.undo(&scope, cur) } else { self.history.redo(&scope, cur) };
                let Some(HistorySnapshot::Inspector(snap)) = target else { return };
                snap.apply_to(&mut self.viewport.engine.project.objects[idx]);
                if let Some(sp) = self.viewport.engine.sprites.get_mut(idx) {
                    sp.x = snap.x;
                    sp.y = snap.y;
                    sp.size = snap.size_pct;
                    sp.direction = snap.direction;
                    sp.visible = snap.visible;
                }
                match save_sprite_inspector_to_disk(&self.project_path, &self.viewport.engine.project.objects[idx]) {
                    Ok(()) => {
                        self.last_sig = compute_folder_signature(&self.project_path);
                        self.status = format!("{}: {}", verb, label);
                    }
                    Err(e) => self.status = e,
                }
            }
        }
    }

    pub fn handle_inspector_result(
        &mut self,
        pre_tx: InspectorSnapshot,
        pre_hb: HitboxConfig,
        res: InspectorEditResult,
    ) {
        let Some(def) = self.viewport.engine.project.objects.get(self.selected_idx).cloned() else { return };
        if res.transform_active && self.pending_edits.inspector_tx_before.is_none() {
            self.pending_edits.inspector_tx_before = Some((def.name.clone(), pre_tx.clone()));
        }
        if res.hitbox_active && self.pending_edits.inspector_hb_before.is_none() {
            self.pending_edits.inspector_hb_before = Some((def.name.clone(), pre_hb.clone()));
        }
        if res.transform_committed {
            let before = self
                .pending_edits
                .inspector_tx_before
                .take()
                .filter(|(n, _)| n == &def.name)
                .map(|(_, s)| s)
                .unwrap_or(pre_tx);
            let after = HistorySnapshot::Inspector(InspectorSnapshot::from_sprite(&def));
            let scope = HistoryScope::Inspector(def.name.clone());
            if self.history.record(scope.clone(), HistorySnapshot::Inspector(before), &after) {
                self.pending_edits.scope_override = Some(scope);
            }
        }
        if res.hitbox_committed {
            let before = self
                .pending_edits
                .inspector_hb_before
                .take()
                .filter(|(n, _)| n == &def.name)
                .map(|(_, h)| h)
                .unwrap_or(pre_hb);
            let after = HistorySnapshot::Hitbox(def.hitbox.clone());
            let scope = HistoryScope::Hitbox(def.name.clone());
            if self.history.record(scope.clone(), HistorySnapshot::Hitbox(before), &after) {
                self.pending_edits.scope_override = Some(scope);
            }
        }
        if res.any_changed() {
            if let Some(st) = self.viewport.engine.sprites.get_mut(self.selected_idx) {
                st.x = def.x;
                st.y = def.y;
                st.size = def.size;
                st.direction = def.direction;
                st.visible = def.visible;
                st.hitbox = def.hitbox.clone();
            }
            for inst in self.viewport.engine.pool.items.values_mut() {
                if inst.template_idx == self.selected_idx {
                    inst.hitboxes = def.hitboxes.clone();
                    inst.tags = def.tags.clone();
                }
            }
            match save_sprite_inspector_to_disk(&self.project_path, &def) {
                Ok(()) => {
                    self.last_sig = compute_folder_signature(&self.project_path);
                    self.status = format!("Guardado: {}", def.name);
                }
                Err(e) => self.status = e,
            }
        }
    }
}

