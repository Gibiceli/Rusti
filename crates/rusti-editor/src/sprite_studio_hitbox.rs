use crate::editor_icons::StudioIcon;
use crate::sprite_rml_io::{apply_hitbox_to_all_categories, fit_hitbox_to_frame, resolve_frame_and_pivot, round_half};
use crate::sprite_studio::SpriteStudioState;
use crate::sprite_studio_canvas::{
    box_handle_positions, draw_canvas_hint, draw_dark_checkerboard, draw_grid, draw_info_pill,
    draw_pivot_cross, draw_rml_hitbox, draw_rml_sensor, snap_offset, SpriteStudioCanvas,
};
use crate::sprite_studio_hitbox_sensors::{edit_circle_grid, edit_grid_2x2, show_sensors_card};
use crate::sprite_studio_theme::{
    canvas_frame, category_list_panel, draw_v_sep, side_panel_frame, studio_badge, studio_card,
    studio_toggle_pill, studio_tool_btn, top_bar_frame,
    zoom_control_pill, CategoryPanelAction, ACCENT, ACCENT_TEXT, LEFT_CATS_W, PILL_BG,
    RIGHT_PROPS_W, TEXT, TEXT_MUTED, TOP_BAR_H,
};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Layout, PointerButton, Pos2, Rect, RichText,
    Rounding, Sense, Stroke, TextureHandle, Ui, Vec2,
};
use rusti_player::project::SpriteDef;
use rusti_player::rml::{RmlCategory, RmlHitbox, RmlSensor, RmlSensorShape, RmlSprite};
use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub enum HitboxDrag {
    MovePrimary { start_ox: f32, start_oy: f32, start_ptr: Pos2 },
    ResizePrimaryBox { dx: i8, dy: i8, l: f32, r: f32, b: f32, t: f32 },
    ResizePrimaryCircle,
    MoveSensor { idx: usize, start_ox: f32, start_oy: f32, start_ptr: Pos2 },
    ResizeSensorBox { idx: usize, dx: i8, dy: i8, l: f32, r: f32, b: f32, t: f32 },
    ResizeSensorCircle { idx: usize },
}

#[derive(Default)]
pub struct HitboxScreenOutcome {
    pub back_to_main: bool, pub changed: bool, pub commit: bool,
    pub before_rml: Option<RmlSprite>, pub status: Option<String>,
}
const HANDLE_DIRS: [(i8, i8); 8] = [(-1, 1), (0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0)];
fn resize_edges(mut l: f32, mut r: f32, mut b: f32, mut t: f32, dx: i8, dy: i8, wp: Pos2) -> (f32, f32, f32, f32) {
    let (lx, ly) = (round_half(wp.x), round_half(wp.y));
    if dx < 0 { l = lx.min(r - 4.0); } if dx > 0 { r = lx.max(l + 4.0); }
    if dy > 0 { t = ly.max(b + 4.0); } if dy < 0 { b = ly.min(t - 4.0); }
    ((r - l).max(4.0), (t - b).max(4.0), (l + r) * 0.5, (b + t) * 0.5)
}

pub fn show_hitbox_screen<'a, F>(
    ui: &mut Ui, st: &mut SpriteStudioState, work_dir: &Path, obj: &mut SpriteDef,
    _node_name: &str, show_scene: &mut bool, tex_lookup: F,
) -> HitboxScreenOutcome
where F: Fn(&str) -> Option<&'a TextureHandle> {
    let mut out = HitboxScreenOutcome::default();
    let Some(rml) = obj.rml_sprite.clone() else { return out };
    let mut edited = rml.clone();
    let active_cat = edited.categories.get(st.selected_cat).cloned();
    let frame_rel = active_cat.as_ref().and_then(|c| c.frames.first()).cloned();
    let tex = frame_rel.as_deref().and_then(|r| tex_lookup(r));
    let frame_full_path = frame_rel.as_deref().and_then(|rel| {
        let obj_dir = crate::object_io::find_object_dir(&work_dir.join("objects"), &obj.name)?;
        Some(obj_dir.join(rel.replace('\\', "/")))
    });
    let tsz = tex.map(|t| { let v = t.size_vec2(); (v.x, v.y) });
    let (fw, fh, px, py) = active_cat.as_ref().map(|c| resolve_frame_and_pivot(work_dir, obj, c, 0, tsz)).unwrap_or((64.0, 64.0, 32.0, 32.0));
    if !ui.ctx().wants_keyboard_input() {
        ui.input(|i| if !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.alt {
            if i.key_pressed(egui::Key::G) { st.canvas.show_grid = !st.canvas.show_grid; }
            else if i.key_pressed(egui::Key::S) { st.canvas.snap_enabled = !st.canvas.snap_enabled; }
        });
    }
    if let Some((dx, dy)) = crate::hitbox_presets::read_nudge_delta(ui.ctx()) {
        if let Some(cat) = edited.categories.get_mut(st.selected_cat) {
            out.before_rml = Some(rml.clone());
            if let Some(si) = st.selected_sensor.filter(|&i| i < cat.sensors.len()) {
                match &mut cat.sensors[si].shape {
                    RmlSensorShape::Rect { ox, oy, .. } | RmlSensorShape::Circle { ox, oy, .. } => { *ox = round_half(*ox + dx); *oy = round_half(*oy + dy); }
                }
            } else {
                match &mut cat.hitbox {
                    RmlHitbox::Rect { ox, oy, .. } | RmlHitbox::Circle { ox, oy, .. } => { *ox = round_half(*ox + dx); *oy = round_half(*oy + dy); }
                    RmlHitbox::None => {}
                }
            }
            out.changed = true; out.commit = true;
        }
    }

    egui::TopBottomPanel::top("rml_hb_top").exact_height(TOP_BAR_H).frame(top_bar_frame()).show_inside(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if studio_tool_btn(ui, Some(StudioIcon::Back), "Volver", 24.0, false, false, true, 0.0, "Regresar a la Vista previa").clicked() { out.back_to_main = true; }
            draw_v_sep(ui);
            ui.label(RichText::new("Hitbox").strong().size(12.5).color(TEXT));
            if let Some(c) = active_cat.as_ref() { studio_badge(ui, &c.name, ACCENT_TEXT, PILL_BG); }
            studio_badge(ui, &format!("{:.0}×{:.0} px", fw, fh), TEXT_MUTED, PILL_BG);
            if studio_toggle_pill(ui, StudioIcon::Grid, "Rejilla", st.canvas.show_grid, ACCENT, "Mostrar rejilla (G)").clicked() { st.canvas.show_grid = !st.canvas.show_grid; }
            if studio_toggle_pill(ui, StudioIcon::Magnet, "Imán", st.canvas.snap_enabled, crate::sprite_studio_theme::TEAL, "Ajustar al pivote/ejes (S)").clicked() { st.canvas.snap_enabled = !st.canvas.snap_enabled; }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if studio_toggle_pill(ui, StudioIcon::PanelRight, "Escena", *show_scene, ACCENT, "Mostrar u ocultar panel Vista previa e Inspector").clicked() { *show_scene = !*show_scene; }
                zoom_control_pill(ui, &mut st.canvas.zoom, &mut st.canvas.fit_requested);
            });
        });
    });

    egui::SidePanel::left("rml_hb_cats").resizable(false).exact_width(LEFT_CATS_W).frame(side_panel_frame()).show_inside(ui, |ui| {
        let mut dummy = String::new();
        if let Some(CategoryPanelAction::Select(ci)) = category_list_panel(ui, "rml_hb_cats_scroll", &edited.categories, st.selected_cat, false, None, &mut dummy, &tex_lookup) {
            st.selected_cat = ci; st.selected_sensor = None; st.hitbox_drag = None; st.canvas.request_fit();
        }
    });

    egui::SidePanel::right("rml_hb_props").resizable(false).exact_width(RIGHT_PROPS_W).frame(side_panel_frame()).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("rml_hb_props_scroll").auto_shrink([false, false]).show(ui, |ui| {
            show_hitbox_cards(ui, st, &obj.name, &rml, &mut edited, fw, fh, px, py, frame_full_path.as_deref(), &mut out);
        });
    });

    egui::CentralPanel::default().frame(canvas_frame()).show_inside(ui, |ui| {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        draw_dark_checkerboard(&painter, rect);
        if let Some(cat) = edited.categories.get_mut(st.selected_cat) {
            st.canvas.apply_fit_if_needed(rect, fw, fh);
            let pan_used = st.canvas.handle_zoom_pan(ui, rect, &resp);
            let sr = st.canvas.sprite_rect(rect, fw, fh);
            let piv = st.canvas.pivot_screen_pos(sr, px, py);
            if let Some(t) = tex { painter.image(t.id(), sr, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE); }
            if st.canvas.show_grid { draw_grid(&painter, sr, fw, fh, st.canvas.grid_step.min(fw.min(fh).max(1.0)).max(1.0), st.canvas.zoom); }
            painter.rect_stroke(sr, Rounding::ZERO, Stroke::new(1.0_f32, Color32::from_white_alpha(42)));
            if !pan_used { interact_canvas_shapes(ui, st, &rml, &obj.name, cat, &resp, piv, &mut out); }
            for (si, s) in cat.sensors.iter().enumerate() { draw_rml_sensor(&painter, piv, s, st.canvas.zoom, st.selected_sensor == Some(si)); }
            draw_rml_hitbox(&painter, piv, &cat.hitbox, st.canvas.zoom, true);
            draw_pivot_cross(&painter, piv, true, Some((px, py)));
            draw_info_pill(&painter, rect, &format!("{} · {:.0}×{:.0} px · Piv ({:.0},{:.0})", cat.name, fw, fh, px, py));
            draw_canvas_hint(&painter, rect, "Arrastra · Flechas: mover 1px (Shift 4px, Alt 0.5px) · Rueda: zoom hasta 3200% · G Rejilla");
        } else {
            painter.text(rect.center(), Align2::CENTER_CENTER, "Crea una categoría en Editar primero", FontId::proportional(13.0), TEXT_MUTED);
        }
        SpriteStudioCanvas::draw_border(&painter, rect);
    });

    if out.changed { obj.rml_sprite = Some(edited); }
    out
}

#[allow(clippy::too_many_arguments)]
fn show_hitbox_cards(
    ui: &mut Ui, st: &mut SpriteStudioState, obj_name: &str, rml: &RmlSprite,
    edited: &mut RmlSprite, fw: f32, fh: f32, px: f32, py: f32,
    frame_full_path: Option<&Path>, out: &mut HitboxScreenOutcome,
) {
    let Some(cat) = edited.categories.get_mut(st.selected_cat) else {
        studio_card(ui, "Hitbox principal", |ui| { ui.label(RichText::new("Sin categoría").small().color(TEXT_MUTED)); });
        return;
    };
    let mut apply_all_hb: Option<RmlHitbox> = None;
    studio_card(ui, "Hitbox principal", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (is_n, is_r, is_c) = (matches!(cat.hitbox, RmlHitbox::None), matches!(cat.hitbox, RmlHitbox::Rect { .. }), matches!(cat.hitbox, RmlHitbox::Circle { .. }));
            if studio_tool_btn(ui, None, "Ninguna", 22.0, is_n, false, true, 64.0, "").clicked() && !is_n { out.before_rml = Some(rml.clone()); cat.hitbox = RmlHitbox::None; out.changed = true; out.commit = true; }
            if studio_tool_btn(ui, None, "Rectángulo", 22.0, is_r, false, true, 76.0, "").clicked() && !is_r { out.before_rml = Some(rml.clone()); cat.hitbox = fit_hitbox_to_frame(fw, fh, px, py, &RmlHitbox::Rect { w: fw, h: fh, ox: 0.0, oy: 0.0, trigger: false, debug: false }); out.changed = true; out.commit = true; }
            if studio_tool_btn(ui, None, "Círculo", 22.0, is_c, false, true, 58.0, "").clicked() && !is_c { out.before_rml = Some(rml.clone()); cat.hitbox = fit_hitbox_to_frame(fw, fh, px, py, &RmlHitbox::Circle { r: fw.min(fh) * 0.5, ox: 0.0, oy: 0.0, trigger: false, debug: false }); out.changed = true; out.commit = true; }
        });
        match &mut cat.hitbox {
            RmlHitbox::None => {}
            RmlHitbox::Rect { w, h, ox, oy, trigger, debug } => {
                ui.add_space(6.0);
                edit_grid_2x2(ui, "rml_hb_rect_g", "Ancho", w, "Alto", h, "Off X", ox, "Off Y", oy, st, obj_name, rml, out);
                ui.add_space(4.0);
                if ui.checkbox(trigger, "Sensor / Trigger").changed() || ui.checkbox(debug, "Mostrar en debug").changed() { out.before_rml = Some(rml.clone()); out.changed = true; out.commit = true; }
            }
            RmlHitbox::Circle { r, ox, oy, trigger, debug } => {
                ui.add_space(6.0);
                edit_circle_grid(ui, "rml_hb_circ_g", "Radio", r, "Off X", ox, "Off Y", oy, st, obj_name, rml, out);
                ui.add_space(4.0);
                if ui.checkbox(trigger, "Sensor / Trigger").changed() || ui.checkbox(debug, "Mostrar en debug").changed() { out.before_rml = Some(rml.clone()); out.changed = true; out.commit = true; }
            }
        }
        ui.add_space(6.0);
        if let Some(p) = crate::hitbox_presets::show_preset_buttons(ui) {
            out.before_rml = Some(rml.clone());
            let r = crate::hitbox_presets::preset_rect(p, fw, fh, px, py);
            cat.hitbox = crate::hitbox_presets::apply_rect_to_rml_hitbox(&cat.hitbox, r);
            out.changed = true; out.commit = true;
            out.status = Some("Preset de hitbox aplicado".into());
        }
        ui.add_space(6.0);
        if studio_tool_btn(ui, Some(StudioIcon::Fit), "Ajustar a píxeles visibles", 24.0, false, false, frame_full_path.is_some(), ui.available_width(), "Recorta automáticamente a los píxeles no transparentes").clicked() {
            if let Some(fp) = frame_full_path {
                if let Some(r) = crate::hitbox_presets::fit_rect_to_opaque_pixels(fp, fw, fh, px, py) {
                    out.before_rml = Some(rml.clone());
                    cat.hitbox = crate::hitbox_presets::apply_rect_to_rml_hitbox(&cat.hitbox, r);
                    out.changed = true; out.commit = true; out.status = Some("Hitbox ajustada a píxeles visibles".into());
                } else { out.status = Some("La imagen está vacía o totalmente transparente".into()); }
            }
        }
        ui.add_space(4.0);
        if studio_tool_btn(ui, None, "Aplicar a todas las categorías", 26.0, false, true, true, ui.available_width(), "Copia posición, forma y tamaño a todas las categorías").clicked() { apply_all_hb = Some(cat.hitbox.clone()); }
        ui.add_space(3.0);
        ui.label(RichText::new("La hitbox se escala y voltea junto al sprite desde el pivote.").small().weak());
    });
    if let Some(hb) = apply_all_hb {
        out.before_rml = Some(rml.clone()); apply_hitbox_to_all_categories(edited, &hb);
        out.changed = true; out.commit = true; out.status = Some("Hitbox aplicada a todas las categorías".into());
    }
    show_sensors_card(ui, st, obj_name, rml, &mut edited.categories[st.selected_cat].sensors, out);
}

#[allow(clippy::too_many_arguments)]
fn interact_canvas_shapes(ui: &Ui, st: &mut SpriteStudioState, rml: &RmlSprite, obj_name: &str, cat: &mut RmlCategory, resp: &egui::Response, piv: Pos2, out: &mut HitboxScreenOutcome) {
    let z = st.canvas.zoom;
    let ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
    if resp.drag_started_by(PointerButton::Primary) {
        if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(ptr) {
            if let Some(d) = pick_hitbox_drag(piv, z, cat, st.selected_sensor, p) { st.capture_pending(obj_name, rml); st.hitbox_drag = Some(d); }
        }
    }
    let Some(drag) = st.hitbox_drag else { return };
    if !ui.input(|i| i.pointer.primary_down()) { st.hitbox_drag = None; out.commit = true; out.status = Some("Hitbox actualizada".into()); return; }
    let Some(p) = ptr else { return };
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    let sn = |v: f32| snap_offset(v, z, st.canvas.snap_enabled).0;
    let wp = Pos2::new((p.x - piv.x) / z, (piv.y - p.y) / z);
    match drag {
        HitboxDrag::MovePrimary { start_ox, start_oy, start_ptr } => match &mut cat.hitbox {
            RmlHitbox::Rect { ox, oy, .. } | RmlHitbox::Circle { ox, oy, .. } => { *ox = sn(start_ox + (p.x - start_ptr.x) / z); *oy = sn(start_oy - (p.y - start_ptr.y) / z); out.changed = true; }
            RmlHitbox::None => {}
        },
        HitboxDrag::ResizePrimaryBox { dx, dy, l, r, b, t } => if let RmlHitbox::Rect { w, h, ox, oy, .. } = &mut cat.hitbox { let v = resize_edges(l, r, b, t, dx, dy, wp); (*w, *h, *ox, *oy) = v; out.changed = true; },
        HitboxDrag::ResizePrimaryCircle => if let RmlHitbox::Circle { r, ox, oy, .. } = &mut cat.hitbox { *r = round_half((p.distance(Pos2::new(piv.x + *ox * z, piv.y - *oy * z)) / z).max(2.0)); out.changed = true; },
        HitboxDrag::MoveSensor { idx, start_ox, start_oy, start_ptr } => if let Some(s) = cat.sensors.get_mut(idx) {
            match &mut s.shape { RmlSensorShape::Rect { ox, oy, .. } | RmlSensorShape::Circle { ox, oy, .. } => { *ox = sn(start_ox + (p.x - start_ptr.x) / z); *oy = sn(start_oy - (p.y - start_ptr.y) / z); out.changed = true; } }
        },
        HitboxDrag::ResizeSensorBox { idx, dx, dy, l, r, b, t } => if let Some(RmlSensor { shape: RmlSensorShape::Rect { w, h, ox, oy }, .. }) = cat.sensors.get_mut(idx) { let v = resize_edges(l, r, b, t, dx, dy, wp); (*w, *h, *ox, *oy) = v; out.changed = true; },
        HitboxDrag::ResizeSensorCircle { idx } => if let Some(RmlSensor { shape: RmlSensorShape::Circle { r, ox, oy }, .. }) = cat.sensors.get_mut(idx) { *r = round_half((p.distance(Pos2::new(piv.x + *ox * z, piv.y - *oy * z)) / z).max(2.0)); out.changed = true; },
    }
}

fn pick_box(piv: Pos2, z: f32, w: f32, h: f32, ox: f32, oy: f32, p: Pos2) -> Option<Option<((i8, i8), f32, f32, f32, f32)>> {
    let hr = Rect::from_center_size(Pos2::new(piv.x + ox * z, piv.y - oy * z), Vec2::new(w * z, h * z));
    if let Some((i, _)) = box_handle_positions(hr).into_iter().enumerate().find(|(_, hp)| hp.distance(p) <= 9.5) {
        return Some(Some((HANDLE_DIRS[i], ox - w * 0.5, ox + w * 0.5, oy - h * 0.5, oy + h * 0.5)));
    }
    hr.contains(p).then_some(None)
}

fn pick_hitbox_drag(piv: Pos2, z: f32, cat: &RmlCategory, sel_sensor: Option<usize>, p: Pos2) -> Option<HitboxDrag> {
    if let Some(si) = sel_sensor.filter(|&i| i < cat.sensors.len()) {
        match cat.sensors[si].shape {
            RmlSensorShape::Rect { w, h, ox, oy } => if let Some(hi) = pick_box(piv, z, w, h, ox, oy, p) {
                return Some(match hi { Some(((dx, dy), l, r, b, t)) => HitboxDrag::ResizeSensorBox { idx: si, dx, dy, l, r, b, t }, None => HitboxDrag::MoveSensor { idx: si, start_ox: ox, start_oy: oy, start_ptr: p } });
            },
            RmlSensorShape::Circle { r, ox, oy } => {
                let d = p.distance(Pos2::new(piv.x + ox * z, piv.y - oy * z));
                if (d - r * z).abs() <= 9.5 { return Some(HitboxDrag::ResizeSensorCircle { idx: si }); }
                if d <= r * z { return Some(HitboxDrag::MoveSensor { idx: si, start_ox: ox, start_oy: oy, start_ptr: p }); }
            }
        }
    }
    match cat.hitbox {
        RmlHitbox::Rect { w, h, ox, oy, .. } => pick_box(piv, z, w, h, ox, oy, p).map(|hi| match hi {
            Some(((dx, dy), l, r, b, t)) => HitboxDrag::ResizePrimaryBox { dx, dy, l, r, b, t },
            None => HitboxDrag::MovePrimary { start_ox: ox, start_oy: oy, start_ptr: p },
        }),
        RmlHitbox::Circle { r, ox, oy, .. } => {
            let d = p.distance(Pos2::new(piv.x + ox * z, piv.y - oy * z));
            if (d - r * z).abs() <= 9.5 { Some(HitboxDrag::ResizePrimaryCircle) } else if d <= r * z { Some(HitboxDrag::MovePrimary { start_ox: ox, start_oy: oy, start_ptr: p }) } else { None }
        }
        RmlHitbox::None => None,
    }
}
