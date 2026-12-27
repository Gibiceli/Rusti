mod custom_blocks_io; mod edit_menu; mod editor_icons; mod events_io; mod export_template; mod exporter; mod exporter_fs; mod external_player;
mod folder_io; mod history; mod history_sync; mod hitbox_editor; mod inspector;
mod node_views; mod nodes_io; mod object_io; mod object_modals; mod object_nodes;
mod object_tree; mod project_create; mod project_dirty; mod project_io; mod project_modals;
mod sound_async; mod sound_convert; mod sound_editor; mod sound_io; mod sound_panel; mod sound_tree;
mod session_actions; mod sprite_rml_io; mod sprite_studio; mod sprite_studio_canvas; mod sprite_studio_edit; mod sprite_studio_hitbox; mod sprite_studio_modal; mod sprite_studio_preview; mod sprite_studio_tex; mod sprite_studio_theme;
mod img_editor; mod img_editor_io; mod img_editor_modals; mod img_editor_pixel; mod img_editor_pixel_ui; mod img_editor_svg; mod img_editor_svg_panels; mod img_editor_svg_render;
mod theme; mod tree_dnd; mod tree_preview; mod unsaved_session; mod variables_io; mod viewport; mod work_session;
#[cfg(test)] mod sound_tests;
#[cfg(test)] mod v043_editor_tests; #[cfg(test)] mod v044_editor_tests;

use eframe::egui;
use history::{HistoryManager, InspectorSnapshot};
use history_sync::PendingEdits;
use inspector::show_inspector;
use object_tree::{ObjectAction, ObjectTreeState};
use project_dirty::ProjectDirtyState;
use project_io::{compute_folder_signature, empty_fallback_project, parse_args, stop_external_player};
use rusti_blocks::{BlockCatalog, BlocksCanvas};
use rusti_player::nodes::load_and_merge_extra_scripts;
use rusti_player::project::BlockDef;
use rusti_player::{NodeDef, NodeKind, RustiProject};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Child;
use std::time::{Duration, Instant};
use theme::{apply_theme, EditorTheme};
use viewport::StageViewport;

const RUSTI_EDITOR_VERSION: &str = rusti_player::RUSTI_VERSION;

pub(crate) struct RustiEditorApp {
    pub project_path: PathBuf, pub work_session: work_session::WorkSession,
    pub dirty_state: ProjectDirtyState, pub pending_leave: Option<unsaved_session::PendingLeaveAction>,
    pub allow_close: bool, pub show_scene_in_studio: bool,
    pub viewport: StageViewport, pub catalog: BlockCatalog,
    pub blocks_canvas: BlocksCanvas, pub sprite_studio: sprite_studio::SpriteStudioState,
    pub hitbox_editor: hitbox_editor::HitboxEditorState,
    pub sound_editor: sound_editor::SoundEditorState, pub sound_tree: sound_tree::SoundTreeState,
    pub selected_sound_key: Option<String>,
    pub history: HistoryManager, pub pending_edits: PendingEdits,
    pub selected_idx: usize, pub selected_node_id: Option<String>,
    pub active_script_blocks: HashMap<String, BlockDef>, pub active_script_file: Option<String>,
    pub active_script_cam_key: Option<String>, pub script_cameras: rusti_blocks::script_persist::ScriptCameraMap,
    pub scroll_to_hitbox: bool, pub object_tree: ObjectTreeState, pub theme: EditorTheme,
    pub last_sig: u64, pub last_poll: Instant, pub external_player: Option<Child>,
    pub external_build_rx: Option<std::sync::mpsc::Receiver<Result<(Child, u32), String>>>,
    pub exporter: exporter::ExportState,
    pub new_project_modal: project_modals::NewProjectModal,
    pub project_modal: project_modals::ProjectSettingsModal,
    pub windowed: bool, pub startup_frames: u8, pub status: String,
}

impl RustiEditorApp {
    fn new(cc: &eframe::CreationContext<'_>, work_session: work_session::WorkSession, windowed: bool) -> Self {
        let theme = EditorTheme::Dark; apply_theme(&cc.egui_ctx, theme);
        let project_path = work_session.work_dir.clone();
        let is_unsaved = work_session.is_unsaved_location();
        let catalog = BlockCatalog::load_embedded().expect("blocks_catalog.json válido");
        let (project, status) = match RustiProject::load_from_folder(&project_path) {
            Ok(p) => (p, if is_unsaved { "Sesión temporal (sin guardar)".into() } else { "Proyecto cargado".into() }),
            Err(e) => (empty_fallback_project(&project_path), format!("Aviso: {}", e)),
        };
        let selected_idx = project.objects.iter().position(|o| !o.is_stage).unwrap_or(0);
        let last_sig = work_session.saved_path.as_deref().map(compute_folder_signature).unwrap_or(0);
        let mut object_tree = ObjectTreeState::default(); object_tree.folders_order = folder_io::load_folders_order(&project_path);
        let mut viewport = StageViewport::from_project(project);
        viewport.engine.audio.prewarm();
        let mut sound_editor = sound_editor::SoundEditorState::default();
        sound_editor.reset_project(&project_path, &viewport.engine.project.sounds);
        let mut app = Self {
            project_path, work_session,
            dirty_state: ProjectDirtyState::default(), pending_leave: None, allow_close: false,
            show_scene_in_studio: false, viewport, catalog,
            blocks_canvas: BlocksCanvas::default(), sprite_studio: sprite_studio::SpriteStudioState::default(),
            hitbox_editor: hitbox_editor::HitboxEditorState::default(),
            sound_editor, sound_tree: sound_tree::SoundTreeState::default(),
            selected_sound_key: None, history: HistoryManager::default(), pending_edits: PendingEdits::default(),
            selected_idx, selected_node_id: None, active_script_blocks: HashMap::new(),
            active_script_file: None, active_script_cam_key: None, script_cameras: HashMap::new(),
            scroll_to_hitbox: false, object_tree, theme, last_sig,
            last_poll: Instant::now(), external_player: None, external_build_rx: None, exporter: exporter::ExportState::default(),
            new_project_modal: project_modals::NewProjectModal::default(), project_modal: project_modals::ProjectSettingsModal::default(),
            windowed, startup_frames: 0, status,
        };
        app.sync_active_script(true);
        app
    }

    pub fn current_selected_node(&self) -> Option<NodeDef> {
        let id = self.selected_node_id.as_deref()?;
        self.viewport.engine.project.objects.get(self.selected_idx)?.nodes.iter().find(|n| n.id == id).cloned()
    }

    pub fn sync_active_script(&mut self, auto_pick_script: bool) {
        if let Some(prev_key) = self.active_script_cam_key.take() {
            rusti_blocks::script_persist::save_script_camera(&mut self.script_cameras, &prev_key, self.blocks_canvas.pan, self.blocks_canvas.zoom);
        }
        self.pending_edits.scope_override = None; self.pending_edits.script_drag_before = None;
        self.blocks_canvas.inspect_bubble = None; self.blocks_canvas.active_drag = None;
        self.blocks_canvas.context_menu = None; self.blocks_canvas.z_order.clear();
        self.blocks_canvas.dropped_positions.clear(); self.blocks_canvas.layout_cache.invalidate();
        if self.selected_idx >= self.viewport.engine.project.objects.len() {
            self.selected_node_id = None; self.active_script_file = None; self.active_script_blocks.clear();
            self.blocks_canvas.available_variables.clear(); self.blocks_canvas.available_objects.clear();
            self.blocks_canvas.available_costumes.clear(); self.blocks_canvas.available_animations.clear();
            self.blocks_canvas.available_sensors.clear(); self.blocks_canvas.uses_rml_sprites = false;
            self.blocks_canvas.current_object_name.clear(); return;
        }
        self.blocks_canvas.available_variables = variables_io::collect_variables_for_object(&self.viewport.engine.project.objects, self.selected_idx);
        self.blocks_canvas.available_events = events_io::collect_events(&self.viewport.engine.project);
        self.blocks_canvas.available_sounds = sound_io::collect_sound_keys(&self.viewport.engine.project.sounds);
        self.sync_blocks_sprite_context(self.selected_idx);
        let obj = &self.viewport.engine.project.objects[self.selected_idx];
        self.blocks_canvas.available_custom_blocks = custom_blocks_io::collect_custom_blocks_for_object(obj);
        self.blocks_canvas.available_objects = self.viewport.engine.project.objects.iter().filter(|o| !o.is_stage).map(|o| o.name.clone()).collect();
        self.blocks_canvas.current_object_name = obj.name.clone();
        self.blocks_canvas.is_stage_context = obj.is_stage;
        let valid = self.selected_node_id.as_deref().is_some_and(|id| obj.nodes.iter().any(|n| n.id == id));
        if !valid {
            self.selected_node_id = if auto_pick_script { obj.nodes.iter().find(|n| n.kind == NodeKind::Script).map(|n| n.id.clone()) } else { None };
        }
        if let Some(n) = self.selected_node_id.as_deref().and_then(|id| obj.nodes.iter().find(|n| n.id == id)).filter(|n| n.kind == NodeKind::Script) {
            let rel = n.script_file().to_string();
            let (blks, pos) = if let Some(draft) = self.dirty_state.get_dirty_script(&obj.name, &rel) { draft.clone() }
                else { nodes_io::load_script_with_positions(&self.project_path, &obj.name, &rel).unwrap_or_default() };
            let key = format!("{}/{}", obj.name, rel); let (pan, zoom) = rusti_blocks::script_persist::load_script_camera(&self.script_cameras, &key);
            self.blocks_canvas.pan = pan; self.blocks_canvas.zoom = zoom; self.blocks_canvas.dropped_positions = pos;
            self.active_script_blocks = blks; self.active_script_file = Some(rel); self.active_script_cam_key = Some(key); return;
        }
        self.active_script_file = None; self.active_script_blocks.clear();
    }

    pub fn refresh_selected_merged_blocks(&mut self) {
        let Some(obj) = self.viewport.engine.project.objects.get_mut(self.selected_idx) else { return };
        let Some(dir) = object_io::find_object_dir(&self.project_path.join("objects"), &obj.name) else { return };
        let mut merged = self.dirty_state.get_dirty_script(&obj.name, "blocks.json").map(|(b, _)| b.clone())
            .unwrap_or_else(|| nodes_io::load_script_blocks(&self.project_path, &obj.name, "blocks.json").unwrap_or_default());
        let _ = load_and_merge_extra_scripts(&dir, &obj.nodes, &mut merged);
        for n in obj.nodes.iter().filter(|n| n.kind == NodeKind::Script && n.script_file() != "blocks.json") {
            let rel = n.script_file();
            if let Some((draft_b, _)) = self.dirty_state.get_dirty_script(&obj.name, rel) {
                let pfx = rusti_player::nodes::script_prefix_for_file(rel).unwrap_or_default();
                merged.retain(|k, _| !k.starts_with(&format!("{}__", pfx)));
                for (id, blk) in draft_b { merged.insert(format!("{}__{}", pfx, id), blk.clone()); }
            }
        }
        obj.blocks = merged;
    }

    pub(crate) fn load_folder(&mut self, folder: PathBuf, reason: &str) {
        let project_changed = folder != self.project_path;
        let prev_name = self.viewport.engine.project.objects.get(self.selected_idx).map(|o| o.name.clone());
        match RustiProject::load_from_folder(&folder) {
            Ok(proj) => {
                if project_changed {
                    self.history.clear_all(); self.pending_edits.clear(); self.script_cameras.clear();
                    self.active_script_cam_key = None; self.dirty_state.clear_and_cleanup(); self.sprite_studio.tex_cache.clear();
                }
                self.selected_idx = prev_name.and_then(|n| proj.objects.iter().position(|o| o.name == n))
                    .or_else(|| proj.objects.iter().position(|o| !o.is_stage)).unwrap_or(0);
                self.project_path = folder;
                self.object_tree.folders_order = folder_io::load_folders_order(&self.project_path);
                if project_changed { self.last_sig = self.work_session.saved_path.as_deref().map(compute_folder_signature).unwrap_or(0); }
                self.sound_editor.reset_project(&self.project_path, &proj.sounds);
                self.viewport.reload_project(proj);
                self.sync_active_script(true);
                self.status = reason.to_string();
            }
            Err(e) => self.status = format!("Error: {}", e),
        }
    }

    fn apply_object_action(&mut self, action: ObjectAction) {
        self.flush_active_draw_and_reload(None);
        match action {
            ObjectAction::Select(idx) => {
                if idx != self.selected_idx { self.sprite_studio.reset_for_object_switch(); }
                else { self.sprite_studio.cancel_delete_category(); }
                self.selected_idx = idx; self.selected_node_id = None; self.selected_sound_key = None; self.sync_active_script(true); return;
            }
            ObjectAction::SelectNode { object_idx, node_id } => {
                let obj_changed = object_idx != self.selected_idx;
                self.selected_idx = object_idx; self.selected_node_id = Some(node_id); self.selected_sound_key = None;
                let kind = self.current_selected_node().map(|n| n.kind);
                if kind == Some(NodeKind::Hitbox) { self.scroll_to_hitbox = true; }
                if obj_changed || kind == Some(NodeKind::Costume) { self.sprite_studio.reset_for_object_switch(); }
                else { self.sprite_studio.cancel_delete_category(); }
                self.sync_active_script(false); return;
            }
            _ => {}
        }
        let expand_obj = match &action {
            ObjectAction::AddNode { object_name, .. } | ObjectAction::RenameNode { object_name, .. } | ObjectAction::DuplicateNode { object_name, .. } => Some(object_name.clone()),
            _ => None,
        };
        if let Err(e) = self.flush_memory_to_work_dir() { self.status = e; return; }
        match project_io::execute_object_action(&self.project_path, &self.viewport.engine.project.objects, &self.object_tree.folders_order, action) {
            Ok(out) => {
                self.dirty_state.dirty = true;
                if let Some(name) = expand_obj { self.object_tree.expanded_objects.insert(name); }
                self.selected_node_id = out.select_node.clone();
                let p = self.project_path.clone(); self.load_folder(p, &format!("{} (sin guardar)", out.message));
                if let Some(t) = out.select_object {
                    if let Some(i) = self.viewport.engine.project.objects.iter().position(|o| o.name == t) { self.selected_idx = i; }
                }
                if let Some(nid) = out.select_node {
                    self.selected_node_id = Some(nid);
                    if self.current_selected_node().is_some_and(|n| n.kind == NodeKind::Hitbox) { self.scroll_to_hitbox = true; }
                    self.sync_active_script(false);
                } else { self.sync_active_script(true); }
            }
            Err(e) => self.status = e,
        }
    }

    pub(crate) fn launch_external(&mut self, force_rebuild: bool) {
        if let Err(e) = self.flush_memory_to_work_dir() { self.status = e; return; }
        self.status = external_player::trigger_async_launch(&self.work_session.work_dir, &mut self.external_player, &mut self.external_build_rx, RUSTI_EDITOR_VERSION, force_rebuild);
    }

    fn poll_external_player(&mut self, ctx: &egui::Context) {
        if let Some(msg) = external_player::poll_async_launch(ctx, &mut self.external_player, &mut self.external_build_rx, RUSTI_EDITOR_VERSION) { self.status = msg; }
    }
}

impl Drop for RustiEditorApp {
    fn drop(&mut self) {
        self.sound_editor.stop_preview(); stop_external_player(&mut self.external_player);
        self.dirty_state.clear_and_cleanup(); self.work_session.cleanup();
    }
}
impl eframe::App for RustiEditorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.windowed && self.startup_frames < 2 {
            if self.startup_frames == 1 { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true)); } else { ctx.request_repaint(); }
            self.startup_frames += 1;
        }
        self.poll_mcp_live_reload(); self.poll_external_player(ctx);
        if let Some(msg) = self.exporter.poll(ctx) { self.status = msg; }
        self.intercept_close_request(ctx);
        let leave_open = self.pending_leave.is_some();
        if !leave_open {
            self.exporter.show_modal(ctx, &self.project_path);
            if let Some(spec) = self.new_project_modal.show(ctx) { self.request_leave_action(ctx, unsaved_session::PendingLeaveAction::NewProject(spec)); }
            if let Some((w, h, smooth)) = self.project_modal.show(ctx, &self.project_path) {
                self.viewport.engine.project.settings.stage_width = w; self.viewport.engine.project.settings.stage_height = h;
                self.viewport.engine.project.settings.smooth_textures = smooth;
                self.viewport.engine.stage_w = w as f32; self.viewport.engine.stage_h = h as f32;
                self.viewport.set_smooth_textures(ctx, smooth); self.sprite_studio.tex_cache.clear();
                self.dirty_state.mark_settings_dirty(w, h, smooth);
                self.status = format!("{}×{} · {} (sin guardar)", w, h, if smooth { "Suavizado" } else { "Pixel Perfect" });
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F5)) { self.flush_active_draw_and_reload(Some(ctx)); self.launch_external(false); }
            if !self.handle_draw_shortcuts_if_active(ctx) { self.poll_edit_shortcuts(ctx); }
        }
        ctx.request_repaint_after(Duration::from_millis(600));

        self.show_top_bar(ctx);
        self.viewport.ensure_textures(ctx);

        egui::SidePanel::left("rusti_objects_panel")
            .resizable(true).default_width(240.0).min_width(180.0).max_width(360.0)
            .show(ctx, |ui| {
                let snd_h = if self.sound_tree.section_collapsed && self.object_tree.search_query.trim().is_empty() { 34.0 } else { 190.0 };
                let act = ui.allocate_ui(egui::Vec2::new(ui.available_width(), (ui.available_height() - snd_h).max(140.0)), |ui| {
                    self.object_tree.show(ctx, ui, &self.viewport.engine.project.objects, self.selected_idx, self.selected_node_id.as_deref(), |si| self.viewport.first_costume_texture(si))
                }).inner;
                if let Some(a) = act { self.flush_active_draw_and_reload(Some(ctx)); self.apply_object_action(a); }
                if let Some(sact) = self.sound_tree.show(ui, &self.viewport.engine.project.sounds, self.selected_sound_key.as_deref(), &self.object_tree.search_query) { self.handle_sound_tree_action(sact); }
            });

        let selected_node = self.current_selected_node();
        let in_studio = selected_node.as_ref().is_some_and(|n| n.kind == NodeKind::Costume);
        let highlight_hb = selected_node.as_ref().filter(|n| n.kind == NodeKind::Hitbox).map(|n| n.name.clone());
        if !in_studio || self.show_scene_in_studio {
            egui::SidePanel::right("rusti_stage_inspector").default_width(410.0).show(ctx, |ui| {
                ui.add_space(4.0); self.viewport.show(ui); ui.add_space(6.0); ui.separator();
                let do_scroll = std::mem::take(&mut self.scroll_to_hitbox);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let mut edit_out = None;
                    if let Some(def) = self.viewport.engine.project.objects.get_mut(self.selected_idx) {
                        let (pre_tx, pre_hb) = (InspectorSnapshot::from_sprite(def), def.hitbox.clone());
                        edit_out = Some((pre_tx, pre_hb, show_inspector(ui, def, highlight_hb.as_deref(), do_scroll)));
                    }
                    if let Some((pre_tx, pre_hb, res)) = edit_out { self.handle_inspector_result(pre_tx, pre_hb, res); }
                });
            });
        }

        let mut pending_action: Option<ObjectAction> = None;
        let drag_obj = self.object_tree.dragging_object().map(str::to_string);
        let drop_obj = self.object_tree.take_released_object();
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.try_show_sound_editor(ui) { return; }
            let obj_name = self.viewport.engine.project.objects.get(self.selected_idx).map(|o| o.name.clone());
            match (&obj_name, &selected_node) {
                (Some(name), Some(node)) if node.kind == NodeKind::Script => { self.handle_script_canvas_frame(ui, name, node, drag_obj, drop_obj); }
                (Some(_), Some(node)) if node.kind == NodeKind::Costume => { self.handle_sprite_studio_frame(ui, self.selected_idx, &node.name); }
                (Some(_), Some(node)) if node.kind == NodeKind::Hitbox => {
                    let si = self.selected_idx; let ci = self.viewport.engine.project.objects[si].current_costume;
                    let tex = self.viewport.costume_texture(si, ci).cloned();
                    self.handle_hitbox_editor_frame(ui, si, &node.name, tex.as_ref());
                }
                (Some(_), _) => pending_action = node_views::show_empty_object_view(ui, &self.viewport.engine.project.objects[self.selected_idx]),
                (None, _) => { ui.centered_and_justified(|ui| { ui.label("Abre una carpeta .rusti para inspeccionar sus bloques."); }); }
            }
            node_views::evaluate_inspect_bubble(ctx, &mut self.blocks_canvas, &self.catalog, &self.viewport.engine, obj_name, self.active_script_file.as_deref());
        });
        if let Some(act) = pending_action { self.apply_object_action(act); }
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
        self.show_unsaved_leave_modal_if_pending(ctx);
    }
}

fn main() -> eframe::Result<()> {
    let (cli_path, windowed) = parse_args();
    let ws = match cli_path {
        Some(p) => work_session::WorkSession::open_saved(&p).expect("abrir proyecto en sesión temporal"),
        None => work_session::WorkSession::new_untitled().expect("sesión temporal"),
    };
    let init_title = if ws.is_unsaved_location() { format!("Rusti — Sin título {} (OpenGL Glow)", RUSTI_EDITOR_VERSION) } else { format!("Rusti — Editor Nativo {} (OpenGL Glow)", RUSTI_EDITOR_VERSION) };
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow, persist_window: false,
        viewport: egui::ViewportBuilder::default().with_title(init_title).with_inner_size([1280.0, 720.0]).with_min_inner_size([860.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native("Rusti Native Editor", options, Box::new(move |cc| Ok(Box::new(RustiEditorApp::new(cc, ws, windowed)))))
}
