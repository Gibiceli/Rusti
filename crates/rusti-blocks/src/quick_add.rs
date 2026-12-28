use crate::catalog::{BlockCatalog, BlockSpec};
use crate::drag;
use crate::palette;
use crate::palette_preview;
use crate::shapes;
use egui::{
    Area, Color32, Context, FontId, Frame, Id, Key, Modifiers, Order, Pos2, Rect, RichText,
    Rounding, ScrollArea, Sense, Stroke, TextEdit, Vec2,
};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

const POPUP_WIDTH: f32 = 500.0;
const LIST_MAX_HEIGHT: f32 = 360.0;
const PREVIEW_ZOOM: f32 = 0.80;

/// Estado del popup flotante Quick Add (`Tab` o `Ctrl+Espacio`).
#[derive(Debug, Clone, Default)]
pub struct QuickAddState {
    pub open: bool,
    pub screen_pos: Pos2,
    pub world_pos: Pos2,
    pub query: String,
    pub selected_idx: usize,
    pub just_opened: bool,
    pub scroll_to_selected: bool,
}

impl QuickAddState {
    pub fn open_at(&mut self, screen_pos: Pos2, world_pos: Pos2) {
        self.open = true;
        self.screen_pos = screen_pos;
        self.world_pos = world_pos;
        self.query.clear();
        self.selected_idx = 0;
        self.just_opened = true;
        self.scroll_to_selected = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.just_opened = false;
        self.scroll_to_selected = false;
    }
}

/// Filtra `catalog.blocks` para Quick Add: excluye `hidden: true`,
/// busca por subcadena en etiqueta, opcode y nombre de categoría, y ordena por relevancia.
pub fn filter_catalog_blocks<'a>(catalog: &'a BlockCatalog, query: &str) -> Vec<&'a BlockSpec> {
    filter_catalog_blocks_with_context(catalog, query, false)
}

/// Filtra `catalog.blocks` aplicando contexto `.rml` y extensiones activas.
pub fn filter_catalog_blocks_with_context<'a>(
    catalog: &'a BlockCatalog,
    query: &str,
    hide_legacy_costume: bool,
) -> Vec<&'a BlockSpec> {
    filter_catalog_blocks_ext(catalog, query, hide_legacy_costume, &[])
}

pub fn filter_catalog_blocks_ext<'a>(
    catalog: &'a BlockCatalog,
    query: &str,
    hide_legacy_costume: bool,
    active_extensions: &[String],
) -> Vec<&'a BlockSpec> {
    let q = query.trim().to_lowercase();
    let tokens: Vec<&str> = q.split_whitespace().collect();
    let cat_names: HashMap<&str, String> = catalog
        .categories
        .iter()
        .map(|c| (c.id.as_str(), c.name.to_lowercase()))
        .collect();

    let mut ranked: Vec<(u8, &BlockSpec)> = catalog
        .blocks
        .iter()
        .filter(|b| {
            catalog.is_block_visible_for_extensions(b, active_extensions)
                && !(hide_legacy_costume && crate::searchable_dropdown::is_legacy_costume_opcode(&b.opcode))
        })
        .filter_map(|b| {
            if tokens.is_empty() {
                return Some((2, b));
            }
            let lbl = b.label.to_lowercase();
            let op = b.opcode.to_lowercase();
            let cat = cat_names.get(b.category.as_str()).map(|s| s.as_str()).unwrap_or("");
            if !tokens.iter().all(|t| lbl.contains(t) || op.contains(t) || cat.contains(t)) {
                return None;
            }
            let score = if lbl.starts_with(&q) {
                0
            } else if lbl.contains(&q) {
                1
            } else if op.contains(&q) {
                2
            } else {
                3
            };
            Some((score, b))
        })
        .collect();

    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.label.cmp(&b.1.label)));
    ranked.into_iter().map(|(_, s)| s).collect()
}

/// Detecta `Tab` o `Ctrl+Espacio` cuando ningún `TextEdit` tiene foco.
pub fn poll_quick_add_shortcut(ctx: &Context, inline_editing: bool, already_open: bool) -> bool {
    if already_open || inline_editing || ctx.wants_keyboard_input() {
        return false;
    }
    ctx.input_mut(|i| {
        let ctrl_space = i.consume_key(Modifiers::CTRL, Key::Space);
        let tab = i.consume_key(Modifiers::NONE, Key::Tab);
        ctrl_space || tab
    })
}

/// Renderiza el popup flotante de Quick Add con vistas previas reales de bloques Scratch.
/// Devuelve `true` si se insertó un nuevo bloque.
#[allow(clippy::too_many_arguments)]
pub fn show_quick_add_popup(
    ctx: &Context,
    state: &mut QuickAddState,
    catalog: &BlockCatalog,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    selected_block_id: &mut Option<String>,
    hide_legacy_costume: bool,
    active_extensions: &[String],
) -> bool {
    if !state.open {
        return false;
    }

    let matches = filter_catalog_blocks_ext(catalog, &state.query, hide_legacy_costume, active_extensions);
    let max_items = matches.len().min(24);
    if max_items == 0 {
        state.selected_idx = 0;
    } else if state.selected_idx >= max_items {
        state.selected_idx = max_items - 1;
    }

    let esc = ctx.input(|i| i.key_pressed(Key::Escape));
    let enter = ctx.input(|i| i.key_pressed(Key::Enter));
    let mut arrow_down = false;
    let mut arrow_up = false;
    if max_items > 0 {
        arrow_down = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
        arrow_up = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp));
    }
    if arrow_down && max_items > 0 {
        state.selected_idx = (state.selected_idx + 1) % max_items;
        state.scroll_to_selected = true;
    }
    if arrow_up && max_items > 0 {
        state.selected_idx = (state.selected_idx + max_items - 1) % max_items;
        state.scroll_to_selected = true;
    }

    let mut chosen_opcode: Option<String> = None;
    let mut close = esc;
    if enter && max_items > 0 {
        chosen_opcode = Some(matches[state.selected_idx].opcode.clone());
        close = true;
    }

    let cat_labels: HashMap<&str, &str> = catalog
        .categories
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str()))
        .collect();
    let est_h = if max_items == 0 {
        98.0
    } else {
        (92.0 + (max_items as f32) * 44.0).min(LIST_MAX_HEIGHT + 86.0)
    };
    let popup_pos = clamp_to_viewport(ctx, state.screen_pos, Vec2::new(POPUP_WIDTH + 20.0, est_h));
    let font = FontId::proportional(10.0);
    let pill_font = FontId::proportional(9.4);
    let scroll_to_sel = std::mem::take(&mut state.scroll_to_selected);

    let area_resp = Area::new(Id::new("rusti_quick_add_popup"))
        .order(Order::Foreground)
        .fixed_pos(popup_pos)
        .constrain(true)
        .show(ctx, |ui| {
            Frame::popup(ui.style())
                .rounding(Rounding::same(8.0))
                .inner_margin(8.0)
                .stroke(Stroke::new(1.2_f32, Color32::from_rgb(92, 180, 138)))
                .show(ui, |ui| {
                    ui.set_width(POPUP_WIDTH);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Quick Add").strong().small());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new("Arriba/Abajo · Enter · Esc").small().weak());
                        });
                    });
                    ui.add_space(4.0);
                    let edit_resp = ui.add(
                        TextEdit::singleline(&mut state.query)
                            .hint_text("Buscar bloque...")
                            .desired_width(f32::INFINITY),
                    );
                    if state.just_opened {
                        edit_resp.request_focus();
                        state.just_opened = false;
                    }
                    if edit_resp.changed() {
                        state.selected_idx = 0;
                        state.scroll_to_selected = true;
                    }
                    ui.add_space(6.0);
                    if max_items == 0 {
                        ui.label(RichText::new("Sin coincidencias").small().weak());
                        return;
                    }
                    let list_h = ((max_items as f32) * 44.0).clamp(220.0, LIST_MAX_HEIGHT);
                    let avail_h = (ctx.screen_rect().height() - 120.0).max(200.0);
                    let target_h = list_h.min(avail_h);
                    ScrollArea::vertical()
                        .id_salt("rusti_quick_add_list")
                        .max_height(target_h)
                        .min_scrolled_height(target_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(POPUP_WIDTH - 12.0);
                            for (idx, spec) in matches.iter().take(max_items).enumerate() {
                                let is_sel = idx == state.selected_idx;
                                let (fill, stroke_col) = catalog.colors_for_opcode(&spec.opcode);
                                let cat_name = cat_labels.get(spec.category.as_str()).copied().unwrap_or(&spec.category);
                                let hdr_h = 27.0;
                                let overhang = shapes::top_overhang(spec.shape, PREVIEW_ZOOM);
                                let shape_h = palette_preview::preview_total_height(spec, hdr_h, PREVIEW_ZOOM);
                                let row_h = (shape_h + 12.0).max(38.0);
                                let (row_rect, click_resp) = ui.allocate_exact_size(
                                    Vec2::new(POPUP_WIDTH - 14.0, row_h),
                                    Sense::click(),
                                );
                                let p = ui.painter_at(row_rect.expand(2.0));
                                if is_sel {
                                    p.rect_filled(row_rect, Rounding::same(6.0), Color32::from_rgba_unmultiplied(92, 180, 138, 62));
                                    p.rect_stroke(row_rect, Rounding::same(6.0), Stroke::new(1.0_f32, Color32::from_rgb(92, 180, 138)));
                                }
                                let cat_font = FontId::proportional(9.5);
                                let cat_g = p.layout_no_wrap(cat_name.to_string(), cat_font.clone(), ui.visuals().weak_text_color());
                                let cat_reserve = cat_g.size().x + 16.0;
                                let raw_w = palette::measure_spec_width(&p, spec, &font, &pill_font, PREVIEW_ZOOM);
                                let max_blk_w = (row_rect.width() - cat_reserve - 10.0).max(130.0);
                                let blk_w = raw_w.max(100.0).min(max_blk_w);
                                let blk_y = row_rect.center().y - shape_h * 0.5 + overhang;
                                let body_rect = Rect::from_min_size(Pos2::new(row_rect.min.x + 8.0, blk_y), Vec2::new(raw_w.max(100.0), hdr_h));
                                let clip_right = (row_rect.max.x - cat_reserve).max(row_rect.min.x + 80.0);
                                let blk_clip = ui.painter_at(Rect::from_min_max(row_rect.min, Pos2::new(clip_right, row_rect.max.y)));
                                let stroke = Stroke::new(1.0_f32, stroke_col);
                                let draw_rect = if raw_w > max_blk_w {
                                    Rect::from_min_size(body_rect.min, Vec2::new(blk_w, hdr_h))
                                } else {
                                    body_rect
                                };
                                palette::draw_palette_block_shape(&blk_clip, draw_rect, spec, PREVIEW_ZOOM, fill, stroke);
                                palette::paint_spec_preview(&blk_clip, draw_rect, spec, &font, &pill_font, PREVIEW_ZOOM);
                                p.text(
                                    Pos2::new(row_rect.max.x - 8.0, row_rect.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    cat_name,
                                    cat_font,
                                    ui.visuals().weak_text_color(),
                                );
                                if is_sel && scroll_to_sel {
                                    click_resp.scroll_to_me(Some(egui::Align::Center));
                                }
                                if click_resp.hovered() {
                                    state.selected_idx = idx;
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if click_resp.clicked() {
                                    chosen_opcode = Some(spec.opcode.clone());
                                    close = true;
                                }
                                if raw_w > max_blk_w {
                                    click_resp.on_hover_text(&spec.label);
                                }
                                ui.add_space(2.0);
                            }
                        });
                });
        });

    let clicked_outside = ctx.input(|i| i.pointer.any_pressed())
        && ctx.pointer_interact_pos().is_some_and(|p| !area_resp.response.rect.contains(p));
    if clicked_outside {
        close = true;
    }

    let mut inserted = false;
    if let Some(opcode) = chosen_opcode {
        if let Some(spec) = catalog.get_block(&opcode) {
            let new_id = palette::instantiate_block(spec, blocks);
            dropped_positions.insert(new_id.clone(), state.world_pos);
            drag::bring_to_front(z_order, &new_id);
            *selected_block_id = Some(new_id);
            inserted = true;
        }
    }
    if close {
        state.close();
    }
    inserted
}

fn clamp_to_viewport(ctx: &Context, pos: Pos2, size: Vec2) -> Pos2 {
    let screen = ctx.screen_rect();
    let max_x = (screen.max.x - size.x - 12.0).max(screen.min.x + 8.0);
    let max_y = (screen.max.y - size.y - 12.0).max(screen.min.y + 8.0);
    Pos2::new(pos.x.clamp(screen.min.x + 8.0, max_x), pos.y.clamp(screen.min.y + 8.0, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_add_filters_legacy_costume_blocks_in_rml_context() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let legacy = filter_catalog_blocks_with_context(&cat, "disfraz", false);
        assert!(legacy.iter().any(|b| b.opcode == "looks_switchcostumeto"));
        let rml = filter_catalog_blocks_with_context(&cat, "disfraz", true);
        assert!(!rml.iter().any(|b| b.opcode == "looks_switchcostumeto"));
        assert!(!rml.iter().any(|b| b.opcode == "looks_nextcostume"));
        let anim = filter_catalog_blocks_with_context(&cat, "anim_play", true);
        assert!(anim.iter().any(|b| b.opcode == "anim_play"));
    }
}
