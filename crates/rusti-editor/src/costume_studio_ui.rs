use crate::anim_editor::AnimEditorState;
use crate::costume_manager::{delete_costume, duplicate_costume, import_costume_file, rename_costume};
use crate::costume_persist::{save_costume_nineslice, save_costume_pivot, save_costume_svg_scale, save_object_animations};
use crate::costume_visual_editor::{apply_pivot_preset, clamp_nineslice, CanvasEditOutput, CanvasFrameContext, PivotPreset, StudioCanvasState, StudioTool};
use crate::editor_icons::{icon_text_button, small_icon_button, tool_icon_button, StudioIcon, STUDIO_BG, STUDIO_BORDER, STUDIO_GUIDE_CYAN, STUDIO_MUTED, STUDIO_PANEL, STUDIO_TEXT};
use crate::project_io::compute_folder_signature;
use crate::strip_importer_modal::{ImportTab, StripImporterModal};
use crate::RustiEditorApp;
use eframe::egui::{self, Key, RichText, Stroke, Ui};
use rusti_player::costume_metrics::costume_world_metrics;
use rusti_player::nineslice::NineSlice;

pub struct CostumeStudioState {
    pub canvas: StudioCanvasState, pub anim: AnimEditorState, pub importer: StripImporterModal,
    rename_active: bool, rename_buf: String, last_key: (String, usize),
}

impl Default for CostumeStudioState {
    fn default() -> Self {
        Self { canvas: StudioCanvasState::default(), anim: AnimEditorState::default(), importer: StripImporterModal::default(), rename_active: false, rename_buf: String::new(), last_key: (String::new(), 0) }
    }
}

#[derive(Default)]
struct StudioEdits {
    pivot: Option<(f32, f32)>, commit_pivot: bool,
    slice: Option<Option<NineSlice>>, commit_slice: bool,
    svg_scale: Option<Option<u8>>, costume_op: Option<u8>,
}

fn tool_label(t: StudioTool) -> &'static str {
    match t { StudioTool::ViewPan => "Vista/Pan", StudioTool::Pivot => "Pivote", StudioTool::NineSlice => "Nine-Slice" }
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

    fn show_right_panel(&mut self, ui: &mut Ui, obj: &rusti_player::project::SpriteDef, cur_idx: usize, ww: f32, wh: f32, px: f32, py: f32, edits: &mut StudioEdits) {
        let has_costumes = !obj.costumes.is_empty();
        let cref_opt = obj.costumes.get(cur_idx);
        ui.label(RichText::new("Capas de vista").strong().size(11.5).color(STUDIO_TEXT));
        let l = &mut self.canvas.layers;
        for (lbl, flag) in [("Sprite / Frame", &mut l.sprite), ("Papel cebolla", &mut l.onion_skin), ("Hitbox 1:1", &mut l.hitbox), ("Guías Nine-Slice", &mut l.nineslice), ("Pivote y ejes", &mut l.pivot), ("Rejilla", &mut l.grid)] {
            layer_row(ui, lbl, flag);
        }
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
                ui.label(RichText::new("X").small().color(STUDIO_MUTED));
                let cx = ui.add(egui::DragValue::new(&mut ox).speed(0.5).range(-512.0..=2048.0));
                ui.label(RichText::new("Y").small().color(STUDIO_MUTED));
                let cy = ui.add(egui::DragValue::new(&mut oy).speed(0.5).range(-512.0..=2048.0));
                if cx.changed() || cy.changed() { edits.pivot = Some((ox, oy)); }
                if cx.drag_stopped() || cy.drag_stopped() || cx.lost_focus() || cy.lost_focus() { edits.commit_pivot = true; }
            });
            ui.horizontal(|ui| {
                for (lbl, pr) in [("Centro", PivotPreset::Center), ("Base-C", PivotPreset::BottomCenter), ("Arr-Izq", PivotPreset::TopLeft)] {
                    if ui.small_button(lbl).clicked() { edits.pivot = Some(apply_pivot_preset(pr, ww, wh)); edits.commit_pivot = true; }
                }
            });
            ui.separator();
            ui.label(RichText::new("Nine-Slice").strong().size(11.5).color(STUDIO_TEXT));
            let mut ns_on = c.nine_slice.is_some();
            if ui.checkbox(&mut ns_on, "Activar").changed() {
                edits.slice = Some(if ns_on { Some(clamp_nineslice(NineSlice::new(8.0, 8.0, 8.0, 8.0), ww, wh)) } else { None });
                edits.commit_slice = true;
            }
            if let Some(mut ns) = c.nine_slice {
                egui::Grid::new("studio_ns_grid").num_columns(4).spacing([4.0, 3.0]).show(ui, |ui| {
                    ui.label(RichText::new("I").small().color(STUDIO_MUTED)); let dl = ui.add(egui::DragValue::new(&mut ns.l).speed(0.5).range(0.0..=ww));
                    ui.label(RichText::new("D").small().color(STUDIO_MUTED)); let dr = ui.add(egui::DragValue::new(&mut ns.r).speed(0.5).range(0.0..=ww)); ui.end_row();
                    ui.label(RichText::new("A").small().color(STUDIO_MUTED)); let dt = ui.add(egui::DragValue::new(&mut ns.t).speed(0.5).range(0.0..=wh));
                    ui.label(RichText::new("B").small().color(STUDIO_MUTED)); let db = ui.add(egui::DragValue::new(&mut ns.b).speed(0.5).range(0.0..=wh)); ui.end_row();
                    if dl.changed() || dr.changed() || dt.changed() || db.changed() { edits.slice = Some(Some(clamp_nineslice(ns, ww, wh))); }
                    if dl.drag_stopped() || dr.drag_stopped() || dt.drag_stopped() || db.drag_stopped() || dl.lost_focus() || dr.lost_focus() || dt.lost_focus() || db.lost_focus() { edits.commit_slice = true; }
                });
            }
            ui.separator();
        }
        ui.label(RichText::new("Rejilla e Imán").strong().size(11.5).color(STUDIO_TEXT));
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.canvas.snap_enabled, "Imán");
            egui::ComboBox::from_id_salt("studio_grid_step").width(64.0).selected_text(format!("{:.0} px", self.canvas.grid_step)).show_ui(ui, |ui| {
                for step in [4.0, 8.0, 16.0, 32.0] { ui.selectable_value(&mut self.canvas.grid_step, step, format!("{:.0} px", step)); }
            });
        });
        ui.separator();
        ui.label(RichText::new("Gestión disfraz").strong().size(11.5).color(STUDIO_TEXT));
        ui.horizontal(|ui| {
            if small_icon_button(ui, StudioIcon::Import, false, 24.0, "Importar PNG / SVG").clicked() { edits.costume_op = Some(1); }
            if small_icon_button(ui, StudioIcon::XmlAtlas, false, 24.0, "Importar XML / Strip").clicked() { self.importer.open_modal(ImportTab::SparrowXml); }
            if has_costumes && small_icon_button(ui, StudioIcon::Duplicate, false, 24.0, "Duplicar disfraz").clicked() { edits.costume_op = Some(2); }
            if has_costumes && obj.costumes.len() > 1 && small_icon_button(ui, StudioIcon::Trash, false, 24.0, "Borrar disfraz").clicked() { edits.costume_op = Some(3); }
            if has_costumes && ui.small_button("Ren.").on_hover_text("Renombrar disfraz").clicked() {
                self.rename_active = true; self.rename_buf = obj.costumes[cur_idx].name.clone();
            }
        });
        if self.rename_active && has_costumes {
            ui.horizontal(|ui| {
                let ed = ui.add(egui::TextEdit::singleline(&mut self.rename_buf).desired_width(110.0));
                if (ed.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) || ui.small_button("OK").clicked() { edits.costume_op = Some(4); }
            });
        }
    }
}

impl RustiEditorApp {
    pub(crate) fn handle_costume_studio_frame(&mut self, ui: &mut Ui, si: usize, node_name: &str) {
        let ctx = ui.ctx().clone();
        self.costume_studio.handle_shortcuts(&ctx);
        let obj_name = self.viewport.engine.project.objects[si].name.clone();
        if let Some(res) = self.costume_studio.importer.show(&ctx, &self.project_path, &obj_name) {
            match res {
                Ok(msg) => { self.last_sig = compute_folder_signature(&self.project_path); let p = self.project_path.clone(); self.load_folder(p, &msg); self.viewport.reload_textures_now(&ctx); }
                Err(e) => self.status = e,
            }
            return;
        }
        let obj = self.viewport.engine.project.objects[si].clone();
        let cur_idx = obj.current_costume.min(obj.costumes.len().saturating_sub(1));
        if self.costume_studio.last_key != (obj.name.clone(), cur_idx) {
            self.costume_studio.last_key = (obj.name.clone(), cur_idx);
            self.costume_studio.canvas.fit_requested = true; self.costume_studio.rename_active = false;
        }
        let active_anim = self.costume_studio.anim.active_frames(&obj);
        let disp_ci = active_anim.as_ref().map(|a| a.costume_idx).unwrap_or(cur_idx);
        let disp_tex = self.viewport.costume_texture(si, disp_ci).cloned();
        let onion_tex = active_anim.as_ref().and_then(|a| a.onion_costume_idx).and_then(|ci| self.viewport.costume_texture(si, ci).cloned());
        let cref_opt = obj.costumes.get(cur_idx);
        let tsz = disp_tex.as_ref().map(|t| { let v = t.size_vec2(); (v.x, v.y) });
        let (ww, wh, px, py) = cref_opt.map(|c| costume_world_metrics(c, tsz)).unwrap_or((64.0, 64.0, 32.0, 32.0));

        // 1. Top Studio bar
        egui::Frame::none().fill(STUDIO_PANEL).stroke(Stroke::new(1.0_f32, STUDIO_BORDER)).inner_margin(egui::Margin::symmetric(8.0, 5.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} / {}", obj.name, node_name)).strong().color(STUDIO_TEXT).size(12.5));
                if obj.costumes.len() > 1 {
                    egui::ComboBox::from_id_salt("studio_costume_pick").width(110.0).selected_text(cref_opt.map(|c| c.name.as_str()).unwrap_or("-")).show_ui(ui, |ui| {
                        for (ci, c) in obj.costumes.iter().enumerate() {
                            if ui.selectable_label(ci == cur_idx, &c.name).clicked() {
                                self.viewport.engine.project.objects[si].current_costume = ci;
                                if let Some(sp) = self.viewport.engine.sprites.get_mut(si) { sp.current_costume = ci; }
                            }
                        }
                    });
                }
                if let Some(c) = cref_opt {
                    let is_svg = c.data_format.eq_ignore_ascii_case("svg");
                    let real = disp_tex.as_ref().map(|t| { let [w, h] = t.size(); format!("{}×{}", w, h) }).unwrap_or_else(|| "-".into());
                    let badge = if is_svg { format!("SVG {} · {} (lógico {:.0}×{:.0})", c.svg_scale.map(|s| format!("{}x", s)).unwrap_or_else(|| "Auto".into()), real, ww, wh) } else { format!("{} x{} · {}", c.data_format.to_uppercase(), c.bitmap_resolution, real) };
                    ui.separator(); ui.label(RichText::new(badge).monospace().size(11.0).color(if is_svg && c.svg_scale.is_none() { STUDIO_GUIDE_CYAN } else { STUDIO_MUTED }));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_text_button(ui, StudioIcon::XmlAtlas, "Importar XML / Strip", false).clicked() { self.costume_studio.importer.open_modal(ImportTab::SparrowXml); }
                    ui.separator();
                    if small_icon_button(ui, StudioIcon::ZoomFit, false, 22.0, "Encajar vista").clicked() { self.costume_studio.canvas.fit_requested = true; }
                    if small_icon_button(ui, StudioIcon::ZoomIn, false, 22.0, "Acercar").clicked() { self.costume_studio.canvas.zoom = (self.costume_studio.canvas.zoom * 1.25).clamp(0.25, 16.0); }
                    if ui.small_button("100%").clicked() { self.costume_studio.canvas.zoom = 1.0; self.costume_studio.canvas.pan = egui::Vec2::ZERO; }
                    if small_icon_button(ui, StudioIcon::ZoomOut, false, 22.0, "Alejar").clicked() { self.costume_studio.canvas.zoom = (self.costume_studio.canvas.zoom / 1.25).clamp(0.25, 16.0); }
                });
            });
        });

        let mut edits = StudioEdits::default();
        let body_h = (ui.available_height() - 152.0).max(200.0);
        ui.allocate_ui(egui::Vec2::new(ui.available_width(), body_h), |ui| {
            ui.horizontal_top(|ui| {
                egui::Frame::none().fill(STUDIO_PANEL).stroke(Stroke::new(1.0_f32, STUDIO_BORDER)).inner_margin(egui::Margin::symmetric(5.0, 6.0)).show(ui, |ui| {
                    ui.set_width(30.0); ui.set_min_height(body_h - 14.0);
                    ui.vertical_centered(|ui| {
                        let st = &mut self.costume_studio.canvas;
                        if tool_icon_button(ui, StudioIcon::SelectPan, st.tool == StudioTool::ViewPan, "Vista / Pan (V)").clicked() { st.tool = StudioTool::ViewPan; }
                        if tool_icon_button(ui, StudioIcon::Pivot, st.tool == StudioTool::Pivot, "Pivote ox, oy (P)").clicked() { st.tool = StudioTool::Pivot; }
                        if tool_icon_button(ui, StudioIcon::NineSlice, st.tool == StudioTool::NineSlice, "Nine-Slice (N)").clicked() { st.tool = StudioTool::NineSlice; }
                        ui.separator();
                        if tool_icon_button(ui, StudioIcon::Grid, st.layers.grid, "Rejilla (G)").clicked() { st.layers.grid = !st.layers.grid; }
                        if tool_icon_button(ui, StudioIcon::MagnetSnap, st.snap_enabled, "Imán magnético (S)").clicked() { st.snap_enabled = !st.snap_enabled; }
                        if tool_icon_button(ui, StudioIcon::Hitbox, st.layers.hitbox, "Hitbox 1:1 (H)").clicked() { st.layers.hitbox = !st.layers.hitbox; }
                        if tool_icon_button(ui, StudioIcon::OnionSkin, st.layers.onion_skin, "Papel cebolla / Onion Skin (O)").clicked() { st.layers.onion_skin = !st.layers.onion_skin; }
                    });
                });
                let right_w = 228.0;
                let center_w = (ui.available_width() - right_w - 14.0).max(180.0);
                ui.vertical(|ui| {
                    ui.set_width(center_w);
                    let canvas_out = ui.allocate_ui(egui::Vec2::new(center_w, (body_h - 24.0).max(160.0)), |ui| {
                        if obj.costumes.is_empty() {
                            ui.painter().rect_filled(ui.max_rect(), 0.0, STUDIO_BG);
                            ui.centered_and_justified(|ui| ui.label(RichText::new("Sin disfraces. Usa Importar PNG / SVG o XML / Strip.").color(STUDIO_MUTED)));
                            return CanvasEditOutput::default();
                        }
                        self.costume_studio.canvas.show(ui, CanvasFrameContext {
                            obj: &obj, tex: disp_tex.as_ref(), active_atlas: active_anim.as_ref().and_then(|a| a.atlas),
                            onion_tex: onion_tex.as_ref(), onion_atlas: active_anim.as_ref().and_then(|a| a.onion_atlas),
                        })
                    }).inner;
                    if let Some(p) = canvas_out.pivot_changed { edits.pivot = Some(p); }
                    if canvas_out.pivot_committed { edits.commit_pivot = true; }
                    if let Some(ns) = canvas_out.slice_changed { edits.slice = Some(Some(ns)); }
                    if canvas_out.slice_committed { edits.commit_slice = true; }
                    egui::Frame::none().fill(STUDIO_PANEL).stroke(Stroke::new(1.0_f32, STUDIO_BORDER)).inner_margin(egui::Margin::symmetric(8.0, 2.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let xy = self.costume_studio.canvas.cursor_sprite_pos.map(|(x, y)| format!("X: {:.0}  Y: {:.0}", x, y)).unwrap_or_else(|| "X: -  Y: -".into());
                            ui.label(RichText::new(xy).monospace().size(10.5).color(STUDIO_TEXT)); ui.separator();
                            ui.label(RichText::new(format!("{:.0}%", self.costume_studio.canvas.zoom * 100.0)).monospace().size(10.5).color(STUDIO_MUTED)); ui.separator();
                            ui.label(RichText::new(format!("{} · Imán: {}", tool_label(self.costume_studio.canvas.tool), if self.costume_studio.canvas.snap_enabled { format!("{:.0} px", self.costume_studio.canvas.grid_step) } else { "OFF".into() })).size(10.5).color(STUDIO_MUTED));
                        });
                    });
                });
                egui::Frame::none().fill(STUDIO_PANEL).stroke(Stroke::new(1.0_f32, STUDIO_BORDER)).inner_margin(egui::Margin::symmetric(8.0, 6.0)).show(ui, |ui| {
                    ui.set_width(right_w - 16.0); ui.set_min_height(body_h - 14.0);
                    egui::ScrollArea::vertical().id_salt("studio_right_scroll").show(ui, |ui| {
                        self.costume_studio.show_right_panel(ui, &obj, cur_idx, ww, wh, px, py, &mut edits);
                    });
                });
            });
        });

        let updated_anims = self.costume_studio.anim.show(ui, &obj, |ci| self.viewport.costume_texture(si, ci));
        if let Some(c) = cref_opt.filter(|c| c.data_format.eq_ignore_ascii_case("svg") && c.svg_scale.is_none()) {
            let _ = c;
            self.viewport.request_dynamic_svg_upgrade(&ctx, (si, cur_idx), ww.max(wh) * self.costume_studio.canvas.zoom * ctx.pixels_per_point());
        }
        self.apply_studio_edits(&ctx, si, &obj_name, cur_idx, tsz, edits, updated_anims);
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_studio_edits(&mut self, ctx: &egui::Context, si: usize, obj_name: &str, cur_idx: usize, tsz: Option<(f32, f32)>, edits: StudioEdits, updated_anims: Option<Vec<rusti_player::animation::AnimationDef>>) {
        if let Some((ox, oy)) = edits.pivot {
            for c in [self.viewport.engine.project.objects[si].costumes.get_mut(cur_idx), self.viewport.engine.templates.get_mut(si).and_then(|t| t.costumes.get_mut(cur_idx))].into_iter().flatten() {
                let res = if c.data_format.eq_ignore_ascii_case("svg") { 1.0 } else { c.bitmap_resolution.max(0.5) };
                c.rotation_center_x = ox * res; c.rotation_center_y = oy * res; c.has_rotation_center = true;
            }
            if let Some(t) = tsz { self.viewport.engine.set_costume_texture_metrics(si, cur_idx, t.0 as usize, t.1 as usize); }
            if edits.commit_pivot {
                match save_costume_pivot(&self.project_path, obj_name, cur_idx, ox, oy) {
                    Ok(_) => { self.last_sig = compute_folder_signature(&self.project_path); self.status = format!("Pivote guardado ({:.1}, {:.1})", ox, oy); }
                    Err(e) => self.status = e,
                }
            }
        }
        if let Some(slice_opt) = edits.slice {
            if let Some(c) = self.viewport.engine.project.objects[si].costumes.get_mut(cur_idx) { c.nine_slice = slice_opt; }
            if let Some(c) = self.viewport.engine.templates.get_mut(si).and_then(|t| t.costumes.get_mut(cur_idx)) { c.nine_slice = slice_opt; }
            if edits.commit_slice {
                match save_costume_nineslice(&self.project_path, obj_name, cur_idx, slice_opt) {
                    Ok(_) => { self.last_sig = compute_folder_signature(&self.project_path); self.status = if slice_opt.is_some() { "Nine-Slice guardado".into() } else { "Nine-Slice desactivado".into() }; }
                    Err(e) => self.status = e,
                }
            }
        }
        if let Some(scale_opt) = edits.svg_scale {
            match save_costume_svg_scale(&self.project_path, obj_name, cur_idx, scale_opt) {
                Ok(saved) => {
                    if let Some(c) = self.viewport.engine.project.objects[si].costumes.get_mut(cur_idx) { c.svg_scale = saved; }
                    if let Some(c) = self.viewport.engine.templates.get_mut(si).and_then(|t| t.costumes.get_mut(cur_idx)) { c.svg_scale = saved; }
                    self.last_sig = compute_folder_signature(&self.project_path); self.viewport.reload_textures_now(ctx);
                    self.status = match saved { None => "Calidad SVG: Auto (dinámico)".into(), Some(s) => format!("Calidad SVG: {}x", s) };
                }
                Err(e) => self.status = e,
            }
        }
        if let Some(anims) = updated_anims {
            match save_object_animations(&self.project_path, obj_name, &anims) {
                Ok(()) => {
                    self.viewport.engine.project.objects[si].animations = anims.clone();
                    if let Some(t) = self.viewport.engine.templates.get_mut(si) { t.animations = anims; }
                    self.last_sig = compute_folder_signature(&self.project_path); self.status = "Animaciones guardadas".into();
                }
                Err(e) => self.status = e,
            }
        }
        if let Some(op) = edits.costume_op {
            let res = match op {
                1 => rfd::FileDialog::new().add_filter("Imágenes", &["png", "svg"]).pick_file().map(|p| import_costume_file(&self.project_path, obj_name, &p).map(|_| "Disfraz importado".to_string())),
                2 => Some(duplicate_costume(&self.project_path, obj_name, cur_idx).map(|_| "Disfraz duplicado".to_string())),
                3 => Some(delete_costume(&self.project_path, obj_name, cur_idx).map(|_| "Disfraz eliminado".to_string())),
                4 => { self.costume_studio.rename_active = false; Some(rename_costume(&self.project_path, obj_name, cur_idx, &self.costume_studio.rename_buf).map(|n| format!("Renombrado a '{}'", n))) }
                _ => None,
            };
            if let Some(Ok(msg)) = res { self.last_sig = compute_folder_signature(&self.project_path); let p = self.project_path.clone(); self.load_folder(p, &msg); self.viewport.reload_textures_now(ctx); }
            else if let Some(Err(e)) = res { self.status = e; }
        }
    }
}

fn layer_row(ui: &mut Ui, label: &str, visible: &mut bool) {
    ui.horizontal(|ui| {
        let icon = if *visible { StudioIcon::EyeOpen } else { StudioIcon::EyeClosed };
        if small_icon_button(ui, icon, *visible, 20.0, if *visible { "Ocultar capa" } else { "Mostrar capa" }).clicked() { *visible = !*visible; }
        if ui.add(egui::Label::new(RichText::new(label).size(11.5).color(if *visible { STUDIO_TEXT } else { STUDIO_MUTED })).sense(egui::Sense::click())).clicked() { *visible = !*visible; }
    });
}
