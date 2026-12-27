use crate::sprite_studio_theme::{
    studio_tool_btn, CARD_BG, CARD_BORDER, DANGER, TEXT, TEXT_MUTED,
};
use eframe::egui::{
    self, Align, Align2, Color32, Key, Layout, Margin, Modifiers, RichText, Rounding, Sense,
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
    // Query wants_keyboard_input() outside input_mut() to avoid re-entrant Context RwLock deadlock.
    let wants_kb = ctx.wants_keyboard_input();
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            outcome = DeleteCatModalOutcome::Cancel;
        } else if !wants_kb && i.consume_key(Modifiers::NONE, Key::Enter) {
            outcome = DeleteCatModalOutcome::Confirm;
        }
    });

    let screen = ctx.screen_rect();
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

    let modal = egui::Modal::new(egui::Id::new("rml_delete_cat_modal"))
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
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 28.0),
                Layout::right_to_left(Align::Center),
                |ui| {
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
                },
            );
        });

    if outcome == DeleteCatModalOutcome::Pending && modal.should_close() {
        outcome = DeleteCatModalOutcome::Cancel;
    }

    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{epaint::Shape, Event, PointerButton, Pos2, RawInput, Rect};

    fn find_text_center(shapes: &[eframe::egui::epaint::ClippedShape], needle: &str) -> Option<Pos2> {
        fn walk(s: &Shape, needle: &str) -> Option<Pos2> {
            match s {
                Shape::Text(t) if t.galley.job.text == needle => Some(t.visual_bounding_rect().center()),
                Shape::Vec(v) => v.iter().find_map(|c| walk(c, needle)),
                _ => None,
            }
        }
        shapes.iter().find_map(|cs| walk(&cs.shape, needle))
    }

    fn run_modal_click(label: &str) -> DeleteCatModalOutcome {
        let ctx = egui::Context::default();
        let cat = RmlCategory { name: "correr".into(), frames: vec!["a.png".into()], ..Default::default() };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let mut out = DeleteCatModalOutcome::Pending;

        // Settle 2 frames so egui::Modal finishes sizing_pass and centers accurately.
        let mut last_shapes = Vec::new();
        for _ in 0..2 {
            let fo = ctx.run(RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
                assert_eq!(show_delete_category_modal(ctx, &cat), DeleteCatModalOutcome::Pending);
            });
            last_shapes = fo.shapes;
        }
        let click_pos = find_text_center(&last_shapes, label)
            .unwrap_or_else(|| panic!("button text '{label}' not found in modal shapes"));

        for pressed in [true, false] {
            let input = RawInput {
                screen_rect: Some(screen),
                events: vec![
                    Event::PointerMoved(click_pos),
                    Event::PointerButton { pos: click_pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE },
                ],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                out = show_delete_category_modal(ctx, &cat);
            });
        }
        out
    }

    #[test]
    fn delete_category_modal_receives_real_confirm_and_cancel_clicks() {
        assert_eq!(run_modal_click("Eliminar"), DeleteCatModalOutcome::Confirm);
        assert_eq!(run_modal_click("Cancelar"), DeleteCatModalOutcome::Cancel);
    }

    #[test]
    fn delete_category_modal_handles_esc_and_enter_keys() {
        let ctx = egui::Context::default();
        let cat = RmlCategory { name: "idle".into(), ..Default::default() };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let mut esc_out = DeleteCatModalOutcome::Pending;
        let _ = ctx.run(RawInput {
            screen_rect: Some(screen),
            events: vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
            ..Default::default()
        }, |ctx| { esc_out = show_delete_category_modal(ctx, &cat); });
        assert_eq!(esc_out, DeleteCatModalOutcome::Cancel);

        let mut enter_out = DeleteCatModalOutcome::Pending;
        let _ = ctx.run(RawInput {
            screen_rect: Some(screen),
            events: vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
            ..Default::default()
        }, |ctx| { enter_out = show_delete_category_modal(ctx, &cat); });
        assert_eq!(enter_out, DeleteCatModalOutcome::Confirm);
    }
}
