//! Left inner `SidePanel` showing the room's layer stack ordered Front -> Back.

use crate::editor_icons::{draw_studio_icon, StudioIcon};
use crate::room_io::{layer_indices_back_to_front, unique_layer_name};
use crate::sprite_studio_theme::{
    draw_section_sep, side_panel_frame, studio_icon_btn, truncate_label,
    ACCENT, ACCENT_TEXT, CARD_BG, CARD_BORDER, CARD_HOVER_BG, CARD_SEL_BG, PILL_BG, TEXT,
    TEXT_DIM, TEXT_MUTED,
};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Key, Layout, Pos2, Rect, RichText, Rounding, ScrollArea,
    Sense, Stroke, Ui, Vec2,
};
use rusti_player::rooms::{RoomDef, RoomLayer, RoomLayerKind};

#[derive(Debug, Clone, Copy)]
pub enum AddLayerChoice {
    Background,
    Tilemap,
    Assets,
    Instances,
}

#[derive(Default)]
pub struct LayersPanelOutcome {
    pub changed: bool,
    pub commit: bool,
    pub before_room: Option<RoomDef>,
    pub request_delete_layer: Option<usize>,
    pub status: Option<String>,
}

fn layer_icon(kind: &RoomLayerKind) -> StudioIcon {
    match kind {
        RoomLayerKind::Background { .. } => StudioIcon::Image,
        RoomLayerKind::Tilemap { .. } => StudioIcon::Grid,
        RoomLayerKind::Assets { .. } => StudioIcon::Layers,
        RoomLayerKind::Instances { .. } => StudioIcon::Target,
    }
}

fn layer_kind_label(kind: &RoomLayerKind) -> &'static str {
    match kind {
        RoomLayerKind::Background { .. } => "Fondo",
        RoomLayerKind::Tilemap { .. } => "Tilemap",
        RoomLayerKind::Assets { .. } => "Assets",
        RoomLayerKind::Instances { .. } => "Instancias",
    }
}

fn default_layer_for_choice(room: &RoomDef, choice: AddLayerChoice) -> RoomLayer {
    let min_d = room.layers.iter().map(|l| l.depth).min().unwrap_or(0);
    let max_d = room.layers.iter().map(|l| l.depth).max().unwrap_or(0);
    match choice {
        AddLayerChoice::Background => RoomLayer {
            name: unique_layer_name(&room.layers, "Fondo"),
            depth: if room.layers.is_empty() { -100 } else { min_d - 10 },
            visible: true,
            kind: RoomLayerKind::Background {
                color: None,
                image: None,
                parallax_x: 1.0,
                parallax_y: 1.0,
                tile_x: false,
                tile_y: false,
                offset_x: 0.0,
                offset_y: 0.0,
            },
        },
        AddLayerChoice::Tilemap => RoomLayer {
            name: unique_layer_name(&room.layers, "Tilemap"),
            depth: if room.layers.is_empty() { -10 } else { (min_d + 10).min(0) },
            visible: true,
            kind: RoomLayerKind::Tilemap { tilemap: String::new(), offset_x: 0.0, offset_y: 0.0 },
        },
        AddLayerChoice::Assets => RoomLayer {
            name: unique_layer_name(&room.layers, "Assets"),
            depth: 0,
            visible: true,
            kind: RoomLayerKind::Assets { items: Vec::new() },
        },
        AddLayerChoice::Instances => RoomLayer {
            name: unique_layer_name(&room.layers, "Instancias"),
            depth: if room.layers.is_empty() { 0 } else { max_d.max(0) },
            visible: true,
            kind: RoomLayerKind::Instances { items: Vec::new() },
        },
    }
}

/// Moves visual position `vis_pos` by `delta` (`-1` = toward front/top, `+1` = toward back/bottom).
fn reorder_layer_depth(room: &mut RoomDef, front_to_back: &[usize], vis_pos: usize, delta: isize) -> bool {
    let target_pos = vis_pos as isize + delta;
    if target_pos < 0 || target_pos as usize >= front_to_back.len() {
        return false;
    }
    let a = front_to_back[vis_pos];
    let b = front_to_back[target_pos as usize];
    let (da, db) = (room.layers[a].depth, room.layers[b].depth);
    if da != db {
        room.layers[a].depth = db;
        room.layers[b].depth = da;
    } else if delta < 0 {
        room.layers[a].depth = db + 10;
    } else {
        room.layers[a].depth = db - 10;
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub fn show_room_layers_panel(
    ui: &mut Ui,
    room: &mut RoomDef,
    selected_layer: &mut usize,
    selected_item: &mut Option<usize>,
    renaming_layer: &mut Option<usize>,
    rename_buf: &mut String,
) -> LayersPanelOutcome {
    let mut out = LayersPanelOutcome::default();
    egui::SidePanel::left("rusti_room_layers_panel")
        .resizable(false)
        .exact_width(224.0)
        .frame(side_panel_frame())
        .show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Capas").strong().size(12.0).color(TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.menu_button(
                        RichText::new("+ Capa").strong().size(11.0).color(Color32::WHITE),
                        |ui| {
                            ui.set_min_width(185.0);
                            for (choice, label, desc) in [
                                (AddLayerChoice::Background, "Background", "Fondo / Parallax"),
                                (AddLayerChoice::Tilemap, "Tilemap", "Mapa de tiles"),
                                (AddLayerChoice::Assets, "Assets", "Decoraciones (0 costo VM)"),
                                (AddLayerChoice::Instances, "Instances", "Objetos / Instancias"),
                            ] {
                                if ui.button(format!("{} — {}", label, desc)).clicked() {
                                    out.before_room = Some(room.clone());
                                    let nl = default_layer_for_choice(room, choice);
                                    let nm = nl.name.clone();
                                    room.layers.push(nl);
                                    *selected_layer = room.layers.len() - 1;
                                    *selected_item = None;
                                    out.changed = true;
                                    out.commit = true;
                                    out.status = Some(format!("Capa '{}' añadida", nm));
                                    ui.close_menu();
                                }
                            }
                        },
                    );
                });
            });
            ui.add_space(4.0);
            draw_section_sep(ui);
            ui.add_space(2.0);

            let mut front_to_back = layer_indices_back_to_front(&room.layers);
            front_to_back.reverse();
            let sel_vis_pos = front_to_back.iter().position(|&i| i == *selected_layer);
            let list_h = (ui.available_height() - 34.0).max(40.0);

            ScrollArea::vertical()
                .id_salt("room_layers_scroll")
                .auto_shrink([false, false])
                .max_height(list_h)
                .show(ui, |ui| {
                    if front_to_back.is_empty() {
                        ui.add_space(8.0);
                        ui.label(RichText::new("Sin capas.\nPulsa '+ Capa' para empezar.").small().color(TEXT_DIM));
                        return;
                    }
                    for &li in &front_to_back {
                        let is_sel = li == *selected_layer;
                        if *renaming_layer == Some(li) {
                            let (rr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
                            ui.painter().rect(rr, Rounding::same(5.0), CARD_SEL_BG, Stroke::new(1.1_f32, ACCENT));
                            let mut row = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(rr.shrink2(Vec2::new(5.0, 6.0)))
                                    .layout(Layout::left_to_right(Align::Center)),
                            );
                            row.spacing_mut().item_spacing.x = 3.0;
                            let ed = row.add(egui::TextEdit::singleline(rename_buf).desired_width((row.available_width() - 48.0).max(60.0)));
                            let mut commit_name = false;
                            if row.input(|i| i.key_pressed(Key::Escape)) {
                                *renaming_layer = None;
                            } else if row.input(|i| i.key_pressed(Key::Enter)) && (ed.has_focus() || ed.lost_focus()) {
                                commit_name = true;
                            }
                            if studio_icon_btn(&mut row, StudioIcon::Check, 20.0, true, false, true, "Confirmar (Enter)").clicked() {
                                commit_name = true;
                            }
                            if studio_icon_btn(&mut row, StudioIcon::Close, 20.0, false, true, true, "Cancelar (Esc)").clicked() {
                                *renaming_layer = None;
                            }
                            if commit_name {
                                let clean = rename_buf.trim();
                                if !clean.is_empty() && clean != room.layers[li].name {
                                    out.before_room = Some(room.clone());
                                    room.layers[li].name = clean.to_string();
                                    out.changed = true;
                                    out.commit = true;
                                }
                                *renaming_layer = None;
                            }
                            ui.add_space(4.0);
                            continue;
                        }

                        let layer = &room.layers[li];
                        let (card_r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
                        let bg = if is_sel { CARD_SEL_BG } else if resp.hovered() { CARD_HOVER_BG } else { CARD_BG };
                        let bd = Stroke::new(1.0_f32, if is_sel { ACCENT } else { CARD_BORDER });
                        let p = ui.painter();
                        p.rect(card_r, Rounding::same(5.0), bg, bd);
                        if is_sel {
                            p.rect_filled(Rect::from_min_size(card_r.min, Vec2::new(3.0, card_r.height())), Rounding::same(2.0), ACCENT);
                        }
                        let ic_r = Rect::from_min_size(Pos2::new(card_r.left() + 8.0, card_r.center().y - 8.0), Vec2::splat(16.0));
                        draw_studio_icon(p, ic_r, layer_icon(&layer.kind), if is_sel { ACCENT_TEXT } else { TEXT_MUTED });

                        // Eye visibility toggle on the right.
                        let eye_r = Rect::from_min_size(Pos2::new(card_r.right() - 26.0, card_r.center().y - 11.0), Vec2::splat(22.0));
                        let eye_resp = ui.interact(eye_r, ui.make_persistent_id(("layer_eye", li)), Sense::click());
                        if eye_resp.hovered() {
                            p.rect_filled(eye_r, Rounding::same(4.0), CARD_HOVER_BG);
                        }
                        draw_studio_icon(
                            p,
                            eye_r.shrink(3.0),
                            if layer.visible { StudioIcon::Eye } else { StudioIcon::EyeOff },
                            if layer.visible { TEXT_MUTED } else { TEXT_DIM },
                        );

                        // Depth badge (`d: 0`, `d: -100`).
                        let dtxt = format!("d:{}", layer.depth);
                        let dgal = p.layout_no_wrap(dtxt, FontId::monospace(9.5), if is_sel { ACCENT_TEXT } else { TEXT_MUTED });
                        let br = Rect::from_min_size(Pos2::new(eye_r.left() - dgal.size().x - 12.0, card_r.center().y - 9.0), Vec2::new(dgal.size().x + 8.0, 18.0));
                        p.rect(br, Rounding::same(8.0), PILL_BG, Stroke::new(1.0_f32, CARD_BORDER));
                        p.galley(Pos2::new(br.left() + 4.0, br.center().y - dgal.size().y * 0.5), dgal, TEXT_MUTED);

                        let nr = Rect::from_min_max(Pos2::new(ic_r.right() + 6.0, card_r.top() + 3.0), Pos2::new(br.left() - 4.0, card_r.bottom() - 3.0));
                        p.with_clip_rect(nr).text(
                            Pos2::new(nr.left(), card_r.top() + 13.0),
                            Align2::LEFT_CENTER,
                            truncate_label(&layer.name, 14),
                            FontId::proportional(11.5),
                            if layer.visible { if is_sel { TEXT } else { TEXT_MUTED } } else { TEXT_DIM },
                        );
                        p.with_clip_rect(nr).text(
                            Pos2::new(nr.left(), card_r.top() + 27.0),
                            Align2::LEFT_CENTER,
                            layer_kind_label(&layer.kind),
                            FontId::proportional(9.5),
                            TEXT_DIM,
                        );

                        if eye_resp.on_hover_text("Mostrar / ocultar capa").clicked() {
                            out.before_room = Some(room.clone());
                            room.layers[li].visible = !room.layers[li].visible;
                            out.changed = true;
                            out.commit = true;
                        } else if resp.clicked() && !is_sel {
                            *selected_layer = li;
                            *selected_item = None;
                        } else if resp.double_clicked() {
                            *renaming_layer = Some(li);
                            *rename_buf = room.layers[li].name.clone();
                        }
                        ui.add_space(4.0);
                    }
                });

            draw_section_sep(ui);
            let has_sel = *selected_layer < room.layers.len();
            let can_up = sel_vis_pos.is_some_and(|p| p > 0);
            let can_dn = sel_vis_pos.is_some_and(|p| p + 1 < front_to_back.len());
            let (fr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
            let slot_w = (fr.width() / 5.0).max(24.0);
            let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(fr).layout(Layout::left_to_right(Align::Center)));
            bar.spacing_mut().item_spacing.x = 0.0;
            for (ic, en, dng, tip, id) in [
                (StudioIcon::Pencil, has_sel, false, "Renombrar capa", 0u8),
                (StudioIcon::Copy, has_sel, false, "Duplicar capa", 1),
                (StudioIcon::ArrowUp, can_up, false, "Subir (al frente)", 2),
                (StudioIcon::ArrowDown, can_dn, false, "Bajar (al fondo)", 3),
                (StudioIcon::Trash, has_sel, true, "Eliminar capa", 4),
            ] {
                let (sr, _) = bar.allocate_exact_size(Vec2::new(slot_w, 26.0), Sense::hover());
                let mut cell = bar.new_child(egui::UiBuilder::new().max_rect(sr).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
                if studio_icon_btn(&mut cell, ic, 24.0, false, dng, en, tip).clicked() && en {
                    match id {
                        0 => {
                            *renaming_layer = Some(*selected_layer);
                            *rename_buf = room.layers[*selected_layer].name.clone();
                        }
                        1 => {
                            out.before_room = Some(room.clone());
                            let mut dup = room.layers[*selected_layer].clone();
                            dup.name = unique_layer_name(&room.layers, &format!("{}_copia", dup.name));
                            room.layers.push(dup);
                            *selected_layer = room.layers.len() - 1;
                            *selected_item = None;
                            out.changed = true;
                            out.commit = true;
                            out.status = Some("Capa duplicada".into());
                        }
                        2 | 3 => {
                            if let Some(vp) = sel_vis_pos {
                                let before = room.clone();
                                let delta = if id == 2 { -1 } else { 1 };
                                if reorder_layer_depth(room, &front_to_back, vp, delta) {
                                    out.before_room = Some(before);
                                    out.changed = true;
                                    out.commit = true;
                                }
                            }
                        }
                        4 => out.request_delete_layer = Some(*selected_layer),
                        _ => {}
                    }
                }
            }
        });
    out
}
