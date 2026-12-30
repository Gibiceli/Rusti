use crate::history::{encode_script_snapshot_full, HistoryScope};
use crate::RustiEditorApp;
use eframe::egui::{self, Button, Key, Modifiers, Pos2, Ui};
use rusti_blocks::{BlockCatalog, BlocksCanvas};
use rusti_player::project::BlockDef;
use rusti_player::NodeKind;
use serde_json::json;
use std::collections::{HashMap, HashSet};

fn collect_subtree(root_id: &str, blocks: &HashMap<String, BlockDef>) -> HashSet<String> {
    let mut visited = HashSet::new();
    let mut stack = vec![root_id.to_string()];
    while let Some(id) = stack.pop() {
        if !visited.insert(id.clone()) {
            continue;
        }
        let Some(blk) = blocks.get(&id) else { continue };
        if let Some(nxt) = &blk.next {
            stack.push(nxt.clone());
        }
        for val in blk.inputs.values() {
            if let Some(cid) = val.as_array().and_then(|a| a.get(1)).and_then(|v| v.as_str()) {
                if blocks.contains_key(cid) {
                    stack.push(cid.to_string());
                }
            }
        }
    }
    visited
}

fn find_root_pos(id: &str, blocks: &HashMap<String, BlockDef>, pos: &HashMap<String, Pos2>) -> Pos2 {
    let mut cur = id;
    for _ in 0..256 {
        if let Some(&p) = pos.get(cur) {
            return p;
        }
        match blocks.get(cur).and_then(|b| b.parent.as_deref()) {
            Some(p) if blocks.contains_key(p) => cur = p,
            _ => break,
        }
    }
    Pos2::new(48.0, 48.0)
}

pub fn duplicate_selected_block(
    canvas: &mut BlocksCanvas,
    blocks: &mut HashMap<String, BlockDef>,
) -> bool {
    let Some(root_id) = canvas.selected_block_id.clone().filter(|id| blocks.contains_key(id)) else {
        return false;
    };
    let mut id_list: Vec<String> = collect_subtree(&root_id, blocks).into_iter().collect();
    id_list.sort();
    let mut id_map = HashMap::new();
    let mut n = blocks.len() + 1;
    for old in &id_list {
        let cand = loop {
            let c = format!("blk_{}", n);
            n += 1;
            if !blocks.contains_key(&c) && !id_map.values().any(|v| v == &c) {
                break c;
            }
        };
        id_map.insert(old.clone(), cand);
    }
    for old in &id_list {
        let Some(orig) = blocks.get(old) else { continue };
        let is_root = old == &root_id;
        let mut cloned = orig.clone();
        cloned.top_level = is_root;
        cloned.parent = if is_root { None } else { orig.parent.as_ref().and_then(|p| id_map.get(p).cloned()) };
        cloned.next = orig.next.as_ref().and_then(|nx| id_map.get(nx).cloned());
        for val in cloned.inputs.values_mut() {
            if let Some(arr) = val.as_array_mut() {
                if let Some(old_ref) = arr.get(1).and_then(|v| v.as_str()).map(str::to_string) {
                    if let Some(new_ref) = id_map.get(&old_ref) {
                        arr[1] = json!(new_ref);
                    }
                }
            }
        }
        blocks.insert(id_map[old].clone(), cloned);
    }
    let new_root = id_map[&root_id].clone();
    let origin = find_root_pos(&root_id, blocks, &canvas.dropped_positions);
    canvas.dropped_positions.insert(new_root.clone(), Pos2::new(origin.x + 24.0, origin.y + 24.0));
    canvas.z_order.retain(|z| z != &new_root);
    canvas.z_order.push(new_root.clone());
    canvas.selected_block_id = Some(new_root);
    canvas.layout_cache.invalidate();
    true
}

pub fn delete_selected_block(
    canvas: &mut BlocksCanvas,
    catalog: &BlockCatalog,
    blocks: &mut HashMap<String, BlockDef>,
) -> bool {
    let Some(root_id) = canvas.selected_block_id.clone().filter(|id| blocks.contains_key(id)) else {
        return false;
    };
    canvas.inline_inputs.cancel();
    canvas.context_menu = None;
    canvas.inspect_bubble = None;

    if let Some(pid) = blocks.get(&root_id).and_then(|b| b.parent.clone()) {
        let _ = catalog;
        if let Some(parent) = blocks.get_mut(&pid) {
            if parent.next.as_deref() == Some(root_id.as_str()) {
                parent.next = None;
            }
            let keys: Vec<String> = parent
                .inputs
                .iter()
                .filter_map(|(k, v)| {
                    (v.as_array().and_then(|a| a.get(1)).and_then(|x| x.as_str()) == Some(root_id.as_str()))
                        .then(|| k.clone())
                })
                .collect();
            for k in keys {
                if k == "SUBSTACK" || k == "SUBSTACK2" || k == "CONDITION" {
                    parent.inputs.remove(&k);
                } else {
                    parent.inputs.insert(k, json!([1, [10, "0"]]));
                }
            }
        }
    }
    for rid in collect_subtree(&root_id, blocks) {
        blocks.remove(&rid);
        canvas.dropped_positions.remove(&rid);
        canvas.z_order.retain(|z| z != &rid);
    }
    canvas.selected_block_id = None;
    canvas.layout_cache.invalidate();
    true
}

impl RustiEditorApp {
    pub fn show_edit_menu(&mut self, ui: &mut Ui) {
        let scope_info = self.active_history_scope_and_label();
        let can_undo = scope_info.as_ref().is_some_and(|(s, _)| self.history.can_undo(s));
        let can_redo = scope_info.as_ref().is_some_and(|(s, _)| self.history.can_redo(s));
        let undo_lbl = match &scope_info {
            Some((_, lbl)) => format!("↶ Deshacer · {}", lbl),
            None => "↶ Deshacer".to_string(),
        };
        let redo_lbl = match &scope_info {
            Some((_, lbl)) => format!("↷ Rehacer · {}", lbl),
            None => "↷ Rehacer".to_string(),
        };
        let is_script_panel = !self.is_room_editor_open()
            && self.current_selected_node().is_some_and(|n| n.kind == NodeKind::Script);
        let has_sel = is_script_panel
            && self
                .blocks_canvas
                .selected_block_id
                .as_ref()
                .is_some_and(|id| self.active_script_blocks.contains_key(id));

        ui.menu_button("✏ Edición", |ui| {
            ui.set_min_width(235.0);
            if ui.add_enabled(can_undo, Button::new(&undo_lbl).shortcut_text("Ctrl+Z")).clicked() {
                self.perform_undo_or_redo(ui.ctx(), true);
                ui.close_menu();
            }
            if ui.add_enabled(can_redo, Button::new(&redo_lbl).shortcut_text("Ctrl+Y")).clicked() {
                self.perform_undo_or_redo(ui.ctx(), false);
                ui.close_menu();
            }
            if is_script_panel {
                ui.separator();
                if ui.add_enabled(has_sel, Button::new("Duplicar selección").shortcut_text("Ctrl+D")).clicked() {
                    self.perform_script_selection_op(true);
                    ui.close_menu();
                }
                if ui.add_enabled(has_sel, Button::new("Eliminar selección").shortcut_text("Supr")).clicked() {
                    self.perform_script_selection_op(false);
                    ui.close_menu();
                }
            }
        });
    }

    pub fn poll_edit_shortcuts(&mut self, ctx: &egui::Context) {
        let (do_save, do_save_as) = ctx.input(|i| {
            let cmd = i.modifiers.ctrl || i.modifiers.command;
            let s = cmd && !i.modifiers.alt && i.key_pressed(Key::S);
            (s && !i.modifiers.shift, s && i.modifiers.shift)
        });
        if do_save_as {
            self.save_project_as_interactive(ctx);
            return;
        }
        if do_save {
            self.save_project_interactive(ctx);
            return;
        }
        if ctx.wants_keyboard_input()
            || self.blocks_canvas.inline_inputs.is_editing()
            || self.sprite_studio.pending_delete_cat.is_some()
            || self.room_editor.pending_modal.is_some()
            || self.room_editor.renaming_layer.is_some()
            || self.room_editor.tilemap.new_modal.open
            || self.room_editor.tilemap.pending_delete_tm.is_some()
        {
            return;
        }
        let is_script = !self.is_room_editor_open()
            && self.current_selected_node().is_some_and(|n| n.kind == NodeKind::Script);
        let (mut do_undo, mut do_redo, mut do_dup, mut do_del) = (false, false, false, false);
        ctx.input_mut(|i| {
            let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
            let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
            if i.consume_key(cmd_shift, Key::Z) || i.consume_key(ctrl_shift, Key::Z) {
                do_redo = true;
            } else if i.consume_key(Modifiers::COMMAND, Key::Y) || i.consume_key(Modifiers::CTRL, Key::Y) {
                do_redo = true;
            } else if i.consume_key(Modifiers::COMMAND, Key::Z) || i.consume_key(Modifiers::CTRL, Key::Z) {
                do_undo = true;
            } else if is_script && (i.consume_key(Modifiers::COMMAND, Key::D) || i.consume_key(Modifiers::CTRL, Key::D)) {
                do_dup = true;
            } else if is_script && i.consume_key(Modifiers::NONE, Key::Delete) {
                do_del = true;
            }
        });
        if do_undo {
            self.perform_undo_or_redo(ctx, true);
        } else if do_redo {
            self.perform_undo_or_redo(ctx, false);
        } else if do_dup {
            self.perform_script_selection_op(true);
        } else if do_del {
            self.perform_script_selection_op(false);
        }
    }

    pub fn perform_script_selection_op(&mut self, duplicate: bool) {
        let Some((path, obj_name, rel)) = self.active_script_path_and_rel() else { return };
        self.pending_edits.scope_override = None;
        let before = encode_script_snapshot_full(&self.active_script_blocks, &self.blocks_canvas.dropped_positions, &self.blocks_canvas.comments);
        let changed = if duplicate {
            duplicate_selected_block(&mut self.blocks_canvas, &mut self.active_script_blocks)
        } else {
            delete_selected_block(&mut self.blocks_canvas, &self.catalog, &mut self.active_script_blocks)
        };
        if !changed {
            return;
        }
        rusti_blocks::comments::sync_orphaned_comments(&mut self.blocks_canvas.comments, &self.active_script_blocks);
        let after = encode_script_snapshot_full(&self.active_script_blocks, &self.blocks_canvas.dropped_positions, &self.blocks_canvas.comments);
        self.history.record(HistoryScope::Script(path), before, &after);
        self.dirty_state.mark_script_dirty_full(&obj_name, &rel, &self.active_script_blocks, &self.blocks_canvas.dropped_positions, &self.blocks_canvas.comments);
        self.refresh_selected_merged_blocks();
        self.status = if duplicate { "Selección duplicada (sin guardar)".into() } else { "Selección eliminada (sin guardar)".into() };
    }
}
