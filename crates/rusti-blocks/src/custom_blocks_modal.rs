use crate::catalog::{BlockCatalog, BlockShape};
use crate::custom_blocks::{
    self, CustomBlockAction, CustomBlockDef, CustomBlockDrag, CustomParam, ParamKind,
    MYBLOCKS_FILL, MYBLOCKS_PARAM_FILL, MYBLOCKS_PARAM_STROKE,
};
use crate::drag;
use crate::reporters::{self, SlotDropTarget};
use crate::shapes;
use crate::snap::{self, SnapTarget};
use crate::viewport_nav;
use egui::{
    Align2, Color32, Context, FontId, Id, LayerId, Order, Pos2, Rect, RichText, Rounding, Sense,
    Stroke, Ui, Vec2,
};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub enum CustomBlockModal {
    Edit { old_name: Option<String>, def_block_id: Option<String>, name: String, params: Vec<CustomParam>, warp: bool, color: String, error: Option<String> },
    ConfirmDelete { name: String, def_block_id: String, call_count: usize },
}

#[derive(Debug, Clone, Default)]
pub struct CustomBlocksUiState {
    pub modal: Option<CustomBlockModal>,
    pub pending_action: Option<CustomBlockAction>,
    pub dragging: Option<CustomBlockDrag>,
}

impl CustomBlocksUiState {
    pub fn open_create(&mut self) {
        self.modal = Some(CustomBlockModal::Edit { old_name: None, def_block_id: None, name: String::new(), params: Vec::new(), warp: false, color: custom_blocks::MYBLOCKS_DEFAULT_HEX.into(), error: None });
    }
    pub fn open_edit(&mut self, def: &CustomBlockDef) {
        let color = def.color.clone().unwrap_or_else(|| custom_blocks::MYBLOCKS_DEFAULT_HEX.into());
        self.modal = Some(CustomBlockModal::Edit { old_name: Some(def.name.clone()), def_block_id: Some(def.def_block_id.clone()), name: def.name.clone(), params: def.params.clone(), warp: def.warp, color, error: None });
    }
    pub fn open_delete(&mut self, def: &CustomBlockDef, call_count: usize) {
        self.modal = Some(CustomBlockModal::ConfirmDelete { name: def.name.clone(), def_block_id: def.def_block_id.clone(), call_count });
    }
}

/// Sección de gestión y bloques dinámicos al inicio de la categoría `Mis Bloques`.
pub fn show_myblocks_palette_section(
    ui: &mut Ui,
    state: &mut CustomBlocksUiState,
    custom_blocks: &[CustomBlockDef],
    active_blocks: &HashMap<String, BlockDef>,
) {
    if ui.button("+ Crear un bloque").clicked() {
        state.open_create();
    }
    if custom_blocks.is_empty() {
        ui.add_space(3.0);
        ui.label(RichText::new("Sin bloques propios aún.").small().weak());
    } else {
        ui.add_space(5.0);
        let zoom = 0.84;
        let font = FontId::proportional(10.2);
        for def in custom_blocks {
            let calls = custom_blocks::count_calls(active_blocks, &def.name);
            let call_w = measure_palette_call_w(def, zoom);
            let (bf, bs, pf, ps) = custom_blocks::colors_for_hex(def.color.as_deref());
            let stroke = Stroke::new(1.1_f32, bs);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(call_w, 26.0), Sense::click_and_drag());
                let p = ui.painter_at(rect.expand(4.0));
                shapes::draw_block_shape(&p, rect, BlockShape::Stack, zoom, bf, stroke);
                paint_palette_call_preview(&p, rect, def, &font, zoom);
                if resp.drag_started() {
                    state.dragging = Some(CustomBlockDrag::Call { def: def.clone() });
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                resp.context_menu(|ui| {
                    ui.label(RichText::new(&def.name).strong());
                    if def.warp { ui.label(RichText::new("Sin refresco de pantalla").small().weak()); }
                    ui.separator();
                    if ui.button("Editar / Renombrar").clicked() {
                        state.open_edit(def);
                        ui.close_menu();
                    }
                    if ui.button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95))).clicked() {
                        state.open_delete(def, calls);
                        ui.close_menu();
                    }
                });
                if ui.small_button("Edit").on_hover_text("Editar o renombrar bloque").clicked() {
                    state.open_edit(def);
                }
                if ui.small_button(RichText::new("x").color(Color32::from_rgb(235, 110, 110)))
                    .on_hover_text("Eliminar bloque")
                    .clicked()
                {
                    state.open_delete(def, calls);
                }
            });
            if !def.params.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(10.0);
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
                    for param in &def.params {
                        let (cw, ch) = custom_blocks::measure_param_chip(&param.name, param.kind, 0.86);
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, ch), Sense::click_and_drag());
                        custom_blocks::draw_param_chip(
                            ui.painter(), r, &param.name, param.kind, 0.86,
                            pf, Stroke::new(1.0_f32, ps),
                        );
                        if resp.drag_started() {
                            state.dragging = Some(CustomBlockDrag::Param {
                                name: param.name.clone(),
                                kind: param.kind,
                            });
                        }
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                        }
                    }
                });
            }
            ui.add_space(4.0);
        }
    }
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);
}

fn measure_palette_call_w(def: &CustomBlockDef, zoom: f32) -> f32 {
    let mut w = 18.0 * zoom + (def.name.chars().count().max(1) as f32) * 5.9 * zoom + 5.0 * zoom;
    for p in &def.params {
        w += if p.kind == ParamKind::Boolean { 22.0 * zoom } else { 20.0 * zoom } + 4.0 * zoom;
    }
    w.clamp(84.0, 220.0)
}

fn paint_palette_call_preview(painter: &egui::Painter, rect: Rect, def: &CustomBlockDef, font: &FontId, zoom: f32) {
    let cy = rect.center().y + 1.0 * zoom;
    let mut x = rect.min.x + 8.0 * zoom;
    let g = painter.layout_no_wrap(def.name.clone(), font.clone(), Color32::WHITE);
    painter.text(Pos2::new(x, cy), Align2::LEFT_CENTER, &def.name, font.clone(), Color32::WHITE);
    x += g.size().x + 4.0 * zoom;
    let ph = (15.0 * zoom).min(rect.height() - 6.0);
    for p in &def.params {
        if x + 18.0 * zoom > rect.max.x - 4.0 { break; }
        let pr = Rect::from_min_size(Pos2::new(x, cy - ph * 0.5), Vec2::new(if p.kind == ParamKind::Boolean { 20.0 * zoom } else { 18.0 * zoom }, ph));
        if p.kind == ParamKind::Boolean {
            painter.add(egui::epaint::Shape::convex_polygon(
                crate::join_controls::build_hex_rect(pr),
                Color32::from_rgba_unmultiplied(0, 0, 0, 74),
                Stroke::NONE,
            ));
        } else {
            painter.rect_filled(pr, Rounding::same(ph * 0.5), Color32::from_rgb(248, 250, 249));
        }
        x += pr.width() + 4.0 * zoom;
    }
}

/// Renderiza el modal de creación / edición / confirmación de borrado de Mis Bloques.
pub fn show_custom_block_modal(ctx: &Context, state: &mut CustomBlocksUiState, existing: &[CustomBlockDef]) {
    let Some(modal) = state.modal.as_mut() else { return };
    let mut close = false;
    let title = match modal {
        CustomBlockModal::Edit { old_name: None, .. } => "Crear un bloque",
        CustomBlockModal::Edit { old_name: Some(_), .. } => "Editar bloque",
        CustomBlockModal::ConfirmDelete { .. } => "Eliminar bloque",
    };

    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_min_width(340.0);
            match modal {
                CustomBlockModal::Edit { old_name, def_block_id, name, params, warp, color, error } => {
                    let (bf, bs, _, _) = custom_blocks::colors_for_hex(Some(color.as_str()));
                    let preview_def = CustomBlockDef {
                        def_block_id: String::new(),
                        name: if name.trim().is_empty() { "mi bloque".into() } else { name.trim().to_string() },
                        params: params.clone(),
                        warp: *warp,
                        color: Some(color.clone()),
                    };
                    let (pw, ph) = custom_blocks::measure_def_header(&preview_def, 0.92);
                    let overhang = shapes::top_overhang(BlockShape::Hat, 0.92);
                    let (area_r, _) = ui.allocate_exact_size(Vec2::new(pw.max(280.0) + 16.0, ph + overhang + 14.0), Sense::hover());
                    ui.painter().rect_filled(area_r, Rounding::same(6.0), ui.visuals().extreme_bg_color);
                    let hdr = Rect::from_min_size(Pos2::new(area_r.min.x + 8.0, area_r.min.y + overhang + 6.0), Vec2::new(pw, ph));
                    shapes::draw_block_shape(ui.painter(), hdr, BlockShape::Hat, 0.92, bf, Stroke::new(1.2_f32, bs));
                    let mut dummy_hits = Vec::new();
                    custom_blocks::paint_def_header(ui.painter(), "", hdr, &preview_def, 0.92, &mut dummy_hits);
                    ui.add_space(6.0);

                    ui.label("Nombre del bloque:");
                    if ui.text_edit_singleline(name).changed() { *error = None; }
                    ui.add_space(4.0);

                    ui.label(RichText::new("Color del bloque:").strong().small());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for &hex in custom_blocks::MYBLOCKS_PRESET_COLORS {
                            let c = crate::catalog::parse_hex(hex).unwrap_or(MYBLOCKS_FILL);
                            let selected = color.eq_ignore_ascii_case(hex);
                            let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                            ui.painter().rect(sr, Rounding::same(4.0), c, Stroke::new(if selected { 2.2_f32 } else { 1.0_f32 }, if selected { Color32::WHITE } else { Color32::from_black_alpha(90) }));
                            if sresp.on_hover_text(hex).clicked() { *color = hex.to_string(); }
                        }
                        let mut rgb = [bf.r(), bf.g(), bf.b()];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            *color = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                        }
                    });
                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Parámetros:").strong().small());
                        if ui.small_button("+ Texto/Número").clicked() {
                            let pname = format!("param{}", params.len() + 1);
                            let id = custom_blocks::make_param_id(&pname, params);
                            params.push(CustomParam { id, name: pname, kind: ParamKind::StringNumber });
                        }
                        if ui.small_button("+ Booleano").clicked() {
                            let pname = format!("cond{}", params.len() + 1);
                            let id = custom_blocks::make_param_id(&pname, params);
                            params.push(CustomParam { id, name: pname, kind: ParamKind::Boolean });
                        }
                    });
                    let mut rm_idx = None;
                    for (i, p) in params.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            let badge = if p.kind == ParamKind::Boolean { "bool" } else { "txt/num" };
                            ui.label(RichText::new(badge).small().color(MYBLOCKS_FILL));
                            ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(160.0));
                            if ui.small_button(RichText::new("x").color(Color32::from_rgb(235, 110, 110))).clicked() {
                                rm_idx = Some(i);
                            }
                        });
                    }
                    if let Some(i) = rm_idx { params.remove(i); }
                    ui.add_space(4.0);
                    ui.checkbox(warp, "Ejecutar sin refresco de pantalla (warp)");
                    if let Some(err) = error.as_deref() {
                        ui.label(RichText::new(err).small().color(Color32::from_rgb(235, 95, 95)));
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let save_lbl = if old_name.is_some() { "Guardar" } else { "Crear" };
                        if ui.button(save_lbl).clicked() {
                            match custom_blocks::validate_custom_block_name(name, existing, old_name.as_deref()) {
                                Ok(clean_name) => {
                                    let clean_params: Vec<CustomParam> = params.iter().enumerate().map(|(i, p)| {
                                        let pn = if p.name.trim().is_empty() { format!("arg{}", i + 1) } else { p.name.trim().to_string() };
                                        CustomParam { id: p.id.clone(), name: pn, kind: p.kind }
                                    }).collect();
                                    let chosen_color = (!color.trim().is_empty()).then(|| color.trim().to_ascii_uppercase());
                                    state.pending_action = Some(match (old_name.clone(), def_block_id.clone()) {
                                        (Some(on), Some(did)) => CustomBlockAction::Update { old_name: on, def_block_id: did, name: clean_name, params: clean_params, warp: *warp, color: chosen_color },
                                        _ => CustomBlockAction::Create { name: clean_name, params: clean_params, warp: *warp, color: chosen_color },
                                    });
                                    close = true;
                                }
                                Err(msg) => *error = Some(msg),
                            }
                        }
                        if ui.button("Cancelar").clicked() { close = true; }
                    });
                }
                CustomBlockModal::ConfirmDelete { name, def_block_id, call_count } => {
                    ui.label(format!("¿Eliminar el bloque personalizado '{}'?", name));
                    if *call_count > 0 {
                        ui.label(RichText::new(format!("Hay {} llamada(s) en este script que dejarán de ejecutarse.", call_count)).small().weak());
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95))).clicked() {
                            state.pending_action = Some(CustomBlockAction::Delete { name: name.clone(), def_block_id: def_block_id.clone() });
                            close = true;
                        }
                        if ui.button("Cancelar").clicked() { close = true; }
                    });
                }
            }
        });
    if close { state.modal = None; }
}

pub fn draw_custom_drag_ghost(ctx: &Context, drag_item: &CustomBlockDrag, pointer_pos: Pos2, zoom: f32) {
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("rusti_custom_block_ghost")));
    match drag_item {
        CustomBlockDrag::Call { def } => {
            let (bf, bs, _, _) = custom_blocks::colors_for_hex(def.color.as_deref());
            let w = measure_palette_call_w(def, zoom).max(110.0 * zoom);
            let h = (28.0 * zoom).clamp(22.0, 42.0);
            let r = Rect::from_min_size(pointer_pos - Vec2::new(24.0, h * 0.5), Vec2::new(w, h));
            shapes::draw_block_shape(&painter, r, BlockShape::Stack, zoom, bf.gamma_multiply(0.92), Stroke::new(1.3_f32, bs));
            paint_palette_call_preview(&painter, r, def, &FontId::proportional((10.8 * zoom).clamp(9.0, 16.0)), zoom);
        }
        CustomBlockDrag::Param { name, kind } => {
            let (cw, ch) = custom_blocks::measure_param_chip(name, *kind, zoom);
            let r = Rect::from_min_size(pointer_pos - Vec2::new(18.0, ch * 0.5), Vec2::new(cw, ch));
            custom_blocks::draw_param_chip(&painter, r, name, *kind, zoom, MYBLOCKS_PARAM_FILL.gamma_multiply(0.92), Stroke::new(1.2_f32, MYBLOCKS_PARAM_STROKE));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn handle_custom_drag_drop(
    ctx: &Context,
    dragging: &mut Option<CustomBlockDrag>,
    canvas_rect: Rect,
    pan: Vec2,
    zoom: f32,
    catalog: &BlockCatalog,
    palette_snap: Option<&SnapTarget>,
    expr_drop: Option<&SlotDropTarget>,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    selected_block_id: &mut Option<String>,
) -> bool {
    let Some(item) = dragging.clone() else { return false };
    let pointer_pos = ctx.pointer_interact_pos().or_else(|| ctx.pointer_hover_pos());
    if let Some(pos) = pointer_pos { draw_custom_drag_ghost(ctx, &item, pos, zoom); }
    let mut modified = false;
    if ctx.input(|i| i.pointer.any_released()) {
        if let Some(pos) = pointer_pos.filter(|p| canvas_rect.contains(*p)) {
            let wp = viewport_nav::screen_to_world(canvas_rect.min, pan, zoom, pos);
            let new_id = match &item {
                CustomBlockDrag::Call { def } => custom_blocks::instantiate_call_block(blocks, def),
                CustomBlockDrag::Param { name, kind } => custom_blocks::instantiate_param_reporter(blocks, name, *kind),
            };
            if let Some(ed) = expr_drop {
                reporters::apply_expr_drop(&new_id, ed, blocks, dropped_positions, z_order, wp);
            } else if matches!(item, CustomBlockDrag::Call { .. }) && palette_snap.is_some_and(|t| snap::apply_snap(&new_id, t, blocks, dropped_positions, z_order, catalog)) {
            } else {
                dropped_positions.insert(new_id.clone(), wp);
                drag::bring_to_front(z_order, &new_id);
            }
            *selected_block_id = Some(new_id);
            modified = true;
        }
        *dragging = None;
    }
    modified
}
