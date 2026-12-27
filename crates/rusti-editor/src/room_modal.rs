//! Native `egui::Modal` confirmations for deleting rooms or room layers.

use crate::sprite_studio_theme::{
    studio_tool_btn, CARD_BG, CARD_BORDER, DANGER, TEXT, TEXT_MUTED,
};
use eframe::egui::{
    self, Align, Align2, Color32, Key, Layout, Margin, Modifiers, RichText, Rounding, Sense,
    Stroke, Vec2,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomModalTarget {
    Room(String),
    Layer { room: String, idx: usize, name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomModalOutcome {
    Pending,
    Cancel,
    Confirm,
}

/// Displays a native `egui::Modal` confirming deletion of a room or layer.
/// Automatically suspended by returning `Pending` if `pending_leave_active` is `true`.
pub fn show_room_delete_modal(
    ctx: &egui::Context,
    target: &RoomModalTarget,
    pending_leave_active: bool,
) -> RoomModalOutcome {
    if pending_leave_active {
        return RoomModalOutcome::Pending;
    }
    let mut outcome = RoomModalOutcome::Pending;
    let wants_kb = ctx.wants_keyboard_input();
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            outcome = RoomModalOutcome::Cancel;
        } else if !wants_kb && i.consume_key(Modifiers::NONE, Key::Enter) {
            outcome = RoomModalOutcome::Confirm;
        }
    });

    let (title, msg, hint) = match target {
        RoomModalTarget::Room(name) => (
            "Eliminar escena",
            format!("¿Seguro que quieres eliminar la escena \"{}\"?", name),
            "Se borrará del proyecto y de work_dir/rooms/ (Ctrl+S confirma en disco).",
        ),
        RoomModalTarget::Layer { name, .. } => (
            "Eliminar capa",
            format!("¿Seguro que quieres eliminar la capa \"{}\"?", name),
            "Podrás deshacerlo con Ctrl+Z mientras sigas en la escena.",
        ),
    };

    let screen = ctx.screen_rect();
    let modal = egui::Modal::new(egui::Id::new("rusti_room_delete_modal"))
        .backdrop_color(Color32::from_black_alpha(150))
        .frame(
            egui::Frame::none()
                .fill(CARD_BG)
                .stroke(Stroke::new(1.2_f32, CARD_BORDER))
                .rounding(Rounding::same(8.0))
                .inner_margin(Margin::same(18.0)),
        )
        .show(ctx, |ui| {
            ui.set_width(360.0_f32.min((screen.width() - 40.0).max(240.0)));
            ui.label(RichText::new(title).strong().size(15.0).color(TEXT));
            ui.add_space(10.0);
            ui.label(RichText::new(msg).size(12.5).color(TEXT));
            ui.add_space(4.0);
            ui.label(RichText::new(hint).italics().size(11.0).color(TEXT_MUTED));
            ui.add_space(16.0);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 28.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (dr, dresp) = ui.allocate_exact_size(Vec2::new(96.0, 28.0), Sense::click());
                    let dbg = if dresp.hovered() { Color32::from_rgb(235, 96, 96) } else { DANGER };
                    ui.painter().rect(
                        dr,
                        Rounding::same(5.0),
                        dbg,
                        Stroke::new(1.0_f32, Color32::from_rgb(248, 128, 128)),
                    );
                    ui.painter().text(
                        dr.center(),
                        Align2::CENTER_CENTER,
                        "Eliminar",
                        egui::FontId::proportional(12.0),
                        Color32::WHITE,
                    );
                    if dresp.on_hover_text("Confirmar borrado (Enter)").clicked() {
                        outcome = RoomModalOutcome::Confirm;
                    }
                    if studio_tool_btn(
                        ui, None, "Cancelar", 28.0, false, false, true, 90.0, "Cancelar (Esc)",
                    )
                    .clicked()
                    {
                        outcome = RoomModalOutcome::Cancel;
                    }
                },
            );
        });

    if outcome == RoomModalOutcome::Pending && modal.should_close() {
        outcome = RoomModalOutcome::Cancel;
    }
    outcome
}

