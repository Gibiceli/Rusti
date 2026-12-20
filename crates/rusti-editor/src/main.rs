mod folder_io;
mod inspector;
mod object_io;
mod object_modals;
mod object_tree;
mod project_io;
mod theme;
mod tree_dnd;
mod tree_preview;
mod viewport;

use eframe::egui::{self, Color32, RichText, Rounding};
use inspector::show_inspector;
use object_tree::{ObjectAction, ObjectTreeState};
use project_io::{
    compute_folder_signature, empty_fallback_project, launch_external_player, parse_args,
    pick_rusti_folder, save_blocks_to_disk, save_sprite_inspector_to_disk, stop_external_player,
};
use rusti_blocks::{BlockCatalog, BlocksCanvas};
use rusti_player::RustiProject;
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

        Self {
            project_path,
            viewport: StageViewport::from_project(project),
            catalog,
            blocks_canvas: BlocksCanvas::default(),
            selected_idx,
            object_tree,
            theme,
            last_sig,
            last_poll: Instant::now(),
            external_player: None,
            did_maximize: windowed,
            status,
        }
    }

    fn load_folder(&mut self, folder: PathBuf, reason: &str) {
        let prev_name = self
            .viewport
            .engine
            .project
            .objects
            .get(self.selected_idx)
            .map(|o| o.name.clone());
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
                self.status = reason.to_string();
            }
            Err(e) => self.status = format!("Error: {}", e),
        }
    }

    fn poll_mcp_live_reload(&mut self) {
        if self.viewport.playing || self.last_poll.elapsed() < Duration::from_millis(1200) {
            return;
        }
        self.last_poll = Instant::now();
        let sig = compute_folder_signature(&self.project_path);
        if sig != self.last_sig {
            self.last_sig = sig;
            let p = self.project_path.clone();
            self.load_folder(p, "✓ Sincronizado en vivo (MCP)");
        }
    }

    fn apply_object_action(&mut self, action: ObjectAction) {
        if let ObjectAction::Select(idx) = action {
            self.selected_idx = idx;
            self.blocks_canvas.inspect_bubble = None;
            return;
        }
        let res = project_io::execute_object_action(
            &self.project_path, &self.viewport.engine.project.objects,
            &self.object_tree.folders_order, action,
        );
        match res {
            Ok((msg, select_name)) => {
                let p = self.project_path.clone();
                self.load_folder(p, &msg);
                if let Some(target) = select_name {
                    if let Some(i) = self
                        .viewport
                        .engine
                        .project
                        .objects
                        .iter()
                        .position(|o| o.name == target)
                    {
                        self.selected_idx = i;
                    }
                }
                self.blocks_canvas.inspect_bubble = None;
            }
            Err(e) => self.status = e,
        }
    }
}

impl Drop for RustiEditorApp {
    fn drop(&mut self) {
        stop_external_player(&mut self.external_player);
    }
}

impl eframe::App for RustiEditorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.did_maximize {
            self.did_maximize = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        self.poll_mcp_live_reload();
        ctx.request_repaint_after(Duration::from_millis(600));

        ctx.input(|i| {
            if i.key_pressed(egui::Key::F5) {
                match launch_external_player(&self.project_path, &mut self.external_player) {
                    Ok(pid) => self.status = format!("Player externo (PID {})", pid),
                    Err(e) => self.status = e,
                }
            }
        });

        // Top toolbar
        egui::TopBottomPanel::top("rusti_editor_top")
            .exact_height(44.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "🦀 Rusti Native — {}",
                            self.viewport.engine.project.name
                        ))
                        .strong()
                        .size(14.5)
                        .color(ACCENT_SAGE),
                    );
                    ui.separator();

                    if ui.button("📂 Abrir .rusti").clicked() {
                        if let Some(dir) = pick_rusti_folder() {
                            self.load_folder(dir, "Proyecto cargado");
                        }
                    }

                    if ui.button(self.theme.label()).clicked() {
                        self.theme = self.theme.next();
                        apply_theme(ctx, self.theme);
                    }

                    ui.separator();

                    let is_playing = self.viewport.playing;
                    let play_btn = egui::Button::new(
                        RichText::new(if is_playing { "■ Stop" } else { "▶ Play" })
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(if is_playing { ACCENT_STOP } else { ACCENT_PLAY })
                    .rounding(Rounding::same(5.0));
                    if ui.add(play_btn).clicked() {
                        if is_playing {
                            self.viewport.stop();
                            self.status = "Detenido".to_string();
                        } else {
                            self.viewport.start();
                            self.status = "Ejecutando en viewport".to_string();
                        }
                    }

                    if ui.button("▶ Play Externo (F5)").clicked() {
                        match launch_external_player(&self.project_path, &mut self.external_player) {
                            Ok(pid) => self.status = format!("Player externo (PID {})", pid),
                            Err(e) => self.status = e,
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(&self.status).small().weak());
                    });
                });
            });

        self.viewport.ensure_textures(ctx);

        // Left panel: Object Tree
        egui::SidePanel::left("rusti_objects_panel")
            .resizable(true).default_width(240.0).min_width(180.0).max_width(360.0)
            .show(ctx, |ui| {
                if let Some(act) = self.object_tree.show(
                    ctx, ui, &self.viewport.engine.project.objects,
                    self.selected_idx, |si| self.viewport.first_costume_texture(si),
                ) {
                    self.apply_object_action(act);
                }
            });

        // Right panel: OpenGL Viewport + Inspector
        egui::SidePanel::right("rusti_stage_inspector")
            .default_width(410.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                self.viewport.show(ui);
                ui.add_space(6.0);
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(def) = self
                        .viewport
                        .engine
                        .project
                        .objects
                        .get_mut(self.selected_idx)
                    {
                        if show_inspector(ui, def) {
                            if let Some(st) = self.viewport.engine.sprites.get_mut(self.selected_idx)
                            {
                                st.x = def.x;
                                st.y = def.y;
                                st.size = def.size;
                                st.direction = def.direction;
                                st.visible = def.visible;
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

        // Central panel: rusti-blocks canvas
        egui::CentralPanel::default().show(ctx, |ui| {
            let mut save_name: Option<String> = None;
            let mut obj_name: Option<String> = None;
            if let Some(obj) = self
                .viewport
                .engine
                .project
                .objects
                .get_mut(self.selected_idx)
            {
                obj_name = Some(obj.name.clone());
                if self
                    .blocks_canvas
                    .show(ui, &self.catalog, &obj.name, &mut obj.blocks)
                {
                    match save_blocks_to_disk(&self.project_path, obj) {
                        Ok(()) => save_name = Some(obj.name.clone()),
                        Err(e) => self.status = e,
                    }
                }
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label("Abre una carpeta .rusti para inspeccionar sus bloques.");
                });
            }
            if let Some(name) = save_name {
                self.last_sig = compute_folder_signature(&self.project_path);
                self.status = format!("Bloques guardados: {}", name);
            }
            if let (Some(req), Some(name)) = (self.blocks_canvas.take_inspect_request(), obj_name) {
                let (val, anchor) = match req {
                    rusti_blocks::BubbleRequest::Block { block_id, rect } => {
                        (self.viewport.engine.eval_block_preview(&name, &block_id), rect)
                    }
                    rusti_blocks::BubbleRequest::Palette { opcode, rect } => {
                        let mut tmp = std::collections::HashMap::new();
                        let v = self.catalog.get_block(&opcode).and_then(|spec| {
                            let id = rusti_blocks::palette::instantiate_block(spec, &mut tmp);
                            let blk = tmp.get(&id)?;
                            self.viewport.engine.eval_opcode_preview(&name, &blk.opcode, &blk.inputs, &blk.fields)
                        });
                        (v, rect)
                    }
                };
                if let Some(text) = val {
                    self.blocks_canvas.show_inspect_bubble(ctx, text, anchor);
                }
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    let (project_path, windowed) = parse_args();
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        persist_window: false,
        viewport: egui::ViewportBuilder::default()
            .with_title("Rusti — Editor Nativo (OpenGL Glow)")
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([860.0, 560.0])
            .with_maximized(!windowed),
        ..Default::default()
    };

    eframe::run_native(
        "Rusti Native Editor",
        options,
        Box::new(move |cc| Ok(Box::new(RustiEditorApp::new(cc, project_path, windowed)))),
    )
}
