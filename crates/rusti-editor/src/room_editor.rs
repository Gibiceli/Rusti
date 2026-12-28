//! Main Room Editor state, top toolbar (`show_inside`), and local keyboard shortcuts.

use crate::editor_icons::StudioIcon;
use crate::room_canvas::show_room_canvas;
use crate::room_inspector::show_room_inspector;
use crate::room_layers_panel::show_room_layers_panel;
use crate::room_modal::RoomModalTarget;
use crate::room_render_ui::RoomTexCache;
use crate::tilemap_canvas::{handle_tilemap_shortcuts, show_tilemap_toolbar_tools};
use crate::tilemap_palette::TilemapEditorState;
use crate::sprite_studio_theme::{
    draw_v_sep, studio_badge, studio_toggle_pill, studio_tool_btn, top_bar_frame,
    zoom_control_pill_bounds, ACCENT, ACCENT_TEXT, PILL_BG, TEAL, TEXT, TOP_BAR_H,
};
use eframe::egui::{self, Align, Key, Layout, Modifiers, RichText, Ui, Vec2};
use rusti_player::rooms::{RoomDef, RoomLayerKind};
use rusti_player::tilemap::TilemapData;
use rusti_player::{ObjectTemplate, RustiProject};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RoomTool {
    #[default]
    Select,
    Place,
    Erase,
}

pub struct RoomEditorState {
    pub active_room_name: Option<String>,
    pub selected_layer: usize,
    pub selected_item: Option<usize>,
    pub tool: RoomTool,
    pub pan: Vec2,
    pub zoom: f32,
    pub fit_requested: bool,
    pub panning: bool,
    pub show_grid: bool,
    pub snap_enabled: bool,
    pub grid_step: f32,
    pub brush_object: String,
    pub brush_category: String,
    pub brush_frame: usize,
    pub brush_scale_x: f32,
    pub brush_scale_y: f32,
    pub brush_rotation: f32,
    pub brush_alpha: f32,
    pub brush_flip_x: bool,
    pub brush_flip_y: bool,
    pub allow_overlap: bool,
    pub brush_search: String,
    pub brush_folder: String,
    pub paint_stroke_active: bool,
    pub renaming_layer: Option<usize>,
    pub layer_rename_buf: String,
    pub pending_modal: Option<RoomModalTarget>,
    pub dragging_item: Option<(usize, f32, f32)>,
    pub pending_before: Option<(String, RoomDef)>,
    pub tex_cache: RoomTexCache,
    pub tilemap: TilemapEditorState,
}

impl Default for RoomEditorState {
    fn default() -> Self {
        Self {
            active_room_name: None,
            selected_layer: 0,
            selected_item: None,
            tool: RoomTool::Select,
            pan: Vec2::ZERO,
            zoom: 1.0,
            fit_requested: true,
            panning: false,
            show_grid: true,
            snap_enabled: true,
            grid_step: 32.0,
            brush_object: String::new(),
            brush_category: String::new(),
            brush_frame: 0,
            brush_scale_x: 1.0,
            brush_scale_y: 1.0,
            brush_rotation: 0.0,
            brush_alpha: 1.0,
            brush_flip_x: false,
            brush_flip_y: false,
            allow_overlap: false,
            brush_search: String::new(),
            brush_folder: String::new(),
            paint_stroke_active: false,
            renaming_layer: None,
            layer_rename_buf: String::new(),
            pending_modal: None,
            dragging_item: None,
            pending_before: None,
            tex_cache: RoomTexCache::default(),
            tilemap: TilemapEditorState::default(),
        }
    }
}

impl RoomEditorState {
    pub fn open_room(&mut self, name: String, room: Option<&RoomDef>) {
        let changed = self.active_room_name.as_deref().is_none_or(|a| !a.eq_ignore_ascii_case(&name));
        self.active_room_name = Some(name);
        if changed {
            self.selected_item = None;
            self.renaming_layer = None;
            self.dragging_item = None;
            self.pending_before = None;
            self.tilemap.cancel_gesture();
            self.fit_requested = true;
            // Pick the first `Instances` layer by default so placing works right away.
            self.selected_layer = room
                .and_then(|r| r.layers.iter().position(|l| matches!(l.kind, RoomLayerKind::Instances { .. })))
                .unwrap_or(0);
        }
    }

    pub fn close(&mut self) {
        self.active_room_name = None;
        self.selected_item = None;
        self.dragging_item = None;
        self.pending_before = None;
        self.renaming_layer = None;
        self.tilemap.cancel_gesture();
    }

    pub fn sync_bounds(&mut self, room: &RoomDef) {
        if room.layers.is_empty() {
            self.selected_layer = 0;
            self.selected_item = None;
            return;
        }
        self.selected_layer = self.selected_layer.min(room.layers.len() - 1);
        let len = match &room.layers[self.selected_layer].kind {
            RoomLayerKind::Instances { items } => items.len(),
            RoomLayerKind::Assets { items } => items.len(),
            _ => 0,
        };
        if self.selected_item.is_some_and(|i| i >= len) {
            self.selected_item = None;
        }
        if self.renaming_layer.is_some_and(|i| i >= room.layers.len()) {
            self.renaming_layer = None;
        }
    }
}

#[derive(Default)]
pub struct RoomEditorOutcome {
    pub changed: bool,
    pub commit: bool,
    pub before_room: Option<RoomDef>,
    pub tilemap_changed: bool,
    pub tilemap_commit: bool,
    pub before_tilemap: Option<(String, TilemapData)>,
    pub open_new_tilemap: bool,
    pub delete_tilemap: Option<String>,
    pub set_as_initial: bool,
    pub status: Option<String>,
}

fn handle_room_shortcuts(
    ctx: &egui::Context,
    state: &mut RoomEditorState,
    room: &mut RoomDef,
    out: &mut RoomEditorOutcome,
) {
    if ctx.wants_keyboard_input() || state.pending_modal.is_some() || state.renaming_layer.is_some() {
        return;
    }
    let mut duplicate = false;
    let mut delete = false;
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::V) { state.tool = RoomTool::Select; }
        else if i.consume_key(Modifiers::NONE, Key::B) { state.tool = RoomTool::Place; }
        else if i.consume_key(Modifiers::NONE, Key::E) { state.tool = RoomTool::Erase; }
        else if i.consume_key(Modifiers::NONE, Key::G) { state.show_grid = !state.show_grid; }
        else if i.consume_key(Modifiers::NONE, Key::S) { state.snap_enabled = !state.snap_enabled; }
        else if i.consume_key(Modifiers::NONE, Key::F) || i.consume_key(Modifiers::NONE, Key::Num0) { state.fit_requested = true; }
        else if i.consume_key(Modifiers::COMMAND, Key::D) || i.consume_key(Modifiers::CTRL, Key::D) { duplicate = true; }
        else if i.consume_key(Modifiers::NONE, Key::Delete) { delete = true; }
    });
    if let Some(ii) = state.selected_item {
        if duplicate {
            let before = room.clone();
            match room.layers.get_mut(state.selected_layer).map(|l| &mut l.kind) {
                Some(RoomLayerKind::Instances { items }) if ii < items.len() => {
                    let mut c = items[ii].clone();
                    c.x += 16.0; c.y -= 16.0;
                    items.push(c);
                    state.selected_item = Some(items.len() - 1);
                    out.before_room = Some(before); out.changed = true; out.commit = true;
                }
                Some(RoomLayerKind::Assets { items }) if ii < items.len() => {
                    let mut c = items[ii].clone();
                    c.x += 16.0; c.y -= 16.0;
                    items.push(c);
                    state.selected_item = Some(items.len() - 1);
                    out.before_room = Some(before); out.changed = true; out.commit = true;
                }
                _ => {}
            }
        } else if delete {
            let before = room.clone();
            match room.layers.get_mut(state.selected_layer).map(|l| &mut l.kind) {
                Some(RoomLayerKind::Instances { items }) if ii < items.len() => {
                    items.remove(ii);
                    state.selected_item = None;
                    out.before_room = Some(before); out.changed = true; out.commit = true;
                }
                Some(RoomLayerKind::Assets { items }) if ii < items.len() => {
                    items.remove(ii);
                    state.selected_item = None;
                    out.before_room = Some(before); out.changed = true; out.commit = true;
                }
                _ => {}
            }
        }
    }
}

/// Renders the complete 4-panel native Room Editor using strict `show_inside` ordering.
#[allow(clippy::too_many_arguments)]
pub fn show_room_editor(
    ui: &mut Ui,
    work_dir: &Path,
    state: &mut RoomEditorState,
    room: &mut RoomDef,
    is_initial: bool,
    project: &RustiProject,
    tilemaps: &mut [TilemapData],
    templates: &[ObjectTemplate],
    default_smooth: bool,
    suspend_shortcuts: bool,
) -> RoomEditorOutcome {
    let mut out = RoomEditorOutcome::default();
    state.sync_bounds(room);
    let active_is_tilemap = room.layers.get(state.selected_layer).is_some_and(|l| matches!(l.kind, RoomLayerKind::Tilemap { .. }));
    if !suspend_shortcuts && !state.tilemap.new_modal.open && state.tilemap.pending_delete_tm.is_none() {
        if active_is_tilemap {
            if !ui.ctx().wants_keyboard_input() && state.pending_modal.is_none() && state.renaming_layer.is_none() {
                handle_tilemap_shortcuts(ui.ctx(), &mut state.tilemap, &mut state.show_grid);
            }
        } else {
            handle_room_shortcuts(ui.ctx(), state, room, &mut out);
        }
    }
    state.tex_cache.sync_for_room(ui.ctx(), project, tilemaps, room, default_smooth);

    // 1. TopBottomPanel::top (38 px)
    egui::TopBottomPanel::top("rusti_room_top_bar")
        .exact_height(TOP_BAR_H)
        .frame(top_bar_frame())
        .show_inside(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(&room.name).strong().size(13.0).color(TEXT));
                studio_badge(ui, &format!("{}×{} px", room.width, room.height), ACCENT_TEXT, PILL_BG);
                if is_initial {
                    studio_badge(ui, "Escena inicial", egui::Color32::from_rgb(104, 240, 224), TEAL.gamma_multiply(0.18));
                } else if studio_tool_btn(ui, Some(StudioIcon::Target), "Hacer inicial", 24.0, false, false, true, 96.0, "Marcar como escena inicial del juego").clicked() {
                    out.set_as_initial = true;
                }
                draw_v_sep(ui);
                if active_is_tilemap {
                    show_tilemap_toolbar_tools(ui, &mut state.tilemap);
                } else {
                    if studio_tool_btn(ui, Some(StudioIcon::Cursor), "Sel (V)", 24.0, state.tool == RoomTool::Select, false, true, 66.0, "Seleccionar y mover (V)").clicked() { state.tool = RoomTool::Select; }
                    if studio_tool_btn(ui, Some(StudioIcon::Plus), "Colocar (B)", 24.0, state.tool == RoomTool::Place, false, true, 88.0, "Colocar objeto/estampa (B)").clicked() { state.tool = RoomTool::Place; }
                    if studio_tool_btn(ui, Some(StudioIcon::Eraser), "Borrar (E)", 24.0, state.tool == RoomTool::Erase, false, true, 80.0, "Borrar elemento bajo el cursor (E)").clicked() { state.tool = RoomTool::Erase; }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    zoom_control_pill_bounds(
                        ui, &mut state.zoom, &mut state.fit_requested,
                        crate::sprite_studio_canvas::MIN_ROOM_ZOOM,
                        crate::sprite_studio_canvas::MAX_ROOM_ZOOM,
                    );
                    if !active_is_tilemap {
                        egui::ComboBox::from_id_salt("room_grid_step")
                            .selected_text(format!("{:.0}px", state.grid_step))
                            .width(56.0)
                            .show_ui(ui, |ui| {
                                for s in [8.0_f32, 16.0, 32.0, 64.0] {
                                    if ui.selectable_label((state.grid_step - s).abs() < 0.1, format!("{:.0} px", s)).clicked() { state.grid_step = s; }
                                }
                            });
                        if studio_toggle_pill(ui, StudioIcon::Magnet, "Imán", state.snap_enabled, TEAL, "Ajustar a rejilla (S)").clicked() {
                            state.snap_enabled = !state.snap_enabled;
                        }
                    }
                    if studio_toggle_pill(ui, StudioIcon::Grid, "Rejilla", state.show_grid, ACCENT, "Mostrar rejilla (G)").clicked() {
                        state.show_grid = !state.show_grid;
                    }
                });
            });
        });

    // 2. SidePanel::left (224 px) — Layers stack
    let prev_layer = state.selected_layer;
    let l_out = show_room_layers_panel(
        ui, room, &mut state.selected_layer, &mut state.selected_item,
        &mut state.renaming_layer, &mut state.layer_rename_buf,
    );
    if state.selected_layer != prev_layer { state.tilemap.cancel_gesture(); }
    if l_out.changed { out.changed = true; }
    if l_out.commit { out.commit = true; }
    if l_out.before_room.is_some() { out.before_room = l_out.before_room; }
    if l_out.status.is_some() { out.status = l_out.status; }
    if let Some(li) = l_out.request_delete_layer {
        if let Some(layer) = room.layers.get(li) {
            state.pending_modal = Some(RoomModalTarget::Layer { room: room.name.clone(), idx: li, name: layer.name.clone() });
        }
    }

    // 3. SidePanel::right (256 px) — Scene / Layer / Item inspector
    let i_out = show_room_inspector(ui, work_dir, room, is_initial, state, project, tilemaps);
    if i_out.changed { out.changed = true; }
    if i_out.commit { out.commit = true; }
    if i_out.before_room.is_some() { out.before_room = i_out.before_room; }
    if i_out.tilemap_changed { out.tilemap_changed = true; }
    if i_out.tilemap_commit { out.tilemap_commit = true; }
    if i_out.before_tilemap.is_some() { out.before_tilemap = i_out.before_tilemap; }
    if i_out.open_new_tilemap { out.open_new_tilemap = true; }
    if i_out.delete_tilemap.is_some() { out.delete_tilemap = i_out.delete_tilemap; }
    if i_out.set_as_initial == Some(true) { out.set_as_initial = true; }
    if i_out.status.is_some() { out.status = i_out.status; }

    // 4. CentralPanel — Interactive Room Canvas
    let c_out = show_room_canvas(ui, state, room, project, tilemaps, templates);
    if c_out.changed { out.changed = true; }
    if c_out.commit { out.commit = true; }
    if c_out.before_room.is_some() { out.before_room = c_out.before_room; }
    if c_out.tilemap_changed { out.tilemap_changed = true; }
    if c_out.tilemap_commit { out.tilemap_commit = true; }
    if c_out.before_tilemap.is_some() { out.before_tilemap = c_out.before_tilemap; }
    if c_out.status.is_some() { out.status = c_out.status; }
    out
}

