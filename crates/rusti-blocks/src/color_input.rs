//! Selector visual compacto de color `#RRGGBB` para slots `"color"` de `rusti-blocks`.
//! Usa exclusivamente conversiones sin premultiplicar (`from_srgba_unmultiplied` / `to_srgba_unmultiplied`).

use egui::color_picker::{color_picker_hsva_2d, Alpha};
use egui::ecolor::Hsva;
use egui::{
    Area, Color32, Context, FontId, Frame, Id, Key, Order, Painter, Pos2, Rect, RichText,
    Rounding, Sense, Stroke, TextEdit, Vec2,
};

pub const QUICK_COLORS_16: [&str; 16] = [
    "#FFFFFF", "#C0C0C0", "#808080", "#000000",
    "#FF0000", "#FF7A00", "#FFD600", "#76FF03",
    "#00C853", "#00BFA5", "#00E5FF", "#2979FF",
    "#3D5AFE", "#9966FF", "#E040FB", "#FF4081",
];

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ColorPopupOutcome {
    pub live_hex: Option<String>,
    pub revert_hex: Option<String>,
    pub keep_open: bool,
}

/// Parsea estrictamente `#RRGGBB` o `RRGGBB` ASCII en `[r, g, b]`.
pub fn parse_hex_rgb(raw: &str) -> Option<[u8; 3]> {
    let s = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

pub fn parse_hex_or_default(raw: &str, fallback: [u8; 3]) -> [u8; 3] {
    parse_hex_rgb(raw).unwrap_or(fallback)
}

pub fn format_hex_rgb(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

pub fn normalize_hex_or_default(raw: &str, fallback: [u8; 3]) -> String {
    format_hex_rgb(parse_hex_or_default(raw, fallback))
}

pub fn rgb_to_hsva(rgb: [u8; 3]) -> Hsva {
    Hsva::from_srgba_unmultiplied([rgb[0], rgb[1], rgb[2], 255])
}

pub fn hsva_to_rgb(hsva: Hsva) -> [u8; 3] {
    let [r, g, b, _] = hsva.to_srgba_unmultiplied();
    [r, g, b]
}

/// Borde de contraste sutil para distinguir blanco puro `#FFFFFF` y negro puro `#000000`.
pub fn contrast_border(rgb: [u8; 3]) -> Color32 {
    let lum = 0.2126 * rgb[0] as f32 + 0.7152 * rgb[1] as f32 + 0.0722 * rgb[2] as f32;
    if lum > 168.0 {
        Color32::from_rgba_unmultiplied(20, 24, 28, 200)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 210)
    }
}

/// Dibuja la pastilla redondeada compacta pintada con el color real.
pub fn paint_color_swatch(painter: &Painter, rect: Rect, raw_hex: &str, zoom: f32) {
    let rgb = parse_hex_or_default(raw_hex, [255, 255, 255]);
    let fill = Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], 255);
    let r = (rect.height() * 0.42).min(6.0 * zoom).max(3.5);
    painter.rect_filled(rect, Rounding::same(r), fill);
    painter.rect_stroke(
        rect,
        Rounding::same(r),
        Stroke::new((1.15 * zoom).clamp(1.0, 1.8), contrast_border(rgb)),
    );
}

/// Popup compacto de selección de color: HSV 2D opaco + paleta rápida de 16 colores + `#RRGGBB`.
pub fn show_color_popup(
    ctx: &Context,
    anchor: Rect,
    original_hex: &str,
    hex_buf: &mut String,
    hsva: &mut Hsva,
    focus_requested: &mut bool,
) -> ColorPopupOutcome {
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        return ColorPopupOutcome {
            live_hex: None,
            revert_hex: Some(original_hex.to_string()),
            keep_open: false,
        };
    }
    let mut outcome = ColorPopupOutcome { keep_open: true, ..Default::default() };
    let area_resp = Area::new(Id::new("rusti_color_picker_popup"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(anchor.min.x, anchor.max.y + 3.0))
        .constrain(true)
        .show(ctx, |ui| {
            Frame::popup(ui.style())
                .rounding(Rounding::same(8.0))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_width(214.0);
                    let cur_rgb = hsva_to_rgb(*hsva);
                    let cur_col = Color32::from_rgba_unmultiplied(cur_rgb[0], cur_rgb[1], cur_rgb[2], 255);
                    ui.horizontal(|ui| {
                        let (pr, _) = ui.allocate_exact_size(Vec2::new(22.0, 16.0), Sense::hover());
                        ui.painter().rect(pr, Rounding::same(4.0), cur_col, Stroke::new(1.0_f32, contrast_border(cur_rgb)));
                        ui.label(RichText::new("Color").strong().small());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format_hex_rgb(cur_rgb)).monospace().small().weak());
                        });
                    });
                    ui.add_space(4.0);

                    if color_picker_hsva_2d(ui, hsva, Alpha::Opaque) {
                        let hex = format_hex_rgb(hsva_to_rgb(*hsva));
                        *hex_buf = hex.clone();
                        outcome.live_hex = Some(hex);
                    }
                    ui.add_space(6.0);

                    // Paleta rápida de 16 colores (2 filas x 8 swatches) en 1 clic.
                    for row in QUICK_COLORS_16.chunks(8) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for &preset in row {
                                let rgb = parse_hex_or_default(preset, [255, 255, 255]);
                                let c = Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], 255);
                                let (sr, resp) = ui.allocate_exact_size(Vec2::new(22.0, 18.0), Sense::click());
                                let active = format_hex_rgb(cur_rgb).eq_ignore_ascii_case(preset);
                                let stroke = if active {
                                    Stroke::new(2.0_f32, Color32::from_rgb(92, 220, 168))
                                } else {
                                    Stroke::new(1.0_f32, contrast_border(rgb))
                                };
                                ui.painter().rect(sr, Rounding::same(4.0), c, stroke);
                                if resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.on_hover_text(preset).clicked() {
                                    *hsva = rgb_to_hsva(rgb);
                                    *hex_buf = preset.to_string();
                                    outcome.live_hex = Some(preset.to_string());
                                    outcome.keep_open = false;
                                }
                            }
                        });
                        ui.add_space(3.0);
                    }

                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Hex").small());
                        let ed = ui.add(
                            TextEdit::singleline(hex_buf)
                                .id(Id::new("rusti_color_hex_input"))
                                .font(FontId::monospace(11.5))
                                .hint_text("#RRGGBB")
                                .desired_width(88.0),
                        );
                        if !*focus_requested {
                            *focus_requested = true;
                            let _ = &ed;
                        }
                        if ed.changed() {
                            if let Some(rgb) = parse_hex_rgb(hex_buf) {
                                *hsva = rgb_to_hsva(rgb);
                                outcome.live_hex = Some(format_hex_rgb(rgb));
                            }
                        }
                        if (ed.has_focus() || ed.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter)) {
                            if let Some(rgb) = parse_hex_rgb(hex_buf) {
                                let norm = format_hex_rgb(rgb);
                                *hsva = rgb_to_hsva(rgb);
                                *hex_buf = norm.clone();
                                outcome.live_hex = Some(norm);
                            }
                            outcome.keep_open = false;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("OK").clicked() {
                                if let Some(rgb) = parse_hex_rgb(hex_buf) {
                                    let norm = format_hex_rgb(rgb);
                                    *hsva = rgb_to_hsva(rgb);
                                    *hex_buf = norm.clone();
                                    outcome.live_hex = Some(norm);
                                }
                                outcome.keep_open = false;
                            }
                        });
                    });
                });
        });

    let outside = ctx.input(|i| i.pointer.any_pressed())
        && ctx.pointer_interact_pos().is_some_and(|p| {
            !area_resp.response.rect.contains(p) && !anchor.contains(p)
        });
    if outside {
        outcome.keep_open = false;
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_formats_and_roundtrips_unmultiplied_hex_safely() {
        for hex in ["#FFFFFF", "#000000", "#FF0000", "#00FF00", "#0000FF", "#00BFA5", "#9966FF"] {
            let rgb = parse_hex_rgb(hex).expect("valid hex");
            assert_eq!(format_hex_rgb(rgb), hex);
            let round = hsva_to_rgb(rgb_to_hsva(rgb));
            for i in 0..3 {
                assert!((round[i] as i16 - rgb[i] as i16).abs() <= 1, "hex={} {:?} vs {:?}", hex, rgb, round);
            }
        }
        assert_eq!(parse_hex_rgb("ff7a00"), Some([255, 122, 0]));
        assert_eq!(parse_hex_rgb("  #1a2b3c  "), Some([0x1a, 0x2b, 0x3c]));
        assert_eq!(parse_hex_rgb(""), None);
        assert_eq!(parse_hex_rgb("#FFF"), None);
        assert_eq!(parse_hex_rgb("#ZZZZZZ"), None);
        assert_eq!(parse_hex_rgb("áéíóúñ"), None);
        assert_eq!(normalize_hex_or_default("invalido", [255, 255, 255]), "#FFFFFF");
        assert_eq!(normalize_hex_or_default("no", [0, 0, 0]), "#000000");

        // Borde de contraste distinto para blanco y negro.
        assert_ne!(contrast_border([255, 255, 255]), contrast_border([0, 0, 0]));
        assert_eq!(QUICK_COLORS_16.len(), 16);
        assert!(QUICK_COLORS_16.iter().all(|c| parse_hex_rgb(c).is_some()));
    }

    #[test]
    fn inline_inputs_resolves_color_slot_and_preserves_connected_reporter() {
        use crate::catalog::BlockCatalog;
        use crate::inline_inputs::{apply_inline_value, resolve_slot, InlineKind};
        use rusti_player::project::BlockDef;
        use serde_json::json;
        use std::collections::HashMap;

        let cat = BlockCatalog::load_embedded().unwrap();
        let spec = cat.get_block("looks_set_tint").unwrap();
        let mut blocks = HashMap::from([(
            "t1".into(),
            BlockDef {
                opcode: "looks_set_tint".into(), next: None, parent: None,
                inputs: HashMap::from([("COLOR".into(), json!([1, [9, "#00BFA5"]]))]),
                fields: HashMap::new(), shadow: false, top_level: true, collapsed: false,
            },
        )]);
        assert_eq!(resolve_slot(&blocks["t1"], Some(spec), "COLOR", &blocks), (InlineKind::Color, false, "#00BFA5".into()));
        apply_inline_value(&mut blocks, "t1", "COLOR", false, InlineKind::Color, "#FF0000");
        assert_eq!(blocks["t1"].inputs["COLOR"], json!([1, [9, "#FF0000"]]));

        // Reportero encajado en el slot color sigue resolviéndose como Connected.
        blocks.insert("mc".into(), BlockDef {
            opcode: "operator_merge_color".into(), next: None, parent: Some("t1".into()),
            inputs: HashMap::new(), fields: HashMap::new(), shadow: false, top_level: false, collapsed: false,
        });
        blocks.get_mut("t1").unwrap().inputs.insert("COLOR".into(), json!([2, "mc"]));
        assert_eq!(resolve_slot(&blocks["t1"], Some(spec), "COLOR", &blocks).0, InlineKind::Connected);
    }
}

