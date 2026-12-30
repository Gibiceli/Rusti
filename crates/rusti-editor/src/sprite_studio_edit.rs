use crate::editor_icons::{draw_studio_icon, StudioIcon};
use crate::sprite_rml_io::{
    add_category, apply_pivot_to_all_categories, duplicate_category,
    move_category, move_frame, remove_frame, resolve_frame_and_pivot,
};
use crate::sprite_studio::SpriteStudioState;
use crate::sprite_studio_canvas::{
    draw_canvas_hint, draw_dark_checkerboard, draw_grid, draw_info_pill, draw_pivot_cross,
    fit_rect_in_box, snap_coord, SpriteStudioCanvas,
};
use crate::sprite_studio_modal::{show_delete_category_modal, DeleteCatModalOutcome};
use crate::sprite_studio_theme::{
    bottom_bar_frame, canvas_frame, category_list_panel, draw_canvas_pill, draw_v_sep,
    side_panel_frame, studio_badge, studio_card, studio_icon_btn, studio_toggle_pill, studio_tool_btn,
    top_bar_frame, zoom_control_pill, CategoryPanelAction, ACCENT, ACCENT_TEXT, BOTTOM_STRIP_H, CARD_BG,
    CARD_BORDER, CARD_SEL_BG, LEFT_CATS_W, PILL_BG, RIGHT_PROPS_W, TEAL, TEXT, TEXT_DIM, TEXT_MUTED, TOP_BAR_H,
};
use eframe::egui::{self, Align, Align2, Color32, CursorIcon, FontId, Key, Layout, Margin, PointerButton, Pos2, Rect, RichText, Rounding, Sense, Stroke, TextureHandle, Ui, Vec2};
use rusti_player::project::SpriteDef;
use rusti_player::rml::{RmlLoopMode, RmlPivot, RmlSmooth, RmlSprite};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct EditScreenOutcome {
    pub back_to_main: bool, pub changed: bool, pub reload_textures: bool, pub commit: bool,
    pub open_draw: bool, pub open_new_draw: bool, pub open_external: bool,
    pub before_rml: Option<RmlSprite>, pub import_paths: Option<Vec<PathBuf>>, pub status: Option<String>,
}

pub fn show_edit_screen<'a, F>(
    ui: &mut Ui, st: &mut SpriteStudioState, work_dir: &Path, obj: &mut SpriteDef,
    _node_name: &str, show_scene: &mut bool, tex_lookup: F,
) -> EditScreenOutcome
where F: Fn(&str) -> Option<&'a TextureHandle> {
    let mut out = EditScreenOutcome::default();
    let modal_open = st.pending_delete_cat.is_some() || st.draw_editor.new_modal.open;
    if !modal_open && !ui.ctx().wants_keyboard_input() {
        ui.input(|i| if !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.alt {
            if i.key_pressed(Key::G) { st.canvas.show_grid = !st.canvas.show_grid; }
            else if i.key_pressed(Key::S) { st.canvas.snap_enabled = !st.canvas.snap_enabled; }
        });
    }
    let Some(rml) = obj.rml_sprite.clone() else { return out };
    let mut edited = rml.clone();

    // 1. Top bar
    egui::TopBottomPanel::top("rml_edit_top").exact_height(TOP_BAR_H).frame(top_bar_frame()).show_inside(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if studio_tool_btn(ui, Some(StudioIcon::Back), "Volver", 24.0, false, false, true, 0.0, "Regresar a la Vista previa").clicked() { out.back_to_main = true; }
            draw_v_sep(ui); ui.label(RichText::new("Editar").strong().size(12.5).color(TEXT));
            if let Some(c) = edited.categories.get(st.selected_cat) { studio_badge(ui, &c.name, ACCENT_TEXT, PILL_BG); }
            draw_v_sep(ui);
            if studio_tool_btn(ui, Some(StudioIcon::Image), "+ Imagen", 24.0, false, false, true, 0.0, "Subir una imagen PNG o SVG").clicked() { if let Some(p) = rfd::FileDialog::new().add_filter("Imágenes", &["png", "svg"]).pick_file() { out.import_paths = Some(vec![p]); } }
            if studio_tool_btn(ui, Some(StudioIcon::Layers), "+ Varios", 24.0, false, false, true, 0.0, "Importar secuencia de PNGs").clicked() { if let Some(ps) = rfd::FileDialog::new().add_filter("PNG", &["png"]).pick_files() { if !ps.is_empty() { out.import_paths = Some(ps); } } }
            let has_frame = edited.categories.get(st.selected_cat).is_some_and(|c| !c.frames.is_empty());
            if studio_tool_btn(ui, Some(StudioIcon::Brush), "Dibujar", 24.0, false, false, true, 0.0, "Editar el frame actual o crear un dibujo nuevo").clicked() { out.open_draw = true; }
            if studio_tool_btn(ui, Some(StudioIcon::Plus), "Nuevo dibujo", 24.0, false, false, true, 0.0, "Crear un nuevo dibujo (Píxeles PNG o Vectorial SVG)").clicked() { out.open_new_draw = true; }
            if studio_tool_btn(ui, Some(StudioIcon::ExternalLink), "Abrir fuera", 24.0, false, false, has_frame, 0.0, "Abre este frame en tu editor externo (Aseprite, LibreSprite, Inkscape...) y recarga automáticamente al guardar").clicked() { out.open_external = true; }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if studio_toggle_pill(ui, StudioIcon::PanelRight, "Escena", *show_scene, ACCENT, "Mostrar u ocultar panel Escena e Inspector").clicked() { *show_scene = !*show_scene; }
                zoom_control_pill(ui, &mut st.canvas.zoom, &mut st.canvas.fit_requested);
            });
        });
    });

    // 2. Bottom frame strip (fixed 112px height, ALWAYS visible).
    egui::TopBottomPanel::bottom("rml_edit_strip").exact_height(BOTTOM_STRIP_H).frame(bottom_bar_frame()).show_inside(ui, |ui| {
        show_frame_strip(ui, st, &rml, &mut edited, &tex_lookup, &mut out);
    });

    // 3. Left Categories panel (strict fixed width 216px).
    egui::SidePanel::left("rml_edit_cats").resizable(false).exact_width(LEFT_CATS_W).frame(side_panel_frame()).show_inside(ui, |ui| {
        let act = category_list_panel(ui, "rml_edit_cats_scroll", &edited.categories, st.selected_cat, true, st.renaming_cat, &mut st.rename_buf, &tex_lookup);
        apply_cat_action(act, st, &rml, &mut edited, &mut out);
    });

    // 4. Right Properties panel (strict fixed width 256px, vertical cards).
    egui::SidePanel::right("rml_edit_props").resizable(false).exact_width(RIGHT_PROPS_W).frame(side_panel_frame()).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("rml_edit_props_scroll").auto_shrink([false, false]).show(ui, |ui| {
            show_edit_cards(ui, st, work_dir, obj, &rml, &mut edited, &tex_lookup, &mut out);
        });
    });

    // 5. Central canvas (exact remaining area).
    egui::CentralPanel::default().frame(canvas_frame()).show_inside(ui, |ui| {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        draw_dark_checkerboard(&painter, rect);
        if let Some(cat) = edited.categories.get_mut(st.selected_cat) {
            let frame_rel = cat.frames.get(st.selected_frame).or_else(|| cat.frames.first()).cloned();
            let tex = frame_rel.as_deref().and_then(&tex_lookup);
            let tsz = tex.map(|t| { let v = t.size_vec2(); (v.x, v.y) });
            let (fw, fh, px, py) = resolve_frame_and_pivot(work_dir, obj, cat, st.selected_frame, tsz);
            st.canvas.apply_fit_if_needed(rect, fw, fh);
            let pan_used = if modal_open { true } else { st.canvas.handle_zoom_pan(ui, rect, &resp) };
            let sr = st.canvas.sprite_rect(rect, fw, fh);
            let ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
            st.canvas.guides_x.clear(); st.canvas.guides_y.clear();
            let start_piv = !pan_used && (resp.drag_started_by(PointerButton::Primary) || resp.clicked_by(PointerButton::Primary));
            let snap_ptr = |p: Pos2, st: &mut SpriteStudioState| {
                let (nx, gx) = snap_coord((p.x - sr.left()) / st.canvas.zoom, fw, st.canvas.grid_step, st.canvas.zoom, st.canvas.snap_enabled);
                let (ny, gy) = snap_coord((p.y - sr.top()) / st.canvas.zoom, fh, st.canvas.grid_step, st.canvas.zoom, st.canvas.snap_enabled);
                if let Some(g) = gx { st.canvas.guides_x.push(g); }
                if let Some(g) = gy { st.canvas.guides_y.push(g); }
                (nx, ny)
            };
            if start_piv {
                if let Some(p) = ptr.filter(|p| sr.contains(*p)) {
                    let (nx, ny) = snap_ptr(p, st);
                    let is_drag = resp.drag_started_by(PointerButton::Primary);
                    if is_drag { st.capture_pending(&obj.name, &rml); st.pivot_dragging = true; }
                    else { out.before_rml = Some(rml.clone()); out.commit = true; out.status = Some(format!("Pivote: ({:.1}, {:.1})", nx, ny)); }
                    cat.pivot = RmlPivot::Fixed(nx, ny); out.changed = true;
                }
            } else if st.pivot_dragging {
                if ui.input(|i| i.pointer.primary_down()) {
                    if let Some(p) = ptr {
                        let (nx, ny) = snap_ptr(p, st);
                        cat.pivot = RmlPivot::Fixed(nx, ny);
                        out.changed = true;
                        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                    }
                } else { st.pivot_dragging = false; out.commit = true; out.status = Some("Pivote actualizado".into()); }
            } else if resp.hovered() && ptr.is_some_and(|p| sr.contains(p)) {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            if let Some(t) = tex { crate::rml_atlas_tools::paint_rml_frame(&painter, t, sr, cat.frame_rect(st.selected_frame).or_else(|| cat.frame_rect(0))); }
            else { painter.text(sr.center(), Align2::CENTER_CENTER, "Sin imágenes en esta categoría", FontId::proportional(12.0), TEXT_MUTED); }
            painter.rect_stroke(sr, Rounding::ZERO, Stroke::new(1.0_f32, Color32::from_white_alpha(42)));
            if st.canvas.show_grid { draw_grid(&painter, sr, fw, fh, st.canvas.grid_step, st.canvas.zoom); }
            st.canvas.draw_guides(&painter, rect, sr);
            let cur_piv = match cat.pivot { RmlPivot::Auto => (px, py), RmlPivot::Fixed(x, y) => (x, y) };
            draw_pivot_cross(&painter, st.canvas.pivot_screen_pos(sr, cur_piv.0, cur_piv.1), true, Some(cur_piv));
            draw_info_pill(&painter, rect, &format!("{} · {:.0}×{:.0} px · F{}", cat.name, fw, fh, st.selected_frame));
            draw_canvas_hint(&painter, rect, "Clic/arrastrar: pivote · Rueda: zoom · Espacio+arrastrar: mover · G: rejilla · S: imán");
        } else {
            painter.text(rect.center(), Align2::CENTER_CENTER, "Sube PNG/SVG para empezar a editar", FontId::proportional(13.0), TEXT_MUTED);
        }
        SpriteStudioCanvas::draw_border(&painter, rect);
    });

    if let Some(del_idx) = st.pending_delete_cat {
        if let Some(target_cat) = edited.categories.get(del_idx).cloned() {
            match show_delete_category_modal(ui.ctx(), &target_cat) {
                DeleteCatModalOutcome::Pending => {}
                DeleteCatModalOutcome::Cancel => st.cancel_delete_category(),
                DeleteCatModalOutcome::Confirm => {
                    if let Some((_, before)) = st.confirm_delete_category(&mut edited) {
                        out.changed = true; out.reload_textures = true; out.commit = true;
                        out.before_rml = Some(before);
                        out.status = Some(format!("Categoría \"{}\" eliminada", target_cat.name));
                    }
                }
            }
        } else {
            st.cancel_delete_category();
        }
    }

    if out.changed { obj.rml_sprite = Some(edited); }
    out
}

fn apply_cat_action(
    act: Option<CategoryPanelAction>, st: &mut SpriteStudioState,
    rml: &RmlSprite, edited: &mut RmlSprite, out: &mut EditScreenOutcome,
) {
    let Some(act) = act else { return };
    let commit = |out: &mut EditScreenOutcome, rml: &RmlSprite, reload: bool, msg: Option<&str>| {
        out.changed = true; out.reload_textures = reload; out.commit = true; out.before_rml = Some(rml.clone());
        if let Some(m) = msg { out.status = Some(m.into()); }
    };
    match act {
        CategoryPanelAction::Select(ci) => { st.selected_cat = ci; st.selected_frame = 0; st.renaming_cat = None; st.canvas.request_fit(); }
        CategoryPanelAction::Create => { st.selected_cat = add_category(edited, "categoria"); st.selected_frame = 0; st.canvas.request_fit(); commit(out, rml, true, Some("Categoría creada")); }
        CategoryPanelAction::StartRename(ci) => if let Some(c) = edited.categories.get(ci) { st.renaming_cat = Some(ci); st.rename_buf = c.name.clone(); },
        CategoryPanelAction::CommitRename(ci, next) => {
            if let Some(c) = edited.categories.get_mut(ci) {
                if !next.is_empty() && next != c.name { c.name = next; commit(out, rml, false, Some("Categoría renombrada")); }
            }
            st.renaming_cat = None;
        }
        CategoryPanelAction::CancelRename => st.renaming_cat = None,
        CategoryPanelAction::Duplicate(ci) => if let Some(ni) = duplicate_category(edited, ci) { st.selected_cat = ni; st.selected_frame = 0; commit(out, rml, true, Some("Categoría duplicada")); },
        CategoryPanelAction::MoveUp(ci) => if let Some(ni) = move_category(edited, ci, -1) { st.selected_cat = ni; commit(out, rml, true, None); },
        CategoryPanelAction::MoveDown(ci) => if let Some(ni) = move_category(edited, ci, 1) { st.selected_cat = ni; commit(out, rml, true, None); },
        CategoryPanelAction::Delete(ci) => if ci < edited.categories.len() { st.request_delete_category(ci); },
    }
}

#[allow(clippy::too_many_arguments)]
fn show_edit_cards<'a, F>(
    ui: &mut Ui, st: &mut SpriteStudioState, work_dir: &Path, obj: &SpriteDef,
    rml: &RmlSprite, edited: &mut RmlSprite, tex_lookup: &F, out: &mut EditScreenOutcome,
) where F: Fn(&str) -> Option<&'a TextureHandle> {
    let Some(cat) = edited.categories.get_mut(st.selected_cat) else {
        studio_card(ui, "Propiedades", |ui| { ui.label(RichText::new("Sin categoría seleccionada").small().color(TEXT_MUTED)); });
        return;
    };
    let tsz = cat.frames.get(st.selected_frame).and_then(|r| tex_lookup(r)).map(|t| { let v = t.size_vec2(); (v.x, v.y) });
    let (fw, fh, px, py) = resolve_frame_and_pivot(work_dir, obj, cat, st.selected_frame, tsz);

    studio_card(ui, "Animación", |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("FPS").small().color(TEXT_MUTED));
            let dv = ui.add(egui::DragValue::new(&mut cat.fps).range(0.5..=120.0).speed(0.5));
            if dv.drag_started() || dv.gained_focus() { st.capture_pending(&obj.name, rml); }
            if dv.changed() { st.capture_pending(&obj.name, rml); out.changed = true; }
            if dv.drag_stopped() || dv.lost_focus() { out.commit = true; out.status = Some("FPS actualizado".into()); }
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Modo").small().color(TEXT_MUTED));
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for m in [RmlLoopMode::Loop, RmlLoopMode::Once, RmlLoopMode::PingPong] {
                if studio_tool_btn(ui, None, m.display_label(), 24.0, cat.loop_mode == m, false, true, 66.0, "").clicked() && cat.loop_mode != m {
                    out.before_rml = Some(rml.clone()); cat.loop_mode = m;
                    out.changed = true; out.commit = true; out.status = Some("Modo actualizado".into());
                }
            }
        });
    });

    let mut apply_all_piv: Option<RmlPivot> = None;
    studio_card(ui, "Pivote unificado", |ui| {
        let (mut ox, mut oy) = (px, py);
        egui::Grid::new("rml_edit_piv_grid").num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new("X").small().color(TEXT_MUTED));
            let dx = ui.add(egui::DragValue::new(&mut ox).speed(0.5).range(-1024.0..=4096.0));
            ui.label(RichText::new("Y").small().color(TEXT_MUTED));
            let dy = ui.add(egui::DragValue::new(&mut oy).speed(0.5).range(-1024.0..=4096.0));
            if dx.drag_started() || dy.drag_started() || dx.gained_focus() || dy.gained_focus() { st.capture_pending(&obj.name, rml); }
            if dx.changed() || dy.changed() { st.capture_pending(&obj.name, rml); cat.pivot = RmlPivot::Fixed(ox, oy); out.changed = true; }
            if dx.drag_stopped() || dy.drag_stopped() || dx.lost_focus() || dy.lost_focus() { out.commit = true; out.status = Some("Pivote actualizado".into()); }
            ui.end_row();
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (lbl, p) in [("Centro", (fw * 0.5, fh * 0.5)), ("Base", (fw * 0.5, fh)), ("Esq.", (0.0, 0.0))] {
                if studio_tool_btn(ui, None, lbl, 24.0, false, false, true, 66.0, "").clicked() {
                    out.before_rml = Some(rml.clone());
                    cat.pivot = RmlPivot::Fixed((p.0 * 2.0).round() * 0.5, (p.1 * 2.0).round() * 0.5);
                    out.changed = true; out.commit = true; out.status = Some(format!("Pivote: {}", lbl));
                }
            }
        });
        ui.add_space(6.0);
        if studio_tool_btn(ui, None, "Aplicar pivote a todas", 26.0, false, true, true, ui.available_width(), "Copia este pivote a todas las categorías").clicked() {
            apply_all_piv = Some(cat.pivot);
        }
    });
    if let Some(p) = apply_all_piv {
        out.before_rml = Some(rml.clone()); apply_pivot_to_all_categories(edited, p);
        out.changed = true; out.commit = true; out.status = Some("Pivote aplicado a todas".into());
    }

    let mut tmp = obj.clone(); tmp.rml_sprite = Some(edited.clone());
    if let Some((ch, rl, bef, msg)) = crate::rml_atlas_tools::show_atlas_tools_card(ui, work_dir, &mut tmp) {
        out.status = Some(msg);
        if ch { if let Some(nr) = tmp.rml_sprite { *edited = nr; } out.changed = true; out.commit = true; out.reload_textures = rl; out.before_rml = bef; }
    }
    studio_card(ui, "Lienzo", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if studio_toggle_pill(ui, StudioIcon::Grid, "Rejilla (G)", st.canvas.show_grid, ACCENT, "Mostrar u ocultar rejilla").clicked() { st.canvas.show_grid = !st.canvas.show_grid; }
            if studio_toggle_pill(ui, StudioIcon::Magnet, "Imán (S)", st.canvas.snap_enabled, TEAL, "Ajuste magnético a bordes, centro y rejilla").clicked() { st.canvas.snap_enabled = !st.canvas.snap_enabled; }
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Filtro (override de este sprite)").small().color(TEXT_MUTED));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (lbl, val) in [("Auto", RmlSmooth::Auto), ("Pixel", RmlSmooth::False), ("Suave", RmlSmooth::True)] {
                if studio_tool_btn(ui, None, lbl, 22.0, edited.settings.smooth == val, false, true, 66.0, "Auto usa el ajuste del proyecto; Pixel=NEAREST; Suave=LINEAR").clicked() && edited.settings.smooth != val {
                    out.before_rml = Some(rml.clone()); edited.settings.smooth = val;
                    out.changed = true; out.reload_textures = true; out.commit = true; out.status = Some(format!("Filtro: {lbl}"));
                }
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Paso de rejilla").small().color(TEXT_MUTED));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for step in [4.0_f32, 8.0, 16.0, 32.0] {
                if studio_tool_btn(ui, None, &format!("{:.0}", step), 22.0, (st.canvas.grid_step - step).abs() < 0.1, false, true, 49.0, "").clicked() { st.canvas.grid_step = step; }
            }
        });
    });
}

fn show_frame_strip<'a, F>(
    ui: &mut Ui, st: &mut SpriteStudioState, rml: &RmlSprite, edited: &mut RmlSprite,
    tex_lookup: &F, out: &mut EditScreenOutcome,
) where F: Fn(&str) -> Option<&'a TextureHandle> {
    let Some(cat) = edited.categories.get_mut(st.selected_cat) else {
        ui.horizontal_centered(|ui| { ui.label(RichText::new("Crea o selecciona una categoría para ver sus frames.").small().color(TEXT_MUTED)); });
        return;
    };
    egui::ScrollArea::horizontal().id_salt("rml_edit_frames_scroll").auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let mut pending_op: Option<(usize, i8)> = None;
            let total = cat.frames.len();
            for fi in 0..total {
                let active = fi == st.selected_frame;
                let bd = Stroke::new(if active { 1.4_f32 } else { 1.0_f32 }, if active { ACCENT } else { CARD_BORDER });
                egui::Frame::none().fill(if active { CARD_SEL_BG } else { CARD_BG }).stroke(bd).rounding(Rounding::same(6.0)).inner_margin(Margin::same(3.0)).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let (ir, resp) = ui.allocate_exact_size(Vec2::splat(68.0), Sense::click());
                        ui.painter().rect(ir, Rounding::same(4.0), PILL_BG, Stroke::NONE);
                        if let Some(t) = tex_lookup(&cat.frames[fi]) {
                            let sz = t.size_vec2();
                            ui.painter().image(t.id(), fit_rect_in_box(ir.shrink(2.0), sz.x, sz.y), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        } else { draw_studio_icon(ui.painter(), ir.shrink(18.0), StudioIcon::Image, TEXT_DIM); }
                        draw_canvas_pill(ui.painter(), ir.left_top() + Vec2::new(2.0, 2.0), Align2::LEFT_TOP, &format!("F{}", fi), TEXT, 9.0);
                        if resp.clicked() { st.selected_frame = fi; }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if studio_icon_btn(ui, StudioIcon::ArrowLeft, 18.0, false, false, fi > 0, "Mover antes").clicked() && fi > 0 { pending_op = Some((fi, -1)); }
                            if studio_icon_btn(ui, StudioIcon::ArrowRight, 18.0, false, false, fi + 1 < total, "Mover después").clicked() && fi + 1 < total { pending_op = Some((fi, 1)); }
                            if studio_icon_btn(ui, StudioIcon::Close, 18.0, false, true, true, "Quitar frame (reversible con Ctrl+Z)").clicked() { pending_op = Some((fi, 0)); }
                        });
                    });
                });
            }
            let (ar, aresp) = ui.allocate_exact_size(Vec2::new(68.0, 94.0), Sense::click());
            let hov = aresp.hovered();
            ui.painter().rect(ar, Rounding::same(6.0), if hov { CARD_SEL_BG } else { PILL_BG }, Stroke::new(1.2_f32, if hov { ACCENT } else { CARD_BORDER }));
            draw_studio_icon(ui.painter(), Rect::from_center_size(ar.center(), Vec2::splat(26.0)), StudioIcon::Plus, if hov { TEXT } else { TEXT_MUTED });
            if aresp.on_hover_text("Subir imagen(es) a esta categoría").clicked() {
                if let Some(ps) = rfd::FileDialog::new().add_filter("Imágenes", &["png", "svg"]).pick_files() { if !ps.is_empty() { out.import_paths = Some(ps); } }
            }
            if let Some((fi, op)) = pending_op {
                out.before_rml = Some(rml.clone());
                if op == 0 { st.selected_frame = remove_frame(cat, fi).unwrap_or(0); out.status = Some("Frame quitado (Ctrl+Z para restaurar)".into()); }
                else if let Some(ni) = move_frame(cat, fi, op as isize) { st.selected_frame = ni; out.status = Some("Frame reordenado".into()); }
                out.changed = true; out.reload_textures = true; out.commit = true;
            }
        });
    });
}
