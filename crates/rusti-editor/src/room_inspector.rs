//! Right inner `SidePanel` inspector for room properties, active layer, and selected item.

use crate::editor_icons::StudioIcon;
use crate::room_editor::RoomEditorState;
use crate::room_inspector_items::{
    show_asset_brush_controls, show_instances_palette, show_selected_item_card,
};
use crate::room_io::import_background_image;
use crate::sprite_studio_theme::{
    side_panel_frame, studio_card, studio_tool_btn, TEXT_DIM, TEXT_MUTED,
};
use eframe::egui::{self, DragValue, RichText, ScrollArea, Ui};
use rusti_player::rooms::{RoomDef, RoomLayerKind};
use rusti_player::tilemap::TilemapData;
use rusti_player::RustiProject;
use std::path::Path;

#[derive(Default)]
pub struct RoomInspectorOutcome {
    pub changed: bool,
    pub commit: bool,
    pub before_room: Option<RoomDef>,
    pub set_as_initial: Option<bool>,
    pub tilemap_changed: bool,
    pub tilemap_commit: bool,
    pub before_tilemap: Option<(String, TilemapData)>,
    pub open_new_tilemap: bool,
    pub delete_tilemap: Option<String>,
    pub status: Option<String>,
}

pub fn track_drag(
    resp: &egui::Response,
    before_frame: &RoomDef,
    room: &RoomDef,
    pending: &mut Option<(String, RoomDef)>,
    out: &mut RoomInspectorOutcome,
) {
    if resp.changed() {
        out.changed = true;
    }
    if (resp.drag_started() || resp.gained_focus() || resp.changed()) && pending.is_none() {
        *pending = Some((before_frame.name.clone(), before_frame.clone()));
    }
    if resp.drag_stopped() || resp.lost_focus() {
        if let Some((_, before)) = pending.take() {
            if before != *room {
                out.before_room = Some(before);
                out.commit = true;
            }
        }
    }
}

pub fn commit_now(before: RoomDef, room: &RoomDef, out: &mut RoomInspectorOutcome) {
    if before != *room {
        out.before_room = Some(before);
        out.changed = true;
        out.commit = true;
    }
}

/// Straight-RGBA unmultiplied color picker (preserves RGB even at low alpha).
fn color_edit_straight_rgba(ui: &mut Ui, rgba: &mut [u8; 4]) -> bool {
    let mut hsva = egui::ecolor::Hsva::from_srgba_unmultiplied(*rgba);
    if egui::color_picker::color_edit_button_hsva(
        ui,
        &mut hsva,
        egui::color_picker::Alpha::OnlyBlend,
    )
    .changed()
    {
        *rgba = hsva.to_srgba_unmultiplied();
        return true;
    }
    false
}

pub fn show_room_inspector(
    ui: &mut Ui,
    work_dir: &Path,
    room: &mut RoomDef,
    is_initial: bool,
    state: &mut RoomEditorState,
    project: &RustiProject,
    tilemaps: &mut [TilemapData],
) -> RoomInspectorOutcome {
    let mut out = RoomInspectorOutcome::default();
    egui::SidePanel::right("rusti_room_inspector_panel")
        .resizable(false)
        .exact_width(256.0)
        .frame(side_panel_frame())
        .show_inside(ui, |ui| {
            ScrollArea::vertical().id_salt("room_inspector_scroll").auto_shrink([false, false]).show(ui, |ui| {
                // 1. Escena card
                let before_scene = room.clone();
                studio_card(ui, "Escena", |ui| {
                    ui.horizontal(|ui| {
                        let rw = ui.add(DragValue::new(&mut room.width).prefix("Ancho ").speed(8).range(160..=32768));
                        let rh = ui.add(DragValue::new(&mut room.height).prefix("Alto ").speed(8).range(160..=32768));
                        track_drag(&rw, &before_scene, room, &mut state.pending_before, &mut out);
                        track_drag(&rh, &before_scene, room, &mut state.pending_before, &mut out);
                    });
                    let mut bg_rgba = room.background_color.unwrap_or([31, 41, 37, 255]);
                    ui.horizontal(|ui| {
                        ui.label("Fondo:");
                        if color_edit_straight_rgba(ui, &mut bg_rgba) {
                            room.background_color = Some(bg_rgba);
                            out.changed = true;
                        }
                        if room.background_color.is_some() && ui.small_button("Quitar").clicked() {
                            room.background_color = None;
                            commit_now(before_scene.clone(), room, &mut out);
                        }
                    });
                    let mut init_chk = is_initial;
                    if ui.checkbox(&mut init_chk, "Escena inicial del juego").changed() && init_chk {
                        out.set_as_initial = Some(true);
                    }
                    if ui.checkbox(&mut room.clamp_camera, "Limitar cámara a escena").changed() {
                        commit_now(before_scene.clone(), room, &mut out);
                    }
                    ui.label(
                        RichText::new(format!(
                            "Pantalla: {}×{} px (Proyecto)",
                            project.settings.stage_width, project.settings.stage_height
                        ))
                        .small()
                        .color(TEXT_DIM),
                    );
                });

                // 2. Capa seleccionada card
                let li = state.selected_layer;
                let active_is_tilemap = room.layers.get(li).is_some_and(|l| matches!(l.kind, RoomLayerKind::Tilemap { .. }));
                if li < room.layers.len() {
                    let before_layer = room.clone();
                    let mut tm_snap_out = None;
                    studio_card(ui, "Capa seleccionada", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Nombre:");
                            let r = ui.add(egui::TextEdit::singleline(&mut room.layers[li].name).desired_width(148.0));
                            track_drag(&r, &before_layer, room, &mut state.pending_before, &mut out);
                        });
                        ui.horizontal(|ui| {
                            let rd = ui.add(DragValue::new(&mut room.layers[li].depth).prefix("Depth ").speed(1));
                            track_drag(&rd, &before_layer, room, &mut state.pending_before, &mut out);
                            if ui.checkbox(&mut room.layers[li].visible, "Visible").changed() {
                                commit_now(before_layer.clone(), room, &mut out);
                            }
                        });
                        if !active_is_tilemap {
                            ui.separator();
                        }
                        let mut snap_kind = room.layers[li].kind.clone();
                        let mut commit_layer = false;
                        let mut drag_changed = false;
                        let mut write_back = false;
                        match &mut snap_kind {
                            RoomLayerKind::Background { color, image, parallax_x, parallax_y, tile_x, tile_y, offset_x, offset_y } => {
                                let mut has_col = color.is_some();
                                let mut rgba = color.unwrap_or([31, 41, 37, 255]);
                                ui.horizontal(|ui| {
                                    if ui.checkbox(&mut has_col, "Color sólido").changed() {
                                        *color = has_col.then_some(rgba);
                                        write_back = true; commit_layer = true;
                                    }
                                    if has_col && color_edit_straight_rgba(ui, &mut rgba) {
                                        *color = Some(rgba);
                                        write_back = true; out.changed = true;
                                    }
                                });
                                if let Some(ref img) = image {
                                    ui.label(RichText::new(img).monospace().small().color(TEXT_MUTED));
                                }
                                ui.horizontal(|ui| {
                                    if studio_tool_btn(ui, Some(StudioIcon::Image), "+ Elegir imagen", 24.0, false, false, true, 128.0, "PNG o SVG").clicked() {
                                        if let Some(src) = rfd::FileDialog::new().add_filter("Imagen", &["png", "svg"]).pick_file() {
                                            match import_background_image(work_dir, &src) {
                                                Ok(rel) => {
                                                    *image = Some(rel);
                                                    write_back = true; commit_layer = true;
                                                    out.status = Some("Fondo copiado a work_dir/backgrounds/".into());
                                                }
                                                Err(e) => out.status = Some(e),
                                            }
                                        }
                                    }
                                    if image.is_some() && studio_tool_btn(ui, None, "Quitar", 24.0, false, false, true, 64.0, "").clicked() {
                                        *image = None;
                                        write_back = true; commit_layer = true;
                                    }
                                });
                                let (p1, p2) = ui.horizontal(|ui| (
                                    ui.add(DragValue::new(parallax_x).prefix("Px ").speed(0.05)),
                                    ui.add(DragValue::new(parallax_y).prefix("Py ").speed(0.05)),
                                )).inner;
                                if p1.changed() || p2.changed() { write_back = true; drag_changed = true; }
                                if ui.horizontal(|ui| ui.checkbox(tile_x, "Repetir X").changed() | ui.checkbox(tile_y, "Repetir Y").changed()).inner {
                                    write_back = true; commit_layer = true;
                                }
                                let (o1, o2) = ui.horizontal(|ui| (
                                    ui.add(DragValue::new(offset_x).prefix("Ox ").speed(1.0)),
                                    ui.add(DragValue::new(offset_y).prefix("Oy ").speed(1.0)),
                                )).inner;
                                if o1.changed() || o2.changed() { write_back = true; drag_changed = true; }
                                if p1.drag_stopped() || p2.drag_stopped() || o1.drag_stopped() || o2.drag_stopped()
                                    || p1.lost_focus() || p2.lost_focus() || o1.lost_focus() || o2.lost_focus()
                                {
                                    write_back = true; commit_layer = true;
                                }
                            }
                            RoomLayerKind::Tilemap { .. } => {}
                            RoomLayerKind::Assets { .. } => show_asset_brush_controls(ui, state, project),
                            RoomLayerKind::Instances { .. } => show_instances_palette(ui, state, project),
                        }
                        if write_back {
                            if drag_changed && state.pending_before.is_none() {
                                state.pending_before = Some((before_layer.name.clone(), before_layer.clone()));
                            }
                            room.layers[li].kind = snap_kind;
                            out.changed = true;
                        }
                        if commit_layer {
                            let prev = state.pending_before.take().map(|(_, b)| b).unwrap_or(before_layer.clone());
                            commit_now(prev, room, &mut out);
                        }
                    });
                    if active_is_tilemap {
                        let mut snap_kind = room.layers[li].kind.clone();
                        if let RoomLayerKind::Tilemap { tilemap, offset_x, offset_y } = &mut snap_kind {
                            let t_out = crate::tilemap_palette::show_tilemap_inspector_cards(
                                ui, work_dir, tilemap, offset_x, offset_y, tilemaps, &mut state.tilemap, &state.tex_cache,
                            );
                            if t_out.layer_changed {
                                if t_out.layer_drag_changed && state.pending_before.is_none() {
                                    state.pending_before = Some((before_layer.name.clone(), before_layer.clone()));
                                }
                                room.layers[li].kind = snap_kind;
                                out.changed = true;
                            }
                            if t_out.layer_commit {
                                let prev = state.pending_before.take().map(|(_, b)| b).unwrap_or(before_layer);
                                commit_now(prev, room, &mut out);
                            }
                            tm_snap_out = Some(t_out);
                        }
                    }
                    if let Some(t_out) = tm_snap_out {
                        if t_out.tilemap_changed { out.tilemap_changed = true; }
                        if t_out.tilemap_commit { out.tilemap_commit = true; }
                        if t_out.before_tilemap.is_some() { out.before_tilemap = t_out.before_tilemap; }
                        if t_out.request_new_modal { out.open_new_tilemap = true; }
                        if t_out.request_delete_tm.is_some() { out.delete_tilemap = t_out.request_delete_tm; }
                        if t_out.status.is_some() { out.status = t_out.status; }
                    }
                }

                // 3. Elemento seleccionado card
                show_selected_item_card(ui, room, state, project, &mut out);
            });
        });
    out
}
