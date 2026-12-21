use crate::bubble::{self, BubbleRequest, InspectBubble};
use crate::canvas_paint;
use crate::catalog::{BlockCatalog, BlockShape};
use crate::collapse;
use crate::context_menu::BlockContextMenu;
use crate::drag::{self, ActiveStackDrag};
use crate::events_ui::{EventAction, EventsUiState};
use crate::hit_test::{self, TopCanvasHit};
use crate::inline_inputs::{InlineInputState, InlineKind};
use crate::layout::BlockLayout;
use crate::layout_cache::{self, LayoutCache};
use crate::palette;
use crate::quick_add::{self, QuickAddState};
use crate::reporters::{self, ExprRegistry, SlotDropTarget};
use crate::shapes;
use crate::snap::{self, SnapTarget};
use crate::variables_ui::{VariableAction, VariableItem, VariablesUiState};
use crate::viewport_nav;
use egui::{Align2, Color32, CursorIcon, FontId, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2};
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
    pub available_events: Vec<String>,
    pub available_sounds: Vec<String>,
    pub available_objects: Vec<String>,
    pub current_object_name: String,
    pub external_drag_object: Option<String>,
    pub external_drop_object: Option<String>,
    pub is_stage_context: bool,
    pub variables_ui: VariablesUiState,
    pub events_ui: EventsUiState,
    pub dragging_var_name: Option<String>,
    pub layout_cache: LayoutCache,
    pub collapse_hits: Vec<(String, Rect)>,
    pub quick_add: QuickAddState,
    pub is_panning: bool,
    pub last_canvas_rect: Rect,
}

impl Default for BlocksCanvas {
    fn default() -> Self {
        Self {
            pan: Vec2::new(32.0, 28.0), zoom: 1.0, selected_category: "motion".to_string(),
            selected_block_id: None, dragging_opcode: None, dropped_positions: HashMap::new(),
            z_order: Vec::new(), active_drag: None, inline_inputs: InlineInputState::default(),
            context_menu: None, exprs: ExprRegistry::default(),
            inspect_bubble: None, pending_inspect: None,
            available_variables: Vec::new(), available_events: Vec::new(), available_sounds: Vec::new(), available_objects: Vec::new(),
            current_object_name: String::new(), external_drag_object: None, external_drop_object: None,
            is_stage_context: false, variables_ui: VariablesUiState::default(), events_ui: EventsUiState::default(), dragging_var_name: None,
            layout_cache: LayoutCache::default(), collapse_hits: Vec::new(),
            quick_add: QuickAddState::default(), is_panning: false, last_canvas_rect: Rect::NOTHING,
        }
    }
}

impl BlocksCanvas {
    pub fn take_inspect_request(&mut self) -> Option<BubbleRequest> { self.pending_inspect.take() }
    pub fn take_variable_action(&mut self) -> Option<VariableAction> { self.variables_ui.pending_action.take() }
    pub fn take_event_action(&mut self) -> Option<EventAction> { self.events_ui.pending_action.take() }
    pub fn show_inspect_bubble(&mut self, ctx: &egui::Context, text: String, anchor: Rect) {
        self.inspect_bubble = Some(InspectBubble::new(text, anchor, ctx.input(|i| i.time)));
        ctx.request_repaint();
    }

    pub fn show(&mut self, ui: &mut Ui, catalog: &BlockCatalog, object_name: &str, blocks: &mut HashMap<String, BlockDef>) -> bool {
        self.show_titled(ui, catalog, &format!("Bloques · {}", object_name), blocks)
    }

    pub fn show_titled(&mut self, ui: &mut Ui, catalog: &BlockCatalog, title: &str, blocks: &mut HashMap<String, BlockDef>) -> bool {
        let mut modified = false;
        self.pending_inspect = None;
        if self.active_drag.as_ref().is_some_and(|d| !blocks.contains_key(&d.root_id)) { self.active_drag = None; }

        canvas_paint::show_canvas_header(self, ui, catalog, title, blocks.len());

        let (mut canvas_rect, mut palette_rect) = (Rect::NOTHING, Rect::NOTHING);
        let (mut palette_snap, mut expr_drop) = (None::<SnapTarget>, None::<SlotDropTarget>);
        let row_h = ui.available_height().max(180.0);

        ui.horizontal_top(|ui| {
            let (pr, req) = ui.allocate_ui(Vec2::new(palette::PALETTE_WIDTH, row_h), |ui| {
                palette::show_palette_panel(ui, catalog, &self.selected_category, &mut self.dragging_opcode, &mut self.variables_ui, &self.available_variables, &mut self.events_ui, &self.available_events, self.is_stage_context, &mut self.dragging_var_name)
            }).inner;
            palette_rect = pr;
            if req.is_some() { self.pending_inspect = req; }
            ui.separator();
            let (rect, response) = ui.allocate_exact_size(ui.available_size().max(Vec2::new(200.0, 180.0)), Sense::click_and_drag());
            canvas_rect = rect;
            self.last_canvas_rect = rect;
            let painter = ui.painter_at(rect);

            // Atajo Quick Add (Tab o Ctrl+Espacio) cuando ningún TextEdit tiene foco.
            if quick_add::poll_quick_add_shortcut(ui.ctx(), self.inline_inputs.is_editing(), self.quick_add.open) {
                let anchor = ui.ctx().pointer_hover_pos().filter(|p| rect.contains(*p)).unwrap_or(rect.center());
                let wp = viewport_nav::screen_to_world(rect.min, self.pan, self.zoom, anchor);
                self.context_menu = None;
                self.inspect_bubble = None;
                self.quick_add.open_at(anchor, wp);
            }

            // Zoom anclado al cursor con la rueda del mouse.
            if response.hovered() && !self.quick_add.open {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.5 {
                    let ptr = ui.ctx().pointer_hover_pos().unwrap_or(rect.center());
                    let factor = if scroll > 0.0 { 1.08 } else { 1.0 / 1.08 };
                    let (new_pan, new_zoom) = viewport_nav::zoom_at_cursor(rect.min, self.pan, self.zoom, ptr, factor);
                    self.pan = new_pan;
                    self.zoom = new_zoom;
                }
            }

            // Pan cómodo: clic central arrastrando O Espacio + arrastrar (sin foco en TextEdit).
            let typing = self.inline_inputs.is_editing() || self.quick_add.open;
            let space_held = viewport_nav::is_space_pan_held(ui.ctx(), typing);
            let middle_pressed = response.hovered() && ui.ctx().input(|i| i.pointer.button_pressed(PointerButton::Middle));
            let space_drag_start = response.hovered() && space_held && ui.ctx().input(|i| i.pointer.button_pressed(PointerButton::Primary));
            if (middle_pressed || space_drag_start) && self.active_drag.is_none() && self.dragging_opcode.is_none() && !self.quick_add.open {
                self.is_panning = true;
            }
            if self.is_panning {
                if viewport_nav::is_pan_gesture_active(ui.ctx(), typing) {
                    self.pan += ui.ctx().input(|i| i.pointer.delta());
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                } else {
                    self.is_panning = false;
                }
            } else if response.hovered() && space_held && self.active_drag.is_none() {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }

            let mut offset = rect.min.to_vec2() + self.pan;
            let active_drag_id = self.active_drag.as_ref().map(|a| a.root_id.as_str());
            self.layout_cache.ensure(blocks, &self.dropped_positions, &self.z_order, active_drag_id, self.zoom, catalog);
            let origins = self.layout_cache.screen_origins(offset);
            let (mut layouts_by_stack, mut stack_bounds) = self.layout_cache.screen_stacks(offset);

            let press_origin = ui.input(|i| i.pointer.press_origin()).or_else(|| response.interact_pointer_pos());
            let press_on_toggle = press_origin.and_then(|p| self.collapse_hits.iter().rev().find(|(_, r)| r.contains(p)).map(|(id, _)| id.clone()));
            let press_on_join = press_origin.and_then(|p| self.exprs.join_hits.iter().rev().find(|h| h.rect.contains(p)).cloned());
            let press_on_branch = press_origin.and_then(|p| self.exprs.branch_hits.iter().rev().find(|h| h.rect.contains(p)).cloned());
            let press_hit = if press_on_toggle.is_some() || press_on_join.is_some() || press_on_branch.is_some() { None } else {
                press_origin.and_then(|p| hit_test::hit_test_canvas_topmost(p, &layouts_by_stack, blocks, &self.inline_inputs.hits, &self.exprs.embedded_hits, self.zoom, true))
            };
            let press_on_input = matches!(press_hit, Some(TopCanvasHit::Input { .. }));

            if !self.is_panning && !space_held && !self.quick_add.open && press_on_toggle.is_none() && press_on_join.is_none() && press_on_branch.is_none()
                && response.drag_started() && !press_on_input && !self.inline_inputs.is_editing()
                && self.dragging_opcode.is_none() && self.active_drag.is_none()
            {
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
                        }
                        TopCanvasHit::Block { hit, .. } => {
                            let (drag_state, detached) = drag::begin_drag_from_hit(hit, pos, &origins, blocks, &mut self.dropped_positions, &mut self.z_order, &mut self.selected_block_id, rect.min, self.pan, self.zoom, single_only);
                            if detached { modified = true; }
                            self.active_drag = Some(drag_state);
                        }
                        TopCanvasHit::Input { .. } => {}
                    }
                    self.layout_cache.invalidate();
                    self.layout_cache.ensure(blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()), self.zoom, catalog);
                    (layouts_by_stack, stack_bounds) = self.layout_cache.screen_stacks(offset);
                }
            }

            if response.secondary_clicked() && self.active_drag.is_none() && !self.is_panning && !self.quick_add.open {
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
            if response.clicked() && self.active_drag.is_none() && !self.is_panning && !self.quick_add.open {
                self.context_menu = None;
                if let Some(p) = response.interact_pointer_pos() {
                    if let Some(jh) = self.exprs.join_hits.iter().rev().find(|h| h.rect.contains(p)).cloned() {
                        let wp = viewport_nav::screen_to_world(rect.min, self.pan, self.zoom, p);
                        if crate::join_controls::apply_join_button(&jh, blocks, &mut self.dropped_positions, &mut self.z_order, wp) {
                            modified = true; self.layout_cache.invalidate();
                            self.layout_cache.ensure(blocks, &self.dropped_positions, &self.z_order, None, self.zoom, catalog);
                            (layouts_by_stack, stack_bounds) = self.layout_cache.screen_stacks(offset);
                        }
                    } else if let Some(bh) = self.exprs.branch_hits.iter().rev().find(|h| h.rect.contains(p)).cloned() {
                        let wp = viewport_nav::screen_to_world(rect.min, self.pan, self.zoom, p);
                        if crate::multi_branch::apply_branch_button(&bh, blocks, &mut self.dropped_positions, &mut self.z_order, wp) {
                            modified = true; self.layout_cache.invalidate();
                            self.layout_cache.ensure(blocks, &self.dropped_positions, &self.z_order, None, self.zoom, catalog);
                            (layouts_by_stack, stack_bounds) = self.layout_cache.screen_stacks(offset);
                        }
                    } else if let Some((tid, _)) = self.collapse_hits.iter().rev().find(|(_, r)| r.contains(p)).cloned() {
                        if collapse::toggle_collapsed(&tid, blocks, catalog) {
                            modified = true;
                            self.layout_cache.invalidate();
                            self.layout_cache.ensure(blocks, &self.dropped_positions, &self.z_order, None, self.zoom, catalog);
                            (layouts_by_stack, stack_bounds) = self.layout_cache.screen_stacks(offset);
                        }
                    } else {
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
            }

            if self.active_drag.is_some() {
                if let Some(pos) = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos()) {
                    if let Some(active) = self.active_drag.as_mut() {
                        drag::update_drag(active, pos, &layouts_by_stack, blocks, &mut self.dropped_positions, catalog, rect.min, self.pan, self.zoom);
                    }
                    self.layout_cache.ensure(blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()), self.zoom, catalog);
                    (layouts_by_stack, stack_bounds) = self.layout_cache.screen_stacks(offset);
                }
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if !self.is_panning && !self.quick_add.open && response.dragged() && !press_on_input && press_on_toggle.is_none() && !self.inline_inputs.is_editing() && self.dragging_opcode.is_none() {
                self.pan += response.drag_delta();
                offset = rect.min.to_vec2() + self.pan;
                (layouts_by_stack, stack_bounds) = self.layout_cache.screen_stacks(offset);
            } else if response.hovered() && !space_held && !self.is_panning && self.dragging_opcode.is_none() && !self.quick_add.open {
                if let Some(p) = ui.ctx().pointer_hover_pos() {
                    if self.collapse_hits.iter().any(|(_, r)| r.contains(p)) || self.exprs.join_hits.iter().any(|h| h.rect.contains(p)) || self.exprs.branch_hits.iter().any(|h| h.rect.contains(p)) {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    } else {
                        match hit_test::hit_test_canvas_topmost(p, &layouts_by_stack, blocks, &self.inline_inputs.hits, &self.exprs.embedded_hits, self.zoom, true) {
                            Some(TopCanvasHit::Input { hit, .. }) => ui.ctx().set_cursor_icon(if hit.kind == InlineKind::Dropdown { CursorIcon::PointingHand } else { CursorIcon::Text }),
                            Some(_) => ui.ctx().set_cursor_icon(CursorIcon::Grab),
                            None => {}
                        }
                    }
                }
            }

            if let Some(opcode) = self.dragging_opcode.as_deref() {
                if let Some(pos) = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos()) {
                    if rect.contains(pos) {
                        let only: Vec<Vec<BlockLayout>> = layouts_by_stack.iter().map(|(_, l)| l.clone()).collect();
                        palette_snap = snap::find_snap_target_for_opcode(opcode, pos - Vec2::new(24.0, 14.0 * self.zoom), &only, blocks, catalog, self.zoom);
                    }
                }
            }

            painter.rect_filled(rect, 6.0, ui.visuals().extreme_bg_color);
            shapes::draw_dot_grid(&painter, rect, self.pan, self.zoom, ui.visuals().widgets.noninteractive.bg_stroke.color);
            self.inline_inputs.hits.clear(); self.exprs.clear(); self.collapse_hits.clear();

            if layouts_by_stack.is_empty() {
                painter.text(rect.center(), Align2::CENTER_CENTER, "Arrastra un bloque o pulsa Tab / Ctrl+Espacio (Quick Add)", FontId::proportional(13.0), ui.visuals().weak_text_color());
                self.layout_cache.last_culled_stacks = 0;
            } else {
                let drag_id = self.active_drag.as_ref().map(|d| d.root_id.clone());
                let mut culled = 0usize;
                for (idx, (id, layouts)) in layouts_by_stack.iter().enumerate() {
                    if drag_id.as_deref() == Some(id.as_str()) { continue; }
                    if !layout_cache::is_stack_visible(stack_bounds[idx], rect) { culled += 1; continue; }
                    canvas_paint::paint_layouts(&painter, rect, catalog, blocks, layouts, self.zoom, &mut self.inline_inputs.hits, &mut self.exprs, &mut self.collapse_hits);
                }
                self.layout_cache.last_culled_stacks = culled;

                if let Some(ptr) = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos()) {
                    if let Some(d) = self.active_drag.as_ref() {
                        let sh = blocks.get(&d.root_id).map(|b| drag::block_shape(b, catalog)).unwrap_or(BlockShape::Stack);
                        let anchor = layouts_by_stack.iter().find(|(id, _)| id == &d.root_id).and_then(|(_, ls)| ls.first())
                            .map(|l| snap::expr_left_anchor(l.pos, l.header_h, self.zoom))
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
                if let Some(t) = self.active_drag.as_ref().and_then(|d| d.snap_target.as_ref()).or(palette_snap.as_ref()) { snap::draw_snap_preview(&painter, t, self.zoom); }
                if let Some(did) = drag_id.as_deref() {
                    if let Some((_, layouts)) = layouts_by_stack.iter().find(|(id, _)| id == did) {
                        canvas_paint::paint_layouts(&painter, rect, catalog, blocks, layouts, self.zoom, &mut self.inline_inputs.hits, &mut self.exprs, &mut self.collapse_hits);
                    }
                }
            }
            if crate::object_drop::handle_external_object_drag_drop(ui.ctx(), &painter, rect, self.pan, self.zoom, self.external_drag_object.as_deref(), &mut self.external_drop_object, &self.inline_inputs.hits, &self.exprs, blocks, catalog, &mut self.dropped_positions, &mut self.z_order) {
                self.layout_cache.invalidate(); modified = true;
            }
            let border_col = if self.dragging_opcode.is_some() && ui.ctx().pointer_hover_pos().is_some_and(|p| rect.contains(p)) { Color32::from_rgb(92, 180, 138) } else { ui.visuals().widgets.noninteractive.bg_stroke.color };
            painter.rect_stroke(rect, 6.0, Stroke::new(1.2_f32, border_col));
        });

        if canvas_paint::finish_frame_interactions(self, ui.ctx(), catalog, blocks, canvas_rect, palette_rect, palette_snap.as_ref(), expr_drop.as_ref()) {
            modified = true;
        }
        crate::variables_ui::show_variable_modal(ui.ctx(), &mut self.variables_ui, self.is_stage_context);
        crate::events_ui::show_event_modal(ui.ctx(), &mut self.events_ui);
        bubble::paint_inspect_bubble(ui.ctx(), &mut self.inspect_bubble);
        modified
    }
}
