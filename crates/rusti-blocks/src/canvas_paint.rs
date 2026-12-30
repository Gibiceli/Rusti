use crate::canvas::BlocksCanvas;
use crate::canvas_drag;
use crate::catalog::{BlockCatalog, BlockShape};
use crate::collapse;
use crate::context_menu;
use crate::drag;
use crate::inline_inputs::InputSlotHit;
use crate::layout::BlockLayout;
use crate::layout_cache;
use crate::palette;
use crate::quick_add;
use crate::reporters::{self, ExprRegistry, SlotDropTarget};
use crate::shapes;
use crate::snap::{self, SnapTarget};
use crate::viewport_nav;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Stroke, Ui, Vec2};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

/// Barra superior del lienzo (título, zoom +/- anclado al centro y categorías).
pub fn show_canvas_header(
    canvas: &mut BlocksCanvas,
    ui: &mut Ui,
    catalog: &BlockCatalog,
    title: &str,
    block_count: usize,
) {
    ui.horizontal(|ui| {
        ui.strong(title);
        ui.separator();
        ui.label(format!("{} bloques", block_count));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Reset vista").clicked() {
                canvas.pan = Vec2::new(32.0, 28.0);
                canvas.zoom = 1.0;
            }
            if ui.small_button("+").clicked() {
                zoom_around_center(canvas, 1.15);
            }
            ui.label(format!("{:.0}%", canvas.zoom * 100.0));
            if ui.small_button("-").clicked() {
                zoom_around_center(canvas, 1.0 / 1.15);
            }
        });
    });
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        for cat in catalog.visible_categories(&canvas.active_extensions) {
            let sample = catalog
                .blocks_in_category(&cat.id)
                .first()
                .map(|b| b.opcode.as_str())
                .unwrap_or("");
            let (fill, _) = catalog.colors_for_opcode(sample);
            let btn = egui::Button::new(egui::RichText::new(&cat.name).size(11.0).color(Color32::WHITE))
                .fill(if canvas.selected_category == cat.id {
                    fill
                } else {
                    fill.gamma_multiply(0.55)
                })
                .rounding(Rounding::same(5.0));
            if ui.add(btn).clicked() {
                canvas.selected_category = cat.id.clone();
            }
        }
        let add_ext_btn = egui::Button::new(
            egui::RichText::new("+").size(13.0).strong().color(Color32::WHITE),
        )
        .fill(Color32::from_rgb(56, 132, 98))
        .rounding(Rounding::same(5.0));
        if ui
            .add(add_ext_btn)
            .on_hover_text("Catálogo de Extensiones (activar o desactivar módulos extra)")
            .clicked()
        {
            canvas.open_extensions_requested = true;
        }
    });
    ui.add_space(4.0);
}

fn zoom_around_center(canvas: &mut BlocksCanvas, factor: f32) {
    if canvas.last_canvas_rect.is_positive() {
        let anchor = canvas.last_canvas_rect.center();
        let (np, nz) =
            viewport_nav::zoom_at_cursor(canvas.last_canvas_rect.min, canvas.pan, canvas.zoom, anchor, factor);
        canvas.pan = np;
        canvas.zoom = nz;
    } else {
        canvas.zoom = (canvas.zoom * factor).clamp(viewport_nav::MIN_ZOOM, viewport_nav::MAX_ZOOM);
    }
}

/// Finaliza drops de pila, paleta, variables, menú contextual y Quick Add tras pintar el lienzo.
#[allow(clippy::too_many_arguments)]
pub fn finish_frame_interactions(
    canvas: &mut BlocksCanvas,
    ctx: &egui::Context,
    catalog: &BlockCatalog,
    blocks: &mut HashMap<String, BlockDef>,
    layouts_by_stack: &[(String, Vec<BlockLayout>)],
    canvas_rect: Rect,
    palette_rect: Rect,
    palette_snap: Option<&SnapTarget>,
    expr_drop: Option<&SlotDropTarget>,
) -> bool {
    let mut modified = false;
    let var_names: Vec<String> = canvas.available_variables.iter().map(|v| v.name.clone()).collect();
    if canvas.inline_inputs.show_active_editor(
        ctx, blocks, &var_names, &canvas.available_objects, &canvas.current_object_name,
        &canvas.available_sounds, &canvas.available_costumes, &canvas.available_animations,
        &canvas.available_sensors, &canvas.available_rooms, &canvas.available_fonts,
    ) {
        canvas.layout_cache.invalidate();
        modified = true;
    }

    let drag_ptr = ctx.pointer_hover_pos().or_else(|| ctx.pointer_interact_pos());
    let over_trash = canvas.active_drag.is_some() && drag_ptr.is_some_and(|p| palette_rect.contains(p));
    if over_trash {
        let fg = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("rusti_trash_overlay")));
        context_menu::draw_trash_overlay(&fg, palette_rect);
    }
    let (drag_mod, _) = canvas_drag::handle_active_drag_events(canvas, ctx, blocks, catalog, over_trash, expr_drop);
    if drag_mod {
        modified = true;
    }
    if let Some((bid, action)) = context_menu::poll_context_action_ext(ctx, &mut canvas.context_menu, blocks, catalog, &canvas.comments) {
        match action {
            context_menu::ContextAction::DuplicateStack => {
                let ptr = ctx.pointer_hover_pos().or_else(|| ctx.pointer_interact_pos()).unwrap_or(canvas.last_canvas_rect.center());
                canvas_drag::start_sticky_duplicate(canvas, &bid, ptr, layouts_by_stack, blocks, catalog, ctx.cumulative_pass_nr());
            }
            context_menu::ContextAction::AddComment => {
                let sr = canvas_drag::find_block_screen_rect(&bid, layouts_by_stack, &canvas.exprs.embedded_hits)
                    .map(|(r, _)| r)
                    .unwrap_or_else(|| Rect::from_min_size(canvas.last_canvas_rect.center(), Vec2::new(140.0 * canvas.zoom, 30.0 * canvas.zoom)));
                let wmin = viewport_nav::screen_to_world(canvas_rect.min, canvas.pan, canvas.zoom, sr.min);
                let wmax = viewport_nav::screen_to_world(canvas_rect.min, canvas.pan, canvas.zoom, sr.max);
                let cid = crate::comments::add_block_comment(&mut canvas.comments, &bid, Rect::from_min_max(wmin, wmax));
                canvas.comment_ui.focus_request_id = Some(cid);
                modified = true;
            }
            context_menu::ContextAction::FocusComment => {
                if let Some(cid) = crate::comments::find_comment_id_for_block(&canvas.comments, &bid) {
                    if let Some(c) = canvas.comments.get_mut(&cid) {
                        c.minimized = false;
                        canvas.pan = crate::comments::focus_comment_pan(c, canvas_rect, canvas.zoom);
                        canvas.comment_ui.focus_request_id = Some(cid);
                    }
                }
            }
            context_menu::ContextAction::DeleteComment => {
                if crate::comments::remove_comment_for_block(&mut canvas.comments, &bid) { modified = true; }
            }
            other => {
                if context_menu::execute_non_dup_action(&bid, other, blocks, catalog, &mut canvas.dropped_positions, &mut canvas.z_order, &mut canvas.selected_block_id) {
                    crate::comments::sync_orphaned_comments(&mut canvas.comments, blocks);
                    canvas.layout_cache.invalidate();
                    modified = true;
                }
            }
        }
    }
    if let Some(act) = crate::empty_menu::show_empty_canvas_menu_ext(ctx, &mut canvas.empty_menu_pos, blocks, &mut canvas.dropped_positions, catalog) {
        match act {
            crate::empty_menu::EmptyMenuAction::ArrangeBlocks => { canvas.layout_cache.invalidate(); modified = true; }
            crate::empty_menu::EmptyMenuAction::AddNote(sp) => {
                let wp = viewport_nav::screen_to_world(canvas_rect.min, canvas.pan, canvas.zoom, sp);
                let cid = crate::comments::add_floating_comment(&mut canvas.comments, wp);
                canvas.comment_ui.focus_request_id = Some(cid);
                modified = true;
            }
        }
    }
    if let Some(opcode) = canvas.dragging_opcode.clone() {
        let pointer_pos = ctx.pointer_interact_pos().or_else(|| ctx.pointer_hover_pos());
        if let Some(pos) = pointer_pos {
            palette::draw_drag_ghost(ctx, catalog, &opcode, pos, canvas.zoom);
        }
        if ctx.input(|i| i.pointer.any_released()) {
            if let Some(pos) = pointer_pos.filter(|p| canvas_rect.contains(*p)) {
                if let Some(spec) = catalog.get_block(&opcode) {
                    let new_id = palette::instantiate_block(spec, blocks);
                    crate::searchable_dropdown::apply_context_defaults(&new_id, blocks, &canvas.available_costumes, &canvas.available_animations);
                    let wp = viewport_nav::screen_to_world(canvas_rect.min, canvas.pan, canvas.zoom, pos);
                    if let Some(ed) = expr_drop {
                        reporters::apply_expr_drop(
                            &new_id, ed, blocks, &mut canvas.dropped_positions, &mut canvas.z_order, wp,
                        );
                    } else if !palette_snap.is_some_and(|t| {
                        snap::apply_snap(&new_id, t, blocks, &mut canvas.dropped_positions, &mut canvas.z_order, catalog)
                    }) {
                        canvas.dropped_positions.insert(new_id.clone(), wp);
                        drag::bring_to_front(&mut canvas.z_order, &new_id);
                    }
                    canvas.selected_block_id = Some(new_id);
                    canvas.layout_cache.invalidate();
                    modified = true;
                }
            }
            canvas.dragging_opcode = None;
        }
    }
    if crate::variables_ui::handle_var_drag_and_drop(
        ctx, &mut canvas.dragging_var_name, canvas_rect, canvas.pan, canvas.zoom, catalog,
        expr_drop, blocks, &mut canvas.dropped_positions, &mut canvas.z_order, &mut canvas.selected_block_id,
    ) {
        canvas.layout_cache.invalidate();
        modified = true;
    }
    if crate::custom_blocks_modal::handle_custom_drag_drop(
        ctx, &mut canvas.custom_blocks_ui.dragging, canvas_rect, canvas.pan, canvas.zoom, catalog,
        palette_snap, expr_drop, blocks, &mut canvas.dropped_positions, &mut canvas.z_order, &mut canvas.selected_block_id,
    ) {
        canvas.layout_cache.invalidate();
        modified = true;
    }
    if quick_add::show_quick_add_popup(
        ctx, &mut canvas.quick_add, catalog, blocks,
        &mut canvas.dropped_positions, &mut canvas.z_order, &mut canvas.selected_block_id,
        canvas.uses_rml_sprites, &canvas.active_extensions,
    ) {
        if let Some(ref new_id) = canvas.selected_block_id {
            crate::searchable_dropdown::apply_context_defaults(new_id, blocks, &canvas.available_costumes, &canvas.available_animations);
        }
        canvas.layout_cache.invalidate();
        modified = true;
    }
    modified
}

/// Pinta las layouts de una pila aplicando viewport culling por bloque y registrando
/// hits de inputs, reporteros anidados y botones de plegado (`▸`/`▾`).
#[allow(clippy::too_many_arguments)]
pub fn paint_layouts(
    painter: &Painter,
    viewport: Rect,
    catalog: &BlockCatalog,
    blocks: &HashMap<String, BlockDef>,
    layouts: &[BlockLayout],
    zoom: f32,
    inline_hits: &mut Vec<InputSlotHit>,
    exprs: &mut ExprRegistry,
    collapse_hits: &mut Vec<(String, Rect)>,
) {
    let m = shapes::BlockMetrics::scaled(zoom);
    let mid_font = FontId::proportional((10.5 * zoom).clamp(8.0, 16.0));
    for item in layouts {
        if !layout_cache::is_stack_visible(layout_cache::compute_block_bounds(item, zoom), viewport) {
            continue;
        }
        let Some(block) = blocks.get(&item.id) else {
            continue;
        };
        let (fill, stroke_col) = if matches!(block.opcode.as_str(), "procedures_definition" | "procedures_call" | "procedures_call_reporter") {
            let (bf, bs, _, _) = crate::custom_blocks::colors_for_block(block);
            (bf, bs)
        } else {
            catalog.colors_for_opcode(&block.opcode)
        };
        let hdr = Rect::from_min_size(item.pos, Vec2::new(item.width, item.header_h));
        let stroke = Stroke::new(1.2_f32, stroke_col);
        let collapsible = collapse::is_collapsible(item.shape);

        if item.collapsed && collapsible {
            let shell_shape = match item.shape {
                BlockShape::Hat => BlockShape::Hat,
                _ if item.is_cap_bottom => BlockShape::Cap,
                _ => BlockShape::Stack,
            };
            shapes::draw_block_shape(painter, hdr, shell_shape, zoom, fill, stroke);
            reporters::paint_block_header(
                painter, &item.id, block, hdr, item.shape, catalog, blocks, zoom, inline_hits, exprs, 0,
            );
            let btn = collapse::toggle_button_rect(hdr, item.header_content_w, zoom);
            collapse::draw_toggle_button(painter, btn, true, zoom);
            collapse_hits.push((item.id.clone(), btn));
            if item.collapsed_count > 0 || matches!(item.shape, BlockShape::CBlock | BlockShape::CElse | BlockShape::CMulti) {
                collapse::draw_collapsed_summary(painter, hdr, item.collapsed_count, zoom, fill, stroke);
            }
            continue;
        }

        match item.shape {
            BlockShape::CBlock => {
                shapes::draw_c_block_shape(painter, hdr, item.sub1_h, None, item.is_cap_bottom, zoom, fill, stroke);
                reporters::paint_block_header(painter, &item.id, block, hdr, item.shape, catalog, blocks, zoom, inline_hits, exprs, 0);
                let btn = collapse::toggle_button_rect(hdr, item.header_content_w, zoom);
                collapse::draw_toggle_button(painter, btn, false, zoom);
                collapse_hits.push((item.id.clone(), btn));
                paint_layouts(painter, viewport, catalog, blocks, &item.sub1, zoom, inline_hits, exprs, collapse_hits);
            }
            BlockShape::CElse => {
                shapes::draw_c_block_shape(painter, hdr, item.sub1_h, Some(item.sub2_h), item.is_cap_bottom, zoom, fill, stroke);
                reporters::paint_block_header(painter, &item.id, block, hdr, item.shape, catalog, blocks, zoom, inline_hits, exprs, 0);
                let btn = collapse::toggle_button_rect(hdr, item.header_content_w, zoom);
                collapse::draw_toggle_button(painter, btn, false, zoom);
                collapse_hits.push((item.id.clone(), btn));
                let mid_y = hdr.max.y + item.sub1_h + m.mid_bar_h * 0.5;
                painter.text(Pos2::new(hdr.min.x + 10.0 * zoom, mid_y), Align2::LEFT_CENTER, "si no", mid_font.clone(), Color32::WHITE);
                paint_layouts(painter, viewport, catalog, blocks, &item.sub1, zoom, inline_hits, exprs, collapse_hits);
                paint_layouts(painter, viewport, catalog, blocks, &item.sub2, zoom, inline_hits, exprs, collapse_hits);
            }
            BlockShape::CMulti => {
                crate::multi_branch_paint::draw_multi_c_block_shape(painter, hdr, item.sub1_h, &item.extra_branches, item.is_cap_bottom, zoom, fill, stroke);
                reporters::paint_block_header(painter, &item.id, block, hdr, item.shape, catalog, blocks, zoom, inline_hits, exprs, 0);
                let btn = collapse::toggle_button_rect(hdr, item.header_content_w, zoom);
                collapse::draw_toggle_button(painter, btn, false, zoom);
                collapse_hits.push((item.id.clone(), btn));
                if !item.sub1.is_empty() {
                    paint_layouts(painter, viewport, catalog, blocks, &item.sub1, zoom, inline_hits, exprs, collapse_hits);
                }
                let mut y = hdr.max.y + item.sub1_h;
                for br in &item.extra_branches {
                    let bar_rect = Rect::from_min_size(Pos2::new(hdr.min.x, y), Vec2::new(hdr.width(), br.bar_h));
                    crate::multi_branch_paint::paint_branch_bar(painter, &item.id, block, bar_rect, br, catalog, blocks, zoom, inline_hits, exprs);
                    if !br.blocks.is_empty() {
                        paint_layouts(painter, viewport, catalog, blocks, &br.blocks, zoom, inline_hits, exprs, collapse_hits);
                    }
                    y += br.bar_h + br.cavity_h;
                }
            }
            _ => {
                shapes::draw_block_shape(painter, hdr, item.shape, zoom, fill, stroke);
                reporters::paint_block_header(
                    painter, &item.id, block, hdr, item.shape, catalog, blocks, zoom, inline_hits, exprs, 0,
                );
                if collapsible {
                    let btn = collapse::toggle_button_rect(hdr, item.header_content_w, zoom);
                    collapse::draw_toggle_button(painter, btn, false, zoom);
                    collapse_hits.push((item.id.clone(), btn));
                }
            }
        }
    }
}

