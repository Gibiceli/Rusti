use crate::editor_icons::{draw_studio_icon, StudioIcon};
use crate::sprite_studio_canvas::{fit_rect_in_box, MAX_STUDIO_ZOOM};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Key, Layout, Margin, Painter, Pos2, Rect, RichText,
    Rounding, Sense, Stroke, TextureHandle, Ui, Vec2,
};
use rusti_player::rml::RmlCategory;

// Unified dark studio hierarchy palette (v0.4.3b).
pub const BG_CANVAS: Color32 = Color32::from_rgb(20, 22, 27);      // #14161B
pub const CHECKER_A: Color32 = Color32::from_rgb(27, 30, 37);      // #1B1E25
pub const CHECKER_B: Color32 = Color32::from_rgb(34, 38, 48);      // #222630
pub const BG_BAR: Color32 = Color32::from_rgb(27, 30, 36);         // #1B1E24
pub const BG_PANEL: Color32 = Color32::from_rgb(26, 29, 36);       // #1A1D24
pub const BORDER: Color32 = Color32::from_rgb(42, 47, 58);         // #2A2F3A
pub const CARD_BG: Color32 = Color32::from_rgb(33, 37, 46);        // #21252E
pub const CARD_BORDER: Color32 = Color32::from_rgb(47, 53, 66);    // #2F3542
pub const CARD_SEL_BG: Color32 = Color32::from_rgb(38, 48, 66);    // #263042
pub const CARD_HOVER_BG: Color32 = Color32::from_rgb(40, 45, 56);  // #282D38
pub const PILL_BG: Color32 = Color32::from_rgb(20, 23, 29);        // #14171D
pub const ACCENT: Color32 = Color32::from_rgb(59, 130, 246);       // #3B82F6
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(147, 197, 253);
pub const TEAL: Color32 = Color32::from_rgb(0, 191, 165);          // #00BFA5
pub const DANGER: Color32 = Color32::from_rgb(224, 82, 82);        // #E05252
pub const AMBER: Color32 = Color32::from_rgb(245, 158, 11);
pub const TEXT: Color32 = Color32::from_rgb(229, 231, 235);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(156, 163, 175);
pub const TEXT_DIM: Color32 = Color32::from_rgb(107, 114, 128);

pub const TOP_BAR_H: f32 = 38.0;
pub const BOTTOM_TRANSPORT_H: f32 = 54.0;
pub const BOTTOM_STRIP_H: f32 = 112.0;
pub const LEFT_CATS_W: f32 = 216.0;
pub const RIGHT_PROPS_W: f32 = 256.0;

pub fn format_frame_badge(count: usize) -> String { format!("{}f", count) }
pub fn format_zoom_percent(zoom: f32) -> String { format!("{:.0}%", zoom * 100.0) }

pub fn truncate_label(text: &str, max_chars: usize) -> String {
    if max_chars == 0 { return String::new(); }
    if text.chars().count() <= max_chars { return text.to_string(); }
    if max_chars == 1 { return "…".into(); }
    let mut s: String = text.chars().take(max_chars - 1).collect();
    s.push('…');
    s
}

pub fn top_bar_frame() -> egui::Frame { egui::Frame::none().fill(BG_BAR).stroke(Stroke::new(1.0_f32, BORDER)).inner_margin(Margin::symmetric(10.0, 5.0)) }
pub fn bottom_bar_frame() -> egui::Frame { egui::Frame::none().fill(BG_BAR).stroke(Stroke::new(1.0_f32, BORDER)).inner_margin(Margin::symmetric(10.0, 4.0)) }
pub fn side_panel_frame() -> egui::Frame { egui::Frame::none().fill(BG_PANEL).stroke(Stroke::new(1.0_f32, BORDER)).inner_margin(Margin::symmetric(8.0, 8.0)) }
pub fn canvas_frame() -> egui::Frame { egui::Frame::none().fill(BG_CANVAS) }

pub fn studio_card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    studio_card_with_action(ui, title, |_| {}, body);
}

pub fn studio_card_with_action(ui: &mut Ui, title: &str, header_right: impl FnOnce(&mut Ui), body: impl FnOnce(&mut Ui)) {
    egui::Frame::none().fill(CARD_BG).stroke(Stroke::new(1.0_f32, CARD_BORDER)).rounding(Rounding::same(6.0)).inner_margin(Margin::same(10.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).strong().size(11.5).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| header_right(ui));
        });
        ui.add_space(6.0);
        body(ui);
    });
    ui.add_space(8.0);
}

pub fn studio_badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::monospace(10.0), fg);
    let (r, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 10.0, 18.0), Sense::hover());
    ui.painter().rect(r, Rounding::same(9.0), bg, Stroke::new(1.0_f32, CARD_BORDER));
    ui.painter().galley(Pos2::new(r.left() + 5.0, r.center().y - galley.size().y * 0.5), galley, fg);
}

/// Painter-drawn icon button immune to `right_to_left` layout reversal.
pub fn studio_icon_btn(ui: &mut Ui, icon: StudioIcon, size: f32, active: bool, danger: bool, enabled: bool, tooltip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), if enabled { Sense::click() } else { Sense::hover() });
    let hov = enabled && resp.hovered();
    let (bg, border, fg) = if !enabled {
        (Color32::TRANSPARENT, Stroke::NONE, TEXT_DIM.gamma_multiply(0.55))
    } else if danger && hov {
        (DANGER.gamma_multiply(0.22), Stroke::new(1.0_f32, DANGER.gamma_multiply(0.75)), DANGER)
    } else if active {
        (ACCENT.gamma_multiply(0.26), Stroke::new(1.1_f32, ACCENT), ACCENT_TEXT)
    } else if hov {
        (CARD_HOVER_BG, Stroke::new(1.0_f32, CARD_BORDER), TEXT)
    } else {
        (Color32::TRANSPARENT, Stroke::NONE, if danger { DANGER.gamma_multiply(0.8) } else { TEXT_MUTED })
    };
    ui.painter().rect(rect, Rounding::same(4.0), bg, border);
    draw_studio_icon(ui.painter(), rect, icon, fg);
    if tooltip.is_empty() { resp } else { resp.on_hover_text(tooltip) }
}

/// Painter-drawn compact button with left vector icon + label (immune to `right_to_left`).
#[allow(clippy::too_many_arguments)]
pub fn studio_tool_btn(
    ui: &mut Ui, icon: Option<StudioIcon>, label: &str, height: f32,
    active: bool, primary: bool, enabled: bool, min_w: f32, tooltip: &str,
) -> egui::Response {
    let fg_calc = if !enabled { TEXT_DIM } else if primary { Color32::WHITE } else if active { ACCENT_TEXT } else { TEXT };
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(11.5), fg_calc);
    let icon_w = if icon.is_some() { 16.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() { 4.0 } else { 0.0 };
    let w = (16.0 + icon_w + gap + galley.size().x).max(min_w);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), if enabled { Sense::click() } else { Sense::hover() });
    let hov = enabled && resp.hovered();
    let (bg, border, fg) = if !enabled {
        (CARD_BG.gamma_multiply(0.6), Stroke::new(1.0_f32, BORDER), TEXT_DIM)
    } else if primary {
        (if hov { Color32::from_rgb(77, 145, 250) } else { ACCENT }, Stroke::new(1.0_f32, Color32::from_rgb(96, 165, 250)), Color32::WHITE)
    } else if active {
        (ACCENT.gamma_multiply(0.24), Stroke::new(1.1_f32, ACCENT), ACCENT_TEXT)
    } else if hov {
        (CARD_HOVER_BG, Stroke::new(1.0_f32, Color32::from_rgb(66, 74, 92)), TEXT)
    } else {
        (CARD_BG, Stroke::new(1.0_f32, CARD_BORDER), TEXT)
    };
    ui.painter().rect(rect, Rounding::same(5.0), bg, border);
    let mut x = rect.center().x - (icon_w + gap + galley.size().x) * 0.5;
    if let Some(ic) = icon {
        draw_studio_icon(ui.painter(), Rect::from_min_size(Pos2::new(x, rect.center().y - 7.5), Vec2::splat(15.0)), ic, fg);
        x += icon_w + gap;
    }
    ui.painter().galley(Pos2::new(x, rect.center().y - galley.size().y * 0.5), galley, fg);
    if tooltip.is_empty() { resp } else { resp.on_hover_text(tooltip) }
}

pub fn studio_toggle_pill(ui: &mut Ui, icon: StudioIcon, label: &str, active: bool, active_col: Color32, tooltip: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(11.5), TEXT);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(35.0 + galley.size().x, 24.0), Sense::click());
    let (bg, border, fg) = if active {
        (active_col.gamma_multiply(0.22), Stroke::new(1.1_f32, active_col), if active_col == TEAL { Color32::from_rgb(104, 240, 224) } else { ACCENT_TEXT })
    } else if resp.hovered() {
        (CARD_HOVER_BG, Stroke::new(1.0_f32, CARD_BORDER), TEXT)
    } else {
        (CARD_BG, Stroke::new(1.0_f32, CARD_BORDER), TEXT_MUTED)
    };
    ui.painter().rect(rect, Rounding::same(5.0), bg, border);
    let ix = rect.left() + 7.0;
    draw_studio_icon(ui.painter(), Rect::from_min_size(Pos2::new(ix, rect.center().y - 7.5), Vec2::splat(15.0)), icon, fg);
    ui.painter().galley(Pos2::new(ix + 19.0, rect.center().y - galley.size().y * 0.5), galley, fg);
    if tooltip.is_empty() { resp } else { resp.on_hover_text(tooltip) }
}

/// Grouped dark zoom pill strictly ordered LEFT->RIGHT: `[-] · 59% · [+] · [Encajar]`.
pub fn zoom_control_pill(ui: &mut Ui, zoom: &mut f32, fit_requested: &mut bool) {
    zoom_control_pill_bounds(ui, zoom, fit_requested, crate::sprite_studio_canvas::MIN_STUDIO_ZOOM, MAX_STUDIO_ZOOM);
}

pub fn zoom_control_pill_max(ui: &mut Ui, zoom: &mut f32, fit_requested: &mut bool, max_zoom: f32) {
    zoom_control_pill_bounds(ui, zoom, fit_requested, crate::sprite_studio_canvas::MIN_STUDIO_ZOOM, max_zoom);
}

pub fn zoom_control_pill_bounds(ui: &mut Ui, zoom: &mut f32, fit_requested: &mut bool, min_zoom: f32, max_zoom: f32) {
    let max_pct = format!("Acercar (máx. {:.0}%)", max_zoom * 100.0);
    let min_pct = format!("Alejar (mín. {:.0}%)", min_zoom * 100.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(200.0, 26.0), Sense::hover());
    ui.painter().rect(rect, Rounding::same(6.0), PILL_BG, Stroke::new(1.0_f32, CARD_BORDER));
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(4.0, 2.0))).layout(Layout::left_to_right(Align::Center)));
    inner.spacing_mut().item_spacing.x = 2.0;
    if studio_icon_btn(&mut inner, StudioIcon::ZoomOut, 22.0, false, false, true, &min_pct).clicked() {
        *zoom = crate::sprite_studio_canvas::clamp_zoom_bounds(*zoom / 1.25, min_zoom, max_zoom);
    }
    let (lr, _) = inner.allocate_exact_size(Vec2::new(50.0, 22.0), Sense::hover());
    inner.painter().text(lr.center(), Align2::CENTER_CENTER, format_zoom_percent(*zoom), FontId::monospace(10.8), TEXT);
    if studio_icon_btn(&mut inner, StudioIcon::ZoomIn, 22.0, false, false, true, &max_pct).clicked() {
        *zoom = crate::sprite_studio_canvas::clamp_zoom_bounds(*zoom * 1.25, min_zoom, max_zoom);
    }
    let (sr, _) = inner.allocate_exact_size(Vec2::new(6.0, 16.0), Sense::hover());
    inner.painter().line_segment([sr.center_top(), sr.center_bottom()], Stroke::new(1.0_f32, BORDER));
    if studio_tool_btn(&mut inner, Some(StudioIcon::Fit), "Encajar", 22.0, false, false, true, 78.0, "Encajar y centrar en la vista (0 / F)").clicked() { *fit_requested = true; }
}

/// Semitransparent rounded dark pill for crisp text readability on top of any sprite pixels.
pub fn draw_canvas_pill(painter: &Painter, anchor: Pos2, align: Align2, text: &str, text_col: Color32, font_size: f32) -> Rect {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::monospace(font_size), text_col);
    let rect = align.anchor_size(anchor, galley.size() + Vec2::new(12.0, 5.0));
    painter.rect(rect, Rounding::same(4.0), Color32::from_black_alpha(190), Stroke::new(1.0_f32, Color32::from_white_alpha(36)));
    painter.galley(rect.min + Vec2::new(6.0, 2.5), galley, text_col);
    rect
}

pub fn draw_section_sep(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(4.0), 5.0), Sense::hover());
    ui.painter().line_segment([Pos2::new(r.left(), r.center().y), Pos2::new(r.right(), r.center().y)], Stroke::new(1.0_f32, BORDER));
}
pub fn draw_v_sep(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(8.0, 20.0), Sense::hover());
    ui.painter().line_segment([Pos2::new(r.center().x, r.top() + 2.0), Pos2::new(r.center().x, r.bottom() - 2.0)], Stroke::new(1.0_f32, BORDER));
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CategoryPanelAction {
    Select(usize), Create, StartRename(usize), CommitRename(usize, String),
    CancelRename, Duplicate(usize), MoveUp(usize), MoveDown(usize), Delete(usize),
}

/// Shared category list panel with thumbnails, frame-count badges, inline rename, and pinned 5-icon footer.
#[allow(clippy::too_many_arguments)]
pub fn category_list_panel<'a, F>(
    ui: &mut Ui, id_salt: &str, categories: &[RmlCategory], selected: usize, editable: bool,
    renaming_cat: Option<usize>, rename_buf: &mut String, tex_lookup: &F,
) -> Option<CategoryPanelAction>
where F: Fn(&str) -> Option<&'a TextureHandle> {
    let mut act = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Categorías").strong().size(12.0).color(TEXT));
        if editable {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if studio_tool_btn(ui, Some(StudioIcon::Plus), "Nueva", 22.0, false, true, true, 66.0, "Crear nueva categoría").clicked() {
                    act = Some(CategoryPanelAction::Create);
                }
            });
        }
    });
    ui.add_space(4.0);
    draw_section_sep(ui);
    ui.add_space(2.0);
    let footer_h = if editable { 34.0 } else { 0.0 };
    let list_h = (ui.available_height() - footer_h).max(40.0);
    let avail_w = ui.available_width();
    egui::ScrollArea::vertical().id_salt(id_salt).auto_shrink([false, false]).max_height(list_h).show(ui, |ui| {
        ui.set_width(avail_w);
        if categories.is_empty() {
            ui.add_space(10.0);
            ui.label(RichText::new("Sin categorías.\nPulsa '+ Nueva' o sube una imagen.").small().color(TEXT_DIM));
        }
        for (ci, cat) in categories.iter().enumerate() {
            let is_sel = ci == selected;
            if editable && renaming_cat == Some(ci) {
                let (rr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
                ui.painter().rect(rr, Rounding::same(5.0), CARD_SEL_BG, Stroke::new(1.1_f32, ACCENT));
                let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rr.shrink2(Vec2::new(5.0, 6.0))).layout(Layout::left_to_right(Align::Center)));
                row.spacing_mut().item_spacing.x = 3.0;
                let ed = row.add(egui::TextEdit::singleline(rename_buf).desired_width((row.available_width() - 48.0).max(60.0)));
                if row.input(|i| i.key_pressed(Key::Escape)) { act = Some(CategoryPanelAction::CancelRename); }
                else if row.input(|i| i.key_pressed(Key::Enter)) && (ed.has_focus() || ed.lost_focus()) {
                    act = Some(CategoryPanelAction::CommitRename(ci, rename_buf.trim().to_string()));
                }
                if studio_icon_btn(&mut row, StudioIcon::Check, 20.0, true, false, true, "Confirmar (Enter)").clicked() {
                    act = Some(CategoryPanelAction::CommitRename(ci, rename_buf.trim().to_string()));
                }
                if studio_icon_btn(&mut row, StudioIcon::Close, 20.0, false, true, true, "Cancelar (Esc)").clicked() {
                    act = Some(CategoryPanelAction::CancelRename);
                }
                ui.add_space(4.0);
                continue;
            }
            let (card_r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click());
            let bg = if is_sel { CARD_SEL_BG } else if resp.hovered() { CARD_HOVER_BG } else { CARD_BG };
            let bd = Stroke::new(1.0_f32, if is_sel { ACCENT.gamma_multiply(0.65) } else { CARD_BORDER });
            let p = ui.painter();
            p.rect(card_r, Rounding::same(5.0), bg, bd);
            if is_sel { p.rect_filled(Rect::from_min_size(card_r.min, Vec2::new(3.0, card_r.height())), Rounding::same(2.0), ACCENT); }
            let thumb = Rect::from_min_size(Pos2::new(card_r.left() + 8.0, card_r.center().y - 14.0), Vec2::splat(28.0));
            p.rect(thumb, Rounding::same(4.0), PILL_BG, Stroke::new(1.0_f32, CARD_BORDER));
            if let Some(t) = cat.frames.first().and_then(|rel| tex_lookup(rel)) {
                let sz = t.size_vec2();
                p.image(t.id(), fit_rect_in_box(thumb.shrink(2.0), sz.x, sz.y), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            } else { draw_studio_icon(p, thumb.shrink(5.0), StudioIcon::Image, TEXT_DIM); }
            let badge_txt = format_frame_badge(cat.frames.len());
            let bgal = p.layout_no_wrap(badge_txt.clone(), FontId::monospace(9.5), if is_sel { ACCENT_TEXT } else { TEXT_MUTED });
            let b_rect = Rect::from_min_size(Pos2::new(card_r.right() - bgal.size().x - 16.0, card_r.center().y - 9.0), Vec2::new(bgal.size().x + 10.0, 18.0));
            p.rect(b_rect, Rounding::same(9.0), PILL_BG, Stroke::new(1.0_f32, CARD_BORDER));
            p.galley(Pos2::new(b_rect.left() + 5.0, b_rect.center().y - bgal.size().y * 0.5), bgal, TEXT_MUTED);
            let name_rect = Rect::from_min_max(Pos2::new(thumb.right() + 7.0, card_r.top()), Pos2::new(b_rect.left() - 4.0, card_r.bottom()));
            p.with_clip_rect(name_rect).text(Pos2::new(name_rect.left(), card_r.center().y), Align2::LEFT_CENTER, truncate_label(&cat.name, 16), FontId::proportional(11.5), if is_sel { TEXT } else { TEXT_MUTED });
            if resp.clicked() && !is_sel { act = Some(CategoryPanelAction::Select(ci)); }
            if editable && resp.double_clicked() { act = Some(CategoryPanelAction::StartRename(ci)); }
            resp.on_hover_text(format!("{} · {}", cat.name, badge_txt));
            ui.add_space(4.0);
        }
    });
    if editable {
        draw_section_sep(ui);
        let (has_sel, can_up, can_dn) = (selected < categories.len(), selected < categories.len() && selected > 0, selected + 1 < categories.len());
        let (fr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
        let slot_w = (fr.width() / 5.0).max(24.0);
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(fr).layout(Layout::left_to_right(Align::Center)));
        bar.spacing_mut().item_spacing.x = 0.0;
        let del_tip = if has_sel { format!("Eliminar '{}'", categories[selected].name) } else { "Eliminar".into() };
        for (ic, en, dng, tip, next_act) in [
            (StudioIcon::Pencil, has_sel, false, "Renombrar", CategoryPanelAction::StartRename(selected)),
            (StudioIcon::Copy, has_sel, false, "Duplicar", CategoryPanelAction::Duplicate(selected)),
            (StudioIcon::ArrowUp, can_up, false, "Subir", CategoryPanelAction::MoveUp(selected)),
            (StudioIcon::ArrowDown, can_dn, false, "Bajar", CategoryPanelAction::MoveDown(selected)),
            (StudioIcon::Trash, has_sel, true, del_tip.as_str(), CategoryPanelAction::Delete(selected)),
        ] {
            let (sr, _) = bar.allocate_exact_size(Vec2::new(slot_w, 26.0), Sense::hover());
            let mut cell = bar.new_child(egui::UiBuilder::new().max_rect(sr).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
            if studio_icon_btn(&mut cell, ic, 24.0, false, dng, en, tip).clicked() && en { act = Some(next_act); }
        }
    }
    act
}
