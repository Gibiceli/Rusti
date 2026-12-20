use crate::bubble::{self, BubbleRequest, InspectBubble};
use crate::catalog::{BlockCatalog, BlockShape};
use crate::context_menu::{self, BlockContextMenu};
use crate::drag::{self, ActiveStackDrag};
use crate::hit_test::{self, TopCanvasHit};
use crate::inline_inputs::{InlineInputState, InlineKind};
use crate::layout::BlockLayout;
use crate::ops;
use crate::palette;
use crate::reporters::{self, ExprRegistry, SlotDropTarget};
use crate::shapes;
use crate::snap::{self, SnapTarget};
use crate::variables_ui::{VariableAction, VariableItem, VariablesUiState};
use egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct BlocksCanvas {
    pub pan: Vec2,
    pub zoom: f32,
    pub selected_category: String,
    pub selected_block_id: Option<String>,
    pub dragging_opcode: Option<String>,
    pub dropped_positions: HashMap<String, Pos2>,
    pub z_order: Vec<String>,
    pub active_drag: Option<ActiveStackDrag>,
    pub inline_inputs: InlineInputState,
    pub context_menu: Option<BlockContextMenu>,
    pub exprs: ExprRegistry,
    pub inspect_bubble: Option<InspectBubble>,
    pub pending_inspect: Option<BubbleRequest>,
    pub available_variables: Vec<VariableItem>,
    pub available_objects: Vec<String>,
    pub current_object_name: String,
    pub external_drag_object: Option<String>,
    pub external_drop_object: Option<String>,
    pub is_stage_context: bool,
    pub variables_ui: VariablesUiState,
    pub dragging_var_name: Option<String>,
}

impl Default for BlocksCanvas {
    fn default() -> Self {
        Self {
            pan: Vec2::new(32.0, 28.0), zoom: 1.0, selected_category: "motion".to_string(),
            selected_block_id: None, dragging_opcode: None, dropped_positions: HashMap::new(),
            z_order: Vec::new(), active_drag: None, inline_inputs: InlineInputState::default(),
            context_menu: None, exprs: ExprRegistry::default(),
            inspect_bubble: None, pending_inspect: None,
            available_variables: Vec::new(), available_objects: Vec::new(),
            current_object_name: String::new(), external_drag_object: None, external_drop_object: None,
            is_stage_context: false, variables_ui: VariablesUiState::default(), dragging_var_name: None,
        }
    }
}

impl BlocksCanvas {
    pub fn take_inspect_request(&mut self) -> Option<BubbleRequest> { self.pending_inspect.take() }
    pub fn take_variable_action(&mut self) -> Option<VariableAction> { self.variables_ui.pending_action.take() }
    pub fn show_inspect_bubble(&mut self, ctx: &egui::Context, text: String, anchor: Rect) {
        self.inspect_bubble = Some(InspectBubble::new(text, anchor, ctx.input(|i| i.time)));
        ctx.request_repaint();
    }

    pub fn show(
        &mut self, ui: &mut Ui, catalog: &BlockCatalog, object_name: &str, blocks: &mut HashMap<String, BlockDef>,
    ) -> bool {
        self.show_titled(ui, catalog, &format!("Bloques · {}", object_name), blocks)
    }

    pub fn show_titled(
        &mut self, ui: &mut Ui, catalog: &BlockCatalog, title: &str, blocks: &mut HashMap<String, BlockDef>,
    ) -> bool {
        let mut modified = false;
        self.pending_inspect = None;
        if self.active_drag.as_ref().is_some_and(|d| !blocks.contains_key(&d.root_id)) { self.active_drag = None; }
        ui.horizontal(|ui| {
            ui.strong(title); ui.separator(); ui.label(format!("{} bloques", blocks.len()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Reset vista").clicked() { self.pan = Vec2::new(32.0, 28.0); self.zoom = 1.0; }
                if ui.small_button("+").clicked() { self.zoom = (self.zoom * 1.15).clamp(0.45, 2.2); }
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                if ui.small_button("-").clicked() { self.zoom = (self.zoom / 1.15).clamp(0.45, 2.2); }
            });
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for cat in &catalog.categories {
                let (fill, _) = catalog.colors_for_opcode(catalog.blocks_in_category(&cat.id).first().map(|b| b.opcode.as_str()).unwrap_or(""));
                let btn = egui::Button::new(egui::RichText::new(&cat.name).size(11.0).color(Color32::WHITE))
                    .fill(if self.selected_category == cat.id { fill } else { fill.gamma_multiply(0.55) }).rounding(Rounding::same(5.0));
                if ui.add(btn).clicked() { self.selected_category = cat.id.clone(); }
            }
        });
        ui.add_space(4.0);
        let (mut canvas_rect, mut palette_rect) = (Rect::NOTHING, Rect::NOTHING);
        let (mut palette_snap, mut expr_drop) = (None::<SnapTarget>, None::<SlotDropTarget>);
        let row_h = ui.available_height().max(180.0);
        ui.horizontal_top(|ui| {
            let (pr, req) = ui.allocate_ui(Vec2::new(palette::PALETTE_WIDTH, row_h), |ui| {
                palette::show_palette_panel(ui, catalog, &self.selected_category, &mut self.dragging_opcode, &mut self.variables_ui, &self.available_variables, self.is_stage_context, &mut self.dragging_var_name)
            }).inner;
            palette_rect = pr;
            if req.is_some() { self.pending_inspect = req; }
            ui.separator();
            let (rect, response) = ui.allocate_exact_size(ui.available_size().max(Vec2::new(200.0, 180.0)), Sense::click_and_drag());
            canvas_rect = rect;
            let painter = ui.painter_at(rect);
            if response.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.5 { self.zoom = (self.zoom * if scroll > 0.0 { 1.08 } else { 1.0 / 1.08 }).clamp(0.45, 2.2); }
            }
            let (mut origins, mut layouts_by_stack) = drag::layout_all_stacks(blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()), rect.min, self.pan, self.zoom, catalog);

            // Start dragging an existing block from the canvas (strictly front-to-back Z-order).
            let press_origin = ui.input(|i| i.pointer.press_origin()).or_else(|| response.interact_pointer_pos());
            let press_hit = press_origin.and_then(|p| hit_test::hit_test_canvas_topmost(p, &layouts_by_stack, blocks, &self.inline_inputs.hits, &self.exprs.embedded_hits, self.zoom, true));
            let press_on_input = matches!(press_hit, Some(TopCanvasHit::Input { .. }));
            if response.drag_started() && !press_on_input && !self.inline_inputs.is_editing() && self.dragging_opcode.is_none() && self.active_drag.is_none() {
                if let (Some(pos), Some(top_hit)) = (press_origin, press_hit) {
                    let single_only = ui.input(|i| i.modifiers.alt);
                    match top_hit {
                        TopCanvasHit::Embedded { hit: eh, .. } => {
                            drag::pin_auto_positions(&origins, &mut self.dropped_positions, rect.min, self.pan, self.zoom);
                            reporters::detach_expr_from_parent(&eh.block_id, &eh.parent_id, &eh.slot_name, blocks, catalog);
                            let ow = (eh.rect.min - rect.min - self.pan) / self.zoom;
                            let wp = Pos2::new(ow.x, ow.y);
                            self.dropped_positions.insert(eh.block_id.clone(), wp);
                            drag::bring_to_front(&mut self.z_order, &eh.block_id);
                            self.selected_block_id = Some(eh.block_id.clone());
                            self.active_drag = Some(ActiveStackDrag { root_id: eh.block_id.clone(), grab_offset: (pos - rect.min - self.pan) / self.zoom - ow, world_pos: wp, subtree_ids: drag::collect_subtree_ids(&eh.block_id, blocks), snap_target: None });
                            modified = true;
                            (origins, layouts_by_stack) = drag::layout_all_stacks(blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()), rect.min, self.pan, self.zoom, catalog);
                        }
                        TopCanvasHit::Block { hit, .. } => {
                            let (drag_state, detached) = drag::begin_drag_from_hit(hit, pos, &origins, blocks, &mut self.dropped_positions, &mut self.z_order, &mut self.selected_block_id, rect.min, self.pan, self.zoom, single_only);
                            if detached { modified = true; }
                            self.active_drag = Some(drag_state);
                            (origins, layouts_by_stack) = drag::layout_all_stacks(blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()), rect.min, self.pan, self.zoom, catalog);
                        }
                        TopCanvasHit::Input { .. } => {}
                    }
                }
            }

            if response.secondary_clicked() && self.active_drag.is_none() {
                if let Some(p) = response.interact_pointer_pos() {
                    self.inline_inputs.cancel();
                    match hit_test::hit_test_canvas_topmost(p, &layouts_by_stack, blocks, &self.inline_inputs.hits, &self.exprs.embedded_hits, self.zoom, false) {
                        Some(TopCanvasHit::Embedded { hit, stack_root_id }) => {
                            drag::bring_to_front(&mut self.z_order, &stack_root_id);
                            self.selected_block_id = Some(hit.block_id.clone()); self.context_menu = Some(BlockContextMenu { block_id: hit.block_id, pos: p });
                        }
                        Some(TopCanvasHit::Block { hit, stack_root_id }) => {
                            drag::bring_to_front(&mut self.z_order, &stack_root_id);
                            self.selected_block_id = Some(hit.id.clone()); self.context_menu = Some(BlockContextMenu { block_id: hit.id, pos: p });
                        }
                        _ => self.context_menu = None,
                    }
                }
            }
            if response.clicked() && self.active_drag.is_none() {
                self.context_menu = None;
                if let Some(p) = response.interact_pointer_pos() {
                    match hit_test::hit_test_canvas_topmost(p, &layouts_by_stack, blocks, &self.inline_inputs.hits, &self.exprs.embedded_hits, self.zoom, true) {
                        Some(TopCanvasHit::Input { hit, stack_root_id }) => {
                            drag::bring_to_front(&mut self.z_order, &stack_root_id);
                            self.selected_block_id = Some(hit.block_id.clone()); self.inspect_bubble = None; self.inline_inputs.begin_edit(&hit);
                        }
                        Some(TopCanvasHit::Embedded { hit: eh, stack_root_id }) => {
                            drag::bring_to_front(&mut self.z_order, &stack_root_id); self.inline_inputs.cancel();
                            self.selected_block_id = Some(eh.block_id.clone()); self.pending_inspect = Some(BubbleRequest::Block { block_id: eh.block_id, rect: eh.rect });
                        }
                        Some(TopCanvasHit::Block { hit, stack_root_id }) => {
                            drag::bring_to_front(&mut self.z_order, &stack_root_id); self.inline_inputs.cancel();
                            self.selected_block_id = Some(hit.id.clone());
                            let only: Vec<Vec<BlockLayout>> = layouts_by_stack.iter().map(|(_, l)| l.clone()).collect();
                            if let Some(r) = bubble::find_expr_rect(&only, &hit.id) { self.pending_inspect = Some(BubbleRequest::Block { block_id: hit.id, rect: r }); } else { self.inspect_bubble = None; }
                        }
                        None => { self.inline_inputs.cancel(); self.selected_block_id = None; self.inspect_bubble = None; }
                    }
                }
            }
            if self.active_drag.is_some() {
                if let Some(pos) = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos()) {
                    if let Some(active) = self.active_drag.as_mut() {
                        drag::update_drag(active, pos, &layouts_by_stack, blocks, &mut self.dropped_positions, catalog, rect.min, self.pan, self.zoom);
                    }
                    (_, layouts_by_stack) = drag::layout_all_stacks(blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()), rect.min, self.pan, self.zoom, catalog);
                }
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if response.dragged() && !press_on_input && !self.inline_inputs.is_editing() && self.dragging_opcode.is_none() {
                self.pan += response.drag_delta();
                (_, layouts_by_stack) = drag::layout_all_stacks(blocks, &self.dropped_positions, &self.z_order, None, rect.min, self.pan, self.zoom, catalog);
            } else if response.hovered() && self.dragging_opcode.is_none() {
                if let Some(p) = ui.ctx().pointer_hover_pos() {
                    match hit_test::hit_test_canvas_topmost(p, &layouts_by_stack, blocks, &self.inline_inputs.hits, &self.exprs.embedded_hits, self.zoom, true) {
                        Some(TopCanvasHit::Input { hit, .. }) => ui.ctx().set_cursor_icon(if hit.kind == InlineKind::Dropdown { CursorIcon::PointingHand } else { CursorIcon::Text }),
                        Some(_) => ui.ctx().set_cursor_icon(CursorIcon::Grab),
                        None => {}
                    }
                }
            }
            let _ = &origins;

            // Compute live snap target when dragging a new block from the palette over the canvas.
            if let Some(opcode) = self.dragging_opcode.as_deref() {
                if let Some(pos) = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos()) {
                    if rect.contains(pos) {
                        let only: Vec<Vec<BlockLayout>> = layouts_by_stack.iter().map(|(_, l)| l.clone()).collect();
                        let drag_screen = pos - Vec2::new(24.0, 14.0 * self.zoom);
                        palette_snap = snap::find_snap_target_for_opcode(opcode, drag_screen, &only, blocks, catalog, self.zoom);
                    }
                }
            }

            // Paint background, grid, non-dragged stacks, snap preview, then dragged stack on top.
            painter.rect_filled(rect, 6.0, ui.visuals().extreme_bg_color);
            shapes::draw_dot_grid(&painter, rect, self.pan, self.zoom, ui.visuals().widgets.noninteractive.bg_stroke.color);
            self.inline_inputs.hits.clear();
            self.exprs.clear();

            if layouts_by_stack.is_empty() {
                painter.text(rect.center(), Align2::CENTER_CENTER, "Arrastra un bloque desde la paleta izquierda", FontId::proportional(13.0), ui.visuals().weak_text_color());
            } else {
                let drag_id = self.active_drag.as_ref().map(|d| d.root_id.clone());
                for (id, layouts) in &layouts_by_stack {
                    if drag_id.as_deref() != Some(id.as_str()) { self.paint_layouts(&painter, catalog, blocks, layouts); }
                }
                if let Some(ptr) = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos()) {
                    if let Some(d) = self.active_drag.as_ref() {
                        let sh = blocks.get(&d.root_id).map(|b| drag::block_shape(b, catalog)).unwrap_or(BlockShape::Stack);
                        let anchor = layouts_by_stack.iter().find(|(id, _)| id == &d.root_id)
                            .and_then(|(_, ls)| ls.first()).map(|l| snap::expr_left_anchor(l.pos, l.header_h, self.zoom))
                            .unwrap_or_else(|| snap::expr_left_anchor(ptr - Vec2::new(24.0, 14.0 * self.zoom), 28.0 * self.zoom, self.zoom));
                        expr_drop = reporters::find_expr_drop_target(anchor, sh, &d.subtree_ids, &self.exprs, blocks, catalog);
                    } else if let Some(op) = self.dragging_opcode.as_deref() {
                        let sh = catalog.get_block(op).map(|s| s.shape).unwrap_or(BlockShape::Stack);
                        let h = (28.0 * self.zoom).clamp(22.0, 42.0);
                        expr_drop = reporters::find_expr_drop_target(snap::expr_left_anchor(ptr - Vec2::new(24.0, h * 0.5), h, self.zoom), sh, &std::collections::HashSet::new(), &self.exprs, blocks, catalog);
                    } else if self.dragging_var_name.is_some() {
                        let h = (24.0 * self.zoom).clamp(20.0, 36.0);
                        expr_drop = reporters::find_expr_drop_target(snap::expr_left_anchor(ptr - Vec2::new(24.0, h * 0.5), h, self.zoom), BlockShape::Reporter, &std::collections::HashSet::new(), &self.exprs, blocks, catalog);
                    }
                }
                if let Some(ed) = expr_drop.as_ref() { reporters::draw_expr_drop_highlight(&painter, ed, self.zoom); }
                if let Some(target) = self.active_drag.as_ref().and_then(|d| d.snap_target.as_ref()).or(palette_snap.as_ref()) {
                    snap::draw_snap_preview(&painter, target, self.zoom);
                }
                if let Some(did) = drag_id.as_deref() {
                    if let Some((_, layouts)) = layouts_by_stack.iter().find(|(id, _)| id == did) { self.paint_layouts(&painter, catalog, blocks, layouts); }
                }
            }
            if crate::object_drop::handle_external_object_drag_drop(ui.ctx(), &painter, rect, self.pan, self.zoom, self.external_drag_object.as_deref(), &mut self.external_drop_object, &self.inline_inputs.hits, &self.exprs, blocks, catalog, &mut self.dropped_positions, &mut self.z_order) { modified = true; }

            let border_col = if self.dragging_opcode.is_some() && ui.ctx().pointer_hover_pos().is_some_and(|p| rect.contains(p)) {
                Color32::from_rgb(92, 180, 138)
            } else { ui.visuals().widgets.noninteractive.bg_stroke.color };
            painter.rect_stroke(rect, 6.0, Stroke::new(1.2_f32, border_col));
        });
        let var_names: Vec<String> = self.available_variables.iter().map(|v| v.name.clone()).collect();
        if self.inline_inputs.show_active_editor(ui.ctx(), blocks, &var_names, &self.available_objects, &self.current_object_name) { modified = true; }

        // Finalize stack drag (drop on palette = delete stack, otherwise snap or free drop).
        let drag_ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
        let over_trash = self.active_drag.is_some() && drag_ptr.is_some_and(|p| palette_rect.contains(p));
        if over_trash {
            let fg = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("rusti_trash_overlay")));
            context_menu::draw_trash_overlay(&fg, palette_rect);
        }
        if self.active_drag.is_some() && ui.ctx().input(|i| i.pointer.any_released()) {
            if let Some(active) = self.active_drag.take() {
                if over_trash {
                    if ops::delete_stack(&active.root_id, blocks, &mut self.dropped_positions, &mut self.z_order) > 0 { modified = true; }
                    if self.selected_block_id.as_deref() == Some(active.root_id.as_str()) { self.selected_block_id = None; }
                } else if let Some(ref ed) = expr_drop {
                    reporters::apply_expr_drop(&active.root_id, ed, blocks, &mut self.dropped_positions, &mut self.z_order, active.world_pos);
                    modified = true;
                } else if drag::finish_drag(active, blocks, &mut self.dropped_positions, &mut self.z_order, catalog) {
                    modified = true;
                }
            }
        }
        if context_menu::apply_context_action(ui.ctx(), &mut self.context_menu, blocks, &mut self.dropped_positions, &mut self.z_order, &mut self.selected_block_id) { modified = true; }

        // Handle palette drag ghost & drop onto canvas (snap directly if target is valid).
        if let Some(opcode) = self.dragging_opcode.clone() {
            let ctx = ui.ctx();
            let pointer_pos = ctx.pointer_interact_pos().or_else(|| ctx.pointer_hover_pos());
            if let Some(pos) = pointer_pos { palette::draw_drag_ghost(ctx, catalog, &opcode, pos, self.zoom); }
            if ctx.input(|i| i.pointer.any_released()) {
                if let Some(pos) = pointer_pos.filter(|p| canvas_rect.contains(*p)) {
                    if let Some(spec) = catalog.get_block(&opcode) {
                        let new_id = palette::instantiate_block(spec, blocks);
                        let w = (pos - canvas_rect.min - self.pan) / self.zoom;
                        let wp = Pos2::new(w.x, w.y);
                        if let Some(ref ed) = expr_drop {
                            reporters::apply_expr_drop(&new_id, ed, blocks, &mut self.dropped_positions, &mut self.z_order, wp);
                        } else if !palette_snap.as_ref().is_some_and(|t| snap::apply_snap(&new_id, t, blocks, &mut self.dropped_positions, &mut self.z_order, catalog)) {
                            self.dropped_positions.insert(new_id.clone(), wp);
                            drag::bring_to_front(&mut self.z_order, &new_id);
                        }
                        self.selected_block_id = Some(new_id);
                        modified = true;
                    }
                }
                self.dragging_opcode = None;
            }
        }

        if crate::variables_ui::handle_var_drag_and_drop(
            ui.ctx(), &mut self.dragging_var_name, canvas_rect, self.pan, self.zoom, catalog,
            expr_drop.as_ref(), blocks, &mut self.dropped_positions, &mut self.z_order, &mut self.selected_block_id,
        ) { modified = true; }
        crate::variables_ui::show_variable_modal(ui.ctx(), &mut self.variables_ui, self.is_stage_context);
        bubble::paint_inspect_bubble(ui.ctx(), &mut self.inspect_bubble);
        modified
    }

    fn paint_layouts(&mut self, painter: &egui::Painter, catalog: &BlockCatalog, blocks: &HashMap<String, BlockDef>, layouts: &[BlockLayout]) {
        let m = shapes::BlockMetrics::scaled(self.zoom);
        let mid_font = FontId::proportional((10.5 * self.zoom).clamp(8.0, 16.0));
        for item in layouts {
            let Some(block) = blocks.get(&item.id) else { continue };
            let (fill, stroke_col) = catalog.colors_for_opcode(&block.opcode);
            let hdr = Rect::from_min_size(item.pos, Vec2::new(item.width, item.header_h));
            let stroke = Stroke::new(1.2_f32, stroke_col);
            match item.shape {
                BlockShape::CBlock => {
                    shapes::draw_c_block_shape(painter, hdr, item.sub1_h, None, item.is_cap_bottom, self.zoom, fill, stroke);
                    reporters::paint_block_header(painter, &item.id, block, hdr, item.shape, catalog, blocks, self.zoom, &mut self.inline_inputs.hits, &mut self.exprs, 0);
                    self.paint_layouts(painter, catalog, blocks, &item.sub1);
                }
                BlockShape::CElse => {
                    shapes::draw_c_block_shape(painter, hdr, item.sub1_h, Some(item.sub2_h), item.is_cap_bottom, self.zoom, fill, stroke);
                    reporters::paint_block_header(painter, &item.id, block, hdr, item.shape, catalog, blocks, self.zoom, &mut self.inline_inputs.hits, &mut self.exprs, 0);
                    let mid_y = hdr.max.y + item.sub1_h + m.mid_bar_h * 0.5;
                    painter.text(Pos2::new(hdr.min.x + 10.0 * self.zoom, mid_y), Align2::LEFT_CENTER, "si no", mid_font.clone(), Color32::WHITE);
                    self.paint_layouts(painter, catalog, blocks, &item.sub1);
                    self.paint_layouts(painter, catalog, blocks, &item.sub2);
                }
                _ => {
                    shapes::draw_block_shape(painter, hdr, item.shape, self.zoom, fill, stroke);
                    reporters::paint_block_header(painter, &item.id, block, hdr, item.shape, catalog, blocks, self.zoom, &mut self.inline_inputs.hits, &mut self.exprs, 0);
                }
            }
        }
    }
}
