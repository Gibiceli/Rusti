use crate::editor_icons::StudioIcon;
use crate::sprite_studio::SpriteStudioState;
use crate::sprite_studio_hitbox::HitboxScreenOutcome;
use crate::sprite_studio_theme::{
    studio_card_with_action, studio_icon_btn, studio_tool_btn, CARD_BORDER, PILL_BG, TEXT,
    TEXT_MUTED,
};
use eframe::egui::{self, RichText, Rounding, Stroke, Ui};
use rusti_player::rml::{RmlSensor, RmlSensorShape, RmlSprite};

#[allow(clippy::too_many_arguments)]
pub(crate) fn edit_grid_2x2(
    ui: &mut Ui, id: &str, l1: &str, v1: &mut f32, l2: &str, v2: &mut f32, l3: &str, v3: &mut f32, l4: &str, v4: &mut f32,
    st: &mut SpriteStudioState, obj_name: &str, rml: &RmlSprite, out: &mut HitboxScreenOutcome,
) {
    egui::Grid::new(id).num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
        edit_row(ui, l1, v1, l2, v2, 1.0..=4096.0, st, obj_name, rml, out);
        edit_row(ui, l3, v3, l4, v4, -4096.0..=4096.0, st, obj_name, rml, out);
    });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn edit_circle_grid(
    ui: &mut Ui, id: &str, lr: &str, r: &mut f32, lx: &str, ox: &mut f32, ly: &str, oy: &mut f32,
    st: &mut SpriteStudioState, obj_name: &str, rml: &RmlSprite, out: &mut HitboxScreenOutcome,
) {
    egui::Grid::new(id).num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
        ui.label(RichText::new(lr).small().color(TEXT_MUTED));
        let dr = ui.add(egui::DragValue::new(r).range(1.0..=4096.0).speed(0.5));
        if dr.drag_started() || dr.gained_focus() { st.capture_pending(obj_name, rml); }
        if dr.changed() { st.capture_pending(obj_name, rml); out.changed = true; }
        if dr.drag_stopped() || dr.lost_focus() { out.commit = true; }
        ui.label(""); ui.label(""); ui.end_row();
        edit_row(ui, lx, ox, ly, oy, -4096.0..=4096.0, st, obj_name, rml, out);
    });
}

#[allow(clippy::too_many_arguments)]
fn edit_row(
    ui: &mut Ui, l1: &str, v1: &mut f32, l2: &str, v2: &mut f32, range: std::ops::RangeInclusive<f32>,
    st: &mut SpriteStudioState, obj_name: &str, rml: &RmlSprite, out: &mut HitboxScreenOutcome,
) {
    ui.label(RichText::new(l1).small().color(TEXT_MUTED));
    let d1 = ui.add(egui::DragValue::new(v1).range(range.clone()).speed(0.5));
    ui.label(RichText::new(l2).small().color(TEXT_MUTED));
    let d2 = ui.add(egui::DragValue::new(v2).range(range).speed(0.5));
    if d1.drag_started() || d2.drag_started() || d1.gained_focus() || d2.gained_focus() { st.capture_pending(obj_name, rml); }
    if d1.changed() || d2.changed() { st.capture_pending(obj_name, rml); out.changed = true; }
    if d1.drag_stopped() || d2.drag_stopped() || d1.lost_focus() || d2.lost_focus() { out.commit = true; }
    ui.end_row();
}

pub(crate) fn show_sensors_card(
    ui: &mut Ui,
    st: &mut SpriteStudioState,
    obj_name: &str,
    rml: &RmlSprite,
    sensors: &mut Vec<RmlSensor>,
    out: &mut HitboxScreenOutcome,
) {
    let mut add_zone = false;
    studio_card_with_action(ui, "Zonas sensor (ej. espada)", |ui| {
        if studio_tool_btn(ui, Some(StudioIcon::Plus), "Zona", 20.0, false, true, true, 54.0, "Añadir zona sensor").clicked() { add_zone = true; }
    }, |ui| {
        if sensors.is_empty() { ui.label(RichText::new("Sin zonas sensor").small().color(TEXT_MUTED)); }
        for (i, s) in sensors.iter().enumerate() {
            let sel = st.selected_sensor == Some(i);
            if ui.selectable_label(sel, RichText::new(&s.name).size(11.5).color(if sel { TEXT } else { TEXT_MUTED })).clicked() { st.selected_sensor = Some(i); }
        }
        let Some(si) = st.selected_sensor.filter(|&i| i < sensors.len()) else { return };
        let mut del = false;
        let mut dup = false;
        ui.add_space(6.0);
        egui::Frame::none().fill(PILL_BG).stroke(Stroke::new(1.0_f32, CARD_BORDER)).rounding(Rounding::same(5.0)).inner_margin(8.0).show(ui, |ui| {
            let s = &mut sensors[si];
            ui.horizontal(|ui| {
                ui.label(RichText::new("Nombre").small().color(TEXT_MUTED));
                let te = ui.add(egui::TextEdit::singleline(&mut s.name).desired_width((ui.available_width() - 52.0).max(52.0)));
                if te.gained_focus() { st.capture_pending(obj_name, rml); }
                if te.changed() { st.capture_pending(obj_name, rml); out.changed = true; }
                if te.lost_focus() { out.commit = true; }
                if studio_icon_btn(ui, StudioIcon::Copy, 22.0, false, false, true, "Duplicar zona").clicked() { dup = true; }
                if studio_icon_btn(ui, StudioIcon::Trash, 22.0, false, true, true, "Eliminar zona").clicked() { del = true; }
            });
            ui.add_space(4.0);
            let is_c = matches!(s.shape, RmlSensorShape::Circle { .. });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if studio_tool_btn(ui, None, "Rect", 20.0, !is_c, false, true, 56.0, "").clicked() && is_c {
                    out.before_rml = Some(rml.clone());
                    if let RmlSensorShape::Circle { r, ox, oy } = s.shape { s.shape = RmlSensorShape::Rect { w: r * 2.0, h: r * 2.0, ox, oy }; }
                    out.changed = true; out.commit = true;
                }
                if studio_tool_btn(ui, None, "Círculo", 20.0, is_c, false, true, 56.0, "").clicked() && !is_c {
                    out.before_rml = Some(rml.clone());
                    if let RmlSensorShape::Rect { w, h, ox, oy } = s.shape { s.shape = RmlSensorShape::Circle { r: w.min(h) * 0.5, ox, oy }; }
                    out.changed = true; out.commit = true;
                }
            });
            ui.add_space(4.0);
            match &mut s.shape {
                RmlSensorShape::Rect { w, h, ox, oy } => edit_grid_2x2(ui, "rml_sn_r", "W", w, "H", h, "OX", ox, "OY", oy, st, obj_name, rml, out),
                RmlSensorShape::Circle { r, ox, oy } => edit_circle_grid(ui, "rml_sn_c", "R", r, "OX", ox, "OY", oy, st, obj_name, rml, out),
            }
            if ui.checkbox(&mut s.enabled, "Activa al iniciar").changed() || ui.checkbox(&mut s.trigger, "Trigger").changed() { out.before_rml = Some(rml.clone()); out.changed = true; out.commit = true; }
        });
        if dup {
            out.before_rml = Some(rml.clone());
            let mut copy = sensors[si].clone();
            copy.name = format!("{}_copia", copy.name);
            sensors.insert(si + 1, copy);
            st.selected_sensor = Some(si + 1);
            out.changed = true; out.commit = true; out.status = Some("Zona sensor duplicada".into());
        } else if del {
            out.before_rml = Some(rml.clone()); sensors.remove(si);
            st.selected_sensor = if sensors.is_empty() { None } else { Some(si.min(sensors.len() - 1)) };
            out.changed = true; out.commit = true; out.status = Some("Zona sensor eliminada".into());
        }
    });
    if add_zone {
        out.before_rml = Some(rml.clone());
        sensors.push(RmlSensor { name: format!("zona_{}", sensors.len() + 1), shape: RmlSensorShape::Rect { w: 32.0, h: 24.0, ox: 20.0, oy: 0.0 }, enabled: true, trigger: true });
        st.selected_sensor = Some(sensors.len() - 1); out.changed = true; out.commit = true; out.status = Some("Zona sensor añadida".into());
    }
}

