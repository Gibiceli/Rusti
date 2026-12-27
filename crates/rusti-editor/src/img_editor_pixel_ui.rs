//! Left tool rail, right properties panel, and preview overlays for `PixelDrawState`.

use crate::editor_icons::StudioIcon;
use crate::img_editor_pixel::{mirror_x_coord, PixelDrawState, PixelTool, QUICK_PALETTE};
use crate::sprite_studio_theme::{
    side_panel_frame, studio_card, studio_toggle_pill, studio_tool_btn, ACCENT, CARD_BORDER, TEAL,
    TEXT, TEXT_MUTED,
};
use eframe::egui::{
    self, Color32, Painter, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui, Vec2,
};
use rusti_core::pixel_doc::{
    for_each_bresenham_point, for_each_brush_pixel, for_each_rect_outline_pixel, BrushShape,
    MAX_PIXEL_CANVAS_DIM,
};
use rusti_core::svg_doc::Rgba8;
use std::collections::HashSet;

pub(crate) fn show_pixel_tools_panel(st: &mut PixelDrawState, ui: &mut Ui) {
    egui::SidePanel::left("rml_draw_px_tools")
        .resizable(false)
        .exact_width(138.0)
        .frame(side_panel_frame())
        .show_inside(ui, |ui| {
            ui.label(RichText::new("Herramientas").strong().size(11.5).color(TEXT));
            ui.add_space(6.0);
            for (tool, icon, label, tip) in [
                (PixelTool::Pencil, StudioIcon::Pencil, "Lápiz (B)", "Pintar con interpolación continua"),
                (PixelTool::Eraser, StudioIcon::Eraser, "Goma (E)", "Borrar píxeles a transparente"),
                (PixelTool::Line, StudioIcon::Line, "Línea (L)", "Arrastrar para trazar línea recta"),
                (PixelTool::Rect, StudioIcon::Rect, "Rectáng. (R)", "Arrastrar para dibujar rectángulo"),
                (PixelTool::Bucket, StudioIcon::Bucket, "Bote (G)", "Rellenar área del mismo color"),
                (PixelTool::Eyedropper, StudioIcon::Eyedropper, "Gotero (I)", "Tomar color del lienzo"),
            ] {
                if studio_tool_btn(
                    ui, Some(icon), label, 28.0, st.tool == tool, false, true, ui.available_width(), tip,
                ).clicked() {
                    st.tool = tool;
                }
                ui.add_space(4.0);
            }
        });
}

pub(crate) fn show_pixel_props_panel(st: &mut PixelDrawState, ui: &mut Ui) -> (bool, bool) {
    let mut modified = false;
    let mut fit_req = false;
    egui::SidePanel::right("rml_draw_px_props")
        .resizable(false)
        .exact_width(244.0)
        .frame(side_panel_frame())
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("rml_draw_px_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    studio_card(ui, "Color y paleta", |ui| {
                        ui.horizontal(|ui| {
                            let mut hsva = egui::ecolor::Hsva::from_srgba_unmultiplied(st.color_rgba());
                            if egui::color_picker::color_edit_button_hsva(
                                ui, &mut hsva, egui::color_picker::Alpha::OnlyBlend,
                            ).changed() {
                                let [r, g, b, a] = hsva.to_srgba_unmultiplied();
                                st.color = Rgba8::new(r, g, b, a);
                            }
                            ui.label(RichText::new(format!("{}  α{}", st.color.to_hex(), st.color.a)).monospace().size(10.5).color(TEXT_MUTED));
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Opacidad (A)").small().color(TEXT_MUTED));
                            let mut a = st.color.a;
                            let pct = ((a as f32 / 255.0) * 100.0).round() as u32;
                            if ui.add(egui::Slider::new(&mut a, 0..=255).suffix(format!(" ({pct}%)"))).changed() {
                                st.color.a = a;
                            }
                        });
                        ui.add_space(6.0);
                        for row in QUICK_PALETTE.chunks(4) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for &sw in row {
                                    let (r, resp) = ui.allocate_exact_size(Vec2::new(48.0, 22.0), Sense::click());
                                    let active = sw == st.color;
                                    let col = Color32::from_rgba_unmultiplied(sw.r, sw.g, sw.b, sw.a);
                                    ui.painter().rect(
                                        r, Rounding::same(4.0), col,
                                        Stroke::new(if active { 2.0_f32 } else { 1.0_f32 }, if active { Color32::WHITE } else { CARD_BORDER }),
                                    );
                                    if resp.clicked() { st.color = sw; }
                                }
                            });
                            ui.add_space(4.0);
                        }
                    });

                    studio_card(ui, "Herramienta", |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Grosor").small().color(TEXT_MUTED));
                            ui.add(egui::Slider::new(&mut st.brush_size, 1..=16).suffix(" px"));
                        });
                        ui.add_space(6.0);
                        if studio_toggle_pill(ui, StudioIcon::MirrorX, "Espejo X", st.mirror_x, TEAL, "Simetría horizontal").clicked() {
                            st.mirror_x = !st.mirror_x;
                        }
                        ui.add_space(4.0);
                        if studio_toggle_pill(ui, StudioIcon::Grid, "Rejilla de píxeles", st.show_pixel_grid, ACCENT, "Visible a zoom ≥ 400%").clicked() {
                            st.show_pixel_grid = !st.show_pixel_grid;
                        }
                        if st.tool == PixelTool::Rect {
                            ui.add_space(6.0);
                            ui.checkbox(&mut st.rect_filled, "Relleno (si no, contorno)");
                        }
                    });

                    studio_card(ui, "Lienzo", |ui| {
                        if studio_tool_btn(ui, Some(StudioIcon::Trash), "Limpiar (transparente)", 26.0, false, false, true, ui.available_width(), "Vacía el lienzo (reversible con Ctrl+Z)").clicked() {
                            if st.clear_canvas() { modified = true; }
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new("Redimensionar (1..1024)").small().color(TEXT_MUTED));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut st.resize_w).range(1..=MAX_PIXEL_CANVAS_DIM).prefix("W "));
                            ui.add(egui::DragValue::new(&mut st.resize_h).range(1..=MAX_PIXEL_CANVAS_DIM).prefix("H "));
                        });
                        ui.add_space(4.0);
                        if studio_tool_btn(ui, Some(StudioIcon::Check), "Aplicar tamaño", 24.0, false, true, true, ui.available_width(), "Redimensiona conservando la esquina superior izquierda").clicked() {
                            if st.apply_resize() { modified = true; fit_req = true; }
                        }
                    });
                });
        });
    (modified, fit_req)
}

pub(crate) fn draw_pixel_overlays(
    painter: &Painter, sr: Rect, width: u32, height: u32, zoom: f32,
    show_grid: bool, mirror_x: bool,
) {
    if show_grid && zoom >= 4.0 {
        let st = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28));
        for x in 1..width {
            let sx = sr.left() + x as f32 * zoom;
            painter.line_segment([Pos2::new(sx, sr.top()), Pos2::new(sx, sr.bottom())], st);
        }
        for y in 1..height {
            let sy = sr.top() + y as f32 * zoom;
            painter.line_segment([Pos2::new(sr.left(), sy), Pos2::new(sr.right(), sy)], st);
        }
    }
    if mirror_x {
        let mx = sr.left() + (width as f32) * 0.5 * zoom;
        painter.line_segment(
            [Pos2::new(mx, sr.top()), Pos2::new(mx, sr.bottom())],
            Stroke::new(1.3_f32, TEAL.gamma_multiply(0.75)),
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_pixel_ghost(
    painter: &Painter, sr: Rect, zoom: f32, width: u32, height: u32, tool: PixelTool,
    color: Rgba8, brush_size: u32, rect_filled: bool, mirror_x: bool,
    x0: i32, y0: i32, x1: i32, y1: i32,
) {
    let sz = brush_size.clamp(1, 16);
    let ghost_col = if color.a == 0 {
        Color32::from_rgba_unmultiplied(240, 240, 240, 120)
    } else {
        Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
    };
    let (w, h) = (width as i64, height as i64);
    let mut cells: HashSet<(i64, i64)> = HashSet::new();
    let mut collect_one = |ax: i32, ay: i32, bx: i32, by: i32| match tool {
        PixelTool::Line => {
            for_each_bresenham_point(ax as i64, ay as i64, bx as i64, by as i64, |lx, ly| {
                for_each_brush_pixel(lx as i32, ly as i32, sz, BrushShape::Circle, |px, py| {
                    if px >= 0 && py >= 0 && px < w && py < h {
                        cells.insert((px, py));
                    }
                });
            });
        }
        PixelTool::Rect => {
            let (lx, rx) = (ax.min(bx), ax.max(bx));
            let (ty, by) = (ay.min(by), ay.max(by));
            if rect_filled {
                for py in (ty as i64).max(0)..=(by as i64).min(h - 1) {
                    for px in (lx as i64).max(0)..=(rx as i64).min(w - 1) {
                        cells.insert((px, py));
                    }
                }
            } else {
                for_each_rect_outline_pixel(lx, ty, rx, by, sz, (0, 0), (w - 1, h - 1), |px, py| {
                    cells.insert((px, py));
                });
            }
        }
        _ => {}
    };
    collect_one(x0, y0, x1, y1);
    if mirror_x {
        if tool == PixelTool::Line && sz % 2 == 0 {
            collect_one(mirror_x_coord(x0, width) - 1, y0, mirror_x_coord(x1, width) - 1, y1);
        } else {
            collect_one(mirror_x_coord(x0, width), y0, mirror_x_coord(x1, width), y1);
        }
    }
    for (px, py) in cells {
        let cell = Rect::from_min_size(
            Pos2::new(sr.left() + px as f32 * zoom, sr.top() + py as f32 * zoom),
            Vec2::splat(zoom),
        );
        painter.rect_filled(cell, Rounding::ZERO, ghost_col);
    }
}

