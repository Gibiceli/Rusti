use crate::sprite_studio_theme::{
    studio_tool_btn, CARD_BG, CARD_BORDER, DANGER, TEXT, TEXT_MUTED,
};
use eframe::egui::{
    self, Align, Align2, Color32, Key, Layout, Margin, Modifiers, Order, RichText, Rounding, Sense,
    Stroke, Vec2,
};
use rusti_player::rml::RmlCategory;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteCatModalOutcome {
    Pending,
    Cancel,
    Confirm,
}

/// Centered confirmation modal displayed before removing a `.rml` category.
/// Supports `Esc` to cancel and `Enter` to confirm.
pub fn show_delete_category_modal(
    ctx: &egui::Context,
    cat: &RmlCategory,
) -> DeleteCatModalOutcome {
    let mut outcome = DeleteCatModalOutcome::Pending;

    // Intercept Esc / Enter while the modal is open so canvas shortcuts do not fire underneath.
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            outcome = DeleteCatModalOutcome::Cancel;
        } else if i.consume_key(Modifiers::NONE, Key::Enter) {
            outcome = DeleteCatModalOutcome::Confirm;
        }
    });

    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("rml_delete_cat_backdrop"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(150));
        });

    let frame_count = cat.frames.len();
    let frame_label = if frame_count == 1 {
        "1 frame".to_string()
    } else {
        format!("{} frames", frame_count)
    };
    let msg = format!(
        "¿Seguro que quieres eliminar la categoría \"{}\" ({})?",
        cat.name, frame_label
    );

    egui::Area::new(egui::Id::new("rml_delete_cat_card"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(CARD_BG)
                .stroke(Stroke::new(1.2_f32, CARD_BORDER))
                .rounding(Rounding::same(8.0))
                .inner_margin(Margin::same(18.0))
                .show(ui, |ui| {
                    ui.set_width(360.0_f32.min((screen.width() - 40.0).max(240.0)));
                    ui.label(RichText::new("Eliminar categoría").strong().size(15.0).color(TEXT));
                    ui.add_space(10.0);
                    ui.label(RichText::new(msg).size(12.5).color(TEXT));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Podrás deshacerlo con Ctrl+Z")
                            .italics()
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(16.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (dr, dresp) = ui.allocate_exact_size(Vec2::new(96.0, 28.0), Sense::click());
                        let dhov = dresp.hovered();
                        let dbg = if dhov { Color32::from_rgb(235, 96, 96) } else { DANGER };
                        ui.painter().rect(dr, Rounding::same(5.0), dbg, Stroke::new(1.0_f32, Color32::from_rgb(248, 128, 128)));
                        ui.painter().text(dr.center(), Align2::CENTER_CENTER, "Eliminar", egui::FontId::proportional(12.0), Color32::WHITE);
                        if dresp.on_hover_text("Confirmar borrado (Enter)").clicked() {
                            outcome = DeleteCatModalOutcome::Confirm;
                        }
                        if studio_tool_btn(ui, None, "Cancelar", 28.0, false, false, true, 90.0, "Conservar categoría (Esc)").clicked() {
                            outcome = DeleteCatModalOutcome::Cancel;
                        }
                    });
                });
        });

    outcome
}
