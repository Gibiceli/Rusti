use crate::anim_editor::{AnimEditOutcome, AnimEditorState};
pub use crate::costume_pivot::studio_badge_text;
use crate::costume_pivot::{base_pivot_to_frame_pivot, frame_pivot_to_base_pivot, tool_hint, tool_label};
use crate::costume_visual_editor::{apply_pivot_preset, clamp_nineslice, CanvasEditOutput, CanvasFrameContext, PivotPreset, StudioCanvasState, StudioTool};
use crate::editor_icons::{icon_text_button, small_icon_button, tool_icon_button, StudioIcon, STUDIO_ACCENT, STUDIO_BG, STUDIO_BORDER, STUDIO_GUIDE_CYAN, STUDIO_MUTED, STUDIO_PANEL, STUDIO_TEXT};
use crate::history::{HistoryScope, HistorySnapshot};
use crate::strip_importer_modal::{ImportTab, StripImporterModal};
use crate::studio_history::{delete_costume_in_memory, rename_costume_in_memory, stage_atlas_import, stage_duplicate_costume, stage_import_costume, CostumeStudioSnapshot};
use crate::RustiEditorApp;
use eframe::egui::{self, Key, RichText, Rounding, Stroke, Ui};
use rusti_player::costume_metrics::costume_world_metrics;
use rusti_player::nineslice::NineSlice;

pub struct CostumeStudioState {
    pub canvas: StudioCanvasState, pub anim: AnimEditorState, pub importer: StripImporterModal,
    rename_active: bool, rename_buf: String, last_key: (String, usize),
    pending_before: Option<(String, CostumeStudioSnapshot)>,
}

impl Default for CostumeStudioState {
    fn default() -> Self {
        Self { canvas: StudioCanvasState::default(), anim: AnimEditorState::default(), importer: StripImporterModal::default(), rename_active: false, rename_buf: String::new(), last_key: (String::new(), 0), pending_before: None }
    }
}

#[derive(Default)]
struct StudioEdits {
    pivot: Option<(f32, f32)>, commit_pivot: bool,
    slice: Option<Option<NineSlice>>, commit_slice: bool,
    svg_scale: Option<Option<u8>>, costume_op: Option<u8>,
}

fn layer_row(ui: &mut Ui, label: &str, visible: &mut bool) {
    ui.horizontal(|ui| {
        let icon = if *visible { StudioIcon::EyeOpen } else { StudioIcon::EyeClosed };
        if small_icon_button(ui, icon, *visible, 20.0, if *visible { "Ocultar capa" } else { "Mostrar capa" }).clicked() { *visible = !*visible; }
        if ui.add(egui::Label::new(RichText::new(label).size(11.5).color(if *visible { STUDIO_TEXT } else { STUDIO_MUTED })).sense(egui::Sense::click())).clicked() { *visible = !*visible; }
    });
}
impl CostumeStudioState {
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() { return; }
        ctx.input(|i| {
            if i.modifiers.ctrl || i.modifiers.command || i.modifiers.alt { return; }
            if i.key_pressed(Key::V) { self.canvas.tool = StudioTool::ViewPan; }
            else if i.key_pressed(Key::P) { self.canvas.tool = StudioTool::Pivot; }
            else if i.key_pressed(Key::N) { self.canvas.tool = StudioTool::NineSlice; }
            else if i.key_pressed(Key::G) { self.canvas.layers.grid = !self.canvas.layers.grid; }
            else if i.key_pressed(Key::S) { self.canvas.snap_enabled = !self.canvas.snap_enabled; }
            else if i.key_pressed(Key::H) { self.canvas.layers.hitbox = !self.canvas.layers.hitbox; }
            else if i.key_pressed(Key::O) { self.canvas.layers.onion_skin = !self.canvas.layers.onion_skin; }
        });
    }
    fn capture_pending(&mut self, obj: &rusti_player::project::SpriteDef) {
        if self.pending_before.as_ref().is_none_or(|(n, _)| n != &obj.name) {
            self.pending_before = Some((obj.name.clone(), CostumeStudioSnapshot::from_sprite(obj)));
        }
    }
    fn show_right_panel(&mut self, ui: &mut Ui, obj: &rusti_player::project::SpriteDef, disp_idx: usize, ww: f32, wh: f32, px: f32, py: f32, edits: &mut StudioEdits) {
        let has_costumes = !obj.costumes.is_empty();
        let cref_opt = obj.costumes.get(disp_idx);
        ui.label(RichText::new("Capas de vista").strong().size(11.5).color(STUDIO_TEXT));
        let l = &mut self.canvas.layers;
        for (lbl, flag) in [("Sprite / Frame", &mut l.sprite), ("Papel cebolla", &mut l.onion_skin), ("Hitbox 1:1", &mut l.hitbox), ("Guías Nine-Slice", &mut l.nineslice), ("Pivote y ejes", &mut l.pivot), ("Rejilla", &mut l.grid)] { layer_row(ui, lbl, flag); }
        ui.separator();
        if let Some(c) = cref_opt {
            if c.data_format.eq_ignore_ascii_case("svg") {
                ui.label(RichText::new("Calidad SVG").strong().size(11.5).color(STUDIO_TEXT));
                ui.horizontal_wrapped(|ui| {
                    if ui.selectable_label(c.svg_scale.is_none(), "Auto").clicked() && c.svg_scale.is_some() { edits.svg_scale = Some(None); }
                    for s in [1u8, 2, 4, 8] { if ui.selectable_label(c.svg_scale == Some(s), format!("{}x", s)).clicked() && c.svg_scale != Some(s) { edits.svg_scale = Some(Some(s)); } }
                });
                ui.separator();
            }
            ui.label(RichText::new("Pivote (ox, oy)").strong().size(11.5).color(STUDIO_TEXT));
            let (mut ox, mut oy) = (px, py);
            ui.horizontal(|ui| {
                ui.label(RichText::new("X").small().color(STUDIO_MUTED)); let cx = ui.add(egui::DragValue::new(&mut ox).speed(0.5).range(-512.0..=2048.0));
                ui.label(RichText::new("Y").small().color(STUDIO_MUTED)); let cy = ui.add(egui::DragValue::new(&mut oy).speed(0.5).range(-512.0..=2048.0));
                if cx.drag_started() || cy.drag_started() { self.capture_pending(obj); }
                if cx.changed() || cy.changed() { self.capture_pending(obj); edits.pivot = Some((ox, oy)); }
                if cx.drag_stopped() || cy.drag_stopped() || cx.lost_focus() || cy.lost_focus() { edits.commit_pivot = true; }
            });
            ui.horizontal_wrapped(|ui| {
                for (lbl, pr) in [("Centro", PivotPreset::Center), ("Base-Centro", PivotPreset::BottomCenter), ("Arriba-Izq", PivotPreset::TopLeft)] {
                    if ui.small_button(lbl).clicked() { self.capture_pending(obj); edits.pivot = Some(apply_pivot_preset(pr, ww, wh)); edits.commit_pivot = true; }
                }
            });
            ui.separator();
            ui.label(RichText::new("Nine-Slice").strong().size(11.5).color(STUDIO_TEXT));
            let mut ns_on = c.nine_slice.is_some();
            if ui.checkbox(&mut ns_on, "Activar bordes fijos").changed() {
                self.capture_pending(obj);
                edits.slice = Some(if ns_on { Some(clamp_nineslice(NineSlice::new(8.0, 8.0, 8.0, 8.0), ww, wh)) } else { None });
                edits.commit_slice = true;
            }
            if let Some(mut ns) = c.nine_slice {
                egui::Grid::new("studio_ns_grid").num_columns(4).spacing([6.0, 3.0]).show(ui, |ui| {
                    ui.label(RichText::new("Izq").small().color(STUDIO_MUTED)); let dl = ui.add(egui::DragValue::new(&mut ns.l).speed(0.5).range(0.0..=ww));
                    ui.label(RichText::new("Der").small().color(STUDIO_MUTED)); let dr = ui.add(egui::DragValue::new(&mut ns.r).speed(0.5).range(0.0..=ww)); ui.end_row();
                    ui.label(RichText::new("Arr").small().color(STUDIO_MUTED)); let dt = ui.add(egui::DragValue::new(&mut ns.t).speed(0.5).range(0.0..=wh));
                    ui.label(RichText::new("Aba").small().color(STUDIO_MUTED)); let db = ui.add(egui::DragValue::new(&mut ns.b).speed(0.5).range(0.0..=wh)); ui.end_row();
                    if dl.changed() || dr.changed() || dt.changed() || db.changed() { self.capture_pending(obj); edits.slice = Some(Some(clamp_nineslice(ns, ww, wh))); }
                    if dl.drag_stopped() || dr.drag_stopped() || dt.drag_stopped() || db.drag_stopped() || dl.lost_focus() || dr.lost_focus() || dt.lost_focus() || db.lost_focus() { edits.commit_slice = true; }
                });
            }
            ui.separator();
        }
        ui.label(RichText::new("Rejilla e Imán").strong().size(11.5).color(STUDIO_TEXT));
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.canvas.snap_enabled, "Imán");
            egui::ComboBox::from_id_salt("studio_grid_step").width(68.0).selected_text(format!("{:.0} px", self.canvas.grid_step)).show_ui(ui, |ui| {
                for step in [4.0, 8.0, 16.0, 32.0] { ui.selectable_value(&mut self.canvas.grid_step, step, format!("{:.0} px", step)); }
            });
        });
        ui.separator();
        ui.label(RichText::new("Disfraz activo").strong().size(11.5).color(STUDIO_TEXT));
        ui.horizontal_wrapped(|ui| {
            if has_costumes && small_icon_button(ui, StudioIcon::Duplicate, false, 24.0, "Duplicar disfraz").clicked() { edits.costume_op = Some(2); }
            if has_costumes && obj.costumes.len() > 1 && small_icon_button(ui, StudioIcon::Trash, false, 24.0, "Borrar disfraz").clicked() { edits.costume_op = Some(3); }
            if has_costumes && ui.small_button("Renombrar").clicked() { self.rename_active = true; self.rename_buf = obj.costumes[disp_idx].name.clone(); }
        });
        if self.rename_active && has_costumes {
            ui.horizontal(|ui| {
                let ed = ui.add(egui::TextEdit::singleline(&mut self.rename_buf).desired_width(136.0));
                if (ed.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) || ui.small_button("OK").clicked() { edits.costume_op = Some(4); }
            });
        }
    }
}

impl RustiEditorApp {
    pub(crate) fn handle_costume_studio_frame(&mut self, ui: &mut Ui, si: usize, node_name: &str) {
        let ctx = ui.ctx().clone();
        self.costume_studio.handle_shortcuts(&ctx);
        if let Some(req) = self.costume_studio.importer.show(&ctx) {
            let before = CostumeStudioSnapshot::from_sprite(&self.viewport.engine.project.objects[si]);
            let res = stage_atlas_import(&mut self.viewport.engine.project.objects[si], req, &mut self.dirty_state);
            match res {
                Ok((msg, _)) => {
                    let obj = &self.viewport.engine.project.objects[si];
                    self.history.record(HistoryScope::Costume(obj.name.clone()), HistorySnapshot::Costume(before), &HistorySnapshot::Costume(CostumeStudioSnapshot::from_sprite(obj)));
                    self.costume_studio.anim.exit_anim_preview();
                    self.viewport.reload_textures_now(&ctx); self.viewport.sync_object_preview(si);
                    self.sync_blocks_costume_anim_lists(si);
                    self.status = format!("{} (sin guardar)", msg);
                }
                Err(e) => self.status = e,
            }
            return;
        }
        let obj = self.viewport.engine.project.objects[si].clone();
        let cur_idx = obj.current_costume.min(obj.costumes.len().saturating_sub(1));
        let active_anim = self.costume_studio.anim.active_frames(&obj);
        let disp_ci = active_anim.as_ref().map(|a| a.costume_idx.min(obj.costumes.len().saturating_sub(1))).unwrap_or(cur_idx);
        if self.costume_studio.last_key != (obj.name.clone(), disp_ci) { self.costume_studio.last_key = (obj.name.clone(), disp_ci); self.costume_studio.canvas.fit_requested = true; self.costume_studio.rename_active = false; }
        let disp_tex = self.viewport.costume_texture(si, disp_ci).cloned();
        let onion_tex = active_anim.as_ref().and_then(|a| a.onion_costume_idx).and_then(|ci| self.viewport.costume_texture(si, ci).cloned());
        let cref_opt = obj.costumes.get(disp_ci);
        let tsz = disp_tex.as_ref().map(|t| { let v = t.size_vec2(); (v.x, v.y) });
        let tsz_u = disp_tex.as_ref().map(|t| { let [w, h] = t.size(); (w, h) });
        let (ww, wh, px, py) = cref_opt.map(|c| costume_world_metrics(c, tsz)).unwrap_or((64.0, 64.0, 32.0, 32.0));
        let active_atlas = active_anim.as_ref().and_then(|a| a.atlas);
        let (disp_w, disp_h, disp_px, disp_py) = if let Some(af) = active_atlas {
            let (lw, lh) = rusti_player::animation::atlas_frame_logical_size(&af);
            let (fpx, fpy) = base_pivot_to_frame_pivot(px, py, ww, wh, lw, lh);
            (lw, lh, fpx, fpy)
        } else { (ww, wh, px, py) };
        let atlas_frame_dims = active_atlas.map(|af| rusti_player::animation::atlas_frame_logical_size(&af));
        let mut edits = StudioEdits::default();
        egui::Frame::none().fill(STUDIO_PANEL).stroke(Stroke::new(1.0_f32, STUDIO_BORDER)).inner_margin(egui::Margin::symmetric(8.0, 5.0)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{} / {}", obj.name, node_name)).strong().color(STUDIO_TEXT).size(12.5));
                if !obj.costumes.is_empty() {
                    let sel_name = obj.costumes.get(cur_idx).map(|c| c.name.as_str()).unwrap_or("-");
                    egui::ComboBox::from_id_salt("studio_costume_pick").width(120.0).selected_text(sel_name).show_ui(ui, |ui| {
                        for (ci, c) in obj.costumes.iter().enumerate() { if ui.selectable_label(ci == cur_idx && active_anim.is_none(), &c.name).clicked() { self.costume_studio.anim.exit_anim_preview(); self.viewport.engine.project.objects[si].current_costume = ci; self.dirty_state.mark_object_dirty(&obj.name); self.viewport.sync_object_preview(si); } }
                    });
                }
                if let Some(c) = cref_opt { let badge = studio_badge_text(c, tsz_u, active_anim.as_ref().and_then(|a| a.atlas), ww, wh); let col = if active_anim.is_none() && c.data_format.eq_ignore_ascii_case("svg") && c.svg_scale.is_none() { STUDIO_GUIDE_CYAN } else { STUDIO_MUTED }; ui.separator(); ui.label(RichText::new(badge).monospace().size(11.0).color(col)); }
                ui.separator();
                if icon_text_button(ui, StudioIcon::Import, "+ Importar PNG / SVG", false).clicked() { edits.costume_op = Some(1); }
                if icon_text_button(ui, StudioIcon::XmlAtlas, "Importar XML / Strip", false).clicked() { self.costume_studio.importer.open_modal(ImportTab::SparrowXml); }
                ui.separator();
                if small_icon_button(ui, StudioIcon::ZoomFit, false, 22.0, "Encajar vista").clicked() { self.costume_studio.canvas.fit_requested = true; }
                if small_icon_button(ui, StudioIcon::ZoomIn, false, 22.0, "Acercar").clicked() { self.costume_studio.canvas.zoom = (self.costume_studio.canvas.zoom * 1.25).clamp(0.25, 16.0); }
                if ui.small_button("100%").clicked() { self.costume_studio.canvas.zoom = 1.0; self.costume_studio.canvas.pan = egui::Vec2::ZERO; }
                if small_icon_button(ui, StudioIcon::ZoomOut, false, 22.0, "Alejar").clicked() { self.costume_studio.canvas.zoom = (self.costume_studio.canvas.zoom / 1.25).clamp(0.25, 16.0); }
                ui.separator();
                let sc_btn = egui::Button::new(RichText::new("Escena").size(11.5).color(if self.show_scene_in_studio { egui::Color32::WHITE } else { STUDIO_TEXT })).fill(if self.show_scene_in_studio { STUDIO_ACCENT.gamma_multiply(0.35) } else { STUDIO_PANEL });
                if ui.add(sc_btn).on_hover_text("Mostrar u ocultar el panel global de Escena e Inspector").clicked() { self.show_scene_in_studio = !self.show_scene_in_studio; }
            });
        });

        let body_h = (ui.available_height() - 166.0).max(200.0);
        ui.allocate_ui(egui::Vec2::new(ui.available_width(), body_h), |ui| {
            ui.horizontal_top(|ui| {
                egui::Frame::none().fill(STUDIO_PANEL).stroke(Stroke::new(1.0_f32, STUDIO_BORDER)).inner_margin(egui::Margin::symmetric(5.0, 6.0)).show(ui, |ui| {
                    ui.set_width(30.0); ui.set_min_height(body_h - 14.0);
                    ui.vertical_centered(|ui| {
                        let st = &mut self.costume_studio.canvas;
                        if tool_icon_button(ui, StudioIcon::SelectPan, st.tool == StudioTool::ViewPan, "Vista / Pan (V): arrastra para mover el lienzo y usa la rueda para zoom").clicked() { st.tool = StudioTool::ViewPan; }
                        if tool_icon_button(ui, StudioIcon::Pivot, st.tool == StudioTool::Pivot, "Pivote (P): mueve el punto de origen/giro del sprite").clicked() { st.tool = StudioTool::Pivot; }
                        if tool_icon_button(ui, StudioIcon::NineSlice, st.tool == StudioTool::NineSlice, "Nine-Slice (N): define bordes que no se estiran para botones/UI").clicked() { st.tool = StudioTool::NineSlice; }
                        ui.separator();
                        if tool_icon_button(ui, StudioIcon::Grid, st.layers.grid, "Rejilla (G): muestra u oculta la cuadrícula guía sobre el sprite").clicked() { st.layers.grid = !st.layers.grid; }
                        if tool_icon_button(ui, StudioIcon::MagnetSnap, st.snap_enabled, "Imán (S): ajusta automáticamente a bordes, centro y rejilla").clicked() { st.snap_enabled = !st.snap_enabled; }
                        if tool_icon_button(ui, StudioIcon::Hitbox, st.layers.hitbox, "Hitbox 1:1 (H): muestra la colisión real superpuesta al sprite").clicked() { st.layers.hitbox = !st.layers.hitbox; }
                        if tool_icon_button(ui, StudioIcon::OnionSkin, st.layers.onion_skin, "Papel cebolla (O): muestra el frame anterior translúcido").clicked() { st.layers.onion_skin = !st.layers.onion_skin; }
                    });
                });
                let right_w = 252.0;
                let center_w = (ui.available_width() - right_w - 14.0).max(180.0);
                ui.vertical(|ui| {
                    ui.set_width(center_w);
                    let banner_h = if let Some(ref aa) = active_anim {
                        let atlas_nm = obj.costumes.get(disp_ci).map(|c| c.name.as_str()).unwrap_or("?");
                        egui::Frame::none().fill(STUDIO_ACCENT.gamma_multiply(0.18)).stroke(Stroke::new(1.0_f32, STUDIO_ACCENT)).rounding(Rounding::same(3.0)).inner_margin(egui::Margin::symmetric(8.0, 3.0)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("Animación: {} (Atlas: {})", aa.anim_name, atlas_nm)).strong().size(11.5).color(STUDIO_TEXT));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("Volver al disfraz").clicked() { self.costume_studio.anim.exit_anim_preview(); }
                                });
                            });
                        });
                        28.0
                    } else { 0.0 };
                    let canvas_out = ui.allocate_ui(egui::Vec2::new(center_w, (body_h - 24.0 - banner_h).max(140.0)), |ui| {
                        if obj.costumes.is_empty() {
                            ui.painter().rect_filled(ui.max_rect(), 0.0, STUDIO_BG);
                            ui.centered_and_justified(|ui| ui.label(RichText::new("Sin disfraces. Usa + Importar PNG / SVG o Importar XML / Strip.").color(STUDIO_MUTED)));
                            return CanvasEditOutput::default();
                        }
                        self.costume_studio.canvas.show(ui, CanvasFrameContext {
                            obj: &obj, display_costume_idx: disp_ci, tex: disp_tex.as_ref(),
                            active_atlas: active_anim.as_ref().and_then(|a| a.atlas),
                            onion_tex: onion_tex.as_ref(), onion_atlas: active_anim.as_ref().and_then(|a| a.onion_atlas),
                        })
                    }).inner;
                    if let Some(p) = canvas_out.pivot_changed { self.costume_studio.capture_pending(&obj); edits.pivot = Some(p); }
                    if canvas_out.pivot_committed { edits.commit_pivot = true; }
                    if let Some(ns) = canvas_out.slice_changed { self.costume_studio.capture_pending(&obj); edits.slice = Some(Some(ns)); }
                    if canvas_out.slice_committed { edits.commit_slice = true; }
                    egui::Frame::none().fill(STUDIO_PANEL).stroke(Stroke::new(1.0_f32, STUDIO_BORDER)).inner_margin(egui::Margin::symmetric(8.0, 2.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let xy = self.costume_studio.canvas.cursor_sprite_pos.map(|(x, y)| format!("X:{:.0} Y:{:.0}", x, y)).unwrap_or_else(|| "X:- Y:-".into());
                            ui.label(RichText::new(xy).monospace().size(10.5).color(STUDIO_TEXT)); ui.separator();
                            ui.label(RichText::new(format!("{:.0}%", self.costume_studio.canvas.zoom * 100.0)).monospace().size(10.5).color(STUDIO_MUTED)); ui.separator();
                            ui.label(RichText::new(format!("{} · Imán:{} — {}", tool_label(self.costume_studio.canvas.tool), if self.costume_studio.canvas.snap_enabled { "ON" } else { "OFF" }, tool_hint(self.costume_studio.canvas.tool))).size(10.5).color(STUDIO_MUTED));
                        });
                    });
                });
                egui::Frame::none().fill(STUDIO_PANEL).stroke(Stroke::new(1.0_f32, STUDIO_BORDER)).inner_margin(egui::Margin::symmetric(8.0, 6.0)).show(ui, |ui| {
                    ui.set_width(right_w - 16.0); ui.set_min_width(right_w - 16.0); ui.set_min_height(body_h - 14.0);
                    ui.vertical(|ui| {
                        ui.set_width(right_w - 16.0);
                        egui::ScrollArea::vertical().id_salt("studio_right_scroll").max_height((body_h - 16.0).max(120.0)).auto_shrink([false, false]).show(ui, |ui| { self.costume_studio.show_right_panel(ui, &obj, disp_ci, disp_w, disp_h, disp_px, disp_py, &mut edits); });
                    });
                });
            });
        });

        let anim_out = self.costume_studio.anim.show(ui, &obj, |ci| self.viewport.costume_texture(si, ci));
        if let Some(c) = cref_opt.filter(|c| c.data_format.eq_ignore_ascii_case("svg") && c.svg_scale.is_none()) {
            let _ = c;
            self.viewport.request_dynamic_svg_upgrade(&ctx, (si, disp_ci), ww.max(wh) * self.costume_studio.canvas.zoom * ctx.pixels_per_point());
        }
        self.apply_studio_edits(&ctx, si, disp_ci, tsz, (ww, wh), atlas_frame_dims, edits, anim_out);
    }

    fn sync_blocks_costume_anim_lists(&mut self, si: usize) {
        if let Some(o) = self.viewport.engine.project.objects.get(si) {
            self.blocks_canvas.available_costumes = o.costumes.iter().map(|c| c.name.clone()).collect();
            self.blocks_canvas.available_animations = o.animations.iter().map(|a| a.name.clone()).collect();
        }
    }

    fn commit_studio_history(&mut self, si: usize, fallback_before: Option<CostumeStudioSnapshot>) {
        let obj = &self.viewport.engine.project.objects[si];
        let before = self.costume_studio.pending_before.take().filter(|(n, _)| n == &obj.name).map(|(_, s)| s).or(fallback_before);
        if let Some(b) = before {
            let after = HistorySnapshot::Costume(CostumeStudioSnapshot::from_sprite(obj));
            self.history.record(HistoryScope::Costume(obj.name.clone()), HistorySnapshot::Costume(b), &after);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_studio_edits(&mut self, ctx: &egui::Context, si: usize, disp_ci: usize, tsz: Option<(f32, f32)>, base_dims: (f32, f32), atlas_dims: Option<(f32, f32)>, edits: StudioEdits, anim_out: AnimEditOutcome) {
        let obj_name = self.viewport.engine.project.objects[si].name.clone();
        let mut sync_vp = false;
        if let Some((ox, oy)) = edits.pivot {
            let (base_ox, base_oy) = match atlas_dims {
                Some((lw, lh)) => frame_pivot_to_base_pivot(ox, oy, lw, lh, base_dims.0, base_dims.1),
                None => (ox, oy),
            };
            let obj = &mut self.viewport.engine.project.objects[si];
            if let Some(c) = obj.costumes.get_mut(disp_ci) {
                let res = if c.data_format.eq_ignore_ascii_case("svg") { 1.0 } else { c.bitmap_resolution.max(0.5) };
                c.rotation_center_x = base_ox * res; c.rotation_center_y = base_oy * res; c.has_rotation_center = true;
            }
            if let Some(t) = tsz { self.viewport.engine.set_costume_texture_metrics(si, disp_ci, t.0 as usize, t.1 as usize); }
            self.dirty_state.mark_object_dirty(&obj_name); sync_vp = true;
            if edits.commit_pivot { self.commit_studio_history(si, None); self.status = format!("Pivote actualizado ({:.1}, {:.1}) — sin guardar", ox, oy); }
        }
        if let Some(slice_opt) = edits.slice {
            if let Some(c) = self.viewport.engine.project.objects[si].costumes.get_mut(disp_ci) { c.nine_slice = slice_opt; }
            self.dirty_state.mark_object_dirty(&obj_name); sync_vp = true;
            if edits.commit_slice { self.commit_studio_history(si, None); self.status = if slice_opt.is_some() { "Nine-Slice actualizado — sin guardar".into() } else { "Nine-Slice desactivado — sin guardar".into() }; }
        }
        if let Some(scale_opt) = edits.svg_scale {
            let before = CostumeStudioSnapshot::from_sprite(&self.viewport.engine.project.objects[si]);
            if let Some(c) = self.viewport.engine.project.objects[si].costumes.get_mut(disp_ci) { c.svg_scale = scale_opt; }
            self.dirty_state.mark_object_dirty(&obj_name);
            self.commit_studio_history(si, Some(before));
            self.viewport.reload_textures_now(ctx); sync_vp = true;
            self.status = match scale_opt { None => "Calidad SVG: Auto — sin guardar".into(), Some(s) => format!("Calidad SVG: {}x — sin guardar", s) };
        }
        if let Some(anims) = anim_out.anims {
            let before = if anim_out.commit_history { Some(CostumeStudioSnapshot::from_sprite(&self.viewport.engine.project.objects[si])) } else { self.costume_studio.capture_pending(&self.viewport.engine.project.objects[si]); None };
            self.viewport.engine.project.objects[si].animations = anims;
            self.dirty_state.mark_object_dirty(&obj_name); sync_vp = true; self.sync_blocks_costume_anim_lists(si);
            if anim_out.commit_history { self.commit_studio_history(si, before); self.status = format!("{} — sin guardar", if anim_out.label.is_empty() { "Animaciones actualizadas" } else { anim_out.label }); }
        }
        if let Some(op) = edits.costume_op {
            let before = CostumeStudioSnapshot::from_sprite(&self.viewport.engine.project.objects[si]);
            let res = match op {
                1 => rfd::FileDialog::new().add_filter("Imágenes", &["png", "svg"]).pick_file().map(|p| stage_import_costume(&self.project_path, &mut self.viewport.engine.project.objects[si], &p, &mut self.dirty_state).map(|_| "Disfraz importado (sin guardar)".to_string())),
                2 => Some(stage_duplicate_costume(&self.project_path, &mut self.viewport.engine.project.objects[si], disp_ci, &mut self.dirty_state).map(|_| "Disfraz duplicado (sin guardar)".to_string())),
                3 => Some(delete_costume_in_memory(&mut self.viewport.engine.project.objects[si], disp_ci, &mut self.dirty_state).map(|_| "Disfraz eliminado (sin guardar)".to_string())),
                4 => { self.costume_studio.rename_active = false; Some(rename_costume_in_memory(&mut self.viewport.engine.project.objects[si], disp_ci, &self.costume_studio.rename_buf, &mut self.dirty_state).map(|n| format!("Renombrado a '{}' (sin guardar)", n))) }
                _ => None,
            };
            if let Some(Ok(msg)) = res { if op != 4 { self.costume_studio.anim.exit_anim_preview(); } self.commit_studio_history(si, Some(before)); self.viewport.reload_textures_now(ctx); sync_vp = true; self.sync_blocks_costume_anim_lists(si); self.status = msg; }
            else if let Some(Err(e)) = res { self.status = e; }
        }
        if sync_vp { self.viewport.sync_object_preview(si); }
    }
}
