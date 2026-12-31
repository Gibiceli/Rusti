use egui::{
    Context, Event, FontId, Frame, Id, Key, Modifiers, Order, Pos2, Rect, RichText, Rounding,
    ScrollArea,
};

const ALL_KEYS: &[&str] = &[
    "any", "space",
    "up", "down", "left", "right",
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
    "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z",
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
    "equal", "plus", "minus",
    "enter", "shift", "ctrl", "alt", "tab", "escape", "backspace",
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
];

pub fn key_options() -> &'static [&'static str] {
    ALL_KEYS
}

pub fn egui_key_to_option(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::Space => "space",
        Key::ArrowUp => "up",
        Key::ArrowDown => "down",
        Key::ArrowLeft => "left",
        Key::ArrowRight => "right",
        Key::A => "a", Key::B => "b", Key::C => "c", Key::D => "d", Key::E => "e",
        Key::F => "f", Key::G => "g", Key::H => "h", Key::I => "i", Key::J => "j",
        Key::K => "k", Key::L => "l", Key::M => "m", Key::N => "n", Key::O => "o",
        Key::P => "p", Key::Q => "q", Key::R => "r", Key::S => "s", Key::T => "t",
        Key::U => "u", Key::V => "v", Key::W => "w", Key::X => "x", Key::Y => "y",
        Key::Z => "z",
        Key::Num0 => "0", Key::Num1 => "1", Key::Num2 => "2", Key::Num3 => "3", Key::Num4 => "4",
        Key::Num5 => "5", Key::Num6 => "6", Key::Num7 => "7", Key::Num8 => "8", Key::Num9 => "9",
        Key::Equals => "equal", Key::Plus => "plus", Key::Minus => "minus",
        Key::Enter => "enter",
        Key::Tab => "tab",
        Key::Escape => "escape",
        Key::Backspace => "backspace",
        Key::F1 => "F1", Key::F2 => "F2", Key::F3 => "F3", Key::F4 => "F4",
        Key::F5 => "F5", Key::F6 => "F6", Key::F7 => "F7", Key::F8 => "F8",
        Key::F9 => "F9", Key::F10 => "F10", Key::F11 => "F11", Key::F12 => "F12",
        _ => return None,
    })
}

/// Detecta si el usuario acaba de presionar una tecla física (`Event::Key` o modificador).
fn capture_physical_key(ctx: &Context) -> Option<String> {
    let mod_id = Id::new("rusti_key_picker_prev_mods");
    let prev: Modifiers = ctx.data(|d| d.get_temp(mod_id)).unwrap_or_default();
    let (captured, cur_mods) = ctx.input(|i| {
        for ev in &i.events {
            if let Event::Key { key, pressed: true, repeat: false, modifiers, .. } = ev {
                if *key == Key::Equals && modifiers.shift {
                    return (Some("plus".to_string()), i.modifiers);
                }
                if let Some(name) = egui_key_to_option(*key) {
                    return (Some(name.to_string()), i.modifiers);
                }
            }
            if let Event::Text(text) = ev {
                if !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.alt {
                    match text.as_str() {
                        "+" => return (Some("plus".to_string()), i.modifiers),
                        "-" => return (Some("minus".to_string()), i.modifiers),
                        "=" => return (Some("equal".to_string()), i.modifiers),
                        _ => {}
                    }
                }
            }
        }
        let m = i.modifiers;
        let mod_hit = if m.shift && !prev.shift {
            Some("shift")
        } else if (m.ctrl || m.command) && !(prev.ctrl || prev.command) {
            Some("ctrl")
        } else if m.alt && !prev.alt {
            Some("alt")
        } else {
            None
        };
        (mod_hit.map(str::to_string), m)
    });
    ctx.data_mut(|d| d.insert_temp(mod_id, cur_mods));
    captured
}

pub fn reset_capture_state(ctx: &Context) {
    let cur = ctx.input(|i| i.modifiers);
    ctx.data_mut(|d| d.insert_temp(Id::new("rusti_key_picker_prev_mods"), cur));
}

/// Sincroniza todas las teclas estándar de `egui` hacia `rusti_player::vm::InputState`.
pub fn sync_egui_keys(i: &egui::InputState, input: &mut rusti_player::vm::InputState) {
    const KEYS: &[Key] = &[
        Key::Space, Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight,
        Key::A, Key::B, Key::C, Key::D, Key::E, Key::F, Key::G, Key::H, Key::I, Key::J,
        Key::K, Key::L, Key::M, Key::N, Key::O, Key::P, Key::Q, Key::R, Key::S, Key::T,
        Key::U, Key::V, Key::W, Key::X, Key::Y, Key::Z,
        Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4,
        Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9,
        Key::Equals, Key::Plus, Key::Minus,
        Key::Enter, Key::Tab, Key::Escape, Key::Backspace,
        Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6,
        Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12,
    ];
    for &k in KEYS {
        if let Some(name) = egui_key_to_option(k) {
            input.set_key(name, i.key_down(k));
        }
    }
    if i.key_down(Key::Equals) && i.modifiers.shift {
        input.set_key("plus", true);
    }
    input.set_key("shift", i.modifiers.shift);
    input.set_key("ctrl", i.modifiers.ctrl || i.modifiers.command);
    input.set_key("alt", i.modifiers.alt);
}

/// Muestra el desplegable compacto con scroll para `KEY_OPTION` y captura teclas físicas.
/// Devuelve `(nuevo_valor_opcional, seguir_abierto)`.
pub fn show_key_dropdown(ctx: &Context, anchor: Rect, current: &str) -> (Option<String>, bool) {
    if let Some(captured) = capture_physical_key(ctx) {
        return (Some(captured), false);
    }

    let mut committed: Option<String> = None;
    let mut keep_open = true;

    let area_resp = egui::Area::new(Id::new("rusti_inline_key_dropdown"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(anchor.min.x, anchor.max.y + 2.0))
        .show(ctx, |ui| {
            Frame::popup(ui.style())
                .rounding(Rounding::same(5.0))
                .inner_margin(5.0)
                .show(ui, |ui| {
                    ui.set_min_width(anchor.width().max(132.0));
                    ui.label(
                        RichText::new("Presiona una tecla...")
                            .font(FontId::proportional(10.5))
                            .italics()
                            .weak(),
                    );
                    ui.separator();
                    ScrollArea::vertical()
                        .id_salt("rusti_key_picker_scroll")
                        .max_height(210.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            if !current.is_empty() && !ALL_KEYS.contains(&current) {
                                if ui.selectable_label(true, current).clicked() {
                                    committed = Some(current.to_string());
                                    keep_open = false;
                                }
                            }
                            for &opt in ALL_KEYS {
                                if ui.selectable_label(opt == current, opt).clicked() {
                                    committed = Some(opt.to_string());
                                    keep_open = false;
                                }
                            }
                        });
                });
        });

    let outside = ctx.input(|i| i.pointer.any_pressed())
        && ctx.pointer_interact_pos().is_some_and(|p| {
            !area_resp.response.rect.contains(p) && !anchor.contains(p)
        });
    if outside {
        keep_open = false;
    }

    (committed, keep_open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_options_include_all_standard_groups() {
        let opts = key_options();
        for expected in [
            "any", "space", "up", "down", "left", "right",
            "a", "z", "0", "9", "equal", "plus", "minus", "enter", "shift", "ctrl", "alt", "tab", "escape", "backspace",
            "F1", "F12",
        ] {
            assert!(opts.contains(&expected), "Falta la tecla {}", expected);
        }
        assert_eq!(egui_key_to_option(Key::Space), Some("space"));
        assert_eq!(egui_key_to_option(Key::ArrowUp), Some("up"));
        assert_eq!(egui_key_to_option(Key::Plus), Some("plus"));
        assert_eq!(egui_key_to_option(Key::Minus), Some("minus"));
        assert_eq!(egui_key_to_option(Key::Equals), Some("equal"));
        assert_eq!(egui_key_to_option(Key::F5), Some("F5"));
    }
}
