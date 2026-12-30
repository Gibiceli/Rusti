use crate::editor_icons::{draw_studio_icon, StudioIcon};
use crate::sprite_rml_io::resolve_frame_and_pivot;
use crate::sprite_studio::{SpriteStudioState, SpriteViewMode};
use crate::sprite_studio_canvas::{
    draw_canvas_hint, draw_dark_checkerboard, draw_grid, draw_info_pill, draw_pivot_cross,
    draw_rml_hitbox, draw_rml_sensor, SpriteStudioCanvas,
};
use crate::sprite_studio_theme::{
    bottom_bar_frame, canvas_frame, draw_v_sep, side_panel_frame, studio_badge, studio_card,
    studio_icon_btn, studio_toggle_pill, studio_tool_btn, top_bar_frame, zoom_control_pill,
    ACCENT, ACCENT_TEXT, BOTTOM_TRANSPORT_H, CARD_BG, CARD_BORDER, PILL_BG, RIGHT_PROPS_W,
    TEXT, TEXT_DIM, TEXT_MUTED, TOP_BAR_H,
};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Rounding, Sense, Stroke,
    TextureHandle, Ui, Vec2,
};
use rusti_player::nineslice::NineSlice;
use rusti_player::project::SpriteDef;
use rusti_player::rml::{RmlLoopMode, RmlSmooth, RmlSprite, RmlSvgScale};
use std::path::Path;

#[derive(Default)]
pub struct PreviewScreenOutcome {
    pub switch_mode: Option<SpriteViewMode>,
    pub changed: bool,
    pub reload_textures: bool,
    pub commit: bool,
    pub before_rml: Option<RmlSprite>,
    pub status: Option<String>,
}

pub fn show_preview_screen<'a, F>(
    ui: &mut Ui, st: &mut SpriteStudioState, work_dir: &Path, obj: &mut SpriteDef,
    _node_name: &str, show_scene: &mut bool, tex_lookup: F,
) -> PreviewScreenOutcome
where F: Fn(&str) -> Option<&'a TextureHandle> {
    let mut out = PreviewScreenOutcome::default();
    let rml = obj.rml_sprite.clone().unwrap_or_else(RmlSprite::empty);
    let has_any_frames = rml.categories.iter().any(|c| !c.frames.is_empty());

    // 1. Top bar (fixed height, immune to panel overflow).
    egui::TopBottomPanel::top("rml_prev_top")
        .exact_height(TOP_BAR_H).frame(top_bar_frame()).show_inside(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let _ = studio_tool_btn(ui, Some(StudioIcon::Image), "Vista previa", 24.0, true, false, true, 0.0, "Vista previa de la animación");
                if studio_tool_btn(ui, Some(StudioIcon::Pencil), "Editar", 24.0, false, false, true, 0.0, "Categorías, imágenes, frames y pivote").clicked() {
                    out.switch_mode = Some(SpriteViewMode::Edit);
                }
                if studio_tool_btn(ui, Some(StudioIcon::Target), "Hitbox", 24.0, false, false, true, 0.0, "Hitbox principal y zonas sensor").clicked() {
                    out.switch_mode = Some(SpriteViewMode::Hitbox);
                }
                draw_v_sep(ui);
                if studio_toggle_pill(ui, StudioIcon::Sliders, "Ajustes", st.settings_open, ACCENT, "Calidad SVG, filtro y Nine-Slice").clicked() {
                    st.settings_open = !st.settings_open;
                }
                if studio_toggle_pill(ui, StudioIcon::Eye, "Guías", st.show_preview_overlay, ACCENT, "Mostrar pivote y hitboxes").clicked() {
                    st.show_preview_overlay = !st.show_preview_overlay;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if studio_toggle_pill(ui, StudioIcon::PanelRight, "Escena", *show_scene, ACCENT, "Mostrar u ocultar panel Escena e Inspector").clicked() {
                        *show_scene = !*show_scene;
                    }
                    zoom_control_pill(ui, &mut st.canvas.zoom, &mut st.canvas.fit_requested);
                });
            });
        });

    // 2. Bottom transport bar (always visible).
    egui::TopBottomPanel::bottom("rml_prev_bottom")
        .exact_height(BOTTOM_TRANSPORT_H).frame(bottom_bar_frame()).show_inside(ui, |ui| {
            show_transport_bar(ui, st, obj, &rml, &mut out);
        });

    // 3. Optional right Settings panel (cards stacked strictly vertically).
    if st.settings_open {
        egui::SidePanel::right("rml_prev_settings")
            .resizable(false).exact_width(RIGHT_PROPS_W).frame(side_panel_frame())
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("rml_prev_settings_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    show_settings_cards(ui, st, work_dir, obj, &rml, &mut out);
                });
            });
    }

    // 4. Central canvas occupies the exact remaining space.
    egui::CentralPanel::default().frame(canvas_frame()).show_inside(ui, |ui| {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        draw_dark_checkerboard(&painter, rect);

        if !has_any_frames {
            let card = Rect::from_center_size(rect.center(), Vec2::new(330.0_f32.min(rect.width() - 32.0), 178.0));
            painter.rect(card, Rounding::same(10.0), CARD_BG, Stroke::new(1.0_f32, CARD_BORDER));
            draw_studio_icon(&painter, Rect::from_center_size(Pos2::new(card.center().x, card.top() + 42.0), Vec2::splat(38.0)), StudioIcon::Image, TEXT_DIM);
            painter.text(Pos2::new(card.center().x, card.top() + 80.0), Align2::CENTER_CENTER, "Sprite vacío", FontId::proportional(16.0), TEXT);
            painter.text(Pos2::new(card.center().x, card.top() + 104.0), Align2::CENTER_CENTER, "Sube PNGs o SVGs para crear tu primera categoría", FontId::proportional(11.5), TEXT_MUTED);
            let btn_rect = Rect::from_center_size(Pos2::new(card.center().x, card.bottom() - 34.0), Vec2::new(136.0, 30.0));
            let mut b_ui = ui.new_child(egui::UiBuilder::new().max_rect(btn_rect).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
            if studio_tool_btn(&mut b_ui, Some(StudioIcon::Plus), "Abrir Editar", 28.0, false, true, true, 128.0, "Ir a la pantalla de edición").clicked() {
                out.switch_mode = Some(SpriteViewMode::Edit);
            }
        } else if let Some(cat) = rml.categories.get(st.selected_cat) {
            let frame_rel = cat.frames.get(st.selected_frame).or_else(|| cat.frames.first());
            let tex = frame_rel.and_then(|r| tex_lookup(r));
            let tsz = tex.map(|t| { let v = t.size_vec2(); (v.x, v.y) });
            let (fw, fh, px, py) = resolve_frame_and_pivot(work_dir, obj, cat, st.selected_frame, tsz);
            st.canvas.apply_fit_if_needed(rect, fw, fh);
            st.canvas.handle_zoom_pan(ui, rect, &resp);
            let sr = st.canvas.sprite_rect(rect, fw, fh);
            if let Some(t) = tex {
                crate::rml_atlas_tools::paint_rml_frame(&painter, t, sr, cat.frame_rect(st.selected_frame).or_else(|| cat.frame_rect(0)));
            } else {
                painter.text(sr.center(), Align2::CENTER_CENTER, "Sin imagen en esta categoría", FontId::proportional(12.0), TEXT_MUTED);
            }
            painter.rect_stroke(sr, Rounding::ZERO, Stroke::new(1.0_f32, Color32::from_white_alpha(40)));
            if st.show_preview_overlay {
                if st.canvas.show_grid { draw_grid(&painter, sr, fw, fh, st.canvas.grid_step, st.canvas.zoom); }
                let piv = st.canvas.pivot_screen_pos(sr, px, py);
                draw_rml_hitbox(&painter, piv, &cat.hitbox, st.canvas.zoom, false);
                for s in &cat.sensors { draw_rml_sensor(&painter, piv, s, st.canvas.zoom, false); }
                draw_pivot_cross(&painter, piv, false, Some((px, py)));
            }
            let fmt = frame_rel
                .and_then(|r| r.rsplit('.').next())
                .map(|e| e.to_ascii_uppercase())
                .unwrap_or_else(|| "—".into());
            draw_info_pill(&painter, rect, &format!("{} · {:.0}×{:.0} px · {}", cat.name, fw, fh, fmt));
            draw_canvas_hint(&painter, rect, "Rueda: zoom · Espacio+arrastrar: mover · Guías: pivote y hitbox");
        }
        SpriteStudioCanvas::draw_border(&painter, rect);
    });

    out
}

fn show_transport_bar(ui: &mut Ui, st: &mut SpriteStudioState, obj: &mut SpriteDef, rml: &RmlSprite, out: &mut PreviewScreenOutcome) {
    ui.horizontal_centered(|ui| {
        if rml.categories.is_empty() {
            ui.label(RichText::new("Sin categorías — abre Editar para importar imágenes").small().color(TEXT_MUTED));
            return;
        }
        ui.spacing_mut().item_spacing.x = 6.0;
        let sel_name = rml.categories.get(st.selected_cat).map(|c| c.name.as_str()).unwrap_or("-");
        egui::ComboBox::from_id_salt("rml_preview_cat").width(136.0).selected_text(sel_name).show_ui(ui, |ui| {
            for (ci, c) in rml.categories.iter().enumerate() {
                if ui.selectable_label(ci == st.selected_cat, format!("{} ({}f)", c.name, c.frames.len())).clicked() {
                    st.selected_cat = ci;
                    st.selected_frame = 0;
                    st.preview_playing = false;
                    st.canvas.request_fit();
                }
            }
        });
        draw_v_sep(ui);
        let cat = &rml.categories[st.selected_cat];
        let total = cat.frames.len();
        if studio_icon_btn(ui, StudioIcon::StepBack, 28.0, false, false, total > 0, "Frame anterior").clicked() && total > 0 {
            st.preview_playing = false;
            st.selected_frame = if st.selected_frame == 0 { total - 1 } else { st.selected_frame - 1 };
        }
        let p_icon = if st.preview_playing { StudioIcon::Pause } else { StudioIcon::Play };
        let (pr, presp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
        let p_bg = if st.preview_playing || presp.hovered() { Color32::from_rgb(77, 145, 250) } else { ACCENT };
        ui.painter().circle(pr.center(), 15.0, p_bg, Stroke::new(1.0_f32, Color32::from_rgb(96, 165, 250)));
        draw_studio_icon(ui.painter(), pr.shrink(4.0), p_icon, Color32::WHITE);
        if presp.on_hover_text("Play / Pausa").clicked() && total > 1 {
            st.preview_playing = !st.preview_playing;
            st.last_tick = std::time::Instant::now();
        }
        if studio_icon_btn(ui, StudioIcon::Stop, 28.0, false, false, total > 0, "Stop").clicked() {
            st.preview_playing = false;
            st.selected_frame = 0;
            st.preview_timer = 0.0;
            st.preview_dir = 1;
        }
        if studio_icon_btn(ui, StudioIcon::StepForward, 28.0, false, false, total > 0, "Frame siguiente").clicked() && total > 0 {
            st.preview_playing = false;
            st.selected_frame = (st.selected_frame + 1) % total;
        }
        let cur_disp = if total == 0 { 0 } else { st.selected_frame + 1 };
        ui.label(RichText::new(format!("F{} / {}", cur_disp, total)).monospace().size(11.5).color(TEXT));
        draw_v_sep(ui);
        studio_badge(ui, &format!("{:.0} FPS", cat.fps), ACCENT_TEXT, PILL_BG);
        ui.spacing_mut().item_spacing.x = 3.0;
        for m in [RmlLoopMode::Loop, RmlLoopMode::Once, RmlLoopMode::PingPong] {
            if studio_tool_btn(ui, None, m.display_label(), 22.0, cat.loop_mode == m, false, true, 0.0, "Modo de reproducción").clicked() && cat.loop_mode != m {
                if let Some(rml_mut) = obj.rml_sprite.as_mut() {
                    if let Some(c_mut) = rml_mut.categories.get_mut(st.selected_cat) {
                        out.before_rml = Some(rml.clone());
                        c_mut.loop_mode = m;
                        out.changed = true; out.commit = true;
                        out.status = Some(format!("Modo: {}", m.display_label()));
                    }
                }
            }
        }
    });
}

fn show_settings_cards(ui: &mut Ui, st: &mut SpriteStudioState, work_dir: &Path, obj: &mut SpriteDef, rml_before: &RmlSprite, out: &mut PreviewScreenOutcome) {
    let obj_name = obj.name.clone();
    let Some(rml) = obj.rml_sprite.as_mut() else { return };
    studio_card(ui, "Calidad SVG", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (lbl, val) in [("Auto", RmlSvgScale::Auto), ("1x", RmlSvgScale::Fixed(1)), ("2x", RmlSvgScale::Fixed(2)), ("4x", RmlSvgScale::Fixed(4)), ("8x", RmlSvgScale::Fixed(8))] {
                if studio_tool_btn(ui, None, lbl, 24.0, rml.settings.svg_scale == val, false, true, 38.0, "").clicked() && rml.settings.svg_scale != val {
                    out.before_rml = Some(rml.clone());
                    rml.settings.svg_scale = val;
                    out.changed = true; out.commit = true; out.reload_textures = true;
                    out.status = Some(format!("Calidad SVG: {}", lbl));
                }
            }
        });
    });
    studio_card(ui, "Filtro de textura", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (lbl, val) in [("Auto", RmlSmooth::Auto), ("Suave", RmlSmooth::True), ("Pixel", RmlSmooth::False)] {
                if studio_tool_btn(ui, None, lbl, 24.0, rml.settings.smooth == val, false, true, 66.0, "").clicked() && rml.settings.smooth != val {
                    out.before_rml = Some(rml.clone());
                    rml.settings.smooth = val;
                    out.changed = true; out.commit = true; out.reload_textures = true;
                    out.status = Some(format!("Filtro: {}", lbl));
                }
            }
        });
    });
    studio_card(ui, "Nine-Slice", |ui| {
        let mut ns_on = rml.settings.nine_slice.is_some();
        if ui.checkbox(&mut ns_on, "Activar bordes Nine-Slice").changed() {
            out.before_rml = Some(rml.clone());
            rml.settings.nine_slice = if ns_on { Some(NineSlice::new(8.0, 8.0, 8.0, 8.0)) } else { None };
            out.changed = true; out.commit = true;
            out.status = Some(if ns_on { "Nine-Slice activado" } else { "Nine-Slice desactivado" }.into());
        }
        if let Some(mut ns) = rml.settings.nine_slice {
            ui.add_space(6.0);
            let mut touched = false;
            let mut stopped = false;
            egui::Grid::new("rml_ns_grid").num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
                ui.label(RichText::new("Izq").small().color(TEXT_MUTED));
                let dl = ui.add(egui::DragValue::new(&mut ns.l).range(0.0..=1024.0).speed(0.5));
                ui.label(RichText::new("Der").small().color(TEXT_MUTED));
                let dr = ui.add(egui::DragValue::new(&mut ns.r).range(0.0..=1024.0).speed(0.5));
                ui.end_row();
                ui.label(RichText::new("Arr").small().color(TEXT_MUTED));
                let dt = ui.add(egui::DragValue::new(&mut ns.t).range(0.0..=1024.0).speed(0.5));
                ui.label(RichText::new("Aba").small().color(TEXT_MUTED));
                let db = ui.add(egui::DragValue::new(&mut ns.b).range(0.0..=1024.0).speed(0.5));
                ui.end_row();
                for r in [dl, dr, dt, db] {
                    if r.drag_started() || r.gained_focus() { st.capture_pending(&obj_name, rml_before); }
                    if r.changed() { st.capture_pending(&obj_name, rml_before); touched = true; }
                    if r.drag_stopped() || r.lost_focus() { stopped = true; }
                }
            });
            if touched {
                rml.settings.nine_slice = Some(ns.sanitized());
                out.changed = true;
                out.status = Some("Nine-Slice actualizado".into());
            }
            if stopped { out.commit = true; }
        }
    });
    if let Some((changed, reload, before, msg)) = crate::rml_atlas_tools::show_atlas_tools_card(ui, work_dir, obj) {
        if changed { out.changed = true; out.commit = true; out.reload_textures = reload; out.before_rml = before; }
        out.status = Some(msg);
    }
}
