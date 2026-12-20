mod folder_io;
mod inspector;
mod node_views;
mod nodes_io;
mod object_io;
mod object_modals;
mod object_nodes;
mod object_tree;
mod project_io;
mod theme;
mod tree_dnd;
mod tree_preview;
mod variables_io;
mod viewport;

use eframe::egui::{self, Color32, RichText, Rounding};
use inspector::show_inspector;
use object_tree::{ObjectAction, ObjectTreeState};
use project_io::{
    compute_folder_signature, empty_fallback_project, launch_external_player, parse_args,
    pick_rusti_folder, save_sprite_inspector_to_disk, stop_external_player,
};
use rusti_blocks::{BlockCatalog, BlocksCanvas};
use rusti_player::nodes::load_and_merge_extra_scripts;
use rusti_player::project::BlockDef;
use rusti_player::{NodeDef, NodeKind, RustiProject};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Child;
use std::time::{Duration, Instant};
use theme::{apply_theme, EditorTheme, ACCENT_PLAY, ACCENT_SAGE, ACCENT_STOP};
use viewport::StageViewport;

struct RustiEditorApp {
    project_path: PathBuf,
    viewport: StageViewport,
    catalog: BlockCatalog,
    blocks_canvas: BlocksCanvas,
    selected_idx: usize,
    selected_node_id: Option<String>,
    active_script_blocks: HashMap<String, BlockDef>,
    active_script_file: Option<String>,
    scroll_to_hitbox: bool,
    object_tree: ObjectTreeState,
    theme: EditorTheme,
    last_sig: u64,
    last_poll: Instant,
    external_player: Option<Child>,
    did_maximize: bool,
    status: String,
}

impl RustiEditorApp {
    fn new(cc: &eframe::CreationContext<'_>, project_path: PathBuf, windowed: bool) -> Self {
        let theme = EditorTheme::Dark;
        apply_theme(&cc.egui_ctx, theme);
        let catalog = BlockCatalog::load_embedded().expect("blocks_catalog.json válido");
        let (project, status) = match RustiProject::load_from_folder(&project_path) {
            Ok(p) => (p, "Proyecto cargado".to_string()),
            Err(e) => (empty_fallback_project(&project_path), format!("Aviso: {}", e)),
        };
        let selected_idx = project.objects.iter().position(|o| !o.is_stage).unwrap_or(0);
        let last_sig = compute_folder_signature(&project_path);
        let mut object_tree = ObjectTreeState::default();
        object_tree.folders_order = folder_io::load_folders_order(&project_path);

        let mut app = Self {
            project_path, viewport: StageViewport::from_project(project), catalog,
            blocks_canvas: BlocksCanvas::default(), selected_idx, selected_node_id: None,
            active_script_blocks: HashMap::new(), active_script_file: None,
            scroll_to_hitbox: false, object_tree, theme, last_sig,
            last_poll: Instant::now(), external_player: None, did_maximize: windowed, status,
        };
        app.sync_active_script(true);
        app
    }

    fn current_selected_node(&self) -> Option<NodeDef> {
        let id = self.selected_node_id.as_deref()?;
        self.viewport.engine.project.objects.get(self.selected_idx)?
            .nodes.iter().find(|n| n.id == id).cloned()
    }

    fn sync_active_script(&mut self, auto_pick_script: bool) {
        self.blocks_canvas.inspect_bubble = None;
        self.blocks_canvas.active_drag = None;
        self.blocks_canvas.dropped_positions.clear();
        self.blocks_canvas.z_order.clear();

        let Some(obj) = self.viewport.engine.project.objects.get(self.selected_idx) else {
            self.selected_node_id = None; self.active_script_file = None;
            self.active_script_blocks.clear(); self.blocks_canvas.available_variables.clear();
            return;
        };
        self.blocks_canvas.available_variables =
            variables_io::collect_variables_for_object(&self.viewport.engine.project.objects, self.selected_idx);
        self.blocks_canvas.is_stage_context = obj.is_stage;
        let valid = self.selected_node_id.as_deref().is_some_and(|id| obj.nodes.iter().any(|n| n.id == id));
        if !valid {
            self.selected_node_id = if auto_pick_script {
                obj.nodes.iter().find(|n| n.kind == NodeKind::Script).map(|n| n.id.clone())
            } else {
                None
            };
        }
        if let Some(n) = self.selected_node_id.as_deref().and_then(|id| obj.nodes.iter().find(|n| n.id == id)) {
            if n.kind == NodeKind::Script {
                let rel = n.script_file().to_string();
                self.active_script_blocks =
                    nodes_io::load_script_blocks(&self.project_path, &obj.name, &rel).unwrap_or_default();
                self.active_script_file = Some(rel);
                return;
            }
        }
        self.active_script_file = None;
        self.active_script_blocks.clear();
    }

    fn refresh_selected_merged_blocks(&mut self) {
        let Some(obj) = self.viewport.engine.project.objects.get_mut(self.selected_idx) else { return; };
        let Some(dir) = object_io::find_object_dir(&self.project_path.join("objects"), &obj.name) else { return; };
        let mut merged = nodes_io::load_script_blocks(&self.project_path, &obj.name, "blocks.json").unwrap_or_default();
        let _ = load_and_merge_extra_scripts(&dir, &obj.nodes, &mut merged);
        obj.blocks = merged;
    }

    fn load_folder(&mut self, folder: PathBuf, reason: &str) {
        let prev_name = self.viewport.engine.project.objects.get(self.selected_idx).map(|o| o.name.clone());
        match RustiProject::load_from_folder(&folder) {
            Ok(proj) => {
                self.selected_idx = prev_name
                    .and_then(|n| proj.objects.iter().position(|o| o.name == n))
                    .or_else(|| proj.objects.iter().position(|o| !o.is_stage))
                    .unwrap_or(0);
                self.project_path = folder;
                self.object_tree.folders_order = folder_io::load_folders_order(&self.project_path);
                self.last_sig = compute_folder_signature(&self.project_path);
                self.viewport.reload_project(proj);
                self.sync_active_script(true);
                self.status = reason.to_string();
            }
            Err(e) => self.status = format!("Error: {}", e),
        }
    }

    fn poll_mcp_live_reload(&mut self) {
        if self.viewport.playing || self.last_poll.elapsed() < Duration::from_millis(1200) { return; }
        self.last_poll = Instant::now();
        let sig = compute_folder_signature(&self.project_path);
        if sig != self.last_sig {
            self.last_sig = sig;
            let p = self.project_path.clone();
            self.load_folder(p, "✓ Sincronizado en vivo (MCP)");
        }
    }

    fn apply_object_action(&mut self, action: ObjectAction) {
        match action {
            ObjectAction::Select(idx) => {
                self.selected_idx = idx;
                self.selected_node_id = None;
                self.sync_active_script(true);
                return;
            }
            ObjectAction::SelectNode { object_idx, node_id } => {
                self.selected_idx = object_idx;
                self.selected_node_id = Some(node_id.clone());
                if self.current_selected_node().is_some_and(|n| n.kind == NodeKind::Hitbox) {
                    self.scroll_to_hitbox = true;
                }
                self.sync_active_script(false);
                return;
            }
            _ => {}
        }
        let expand_obj = match &action {
            ObjectAction::AddNode { object_name, .. }
            | ObjectAction::RenameNode { object_name, .. }
            | ObjectAction::DuplicateNode { object_name, .. } => Some(object_name.clone()),
            _ => None,
        };
        let res = project_io::execute_object_action(
            &self.project_path, &self.viewport.engine.project.objects,
            &self.object_tree.folders_order, action,
        );
        match res {
            Ok(out) => {
                if let Some(name) = expand_obj { self.object_tree.expanded_objects.insert(name); }
                self.selected_node_id = out.select_node.clone();
                let p = self.project_path.clone();
                self.load_folder(p, &out.message);
                if let Some(target) = out.select_object {
                    if let Some(i) = self.viewport.engine.project.objects.iter().position(|o| o.name == target) {
                        self.selected_idx = i;
                    }
                }
                if let Some(nid) = out.select_node {
                    self.selected_node_id = Some(nid);
                    if self.current_selected_node().is_some_and(|n| n.kind == NodeKind::Hitbox) {
                        self.scroll_to_hitbox = true;
                    }
                    self.sync_active_script(false);
                } else {
                    self.sync_active_script(true);
                }
            }
            Err(e) => self.status = e,
        }
    }

    fn launch_external(&mut self) {
        match launch_external_player(&self.project_path, &mut self.external_player) {
            Ok(pid) => self.status = format!("Player externo (PID {})", pid),
            Err(e) => self.status = e,
        }
    }

    fn show_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("rusti_editor_top").exact_height(44.0).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(format!("🦀 Rusti Native — {}", self.viewport.engine.project.name)).strong().size(14.5).color(ACCENT_SAGE));
                ui.separator();
                if ui.button("📂 Abrir .rusti").clicked() {
                    if let Some(dir) = pick_rusti_folder() { self.load_folder(dir, "Proyecto cargado"); }
                }
                if ui.button(self.theme.label()).clicked() {
                    self.theme = self.theme.next();
                    apply_theme(ctx, self.theme);
                }
                ui.separator();
                let is_playing = self.viewport.playing;
                let play_btn = egui::Button::new(RichText::new(if is_playing { "■ Stop" } else { "▶ Play" }).strong().color(Color32::WHITE))
                    .fill(if is_playing { ACCENT_STOP } else { ACCENT_PLAY }).rounding(Rounding::same(5.0));
                if ui.add(play_btn).clicked() {
                    if is_playing { self.viewport.stop(); self.status = "Detenido".into(); }
                    else { self.viewport.start(); self.status = "Ejecutando en viewport".into(); }
                }
                if ui.button("▶ Play Externo (F5)").clicked() { self.launch_external(); }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(&self.status).small().weak());
                });
            });
        });
    }
}

impl Drop for RustiEditorApp {
    fn drop(&mut self) { stop_external_player(&mut self.external_player); }
}

impl eframe::App for RustiEditorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.did_maximize {
            self.did_maximize = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        self.poll_mcp_live_reload();
        ctx.request_repaint_after(Duration::from_millis(600));
        if ctx.input(|i| i.key_pressed(egui::Key::F5)) { self.launch_external(); }

        self.show_top_bar(ctx);
        self.viewport.ensure_textures(ctx);

        egui::SidePanel::left("rusti_objects_panel")
            .resizable(true).default_width(240.0).min_width(180.0).max_width(360.0)
            .show(ctx, |ui| {
                if let Some(act) = self.object_tree.show(
                    ctx, ui, &self.viewport.engine.project.objects,
                    self.selected_idx, self.selected_node_id.as_deref(),
                    |si| self.viewport.first_costume_texture(si),
                ) {
                    self.apply_object_action(act);
                }
            });

        let selected_node = self.current_selected_node();
        let highlight_hb = selected_node.as_ref().filter(|n| n.kind == NodeKind::Hitbox).map(|n| n.name.clone());

        egui::SidePanel::right("rusti_stage_inspector").default_width(410.0).show(ctx, |ui| {
            ui.add_space(4.0);
            self.viewport.show(ui);
            ui.add_space(6.0);
            ui.separator();
            let do_scroll = std::mem::take(&mut self.scroll_to_hitbox);
            egui::ScrollArea::vertical().show(ui, |ui| {
                if let Some(def) = self.viewport.engine.project.objects.get_mut(self.selected_idx) {
                    if show_inspector(ui, def, highlight_hb.as_deref(), do_scroll) {
                        if let Some(st) = self.viewport.engine.sprites.get_mut(self.selected_idx) {
                            st.x = def.x; st.y = def.y; st.size = def.size;
                            st.direction = def.direction; st.visible = def.visible;
                            st.hitbox = def.hitbox.clone();
                        }
                        match save_sprite_inspector_to_disk(&self.project_path, def) {
                            Ok(()) => {
                                self.last_sig = compute_folder_signature(&self.project_path);
                                self.status = format!("Guardado: {}", def.name);
                            }
                            Err(e) => self.status = e,
                        }
                    }
                }
            });
        });

        let mut pending_action: Option<ObjectAction> = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            let mut saved_label: Option<String> = None;
            let obj_name = self.viewport.engine.project.objects.get(self.selected_idx).map(|o| o.name.clone());
            match (&obj_name, &selected_node) {
                (Some(name), Some(node)) if node.kind == NodeKind::Script => {
                    let title = format!("Script · {} / {}", name, node.name);
                    if self.blocks_canvas.show_titled(ui, &self.catalog, &title, &mut self.active_script_blocks) {
                        let rel = self.active_script_file.clone().unwrap_or_else(|| node.script_file().to_string());
                        match nodes_io::save_script_blocks(&self.project_path, name, &rel, &self.active_script_blocks) {
                            Ok(()) => saved_label = Some(format!("{} / {}", name, node.name)),
                            Err(e) => self.status = e,
                        }
                    }
                }
                (Some(_), Some(node)) if node.kind == NodeKind::Costume => {
                    let si = self.selected_idx;
                    let mut obj_clone = self.viewport.engine.project.objects[si].clone();
                    node_views::show_costume_node_view(ui, &mut obj_clone, &node.name, |ci| self.viewport.costume_texture(si, ci));
                    if obj_clone.current_costume != self.viewport.engine.project.objects[si].current_costume {
                        self.viewport.engine.project.objects[si].current_costume = obj_clone.current_costume;
                        if let Some(sp) = self.viewport.engine.sprites.get_mut(si) { sp.current_costume = obj_clone.current_costume; }
                    }
                }
                (Some(_), Some(node)) if node.kind == NodeKind::Hitbox => {
                    node_views::show_hitbox_node_view(ui, &self.viewport.engine.project.objects[self.selected_idx], &node.name);
                }
                (Some(_), _) => {
                    pending_action = node_views::show_empty_object_view(ui, &self.viewport.engine.project.objects[self.selected_idx]);
                }
                (None, _) => {
                    ui.centered_and_justified(|ui| { ui.label("Abre una carpeta .rusti para inspeccionar sus bloques."); });
                }
            }
            if let Some(label) = saved_label {
                self.refresh_selected_merged_blocks();
                self.last_sig = compute_folder_signature(&self.project_path);
                self.status = format!("Script guardado: {}", label);
            }
            node_views::evaluate_inspect_bubble(
                ctx, &mut self.blocks_canvas, &self.catalog, &self.viewport.engine,
                obj_name, self.active_script_file.as_deref(),
            );
        });
        if let Some(act) = pending_action { self.apply_object_action(act); }
        if let Some(vact) = self.blocks_canvas.take_variable_action() {
            match variables_io::apply_variable_action(&self.project_path, &self.viewport.engine.project.objects, self.selected_idx, vact) {
                Ok(msg) => { let p = self.project_path.clone(); self.load_folder(p, &msg); }
                Err(e) => self.status = e,
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    let (project_path, windowed) = parse_args();
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow, persist_window: false,
        viewport: egui::ViewportBuilder::default()
            .with_title("Rusti — Editor Nativo (OpenGL Glow)")
            .with_inner_size([1280.0, 760.0]).with_min_inner_size([860.0, 560.0])
            .with_maximized(!windowed),
        ..Default::default()
    };
    eframe::run_native("Rusti Native Editor", options, Box::new(move |cc| Ok(Box::new(RustiEditorApp::new(cc, project_path, windowed)))))
}
