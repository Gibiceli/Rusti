use crate::ops;
use egui::{Align2, Color32, Context, Id, Order, Pos2, Rect, Rounding, Stroke, Vec2};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

/// Estado del menú contextual (clic derecho sobre un bloque del lienzo).
#[derive(Debug, Clone)]
pub struct BlockContextMenu {
    pub block_id: String,
    pub pos: Pos2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextAction {
    ToggleCollapse,
    AddComment,
    FocusComment,
    DeleteComment,
    DuplicateStack,
    DeleteSingle,
    DeleteStack,
}

/// Dibuja el menú contextual flotante de acciones sobre un bloque.
pub fn show_context_menu(
    ctx: &Context,
    menu: &mut Option<BlockContextMenu>,
    has_next: bool,
    collapse_label: Option<&str>,
) -> Option<(String, ContextAction)> {
    show_context_menu_ext(ctx, menu, has_next, collapse_label, false)
}

/// Variante extendida con opciones de comentarios `//`.
pub fn show_context_menu_ext(
    ctx: &Context,
    menu: &mut Option<BlockContextMenu>,
    has_next: bool,
    collapse_label: Option<&str>,
    has_comment: bool,
) -> Option<(String, ContextAction)> {
    let active = menu.clone()?;
    let mut chosen: Option<ContextAction> = None;
    let mut close = false;

    let area_resp = egui::Area::new(Id::new("rusti_block_context_menu"))
        .order(Order::Foreground)
        .fixed_pos(active.pos)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .rounding(Rounding::same(6.0))
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.set_min_width(178.0);
                    if let Some(lbl) = collapse_label {
                        if ui.button(lbl).clicked() {
                            chosen = Some(ContextAction::ToggleCollapse);
                            close = true;
                        }
                        ui.separator();
                    }
                    if has_comment {
                        if ui.button("Ir al comentario").clicked() { chosen = Some(ContextAction::FocusComment); close = true; }
                        if ui.button("Eliminar comentario").clicked() { chosen = Some(ContextAction::DeleteComment); close = true; }
                    } else if ui.button("Añadir comentario (//)").clicked() {
                        chosen = Some(ContextAction::AddComment); close = true;
                    }
                    ui.separator();
                    let dup_label = if has_next { "Duplicar pila" } else { "Duplicar bloque" };
                    if ui.button(dup_label).clicked() {
                        chosen = Some(ContextAction::DuplicateStack);
                        close = true;
                    }
                    ui.separator();
                    if ui.button("Eliminar bloque").clicked() {
                        chosen = Some(ContextAction::DeleteSingle);
                        close = true;
                    }
                    if has_next && ui.button("Eliminar pila").clicked() {
                        chosen = Some(ContextAction::DeleteStack);
                        close = true;
                    }
                });
        });

    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let outside = ctx.input(|i| i.pointer.any_pressed())
        && ctx.pointer_interact_pos().is_some_and(|p| !area_resp.response.rect.contains(p));
    if escape || outside {
        close = true;
    }
    if close {
        *menu = None;
    }
    chosen.map(|a| (active.block_id, a))
}

/// Muestra el menú contextual y devuelve `(block_id, action)` si el usuario eligió una opción.
pub fn poll_context_action(
    ctx: &Context,
    menu: &mut Option<BlockContextMenu>,
    blocks: &HashMap<String, BlockDef>,
    catalog: &crate::catalog::BlockCatalog,
) -> Option<(String, ContextAction)> {
    poll_context_action_ext(ctx, menu, blocks, catalog, &HashMap::new())
}

/// Variante de `poll_context_action` consciente de comentarios `//` existentes.
pub fn poll_context_action_ext(
    ctx: &Context,
    menu: &mut Option<BlockContextMenu>,
    blocks: &HashMap<String, BlockDef>,
    catalog: &crate::catalog::BlockCatalog,
    comments: &HashMap<String, crate::comments::ScriptComment>,
) -> Option<(String, ContextAction)> {
    let (has_next, collapse_label, has_comment) = menu
        .as_ref()
        .and_then(|m| blocks.get(&m.block_id).map(|b| (m.block_id.as_str(), b)))
        .map(|(bid, b)| {
            let shape = catalog
                .get_block(&b.opcode)
                .map(|s| s.shape)
                .unwrap_or(crate::catalog::BlockShape::Stack);
            let lbl = if crate::collapse::is_collapsible(shape) {
                match (shape, b.collapsed) {
                    (crate::catalog::BlockShape::Hat, true) => Some("Expandir pila"),
                    (crate::catalog::BlockShape::Hat, false) => Some("Plegar pila"),
                    (_, true) => Some("Expandir bloque"),
                    (_, false) => Some("Plegar bloque"),
                }
            } else {
                None
            };
            (b.next.is_some(), lbl, crate::comments::find_comment_id_for_block(comments, bid).is_some())
        })
        .unwrap_or((false, None, false));
    show_context_menu_ext(ctx, menu, has_next, collapse_label, has_comment)
}

/// Ejecuta acciones del menú contextual distintas de `DuplicateStack` (gestionado por `canvas_drag`).
pub fn execute_non_dup_action(
    bid: &str,
    action: ContextAction,
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &crate::catalog::BlockCatalog,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    selected_block_id: &mut Option<String>,
) -> bool {
    match action {
        ContextAction::ToggleCollapse => crate::collapse::toggle_collapsed(bid, blocks, catalog),
        ContextAction::DeleteSingle => {
            ops::delete_single_block(bid, blocks, dropped_positions, z_order);
            if selected_block_id.as_deref() == Some(bid) { *selected_block_id = None; }
            true
        }
        ContextAction::DeleteStack => {
            ops::delete_stack(bid, blocks, dropped_positions, z_order);
            if selected_block_id.as_deref() == Some(bid) { *selected_block_id = None; }
            true
        }
        ContextAction::DuplicateStack | ContextAction::AddComment | ContextAction::FocusComment | ContextAction::DeleteComment => false,
    }
}

/// Ejecuta la acción elegida en el menú contextual sobre `blocks`.
pub fn apply_context_action(
    ctx: &Context,
    menu: &mut Option<BlockContextMenu>,
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &crate::catalog::BlockCatalog,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    selected_block_id: &mut Option<String>,
) -> bool {
    let Some((bid, action)) = poll_context_action(ctx, menu, blocks, catalog) else {
        return false;
    };
    match action {
        ContextAction::DuplicateStack => {
            let origin = dropped_positions.get(&bid).copied().unwrap_or(Pos2::new(40.0, 40.0));
            if let Some(new_id) = ops::duplicate_stack(&bid, blocks, dropped_positions, z_order, origin) {
                *selected_block_id = Some(new_id);
                return true;
            }
            false
        }
        other => execute_non_dup_action(&bid, other, blocks, catalog, dropped_positions, z_order, selected_block_id),
    }
}

/// Dibuja el overlay de papelera sobre la paleta cuando se arrastra una pila hacia ella.
pub fn draw_trash_overlay(painter: &egui::Painter, palette_rect: Rect) {
    let fill = Color32::from_rgba_unmultiplied(200, 48, 48, 72);
    let stroke = Stroke::new(2.0_f32, Color32::from_rgb(235, 80, 80));
    painter.rect_filled(palette_rect, Rounding::same(6.0), fill);
    painter.rect_stroke(palette_rect, Rounding::same(6.0), stroke);
    let badge = Rect::from_center_size(
        palette_rect.center(),
        Vec2::new((palette_rect.width() - 24.0).max(110.0), 54.0),
    );
    painter.rect_filled(badge, Rounding::same(8.0), Color32::from_rgba_unmultiplied(36, 12, 12, 220));
    painter.rect_stroke(badge, Rounding::same(8.0), Stroke::new(1.2_f32, Color32::from_rgb(235, 95, 95)));
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        "🗑 Soltar para eliminar",
        egui::FontId::proportional(13.0),
        Color32::from_rgb(255, 220, 220),
    );
}

