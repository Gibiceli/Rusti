//! Right-side inspector panels (Style, Selected Shape, Layers) and path helpers for `SvgDrawState`.

use crate::editor_icons::StudioIcon;
use crate::img_editor_svg::SvgDrawState;
use crate::sprite_studio_theme::{
    studio_card, studio_card_with_action, studio_icon_btn, studio_tool_btn, ACCENT, CARD_BG,
    CARD_BORDER, CARD_SEL_BG, TEXT, TEXT_DIM, TEXT_MUTED,
};
use eframe::egui::{self, color_picker::Alpha, Color32, RichText, Rounding, Stroke, Ui};
use rusti_core::svg_doc::{PathCmd, Rgba8};
use rusti_core::svg_ops::{
    add_layer, delete_layer, delete_shape, duplicate_shape, move_shape_order, reorder_layer,
};

pub(crate) fn pts_to_path_cmds(pts: &[(f32, f32)]) -> Vec<PathCmd> {
    pts.iter()
        .enumerate()
        .map(|(i, &(x, y))| if i == 0 { PathCmd::MoveTo(x, y) } else { PathCmd::LineTo(x, y) })
        .collect()
}

pub(crate) fn show_style_card(st: &mut SvgDrawState, ui: &mut Ui) -> bool {
    let mut modified = false;
    let sel = st.selected;
    let mut cur_style = sel
        .and_then(|(li, si)| st.doc.layers.get(li)?.shapes.get(si))
        .map(|s| s.style)
        .unwrap_or(st.default_style);
    let (mut instant_commit, mut drag_changed, mut drag_done) = (false, false, false);
    studio_card(ui, if sel.is_some() { "Estilo (selección)" } else { "Estilo (por defecto)" }, |ui| {
        let mut has_fill = cur_style.fill.is_some();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut has_fill, "Relleno").changed() {
                cur_style.fill = has_fill.then_some(cur_style.fill.unwrap_or(Rgba8::new(59, 130, 246, 255)));
                instant_commit = true;
            }
            if let Some(c) = cur_style.fill.as_mut() {
                let mut c32 = Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a);
                if egui::color_picker::color_edit_button_srgba(ui, &mut c32, Alpha::BlendOrAdditive).changed() {
                    *c = Rgba8::new(c32.r(), c32.g(), c32.b(), c32.a());
                    instant_commit = true;
                }
            }
        });
        let mut has_stroke = cur_style.stroke.is_some();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut has_stroke, "Borde").changed() {
                cur_style.stroke = has_stroke.then_some(cur_style.stroke.unwrap_or(Rgba8::BLACK));
                instant_commit = true;
            }
            if let Some(c) = cur_style.stroke.as_mut() {
                let mut c32 = Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a);
                if egui::color_picker::color_edit_button_srgba(ui, &mut c32, Alpha::BlendOrAdditive).changed() {
                    *c = Rgba8::new(c32.r(), c32.g(), c32.b(), c32.a());
                    instant_commit = true;
                }
            }
        });
        let sl_w = ui.add(egui::Slider::new(&mut cur_style.stroke_width, 0.0..=32.0).text("Grosor"));
        let mut op_pct = cur_style.opacity * 100.0;
        let sl_o = ui.add(egui::Slider::new(&mut op_pct, 0.0..=100.0).suffix("%").text("Opacidad"));
        cur_style.opacity = (op_pct / 100.0).clamp(0.0, 1.0);
        if sl_w.drag_started() || sl_o.drag_started() { st.capture_pending(); }
        if sl_w.changed() || sl_o.changed() { st.capture_pending(); drag_changed = true; }
        if sl_w.drag_stopped() || sl_o.drag_stopped() { drag_done = true; }
    });
    if instant_commit || drag_changed {
        if let Some((li, si)) = sel {
            let before = if instant_commit { Some(st.doc.clone()) } else { None };
            if let Some(s) = st.doc.layers.get_mut(li).and_then(|l| l.shapes.get_mut(si)) {
                s.style = cur_style;
                modified = true;
                if let Some(b) = before { st.history.push_if_changed(b); }
            }
        } else {
            st.default_style = cur_style;
        }
    }
    if drag_done && st.commit_pending() {
        modified = true;
    }
    modified
}

pub(crate) fn show_selected_shape_card(st: &mut SvgDrawState, ui: &mut Ui) -> bool {
    let Some((li, si)) = st.selected else { return false };
    let Some(tf_init) = st.doc.layers.get(li).and_then(|l| l.shapes.get(si)).map(|s| s.transform) else { return false };
    let shape_count = st.doc.layers[li].shapes.len();
    let (mut modified, mut tf, mut changed, mut done, mut op) = (false, tf_init, false, false, 0i8);
    studio_card(ui, "Forma seleccionada", |ui| {
        egui::Grid::new("svg_tf_grid").num_columns(4).spacing([4.0, 4.0]).show(ui, |ui| {
            for (lbl, v) in [("Tx", &mut tf.tx), ("Ty", &mut tf.ty)] {
                ui.label(RichText::new(lbl).small().color(TEXT_MUTED));
                let d = ui.add(egui::DragValue::new(v).speed(0.5).range(-4096.0..=4096.0));
                if d.drag_started() || d.gained_focus() { st.capture_pending(); }
                if d.changed() { changed = true; }
                if d.drag_stopped() || d.lost_focus() { done = true; }
            }
            ui.end_row();
            for (lbl, v) in [("Sx", &mut tf.sx), ("Sy", &mut tf.sy)] {
                ui.label(RichText::new(lbl).small().color(TEXT_MUTED));
                let d = ui.add(egui::DragValue::new(v).speed(0.05).range(-50.0..=50.0));
                if d.drag_started() || d.gained_focus() { st.capture_pending(); }
                if d.changed() { changed = true; }
                if d.drag_stopped() || d.lost_focus() { done = true; }
            }
            ui.end_row();
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Rotación").small().color(TEXT_MUTED));
            let d = ui.add(egui::DragValue::new(&mut tf.rot_deg).speed(1.0).range(-360.0..=360.0).suffix("°"));
            if d.drag_started() || d.gained_focus() { st.capture_pending(); }
            if d.changed() { changed = true; }
            if d.drag_stopped() || d.lost_focus() { done = true; }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if studio_tool_btn(ui, Some(StudioIcon::ArrowUp), "Subir", 22.0, false, false, si + 1 < shape_count, 56.0, "Subir orden").clicked() { op = 1; }
            if studio_tool_btn(ui, Some(StudioIcon::ArrowDown), "Bajar", 22.0, false, false, si > 0, 56.0, "Bajar orden").clicked() { op = -1; }
            if studio_icon_btn(ui, StudioIcon::Copy, 22.0, false, false, true, "Duplicar").clicked() { op = 2; }
            if studio_icon_btn(ui, StudioIcon::Trash, 22.0, false, true, true, "Eliminar (Supr)").clicked() { op = 3; }
        });
    });
    if changed {
        st.capture_pending();
        if let Some(s) = st.doc.layers.get_mut(li).and_then(|l| l.shapes.get_mut(si)) {
            s.transform = tf;
            modified = true;
        }
    }
    if done && st.commit_pending() { modified = true; }
    if op != 0 {
        let before = st.doc.clone();
        match op {
            1 => if let Some(ni) = move_shape_order(&mut st.doc, li, si, si + 1) { st.selected = Some((li, ni)); modified = true; },
            -1 => if let Some(ni) = move_shape_order(&mut st.doc, li, si, si - 1) { st.selected = Some((li, ni)); modified = true; },
            2 => if duplicate_shape(&mut st.doc, li, si, 6.0, 6.0).is_some() { st.selected = Some((li, si + 1)); modified = true; },
            3 => if delete_shape(&mut st.doc, li, si).is_some() { st.selected = None; modified = true; },
            _ => {}
        }
        if modified { st.history.push_if_changed(before); }
    }
    modified
}

pub(crate) fn show_layers_card(st: &mut SvgDrawState, ui: &mut Ui) -> bool {
    let mut modified = false;
    let mut add_layer_req = false;
    let mut act: Option<(u8, usize)> = None;
    let len = st.doc.layers.len();
    studio_card_with_action(ui, "Capas", |ui| {
        if studio_tool_btn(ui, Some(StudioIcon::Plus), "Capa", 20.0, false, true, true, 54.0, "Añadir capa").clicked() {
            add_layer_req = true;
        }
    }, |ui| {
        for li in (0..len).rev() {
            let l = &st.doc.layers[li];
            let active = li == st.active_layer;
            egui::Frame::none()
                .fill(if active { CARD_SEL_BG } else { CARD_BG })
                .stroke(Stroke::new(1.0_f32, if active { ACCENT } else { CARD_BORDER }))
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::symmetric(5.0, 3.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if ui.add(egui::SelectableLabel::new(active, RichText::new(&l.name).size(11.0).color(if active { TEXT } else { TEXT_MUTED }))).clicked() {
                            st.active_layer = li;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if studio_icon_btn(ui, StudioIcon::Trash, 18.0, false, true, len > 1, "Eliminar capa").clicked() { act = Some((5, li)); }
                            if studio_icon_btn(ui, StudioIcon::ArrowDown, 18.0, false, false, li > 0, "Bajar capa").clicked() { act = Some((4, li)); }
                            if studio_icon_btn(ui, StudioIcon::ArrowUp, 18.0, false, false, li + 1 < len, "Subir capa").clicked() { act = Some((3, li)); }
                            if studio_icon_btn(ui, StudioIcon::Lock, 18.0, l.locked, false, true, "Bloquear").clicked() { act = Some((2, li)); }
                            if studio_icon_btn(ui, if l.visible { StudioIcon::Eye } else { StudioIcon::EyeOff }, 18.0, l.visible, false, true, "Visibilidad").clicked() { act = Some((1, li)); }
                        });
                    });
                });
            ui.add_space(3.0);
        }
        if st.doc.layers.get(st.active_layer).is_some_and(|l| l.locked || !l.visible) {
            ui.label(RichText::new("La capa activa está oculta o bloqueada.").small().color(TEXT_DIM));
        }
    });
    if add_layer_req && act.is_none() { act = Some((0, 0)); }
    if let Some((code, li)) = act {
        let before = st.doc.clone();
        match code {
            0 => { let n = st.doc.layers.len() + 1; st.active_layer = add_layer(&mut st.doc, format!("Capa {}", n)); modified = true; }
            1 => if let Some(l) = st.doc.layers.get_mut(li) { l.visible = !l.visible; modified = true; },
            2 => if let Some(l) = st.doc.layers.get_mut(li) { l.locked = !l.locked; modified = true; },
            3 => if let Some(ni) = reorder_layer(&mut st.doc, li, li + 1) { st.active_layer = ni; st.selected = None; modified = true; },
            4 => if li > 0 { if let Some(ni) = reorder_layer(&mut st.doc, li, li - 1) { st.active_layer = ni; st.selected = None; modified = true; } },
            5 => if delete_layer(&mut st.doc, li).is_some() { st.selected = None; st.sanitize_selection(); modified = true; },
            _ => {}
        }
        if modified { st.history.push_if_changed(before); }
    }
    modified
}

