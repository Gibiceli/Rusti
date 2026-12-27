//! Integrated simple SVG vector editor mode backed by `rusti_core::svg_doc` and `svg_ops`.

use crate::editor_icons::StudioIcon;
use crate::img_editor_svg_panels::{
    pts_to_path_cmds, show_layers_card, show_selected_shape_card, show_style_card,
};
use crate::img_editor_svg_render::{
    draw_selection_overlay, pick_handle, render_svg_document, render_svg_shape,
    screen_to_doc, selection_screen_rect, SvgHandle,
};
use crate::sprite_studio_canvas::{
    draw_canvas_hint, draw_dark_checkerboard, draw_info_pill, SpriteStudioCanvas, MAX_DRAW_ZOOM,
};
use crate::sprite_studio_theme::{canvas_frame, side_panel_frame, studio_tool_btn, PILL_BG, TEXT};
use eframe::egui::{
    self, Color32, CursorIcon, Key, PointerButton, Pos2, Rect, RichText, Rounding, Sense, Stroke,
    Ui,
};
use rusti_core::svg_doc::{Rgba8, SvgDocument, SvgShape, SvgShapeKind, SvgStyle, Transform2D};
use rusti_core::svg_ops::{
    add_shape, delete_shape, pick_shape_at, shape_bounds, translate_shape, CanvasHistory,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SvgTool { #[default] Select, Rect, Ellipse, Line, Path }

enum SvgDrag {
    Move { li: usize, si: usize, last: (f32, f32), before: SvgDocument },
    Scale { li: usize, si: usize, _handle: SvgHandle, center: (f32, f32), half: (f32, f32), init_tf: Transform2D, before: SvgDocument },
    CreateShape { start: (f32, f32), cur: (f32, f32), shift: bool },
    Freehand { pts: Vec<(f32, f32)> },
}

pub struct SvgDrawState {
    pub doc: SvgDocument,
    pub history: CanvasHistory<SvgDocument>,
    pub tool: SvgTool,
    pub active_layer: usize,
    pub selected: Option<(usize, usize)>,
    pub default_style: SvgStyle,
    drag: Option<SvgDrag>,
    pending_before: Option<SvgDocument>,
}

impl SvgDrawState {
    pub fn new(doc: SvgDocument) -> Self {
        Self {
            doc, history: CanvasHistory::new(), tool: SvgTool::Select,
            active_layer: 0, selected: None,
            default_style: SvgStyle {
                fill: Some(Rgba8::new(59, 130, 246, 255)),
                stroke: Some(Rgba8::new(15, 23, 42, 255)),
                stroke_width: 2.0, opacity: 1.0,
            },
            drag: None, pending_before: None,
        }
    }

    pub(crate) fn sanitize_selection(&mut self) {
        if self.doc.layers.is_empty() { self.active_layer = 0; self.selected = None; return; }
        self.active_layer = self.active_layer.min(self.doc.layers.len() - 1);
        if let Some((li, si)) = self.selected {
            if li >= self.doc.layers.len() || si >= self.doc.layers[li].shapes.len() { self.selected = None; }
        }
    }

    pub(crate) fn capture_pending(&mut self) {
        if self.pending_before.is_none() { self.pending_before = Some(self.doc.clone()); }
    }

    pub(crate) fn commit_pending(&mut self) -> bool {
        if let Some(b) = self.pending_before.take() {
            if b != self.doc { self.history.push_if_changed(b); return true; }
        }
        false
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.history.undo(&self.doc) {
            self.doc = prev; self.drag = None; self.pending_before = None; self.sanitize_selection(); true
        } else { false }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.history.redo(&self.doc) {
            self.doc = next; self.drag = None; self.pending_before = None; self.sanitize_selection(); true
        } else { false }
    }

    /// Commits any in-progress shape/move/scale/freehand drag before leaving `Draw`.
    pub fn flush_pending_drag(&mut self) -> bool {
        let mut modified = self.commit_pending();
        if let Some(drag) = self.drag.take() {
            match drag {
                SvgDrag::Move { before, .. } | SvgDrag::Scale { before, .. } => {
                    if before != self.doc { self.history.push_if_changed(before); modified = true; }
                }
                SvgDrag::CreateShape { start, cur, shift } => {
                    if let Some((name, st, kind)) = self.build_shape_from_drag(start, cur, shift) {
                        let before = self.doc.clone();
                        if add_shape(&mut self.doc, self.active_layer, name, st, kind).is_some() {
                            self.selected = Some((self.active_layer, self.doc.layers[self.active_layer].shapes.len() - 1));
                            self.history.push_if_changed(before); modified = true;
                        }
                    }
                }
                SvgDrag::Freehand { pts } if pts.len() >= 2 => {
                    let before = self.doc.clone();
                    let mut st = self.default_style; st.fill = None;
                    if st.stroke.is_none() { st.stroke = Some(self.default_style.fill.unwrap_or(Rgba8::WHITE)); }
                    st.stroke_width = st.stroke_width.max(1.0);
                    if add_shape(&mut self.doc, self.active_layer, "Trazo", st, SvgShapeKind::Path { commands: pts_to_path_cmds(&pts) }).is_some() {
                        self.selected = Some((self.active_layer, self.doc.layers[self.active_layer].shapes.len() - 1));
                        self.history.push_if_changed(before); modified = true;
                    }
                }
                _ => {}
            }
        }
        modified
    }

    pub fn delete_selected_shape(&mut self) -> bool {
        let Some((li, si)) = self.selected else { return false };
        if self.doc.layers.get(li).is_some_and(|l| l.locked) { return false; }
        let before = self.doc.clone();
        if delete_shape(&mut self.doc, li, si).is_some() {
            self.history.push_if_changed(before); self.selected = None; true
        } else { false }
    }

    fn build_shape_from_drag(&self, start: (f32, f32), cur: (f32, f32), shift: bool) -> Option<(String, SvgStyle, SvgShapeKind)> {
        let (dx, dy) = (cur.0 - start.0, cur.1 - start.1);
        let (ex, ey) = if shift && matches!(self.tool, SvgTool::Rect | SvgTool::Ellipse) {
            let s = dx.abs().max(dy.abs());
            (start.0 + s * dx.signum(), start.1 + s * dy.signum())
        } else { cur };
        if (ex - start.0).hypot(ey - start.1) < 1.0 { return None; }
        let (lx, ly) = (start.0.min(ex), start.1.min(ey));
        let (w, h) = ((ex - start.0).abs().max(0.5), (ey - start.1).abs().max(0.5));
        match self.tool {
            SvgTool::Rect => Some(("Rectángulo".into(), self.default_style, SvgShapeKind::Rect { x: lx, y: ly, w, h, rx: 0.0 })),
            SvgTool::Ellipse => Some(("Elipse".into(), self.default_style, SvgShapeKind::Ellipse { cx: lx + w * 0.5, cy: ly + h * 0.5, rx: w * 0.5, ry: h * 0.5 })),
            SvgTool::Line => {
                let mut st = self.default_style; st.fill = None;
                if st.stroke.is_none() { st.stroke = Some(self.default_style.fill.unwrap_or(Rgba8::WHITE)); }
                st.stroke_width = st.stroke_width.max(1.0);
                Some(("Línea".into(), st, SvgShapeKind::Line { x1: start.0, y1: start.1, x2: cur.0, y2: cur.1 }))
            }
            _ => None,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, view: &mut SpriteStudioCanvas, modal_open: bool) -> bool {
        let mut modified = false;
        self.sanitize_selection();
        if !modal_open && !ui.ctx().wants_keyboard_input() {
            ui.input(|i| if !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.alt {
                if i.key_pressed(Key::V) { self.tool = SvgTool::Select; }
                else if i.key_pressed(Key::R) { self.tool = SvgTool::Rect; }
                else if i.key_pressed(Key::O) { self.tool = SvgTool::Ellipse; }
                else if i.key_pressed(Key::L) { self.tool = SvgTool::Line; }
                else if i.key_pressed(Key::P) { self.tool = SvgTool::Path; }
            });
        }
        egui::SidePanel::left("rml_draw_svg_tools").resizable(false).exact_width(136.0).frame(side_panel_frame()).show_inside(ui, |ui| {
            ui.label(RichText::new("Vectorial").strong().size(11.5).color(TEXT));
            ui.add_space(6.0);
            for (tool, icon, label, tip) in [
                (SvgTool::Select, StudioIcon::Cursor, "Seleccionar (V)", "Seleccionar, mover y escalar formas"),
                (SvgTool::Rect, StudioIcon::Rect, "Rectáng. (R)", "Arrastrar (Shift: cuadrado)"),
                (SvgTool::Ellipse, StudioIcon::Circle, "Elipse (O)", "Arrastrar (Shift: círculo)"),
                (SvgTool::Line, StudioIcon::Line, "Línea (L)", "Arrastrar para crear línea"),
                (SvgTool::Path, StudioIcon::Pencil, "Trazo (P)", "Trazo libre vectorial"),
            ] {
                if studio_tool_btn(ui, Some(icon), label, 28.0, self.tool == tool, false, true, ui.available_width(), tip).clicked() {
                    self.tool = tool;
                }
                ui.add_space(4.0);
            }
        });
        egui::SidePanel::right("rml_draw_svg_props").resizable(false).exact_width(248.0).frame(side_panel_frame()).show_inside(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("rml_draw_svg_scroll").auto_shrink([false, false]).show(ui, |ui| {
                modified |= show_style_card(self, ui);
                modified |= show_selected_shape_card(self, ui);
                modified |= show_layers_card(self, ui);
            });
        });
        egui::CentralPanel::default().frame(canvas_frame()).show_inside(ui, |ui| {
            let rect = ui.available_rect_before_wrap();
            let resp = ui.allocate_rect(rect, Sense::click_and_drag());
            let (fw, fh) = (self.doc.width.max(1.0), self.doc.height.max(1.0));
            view.apply_fit_if_needed_max(rect, fw, fh, MAX_DRAW_ZOOM);
            let pan_used = if modal_open { true } else { view.handle_zoom_pan_max(ui, rect, &resp, MAX_DRAW_ZOOM) };
            let sr = view.sprite_rect(rect, fw, fh);
            let ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
            let shift = ui.input(|i| i.modifiers.shift);
            if !modal_open && !pan_used { modified |= self.handle_canvas_pointer(ui, &resp, sr, view.zoom, ptr, shift); }
            let painter = ui.painter_at(rect);
            draw_dark_checkerboard(&painter, rect);
            painter.rect_filled(sr, Rounding::ZERO, PILL_BG.gamma_multiply(0.30));
            let clip = painter.with_clip_rect(sr);
            render_svg_document(&clip, &self.doc, sr, view.zoom);
            if let Some(SvgDrag::CreateShape { start, cur, shift: sh }) = &self.drag {
                if let Some((_, st, kind)) = self.build_shape_from_drag(*start, *cur, *sh) {
                    render_svg_shape(&clip, &SvgShape { id: 0, name: String::new(), visible: true, style: st, transform: Transform2D::default(), kind }, sr, view.zoom);
                }
            } else if let Some(SvgDrag::Freehand { pts }) = &self.drag {
                if pts.len() >= 2 {
                    let mut st = self.default_style; st.fill = None;
                    if st.stroke.is_none() { st.stroke = Some(self.default_style.fill.unwrap_or(Rgba8::WHITE)); }
                    st.stroke_width = st.stroke_width.max(1.0);
                    render_svg_shape(&clip, &SvgShape { id: 0, name: String::new(), visible: true, style: st, transform: Transform2D::default(), kind: SvgShapeKind::Path { commands: pts_to_path_cmds(pts) } }, sr, view.zoom);
                }
            }
            if let Some((li, si)) = self.selected {
                if let Some(s) = self.doc.layers.get(li).and_then(|l| l.shapes.get(si)) {
                    if let Some(br) = selection_screen_rect(s, sr, view.zoom) { draw_selection_overlay(&painter, br); }
                }
            }
            painter.rect_stroke(sr, Rounding::ZERO, Stroke::new(1.0_f32, Color32::from_white_alpha(64)));
            let layer_name = self.doc.layers.get(self.active_layer).map(|l| l.name.as_str()).unwrap_or("-");
            draw_info_pill(&painter, rect, &format!("{:.0}×{:.0} SVG · {}", fw, fh, layer_name));
            draw_canvas_hint(&painter, rect, "V/R/O/L/P: herramientas · Shift: proporción · Supr: borrar · Ctrl+Z/Y: deshacer/rehacer");
            SpriteStudioCanvas::draw_border(&painter, rect);
        });
        modified
    }

    fn handle_canvas_pointer(&mut self, ui: &Ui, resp: &egui::Response, sr: Rect, zoom: f32, ptr: Option<Pos2>, shift: bool) -> bool {
        let mut modified = false;
        let pressed = resp.hovered() && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        let down = ui.input(|i| i.pointer.primary_down());
        let active_editable = self.doc.layers.get(self.active_layer).is_some_and(|l| l.visible && !l.locked);
        if pressed {
            if let Some(p) = ptr {
                let dp = screen_to_doc(sr, zoom, p);
                match self.tool {
                    SvgTool::Select => {
                        if let Some((li, si)) = self.selected {
                            if let Some(shape) = self.doc.layers.get(li).and_then(|l| l.shapes.get(si)) {
                                if let Some(br) = selection_screen_rect(shape, sr, zoom) {
                                    if let Some(h) = pick_handle(br, p) {
                                        if let Some((x0, y0, x1, y1)) = shape_bounds(shape) {
                                            self.drag = Some(SvgDrag::Scale {
                                                li, si, _handle: h,
                                                center: ((x0 + x1) * 0.5, (y0 + y1) * 0.5),
                                                half: (((x1 - x0) * 0.5).max(1.0), ((y1 - y0) * 0.5).max(1.0)),
                                                init_tf: shape.transform, before: self.doc.clone(),
                                            });
                                            return false;
                                        }
                                    }
                                }
                            }
                        }
                        self.selected = pick_shape_at(&self.doc, dp.0, dp.1, (6.0 / zoom.max(0.1)).max(1.5));
                        if let Some((li, si)) = self.selected {
                            self.active_layer = li;
                            self.drag = Some(SvgDrag::Move { li, si, last: dp, before: self.doc.clone() });
                        }
                    }
                    SvgTool::Rect | SvgTool::Ellipse | SvgTool::Line if active_editable => {
                        self.drag = Some(SvgDrag::CreateShape { start: dp, cur: dp, shift });
                    }
                    SvgTool::Path if active_editable => { self.drag = Some(SvgDrag::Freehand { pts: vec![dp] }); }
                    _ => {}
                }
            }
        } else if down && self.drag.is_some() {
            if let Some(p) = ptr {
                let dp = screen_to_doc(sr, zoom, p);
                match self.drag.as_mut() {
                    Some(SvgDrag::Move { li, si, last, .. }) => {
                        let (dx, dy) = (dp.0 - last.0, dp.1 - last.1);
                        if dx.abs() > 1e-4 || dy.abs() > 1e-4 { translate_shape(&mut self.doc, *li, *si, dx, dy); *last = dp; }
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    }
                    Some(SvgDrag::Scale { li, si, center, half, init_tf, .. }) => {
                        if let Some(s) = self.doc.layers.get_mut(*li).and_then(|l| l.shapes.get_mut(*si)) {
                            let (mut fx, mut fy) = (((dp.0 - center.0).abs() / half.0).clamp(0.05, 50.0), ((dp.1 - center.1).abs() / half.1).clamp(0.05, 50.0));
                            if shift { let u = fx.max(fy); fx = u; fy = u; }
                            s.transform.sx = init_tf.sx * fx; s.transform.sy = init_tf.sy * fy;
                        }
                    }
                    Some(SvgDrag::CreateShape { cur, shift: sh, .. }) => { *cur = dp; *sh = shift; }
                    Some(SvgDrag::Freehand { pts }) => {
                        if pts.last().is_none_or(|&(lx, ly)| (dp.0 - lx).hypot(dp.1 - ly) >= 2.0) { pts.push(dp); }
                    }
                    None => {}
                }
            }
        } else if !down && self.drag.is_some() {
            match self.drag.take() {
                Some(SvgDrag::Move { before, .. }) | Some(SvgDrag::Scale { before, .. }) => {
                    if before != self.doc { self.history.push_if_changed(before); modified = true; }
                }
                Some(SvgDrag::CreateShape { start, cur, shift: sh }) => {
                    if let Some((name, st, kind)) = self.build_shape_from_drag(start, cur, sh) {
                        let before = self.doc.clone();
                        if add_shape(&mut self.doc, self.active_layer, name, st, kind).is_some() {
                            self.selected = Some((self.active_layer, self.doc.layers[self.active_layer].shapes.len() - 1));
                            self.history.push_if_changed(before); modified = true;
                        }
                    }
                }
                Some(SvgDrag::Freehand { pts }) if pts.len() >= 2 => {
                    let before = self.doc.clone();
                    let mut st = self.default_style; st.fill = None;
                    if st.stroke.is_none() { st.stroke = Some(self.default_style.fill.unwrap_or(Rgba8::WHITE)); }
                    st.stroke_width = st.stroke_width.max(1.0);
                    if add_shape(&mut self.doc, self.active_layer, "Trazo", st, SvgShapeKind::Path { commands: pts_to_path_cmds(&pts) }).is_some() {
                        self.selected = Some((self.active_layer, self.doc.layers[self.active_layer].shapes.len() - 1));
                        self.history.push_if_changed(before); modified = true;
                    }
                }
                _ => {}
            }
        }
        modified
    }
}
