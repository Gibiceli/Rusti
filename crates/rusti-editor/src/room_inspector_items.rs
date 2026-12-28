//! Asset brush, instance palette, and selected item cards for `room_inspector.rs`.

use crate::editor_icons::StudioIcon;
use crate::room_editor::RoomEditorState;
use crate::room_inspector::{commit_now, track_drag, RoomInspectorOutcome};
use crate::sprite_studio_theme::{
    studio_card, studio_tool_btn, ACCENT, CARD_BG, CARD_BORDER, CARD_SEL_BG, TEXT, TEXT_DIM,
    TEXT_MUTED,
};
use eframe::egui::{
    self, Color32, DragValue, RichText, Rounding, Sense, Stroke, Ui, Vec2,
};
use rusti_player::rooms::{RoomAssetStamp, RoomDef, RoomInstanceDef, RoomLayerKind};
use rusti_player::RustiProject;

pub fn show_asset_brush_controls(ui: &mut Ui, state: &mut RoomEditorState, project: &RustiProject) {
    let objs: Vec<String> = project.objects.iter().filter(|o| !o.is_stage).map(|o| o.name.clone()).collect();
    if objs.is_empty() {
        ui.label(RichText::new("Crea un objeto para estampar.").small().color(TEXT_DIM));
        return;
    }
    if !objs.iter().any(|n| n.eq_ignore_ascii_case(&state.brush_object)) {
        state.brush_object = objs[0].clone();
        state.brush_category.clear();
        state.brush_frame = 0;
    }
    let cur_obj = state.brush_object.clone();
    egui::ComboBox::from_id_salt("room_asset_obj").selected_text(&cur_obj).show_ui(ui, |ui| {
        for n in &objs {
            if ui.selectable_label(state.brush_object == *n, n).clicked() {
                state.brush_object = n.clone();
                state.brush_category.clear();
                state.brush_frame = 0;
            }
        }
    });
    if let Some(obj) = project.objects.iter().find(|o| o.name.eq_ignore_ascii_case(&state.brush_object)) {
        let mut cats: Vec<String> = obj.animations.iter().map(|a| a.name.clone()).collect();
        for c in &obj.costumes {
            if !cats.iter().any(|n| n.eq_ignore_ascii_case(&c.name)) { cats.push(c.name.clone()); }
        }
        if !cats.is_empty() {
            let cur_cat = if state.brush_category.is_empty() {
                "(Predeterminada)".to_string()
            } else {
                state.brush_category.clone()
            };
            ui.horizontal(|ui| {
                ui.label("Cat:");
                egui::ComboBox::from_id_salt("room_asset_cat").selected_text(&cur_cat).width(145.0).show_ui(ui, |ui| {
                    if ui.selectable_label(state.brush_category.is_empty(), "(Predeterminada)").clicked() {
                        state.brush_category.clear();
                        state.brush_frame = 0;
                    }
                    for c in &cats {
                        if ui.selectable_label(state.brush_category == *c, c).clicked() {
                            state.brush_category = c.clone();
                            state.brush_frame = 0;
                        }
                    }
                });
            });
        }
    }
    ui.horizontal(|ui| {
        ui.label("Frame:");
        ui.add(DragValue::new(&mut state.brush_frame).speed(1).range(0..=512));
    });
    ui.horizontal(|ui| {
        ui.label("Esc:");
        ui.add(DragValue::new(&mut state.brush_scale_x).prefix("X ").speed(0.05).range(0.05..=20.0));
        ui.add(DragValue::new(&mut state.brush_scale_y).prefix("Y ").speed(0.05).range(0.05..=20.0));
    });
    ui.horizontal(|ui| {
        ui.label("Rot:");
        ui.add(DragValue::new(&mut state.brush_rotation).speed(1.0).suffix("°"));
        ui.label("α:");
        ui.add(DragValue::new(&mut state.brush_alpha).speed(0.02).range(0.0..=1.0));
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut state.brush_flip_x, "Flip X");
        ui.checkbox(&mut state.brush_flip_y, "Flip Y");
    });
}

pub fn show_instances_palette(ui: &mut Ui, state: &mut RoomEditorState, project: &RustiProject) {
    let objs: Vec<(usize, String, String, usize)> = project
        .objects
        .iter()
        .enumerate()
        .filter(|(_, o)| !o.is_stage)
        .map(|(i, o)| (i, o.name.clone(), o.folder.clone(), o.current_costume.min(o.costumes.len().saturating_sub(1))))
        .collect();
    if objs.is_empty() {
        ui.label(RichText::new("Sin objetos en el proyecto.").small().color(TEXT_DIM));
        return;
    }
    if !state.brush_object.is_empty() && !objs.iter().any(|(_, n, _, _)| n.eq_ignore_ascii_case(&state.brush_object)) {
        state.brush_object = objs[0].1.clone();
    }
    let mut folders: Vec<String> = Vec::new();
    for (_, _, f, _) in &objs {
        let key = if f.trim().is_empty() { "(Raíz)".to_string() } else { f.trim().to_string() };
        if !folders.iter().any(|x| x.eq_ignore_ascii_case(&key)) { folders.push(key); }
    }
    folders.sort();

    ui.horizontal(|ui| {
        ui.label(RichText::new("Objeto a colocar:").small().color(TEXT_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.checkbox(&mut state.allow_overlap, "Superponer")
                .on_hover_text("Permitir apilar objetos encima de otros en la misma capa");
        });
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.brush_search)
                .hint_text("Buscar objeto...")
                .desired_width((ui.available_width() - 48.0).max(80.0)),
        );
        if ui.small_button("Ning.").on_hover_text("Deseleccionar pincel de objeto").clicked() {
            state.brush_object.clear();
        }
    });
    if folders.len() > 1 {
        let cur_f = if state.brush_folder.is_empty() { "Todas las carpetas".to_string() } else { state.brush_folder.clone() };
        egui::ComboBox::from_id_salt("room_inst_folder_filter")
            .selected_text(cur_f)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                if ui.selectable_label(state.brush_folder.is_empty(), "Todas las carpetas").clicked() {
                    state.brush_folder.clear();
                }
                for f in &folders {
                    if ui.selectable_label(state.brush_folder.eq_ignore_ascii_case(f), f).clicked() {
                        state.brush_folder = f.clone();
                    }
                }
            });
    }
    let q = state.brush_search.trim().to_ascii_lowercase();
    let f_filter = state.brush_folder.trim().to_ascii_lowercase();
    let filtered: Vec<_> = objs
        .into_iter()
        .filter(|(_, name, folder, _)| {
            let fkey = if folder.trim().is_empty() { "(raíz)".to_string() } else { folder.trim().to_ascii_lowercase() };
            let match_folder = f_filter.is_empty() || fkey == f_filter;
            let match_q = q.is_empty() || name.to_ascii_lowercase().contains(&q) || fkey.contains(&q);
            match_folder && match_q
        })
        .collect();
    ui.add_space(3.0);
    egui::ScrollArea::vertical().id_salt("room_inst_palette_scroll").max_height(210.0).auto_shrink([false, true]).show(ui, |ui| {
        if filtered.is_empty() {
            ui.label(RichText::new("Sin coincidencias.").small().color(TEXT_DIM));
            return;
        }
        for (oi, name, folder, ci) in filtered {
            let sel = state.brush_object.eq_ignore_ascii_case(&name);
            let (rr, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
            ui.painter().rect(
                rr,
                Rounding::same(4.0),
                if sel { CARD_SEL_BG } else { CARD_BG },
                Stroke::new(1.0_f32, if sel { ACCENT } else { CARD_BORDER }),
            );
            let thumb = egui::Rect::from_min_size(egui::Pos2::new(rr.left() + 4.0, rr.center().y - 12.0), Vec2::splat(24.0));
            if let Some((tex, _)) = state.tex_cache.costume_texture(oi, ci) {
                let sz = tex.size_vec2();
                let fit = crate::sprite_studio_canvas::fit_rect_in_box(thumb, sz.x, sz.y);
                ui.painter().image(tex.id(), fit, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)), Color32::WHITE);
            } else {
                ui.painter().rect_stroke(thumb.shrink(3.0), Rounding::same(2.0), Stroke::new(1.0_f32, TEXT_DIM));
            }
            ui.painter().text(
                egui::Pos2::new(thumb.right() + 7.0, rr.center().y),
                egui::Align2::LEFT_CENTER,
                &name,
                egui::FontId::proportional(11.5),
                if sel { TEXT } else { TEXT_MUTED },
            );
            if !folder.trim().is_empty() {
                ui.painter().text(
                    egui::Pos2::new(rr.right() - 6.0, rr.center().y),
                    egui::Align2::RIGHT_CENTER,
                    crate::sprite_studio_theme::truncate_label(folder.trim(), 10),
                    egui::FontId::monospace(9.0),
                    TEXT_DIM,
                );
            }
            if resp.clicked() {
                state.brush_object = name;
            }
            ui.add_space(2.0);
        }
    });
}

pub fn show_selected_item_card(
    ui: &mut Ui,
    room: &mut RoomDef,
    state: &mut RoomEditorState,
    project: &RustiProject,
    out: &mut RoomInspectorOutcome,
) {
    let Some(ii) = state.selected_item else { return };
    let layer_idx = state.selected_layer;
    let Some(layer_kind) = room.layers.get(layer_idx).map(|l| l.kind.clone()) else { return };
    let objs: Vec<String> = project.objects.iter().filter(|o| !o.is_stage).map(|o| o.name.clone()).collect();
    match layer_kind {
        RoomLayerKind::Instances { ref items } if ii < items.len() => {
            let before = room.clone();
            let mut cur: RoomInstanceDef = items[ii].clone();
            let (mut act_dup, mut act_del, mut changed_obj, mut changed_vis) = (false, false, false, false);
            studio_card(ui, "Instancia seleccionada", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Objeto:");
                    egui::ComboBox::from_id_salt("sel_inst_obj").selected_text(&cur.object).width(145.0).show_ui(ui, |ui| {
                        for n in &objs {
                            if ui.selectable_label(cur.object == *n, n).clicked() {
                                cur.object = n.clone(); changed_obj = true;
                            }
                        }
                    });
                });
                let (mut rx, mut ry) = (cur.x, cur.y);
                let (mut sx, mut sy) = (cur.scale_x.unwrap_or(1.0), cur.scale_y.unwrap_or(1.0));
                let (mut rot, mut vis) = (cur.rotation.unwrap_or(90.0), cur.visible.unwrap_or(true));
                let (r_x, r_y) = ui.horizontal(|ui| {
                    (ui.add(DragValue::new(&mut rx).prefix("X ").speed(1.0)), ui.add(DragValue::new(&mut ry).prefix("Y ").speed(1.0)))
                }).inner;
                if r_x.changed() || r_y.changed() { cur.x = rx; cur.y = ry; }
                let (r_sx, r_sy) = ui.horizontal(|ui| {
                    (ui.add(DragValue::new(&mut sx).prefix("EscX ").speed(0.05).range(0.05..=20.0)), ui.add(DragValue::new(&mut sy).prefix("EscY ").speed(0.05).range(0.05..=20.0)))
                }).inner;
                if r_sx.changed() || r_sy.changed() { cur.scale_x = Some(sx); cur.scale_y = Some(sy); }
                let r_rot = ui.horizontal(|ui| ui.add(DragValue::new(&mut rot).prefix("Dir ").speed(1.0).suffix("°"))).inner;
                if r_rot.changed() { cur.rotation = Some(rot); }
                if ui.checkbox(&mut vis, "Visible").changed() { cur.visible = Some(vis); changed_vis = true; }
                ui.horizontal(|ui| {
                    if studio_tool_btn(ui, Some(StudioIcon::Copy), "Duplicar", 24.0, false, false, true, 90.0, "Ctrl+D").clicked() { act_dup = true; }
                    if studio_tool_btn(ui, Some(StudioIcon::Trash), "Eliminar", 24.0, false, false, true, 90.0, "Supr").clicked() { act_del = true; }
                });
                if let RoomLayerKind::Instances { items } = &mut room.layers[layer_idx].kind { items[ii] = cur; }
                for r in [&r_x, &r_y, &r_sx, &r_sy, &r_rot] { track_drag(r, &before, room, &mut state.pending_before, out); }
            });
            if changed_obj || changed_vis { commit_now(before.clone(), room, out); }
            if act_dup {
                if let RoomLayerKind::Instances { items } = &mut room.layers[layer_idx].kind {
                    let mut copy = items[ii].clone(); copy.x += 16.0; copy.y -= 16.0;
                    items.push(copy); state.selected_item = Some(items.len() - 1);
                }
                commit_now(before, room, out);
            } else if act_del {
                if let RoomLayerKind::Instances { items } = &mut room.layers[layer_idx].kind { items.remove(ii); }
                state.selected_item = None; commit_now(before, room, out);
            }
        }
        RoomLayerKind::Assets { ref items } if ii < items.len() => {
            let before = room.clone();
            let mut cur: RoomAssetStamp = items[ii].clone();
            let (mut act_dup, mut act_del, mut changed_flip) = (false, false, false);
            studio_card(ui, "Estampa seleccionada", |ui| {
                ui.label(RichText::new(format!("Objeto: {}", cur.object)).small().color(TEXT_MUTED));
                let (r_x, r_y) = ui.horizontal(|ui| {
                    (ui.add(DragValue::new(&mut cur.x).prefix("X ").speed(1.0)), ui.add(DragValue::new(&mut cur.y).prefix("Y ").speed(1.0)))
                }).inner;
                let (r_sx, r_sy) = ui.horizontal(|ui| {
                    (ui.add(DragValue::new(&mut cur.scale_x).prefix("EscX ").speed(0.05).range(0.05..=20.0)), ui.add(DragValue::new(&mut cur.scale_y).prefix("EscY ").speed(0.05).range(0.05..=20.0)))
                }).inner;
                let (r_rot, r_a) = ui.horizontal(|ui| {
                    (ui.add(DragValue::new(&mut cur.rotation).prefix("Rot ").speed(1.0).suffix("°")), ui.add(DragValue::new(&mut cur.alpha).prefix("α ").speed(0.02).range(0.0..=1.0)))
                }).inner;
                let mut fr = cur.frame.unwrap_or(0);
                let r_fr = ui.horizontal(|ui| ui.add(DragValue::new(&mut fr).prefix("Frame ").speed(1).range(0..=512))).inner;
                if r_fr.changed() { cur.frame = Some(fr); }
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut cur.flip_x, "Flip X").changed() || ui.checkbox(&mut cur.flip_y, "Flip Y").changed() { changed_flip = true; }
                });
                ui.horizontal(|ui| {
                    if studio_tool_btn(ui, Some(StudioIcon::Copy), "Duplicar", 24.0, false, false, true, 90.0, "Ctrl+D").clicked() { act_dup = true; }
                    if studio_tool_btn(ui, Some(StudioIcon::Trash), "Eliminar", 24.0, false, false, true, 90.0, "Supr").clicked() { act_del = true; }
                });
                if let RoomLayerKind::Assets { items } = &mut room.layers[layer_idx].kind { items[ii] = cur; }
                for r in [&r_x, &r_y, &r_sx, &r_sy, &r_rot, &r_a, &r_fr] { track_drag(r, &before, room, &mut state.pending_before, out); }
            });
            if changed_flip { commit_now(before.clone(), room, out); }
            if act_dup {
                if let RoomLayerKind::Assets { items } = &mut room.layers[layer_idx].kind {
                    let mut copy = items[ii].clone(); copy.x += 16.0; copy.y -= 16.0;
                    items.push(copy); state.selected_item = Some(items.len() - 1);
                }
                commit_now(before, room, out);
            } else if act_del {
                if let RoomLayerKind::Assets { items } = &mut room.layers[layer_idx].kind { items.remove(ii); }
                state.selected_item = None; commit_now(before, room, out);
            }
        }
        _ => {}
    }
}

