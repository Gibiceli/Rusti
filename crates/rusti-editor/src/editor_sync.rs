use crate::{custom_blocks_io, events_io, nodes_io, object_io, room_io, sound_io, variables_io, RustiEditorApp};
use eframe::egui;
use rusti_player::nodes::load_and_merge_extra_scripts;
use rusti_player::project::ProjectSettings;
use rusti_player::NodeKind;

impl RustiEditorApp {
    pub fn sync_active_script(&mut self, auto_pick_script: bool) {
        if let Some(prev_key) = self.active_script_cam_key.take() {
            rusti_blocks::script_persist::save_script_camera(
                &mut self.script_cameras,
                &prev_key,
                self.blocks_canvas.pan,
                self.blocks_canvas.zoom,
            );
        }
        self.pending_edits.scope_override = None;
        self.pending_edits.script_drag_before = None;
        self.blocks_canvas.inspect_bubble = None;
        self.blocks_canvas.active_drag = None;
        self.blocks_canvas.context_menu = None;
        self.blocks_canvas.z_order.clear();
        self.blocks_canvas.dropped_positions.clear();
        self.blocks_canvas.comments.clear();
        self.blocks_canvas.comment_ui.clear_runtime();
        self.blocks_canvas.layout_cache.invalidate();
        if self.selected_idx >= self.viewport.engine.project.objects.len() {
            self.selected_node_id = None;
            self.active_script_file = None;
            self.active_script_blocks.clear();
            self.blocks_canvas.available_variables.clear();
            self.blocks_canvas.available_objects.clear();
            self.blocks_canvas.available_costumes.clear();
            self.blocks_canvas.available_animations.clear();
            self.blocks_canvas.available_sensors.clear();
            self.blocks_canvas.uses_rml_sprites = false;
            self.blocks_canvas.current_object_name.clear();
            return;
        }
        self.blocks_canvas.available_variables = variables_io::collect_variables_for_object(
            &self.viewport.engine.project.objects,
            self.selected_idx,
        );
        self.blocks_canvas.available_events = events_io::collect_events(&self.viewport.engine.project);
        self.blocks_canvas.available_sounds = sound_io::collect_sound_keys(&self.viewport.engine.project.sounds);
        self.blocks_canvas.available_rooms = room_io::collect_room_names(&self.viewport.engine.project);
        self.blocks_canvas.active_extensions = self.viewport.engine.project.extensions.clone();
        self.refresh_fonts_cache();
        self.sync_blocks_sprite_context(self.selected_idx);
        let obj = &self.viewport.engine.project.objects[self.selected_idx];
        self.blocks_canvas.available_custom_blocks = custom_blocks_io::collect_custom_blocks_for_object(obj);
        self.blocks_canvas.available_objects = self
            .viewport
            .engine
            .project
            .objects
            .iter()
            .filter(|o| !o.is_stage)
            .map(|o| o.name.clone())
            .collect();
        self.blocks_canvas.current_object_name = obj.name.clone();
        self.blocks_canvas.is_stage_context = obj.is_stage;
        let valid = self
            .selected_node_id
            .as_deref()
            .is_some_and(|id| obj.nodes.iter().any(|n| n.id == id));
        if !valid {
            self.selected_node_id = if auto_pick_script {
                obj.nodes.iter().find(|n| n.kind == NodeKind::Script).map(|n| n.id.clone())
            } else {
                None
            };
        }
        if let Some(n) = self
            .selected_node_id
            .as_deref()
            .and_then(|id| obj.nodes.iter().find(|n| n.id == id))
            .filter(|n| n.kind == NodeKind::Script)
        {
            let rel = n.script_file().to_string();
            let (blks, pos, cmts) = if let Some(draft) = self.dirty_state.get_dirty_script(&obj.name, &rel) {
                draft.clone()
            } else {
                nodes_io::load_script_full(&self.project_path, &obj.name, &rel).unwrap_or_default()
            };
            let key = format!("{}/{}", obj.name, rel);
            let (pan, zoom) = rusti_blocks::script_persist::load_script_camera(&self.script_cameras, &key);
            self.blocks_canvas.pan = pan;
            self.blocks_canvas.zoom = zoom;
            self.blocks_canvas.dropped_positions = pos;
            self.blocks_canvas.comments = cmts;
            self.active_script_blocks = blks;
            self.active_script_file = Some(rel);
            self.active_script_cam_key = Some(key);
            return;
        }
        self.active_script_file = None;
        self.active_script_blocks.clear();
    }

    pub fn refresh_selected_merged_blocks(&mut self) {
        let Some(obj) = self.viewport.engine.project.objects.get_mut(self.selected_idx) else { return };
        let Some(dir) = object_io::find_object_dir(&self.project_path.join("objects"), &obj.name) else { return };
        let mut merged = self
            .dirty_state
            .get_dirty_script(&obj.name, "blocks.json")
            .map(|(b, _, _)| b.clone())
            .unwrap_or_else(|| nodes_io::load_script_blocks(&self.project_path, &obj.name, "blocks.json").unwrap_or_default());
        let _ = load_and_merge_extra_scripts(&dir, &obj.nodes, &mut merged);
        for n in obj.nodes.iter().filter(|n| n.kind == NodeKind::Script && n.script_file() != "blocks.json") {
            let rel = n.script_file();
            if let Some((draft_b, _, _)) = self.dirty_state.get_dirty_script(&obj.name, rel) {
                let pfx = rusti_player::nodes::script_prefix_for_file(rel).unwrap_or_default();
                merged.retain(|k, _| !k.starts_with(&format!("{}__", pfx)));
                for (id, blk) in draft_b {
                    merged.insert(format!("{}__{}", pfx, id), blk.clone());
                }
            }
        }
        obj.blocks = merged;
    }

    pub(crate) fn apply_project_settings_change(&mut self, ctx: &egui::Context, settings: ProjectSettings) {
        let (w, h, smooth) = (settings.stage_width, settings.stage_height, settings.smooth_textures);
        self.viewport.engine.project.settings = settings.clone();
        self.viewport.engine.stage_w = w as f32;
        self.viewport.engine.stage_h = h as f32;
        self.viewport.engine.target_fps = settings.target_fps;
        self.viewport.engine.render_scale = settings.render_scale;
        self.viewport.engine.antialiasing_strength = settings.antialiasing_strength;
        self.viewport.engine.fullscreen_runtime = settings.fullscreen;
        self.viewport.engine.vsync_enabled = settings.vsync;
        self.viewport.engine.debug_mode = settings.debug_mode;
        self.viewport.engine.debug_keys_enabled = settings.debug_mode;
        self.viewport.set_smooth_textures(ctx, smooth);
        self.tree_thumbs.clear();
        self.sprite_studio.tex_cache.clear();
        self.room_editor.tex_cache.clear();
        self.dirty_state.mark_settings_dirty(settings);
        let fps_lbl = if self.viewport.engine.target_fps == 0 {
            "∞".into()
        } else {
            format!("{} FPS", self.viewport.engine.target_fps)
        };
        self.status = format!(
            "{}×{} · {} · {:.0}% res · {} (sin guardar)",
            w, h, fps_lbl, self.viewport.engine.render_scale * 100.0,
            if smooth { "Suavizado" } else { "Pixel Perfect" }
        );
    }

    pub(crate) fn apply_extensions_change(&mut self, ext_id: String, enabled: bool) {
        self.blocks_canvas.active_extensions = self.viewport.engine.project.extensions.clone();
        if !enabled && self.blocks_canvas.selected_category == ext_id {
            self.blocks_canvas.selected_category = "motion".into();
        }
        self.dirty_state.mark_extensions_dirty(self.viewport.engine.project.extensions.clone());
        self.status = format!(
            "Extensión {} {} (sin guardar)",
            ext_id,
            if enabled { "activada" } else { "desactivada" }
        );
    }
}

