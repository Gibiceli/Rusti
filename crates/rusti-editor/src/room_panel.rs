//! Global left-panel `Escenas` tab (clean switch with `Objetos` so `Sonidos` is never squeezed).

use crate::editor_icons::StudioIcon;
use crate::sprite_studio_theme::{
    draw_section_sep, studio_icon_btn, studio_tool_btn, truncate_label, ACCENT, ACCENT_TEXT,
    CARD_BG, CARD_BORDER, CARD_HOVER_BG, CARD_SEL_BG, PILL_BG, TEAL, TEXT, TEXT_DIM, TEXT_MUTED,
};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Key, Layout, Pos2, Rect, RichText, Rounding, ScrollArea,
    Sense, Stroke, Ui, Vec2,
};
use rusti_player::rooms::RoomDef;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LeftPanelTab {
    #[default]
    Objects,
    Rooms,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomListAction {
    Create,
    Select(String),
    SetInitial(String),
    Rename { old_name: String, new_name: String },
    Duplicate(String),
    MoveUp(String),
    MoveDown(String),
    RequestDelete(String),
}

#[derive(Default)]
pub struct RoomListPanelState {
    pub renaming: Option<String>,
    pub rename_buf: String,
}

impl RoomListPanelState {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        rooms: &[RoomDef],
        initial_room: Option<&str>,
        active_room: Option<&str>,
    ) -> Option<RoomListAction> {
        let mut act = None;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Escenas (Rooms)").strong().size(12.0).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if studio_tool_btn(
                    ui, Some(StudioIcon::Plus), "Escena", 22.0, false, true, true, 72.0,
                    "Crear nueva escena (room_N)",
                )
                .clicked()
                {
                    act = Some(RoomListAction::Create);
                }
            });
        });
        ui.add_space(4.0);
        draw_section_sep(ui);
        ui.add_space(2.0);

        let sel_idx = active_room
            .and_then(|a| rooms.iter().position(|r| r.name.eq_ignore_ascii_case(a)));
        let footer_h = 34.0;
        let list_h = (ui.available_height() - footer_h).max(40.0);
        let avail_w = ui.available_width();

        ScrollArea::vertical()
            .id_salt("global_rooms_list")
            .auto_shrink([false, false])
            .max_height(list_h)
            .show(ui, |ui| {
                ui.set_width(avail_w);
                if rooms.is_empty() {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("Sin escenas.\nEl proyecto usa el escenario único clásico.\nPulsa '+ Escena' para crear una.")
                            .small()
                            .color(TEXT_DIM),
                    );
                    return;
                }
                for (idx, room) in rooms.iter().enumerate() {
                    let is_active = active_room.is_some_and(|a| a.eq_ignore_ascii_case(&room.name));
                    let is_init = initial_room.is_some_and(|i| i.eq_ignore_ascii_case(&room.name));
                    if self.renaming.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&room.name)) {
                        let (rr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
                        ui.painter().rect(rr, Rounding::same(5.0), CARD_SEL_BG, Stroke::new(1.1_f32, ACCENT));
                        let mut row = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rr.shrink2(Vec2::new(5.0, 5.0)))
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        row.spacing_mut().item_spacing.x = 3.0;
                        let ed = row.add(egui::TextEdit::singleline(&mut self.rename_buf).desired_width((row.available_width() - 48.0).max(52.0)));
                        if row.input(|i| i.key_pressed(Key::Escape)) {
                            self.renaming = None;
                        } else if row.input(|i| i.key_pressed(Key::Enter)) && (ed.has_focus() || ed.lost_focus()) {
                            let new_name = self.rename_buf.trim().to_string();
                            self.renaming = None;
                            if !new_name.is_empty() {
                                act = Some(RoomListAction::Rename { old_name: room.name.clone(), new_name });
                            }
                        }
                        if studio_icon_btn(&mut row, StudioIcon::Check, 20.0, true, false, true, "Confirmar (Enter)").clicked() {
                            let new_name = self.rename_buf.trim().to_string();
                            self.renaming = None;
                            if !new_name.is_empty() {
                                act = Some(RoomListAction::Rename { old_name: room.name.clone(), new_name });
                            }
                        }
                        if studio_icon_btn(&mut row, StudioIcon::Close, 20.0, false, true, true, "Cancelar (Esc)").clicked() {
                            self.renaming = None;
                        }
                        ui.add_space(3.0);
                        continue;
                    }

                    let (card_r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
                    let bg = if is_active { CARD_SEL_BG } else if resp.hovered() { CARD_HOVER_BG } else { CARD_BG };
                    let bd = Stroke::new(1.0_f32, if is_active { ACCENT.gamma_multiply(0.75) } else { CARD_BORDER });
                    let p = ui.painter();
                    p.rect(card_r, Rounding::same(5.0), bg, bd);
                    if is_active {
                        p.rect_filled(Rect::from_min_size(card_r.min, Vec2::new(3.0, card_r.height())), Rounding::same(2.0), ACCENT);
                    }
                    let badge_w = if is_init { 46.0 } else { 0.0 };
                    let right_lim = card_r.right() - 8.0 - badge_w;
                    let text_r = Rect::from_min_max(Pos2::new(card_r.left() + 9.0, card_r.top() + 3.0), Pos2::new(right_lim, card_r.bottom() - 3.0));
                    p.with_clip_rect(text_r).text(
                        Pos2::new(text_r.left(), card_r.top() + 12.0),
                        Align2::LEFT_CENTER,
                        truncate_label(&room.name, 18),
                        FontId::proportional(11.5),
                        if is_active { TEXT } else { TEXT_MUTED },
                    );
                    p.with_clip_rect(text_r).text(
                        Pos2::new(text_r.left(), card_r.top() + 26.0),
                        Align2::LEFT_CENTER,
                        format!("{}×{} · {} capas", room.width, room.height, room.layers.len()),
                        FontId::monospace(9.5),
                        TEXT_DIM,
                    );
                    if is_init {
                        let br = Rect::from_min_size(Pos2::new(card_r.right() - 48.0, card_r.center().y - 9.0), Vec2::new(42.0, 18.0));
                        p.rect(br, Rounding::same(9.0), TEAL.gamma_multiply(0.18), Stroke::new(1.0_f32, TEAL.gamma_multiply(0.75)));
                        p.text(br.center(), Align2::CENTER_CENTER, "Inicial", FontId::proportional(9.5), Color32::from_rgb(104, 240, 224));
                    }
                    if resp.clicked() {
                        act = Some(RoomListAction::Select(room.name.clone()));
                    }
                    if resp.double_clicked() {
                        self.renaming = Some(room.name.clone());
                        self.rename_buf = room.name.clone();
                    }
                    let can_up = idx > 0;
                    let can_dn = idx + 1 < rooms.len();
                    resp.context_menu(|ui| {
                        if ui.add_enabled(!is_init, egui::Button::new("Fijar como inicial")).clicked() {
                            act = Some(RoomListAction::SetInitial(room.name.clone()));
                            ui.close_menu();
                        }
                        if ui.button("Renombrar").clicked() {
                            self.renaming = Some(room.name.clone());
                            self.rename_buf = room.name.clone();
                            ui.close_menu();
                        }
                        if ui.button("Duplicar").clicked() {
                            act = Some(RoomListAction::Duplicate(room.name.clone()));
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.add_enabled(can_up, egui::Button::new("Subir orden")).clicked() {
                            act = Some(RoomListAction::MoveUp(room.name.clone()));
                            ui.close_menu();
                        }
                        if ui.add_enabled(can_dn, egui::Button::new("Bajar orden")).clicked() {
                            act = Some(RoomListAction::MoveDown(room.name.clone()));
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button(RichText::new("Eliminar escena").color(Color32::from_rgb(235, 100, 100))).clicked() {
                            act = Some(RoomListAction::RequestDelete(room.name.clone()));
                            ui.close_menu();
                        }
                    });
                    ui.add_space(3.0);
                }
            });

        draw_section_sep(ui);
        let (has_sel, can_up, can_dn) = (
            sel_idx.is_some(),
            sel_idx.is_some_and(|i| i > 0),
            sel_idx.is_some_and(|i| i + 1 < rooms.len()),
        );
        let sel_name = sel_idx.map(|i| rooms[i].name.clone());
        let (fr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
        let slot_w = (fr.width() / 6.0).max(20.0);
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(fr).layout(Layout::left_to_right(Align::Center)));
        bar.spacing_mut().item_spacing.x = 0.0;
        let is_sel_init = sel_name.as_deref().is_some_and(|n| initial_room.is_some_and(|i| i.eq_ignore_ascii_case(n)));
        let buttons = [
            (StudioIcon::Target, has_sel && !is_sel_init, false, "Fijar como inicial", 0u8),
            (StudioIcon::Pencil, has_sel, false, "Renombrar", 1),
            (StudioIcon::Copy, has_sel, false, "Duplicar", 2),
            (StudioIcon::ArrowUp, can_up, false, "Subir orden", 3),
            (StudioIcon::ArrowDown, can_dn, false, "Bajar orden", 4),
            (StudioIcon::Trash, has_sel, true, "Eliminar escena", 5),
        ];
        for (ic, en, dng, tip, id) in buttons {
            let (sr, _) = bar.allocate_exact_size(Vec2::new(slot_w, 26.0), Sense::hover());
            let mut cell = bar.new_child(egui::UiBuilder::new().max_rect(sr).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
            if studio_icon_btn(&mut cell, ic, 22.0, false, dng, en, tip).clicked() && en {
                if let Some(ref name) = sel_name {
                    match id {
                        0 => act = Some(RoomListAction::SetInitial(name.clone())),
                        1 => {
                            self.renaming = Some(name.clone());
                            self.rename_buf = name.clone();
                        }
                        2 => act = Some(RoomListAction::Duplicate(name.clone())),
                        3 => act = Some(RoomListAction::MoveUp(name.clone())),
                        4 => act = Some(RoomListAction::MoveDown(name.clone())),
                        5 => act = Some(RoomListAction::RequestDelete(name.clone())),
                        _ => {}
                    }
                }
            }
        }
        act
    }
}

/// Draws compact tab switcher `Objetos (N)` | `Escenas (M)` at the top of the left global panel.
pub fn show_left_panel_tabs(
    ui: &mut Ui,
    tab: &mut LeftPanelTab,
    obj_count: usize,
    room_count: usize,
) {
    let w = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::hover());
    ui.painter().rect(rect, Rounding::same(5.0), PILL_BG, Stroke::new(1.0_f32, CARD_BORDER));
    let half = (w - 4.0) * 0.5;
    for (i, (kind, label)) in [
        (LeftPanelTab::Objects, format!("Objetos ({})", obj_count)),
        (LeftPanelTab::Rooms, format!("Escenas ({})", room_count)),
    ]
    .into_iter()
    .enumerate()
    {
        let br = Rect::from_min_size(Pos2::new(rect.left() + 2.0 + i as f32 * half, rect.top() + 2.0), Vec2::new(half, 22.0));
        let resp = ui.interact(br, ui.make_persistent_id(("left_tab", i)), Sense::click());
        let active = *tab == kind;
        let bg = if active { ACCENT.gamma_multiply(0.26) } else if resp.hovered() { CARD_HOVER_BG } else { Color32::TRANSPARENT };
        let bd = if active { Stroke::new(1.0_f32, ACCENT) } else { Stroke::NONE };
        let fg = if active { ACCENT_TEXT } else { TEXT_MUTED };
        ui.painter().rect(br, Rounding::same(4.0), bg, bd);
        ui.painter().text(br.center(), Align2::CENTER_CENTER, label, FontId::proportional(11.0), fg);
        if resp.clicked() { *tab = kind; }
    }
    ui.add_space(4.0);
}

