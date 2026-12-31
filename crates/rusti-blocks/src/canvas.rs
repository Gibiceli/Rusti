use crate::bubble::{self, BubbleRequest, InspectBubble};
use crate::canvas_drag;
use crate::canvas_paint;
use crate::catalog::BlockCatalog;
use crate::collapse;
use crate::context_menu::BlockContextMenu;
use crate::custom_blocks::{self, CustomBlockAction, CustomBlockDef, CustomBlockDrag};
use crate::custom_blocks_modal::{self, CustomBlocksUiState};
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
    pub empty_menu_pos: Option<Pos2>,
    pub exprs: ExprRegistry,
    pub inspect_bubble: Option<InspectBubble>,
    pub pending_inspect: Option<BubbleRequest>,
    pub available_variables: Vec<VariableItem>,
    pub available_events: Vec<String>,
    pub available_sounds: Vec<String>,
    pub available_costumes: Vec<String>,
    pub available_animations: Vec<String>,
    pub available_sensors: Vec<String>,
    pub available_rooms: Vec<String>,
    pub available_fonts: Vec<String>,
    pub active_extensions: Vec<String>,
    pub open_extensions_requested: bool,
    pub uses_rml_sprites: bool,
    pub available_custom_blocks: Vec<CustomBlockDef>,
    pub available_objects: Vec<String>,
    pub current_object_name: String,
    pub external_drag_object: Option<String>,
    pub external_drop_object: Option<String>,
    pub is_stage_context: bool,
    pub variables_ui: VariablesUiState,
    pub events_ui: EventsUiState,
    pub custom_blocks_ui: CustomBlocksUiState,
    pub dragging_var_name: Option<String>,
    pub layout_cache: LayoutCache,
    pub collapse_hits: Vec<(String, Rect)>,
    pub quick_add: QuickAddState,
    pub comments: HashMap<String, crate::comments::ScriptComment>,
    pub comment_ui: crate::comments::CommentUiState,
    pub is_panning: bool,
    pub last_canvas_rect: Rect,
    pub live_anim: crate::block_anim::BlockAnimState,
}

impl Default for BlocksCanvas {
    fn default() -> Self {
        Self {
            pan: crate::script_persist::DEFAULT_PAN, zoom: crate::script_persist::DEFAULT_ZOOM,
            selected_category: "motion".to_string(), selected_block_id: None, dragging_opcode: None,
            dropped_positions: HashMap::new(), z_order: Vec::new(), active_drag: None,
            inline_inputs: InlineInputState::default(), context_menu: None, empty_menu_pos: None, exprs: ExprRegistry::default(),
            inspect_bubble: None, pending_inspect: None,
            available_variables: Vec::new(), available_events: Vec::new(), available_sounds: Vec::new(),
            available_costumes: Vec::new(), available_animations: Vec::new(),
            available_sensors: Vec::new(), available_rooms: Vec::new(), available_fonts: vec!["default".to_string()],
            active_extensions: Vec::new(), open_extensions_requested: false, uses_rml_sprites: false,
            available_custom_blocks: Vec::new(), available_objects: Vec::new(),
            current_object_name: String::new(), external_drag_object: None, external_drop_object: None,
            is_stage_context: false, variables_ui: VariablesUiState::default(), events_ui: EventsUiState::default(),
            custom_blocks_ui: CustomBlocksUiState::default(), dragging_var_name: None,
            layout_cache: LayoutCache::default(), collapse_hits: Vec::new(),
            quick_add: QuickAddState::default(), comments: HashMap::new(), comment_ui: crate::comments::CommentUiState::default(), is_panning: false, last_canvas_rect: Rect::NOTHING, live_anim: crate::block_anim::BlockAnimState::default(),
        }
    }
}

impl BlocksCanvas {
    pub fn take_inspect_request(&mut self) -> Option<BubbleRequest> { self.pending_inspect.take() }
    pub fn take_variable_action(&mut self) -> Option<VariableAction> { self.variables_ui.pending_action.take() }
    pub fn take_event_action(&mut self) -> Option<EventAction> { self.events_ui.pending_action.take() }
    pub fn take_custom_block_action(&mut self) -> Option<CustomBlockAction> { self.custom_blocks_ui.pending_action.take() }
    pub fn take_open_extensions_request(&mut self) -> bool { std::mem::take(&mut self.open_extensions_requested) }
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
        let mut last_layouts: Vec<(String, Vec<BlockLayout>)> = Vec::new();
        let merged_custom = custom_blocks::merge_custom_blocks(&custom_blocks::extract_custom_blocks(blocks), &self.available_custom_blocks);
        let row_h = ui.available_height().max(180.0);

        ui.horizontal_top(|ui| {
            let (pr, req) = ui.allocate_ui(Vec2::new(palette::PALETTE_WIDTH, row_h), |ui| {
                palette::show_palette_panel(ui, catalog, &self.selected_category, &mut self.dragging_opcode, &mut self.variables_ui, &self.available_variables, &mut self.events_ui, &self.available_events, &mut self.custom_blocks_ui, &merged_custom, blocks, self.is_stage_context, self.uses_rml_sprites, &self.active_extensions, &mut self.dragging_var_name)
            }).inner;
            palette_rect = pr;
            if req.is_some() { self.pending_inspect = req; }
            ui.separator();
            let (rect, response) = ui.allocate_exact_size(ui.available_size().max(Vec2::new(200.0, 180.0)), Sense::click_and_drag());
            canvas_rect = rect;
            self.last_canvas_rect = rect;
            let painter = ui.painter_at(rect);

            if quick_add::poll_quick_add_shortcut(ui.ctx(), self.inline_inputs.is_editing(), self.quick_add.open) {
                let anchor = ui.ctx().pointer_hover_pos().filter(|p| rect.contains(*p)).unwrap_or(rect.center());
                let wp = viewport_nav::screen_to_world(rect.min, self.pan, self.zoom, anchor);
                self.context_menu = None; self.empty_menu_pos = None; self.inspect_bubble = None; self.quick_add.open_at(anchor, wp);
            }
            if response.hovered() && !self.quick_add.open {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.5 {
                    let ptr = ui.ctx().pointer_hover_pos().unwrap_or(rect.center());
                    let (np, nz) = viewport_nav::zoom_at_cursor(rect.min, self.pan, self.zoom, ptr, if scroll > 0.0 { 1.08 } else { 1.0 / 1.08 });
                    self.pan = np; self.zoom = nz;
                }
            }
            let typing = self.inline_inputs.is_editing() || self.quick_add.open || self.comment_ui.is_editing();
            let space_held = viewport_nav::is_space_pan_held(ui.ctx(), typing);
            let over_cmt = ui.ctx().pointer_hover_pos().or_else(|| ui.input(|i| i.pointer.press_origin())).is_some_and(|p| self.comment_ui.pointer_over_comment(p));
            let middle_pressed = response.hovered() && !over_cmt && ui.ctx().input(|i| i.pointer.button_pressed(PointerButton::Middle));
            let space_drag_start = response.hovered() && !over_cmt && space_held && ui.ctx().input(|i| i.pointer.button_pressed(PointerButton::Primary));
            if (middle_pressed || space_drag_start) && self.active_drag.is_none() && self.dragging_opcode.is_none() && !self.quick_add.open { self.is_panning = true; }
            if self.is_panning {
                if viewport_nav::is_pan_gesture_active(ui.ctx(), typing) { self.pan += ui.ctx().input(|i| i.pointer.delta()); ui.ctx().set_cursor_icon(CursorIcon::Grabbing); }
                else { self.is_panning = false; }
            } else if response.hovered() && space_held && self.active_drag.is_none() { ui.ctx().set_cursor_icon(CursorIcon::Grab); }

            let mut offset = rect.min.to_vec2() + self.pan;
            self.layout_cache.ensure(blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()), self.zoom, catalog);
            let origins = self.layout_cache.screen_origins(offset);
            let (mut layouts_by_stack, mut stack_bounds) = self.layout_cache.screen_stacks(offset);

            let press_origin = ui.input(|i| i.pointer.press_origin()).or_else(|| response.interact_pointer_pos());
            // Z-order estricto: hit_test_canvas_topmost PRIMERO (frente -> fondo), antes que ParamChipHit.
            let press_on_join = press_origin.and_then(|p| self.exprs.join_hits.iter().rev().find(|h| h.rect.contains(p)).cloned());
            let press_on_branch = press_origin.and_then(|p| self.exprs.branch_hits.iter().rev().find(|h| h.rect.contains(p)).cloned());
            let press_on_toggle = press_origin.and_then(|p| self.collapse_hits.iter().rev().find(|(_, r)| r.contains(p)).map(|(id, _)| id.clone()));
            let press_hit = if press_on_join.is_some() || press_on_branch.is_some() { None } else {
                press_origin.and_then(|p| hit_test::hit_test_canvas_topmost(p, &layouts_by_stack, blocks, &self.inline_inputs.hits, &self.exprs.embedded_hits, self.zoom, true))
            };
            let press_on_top_toggle = press_on_toggle.as_deref().is_some_and(|tid| {
                press_hit.as_ref().is_none_or(|h| h.stack_root_id() == hit_test::stack_root_id(tid, blocks))
            });
            let press_on_input = matches!(press_hit, Some(TopCanvasHit::Input { .. }));
            if !self.is_panning && !over_cmt && !space_held && !self.quick_add.open && !press_on_top_toggle && press_on_join.is_none() && press_on_branch.is_none()
                && response.drag_started() && !press_on_input && !self.inline_inputs.is_editing()
                && self.dragging_opcode.is_none() && self.active_drag.is_none() && self.custom_blocks_ui.dragging.is_none()
            {
                if let (Some(pos), Some(top_hit)) = (press_origin, press_hit) {
                    let single_only = ui.input(|i| i.modifiers.alt);
                    if canvas_drag::handle_drag_start(self, pos, top_hit, &origins, blocks, catalog, rect.min, single_only, ui.ctx().cumulative_pass_nr()) {
                        modified = true;
                    }
                    self.layout_cache.ensure(blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()), self.zoom, catalog);
                    (layouts_by_stack, stack_bounds) = self.layout_cache.screen_stacks(offset);
                }
            }

            if response.secondary_clicked() && !over_cmt && self.active_drag.is_none() && !self.is_panning && !self.quick_add.open {
                if let Some(p) = response.interact_pointer_pos() {
                    self.inline_inputs.cancel();
                    match hit_test::hit_test_canvas_topmost(p, &layouts_by_stack, blocks, &self.inline_inputs.hits, &self.exprs.embedded_hits, self.zoom, false) {
                        Some(TopCanvasHit::Embedded { hit, stack_root_id }) => {
                            drag::bring_to_front(&mut self.z_order, &stack_root_id); self.empty_menu_pos = None;
                            self.selected_block_id = Some(hit.block_id.clone()); self.context_menu = Some(BlockContextMenu { block_id: hit.block_id, pos: p });
                        }
                        Some(TopCanvasHit::Block { hit, stack_root_id }) => {
                            drag::bring_to_front(&mut self.z_order, &stack_root_id); self.empty_menu_pos = None;
                            self.selected_block_id = Some(hit.id.clone()); self.context_menu = Some(BlockContextMenu { block_id: hit.id, pos: p });
                        }
                        _ => { self.context_menu = None; self.empty_menu_pos = Some(p); }
                    }
                }
            }
            if response.clicked() && !over_cmt && self.active_drag.is_none() && !self.is_panning && !self.quick_add.open {
                self.context_menu = None; self.empty_menu_pos = None;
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
                    } else if let Some(tid) = press_on_top_toggle.then_some(press_on_toggle).flatten() {
                        if collapse::toggle_collapsed(&tid, blocks, catalog) {
                            modified = true; self.layout_cache.invalidate();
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
                if let Some(pos) = ui.ctx().pointer_hover_pos().or_else(|| ui.ctx().pointer_interact_pos()) {
                    if let Some(active) = self.active_drag.as_mut() {
                        drag::update_drag(active, pos, &layouts_by_stack, blocks, &mut self.dropped_positions, catalog, rect.min, self.pan, self.zoom);
                    }
                    self.layout_cache.ensure(blocks, &self.dropped_positions, &self.z_order, self.active_drag.as_ref().map(|a| a.root_id.as_str()), self.zoom, catalog);
                    (layouts_by_stack, stack_bounds) = self.layout_cache.screen_stacks(offset);
                }
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if !self.is_panning && !over_cmt && !self.comment_ui.is_interacting() && !self.quick_add.open && response.dragged() && !press_on_input && !press_on_top_toggle && !self.inline_inputs.is_editing() && self.dragging_opcode.is_none() {
                self.pan += response.drag_delta();
                offset = rect.min.to_vec2() + self.pan;
                (layouts_by_stack, stack_bounds) = self.layout_cache.screen_stacks(offset);
            } else if response.hovered() && !space_held && !self.is_panning && self.dragging_opcode.is_none() && !self.quick_add.open {
                if let Some(p) = ui.ctx().pointer_hover_pos() {
                    if self.collapse_hits.iter().any(|(_, r)| r.contains(p)) || self.exprs.join_hits.iter().any(|h| h.rect.contains(p)) || self.exprs.branch_hits.iter().any(|h| h.rect.contains(p)) {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    } else {
                        match hit_test::hit_test_canvas_topmost(p, &layouts_by_stack, blocks, &self.inline_inputs.hits, &self.exprs.embedded_hits, self.zoom, true) {
                            Some(TopCanvasHit::Input { hit, .. }) => ui.ctx().set_cursor_icon(if matches!(hit.kind, InlineKind::Dropdown | InlineKind::Color) { CursorIcon::PointingHand } else { CursorIcon::Text }),
                            Some(_) => ui.ctx().set_cursor_icon(CursorIcon::Grab),
                            None => {}
                        }
                    }
                }
            }

            if let Some(opcode) = self.dragging_opcode.as_deref().or_else(|| matches!(self.custom_blocks_ui.dragging, Some(CustomBlockDrag::Call { .. })).then_some("procedures_call")) {
                if let Some(pos) = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos()).filter(|p| rect.contains(*p)) {
                    let only: Vec<Vec<BlockLayout>> = layouts_by_stack.iter().map(|(_, l)| l.clone()).collect();
                    palette_snap = snap::find_snap_target_for_opcode(opcode, pos - Vec2::new(24.0, 14.0 * self.zoom), &only, blocks, catalog, self.zoom);
                }
            }

            painter.rect_filled(rect, 6.0, ui.visuals().extreme_bg_color);
            shapes::draw_dot_grid(&painter, rect, self.pan, self.zoom, ui.visuals().widgets.noninteractive.bg_stroke.color);
            self.inline_inputs.hits.clear(); self.exprs.clear(); self.collapse_hits.clear();

            if layouts_by_stack.is_empty() {
                painter.text(rect.center(), Align2::CENTER_CENTER, "Arrastra un bloque o pulsa Tab / Ctrl+Espacio (Quick Add)", FontId::proportional(13.0), ui.visuals().weak_text_color());
                self.layout_cache.last_culled_stacks = 0;
            } else {
                let anim_now = ui.ctx().input(|i| i.time);
                self.live_anim.prune(anim_now);
                let anim_active = self.live_anim.is_active(anim_now);
                if anim_active { ui.ctx().request_repaint(); }
                self.live_anim.record_world_positions(&layouts_by_stack, offset, self.zoom);
                let drag_id = self.active_drag.as_ref().map(|d| d.root_id.clone());
                let mut culled = 0usize;
                for (idx, (id, layouts)) in layouts_by_stack.iter().enumerate() {
                    if drag_id.as_deref() == Some(id.as_str()) { continue; }
                    if !layout_cache::is_stack_visible(stack_bounds[idx], rect) { culled += 1; continue; }
                    if anim_active {
                        let moved = crate::block_anim::offset_layouts(layouts, &self.live_anim, anim_now, self.zoom);
                        canvas_paint::paint_layouts(&painter, rect, catalog, blocks, &moved, self.zoom, &mut self.inline_inputs.hits, &mut self.exprs, &mut self.collapse_hits);
                        crate::block_anim::paint_active_glows(&painter, &moved, &self.live_anim, anim_now, self.zoom);
                    } else {
                        canvas_paint::paint_layouts(&painter, rect, catalog, blocks, layouts, self.zoom, &mut self.inline_inputs.hits, &mut self.exprs, &mut self.collapse_hits);
                    }
                }
                self.layout_cache.last_culled_stacks = culled;

                if let Some(ptr) = ui.ctx().pointer_hover_pos().or_else(|| ui.ctx().pointer_interact_pos()) {
                    expr_drop = canvas_drag::compute_active_expr_drop(self, ptr, &layouts_by_stack, blocks, catalog);
                }
                if let Some(ed) = expr_drop.as_ref() { reporters::draw_expr_drop_highlight(&painter, ed, self.zoom); }
                if let Some(t) = self.active_drag.as_ref().and_then(|d| d.snap_target.as_ref()).or(palette_snap.as_ref()) { snap::draw_snap_preview(&painter, t, self.zoom); }
                if let Some(did) = drag_id.as_deref() {
                    if let Some((_, layouts)) = layouts_by_stack.iter().find(|(id, _)| id == did) {
                        canvas_paint::paint_layouts(&painter, rect, catalog, blocks, layouts, self.zoom, &mut self.inline_inputs.hits, &mut self.exprs, &mut self.collapse_hits);
                    }
                }
            }
            last_layouts = layouts_by_stack;
            if crate::comments::show_comments_layer(ui, &painter, rect, self.pan, self.zoom, &mut self.comments, &mut self.comment_ui, blocks, &last_layouts, &self.exprs.embedded_hits, &self.dropped_positions) {
                modified = true;
            }
            if crate::object_drop::handle_external_object_drag_drop(ui.ctx(), &painter, rect, self.pan, self.zoom, self.external_drag_object.as_deref(), &mut self.external_drop_object, &self.inline_inputs.hits, &self.exprs, blocks, catalog, &mut self.dropped_positions, &mut self.z_order) {
                self.layout_cache.invalidate(); modified = true;
            }
            let border_col = if self.dragging_opcode.is_some() && ui.ctx().pointer_hover_pos().is_some_and(|p| rect.contains(p)) { Color32::from_rgb(92, 180, 138) } else { ui.visuals().widgets.noninteractive.bg_stroke.color };
            painter.rect_stroke(rect, 6.0, Stroke::new(1.2_f32, border_col));
        });

        if canvas_paint::finish_frame_interactions(self, ui.ctx(), catalog, blocks, &last_layouts, canvas_rect, palette_rect, palette_snap.as_ref(), expr_drop.as_ref()) {
            modified = true;
        }
        crate::variables_ui::show_variable_modal(ui.ctx(), &mut self.variables_ui, self.is_stage_context);
        crate::events_ui::show_event_modal(ui.ctx(), &mut self.events_ui);
        custom_blocks_modal::show_custom_block_modal(ui.ctx(), &mut self.custom_blocks_ui, &merged_custom);
        bubble::paint_inspect_bubble(ui.ctx(), &mut self.inspect_bubble);
        modified
    }
}
