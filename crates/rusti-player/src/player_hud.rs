use crate::perf_stats::PerfStats;
use crate::renderer::FpsCap;
use crate::vm::RustiEngine;
use eframe::egui::{self, Color32, Frame, Id, Key, Order, RichText, Rounding, Stroke, Vec2};

pub fn sync_keyboard_and_mouse(
    ctx: &egui::Context,
    engine: &mut RustiEngine,
    mouse_world: Option<(f32, f32)>,
    mouse_gui: Option<(f32, f32)>,
) {
    ctx.input(|i| {
        const KEYS: &[(Key, &str)] = &[
            (Key::ArrowRight, "right arrow"), (Key::ArrowLeft, "left arrow"),
            (Key::ArrowUp, "up arrow"), (Key::ArrowDown, "down arrow"),
            (Key::Space, "space"), (Key::Enter, "enter"), (Key::Tab, "tab"),
            (Key::Escape, "escape"), (Key::Backspace, "backspace"),
            (Key::A, "a"), (Key::B, "b"), (Key::C, "c"), (Key::D, "d"), (Key::E, "e"),
            (Key::F, "f"), (Key::G, "g"), (Key::H, "h"), (Key::I, "i"), (Key::J, "j"),
            (Key::K, "k"), (Key::L, "l"), (Key::M, "m"), (Key::N, "n"), (Key::O, "o"),
            (Key::P, "p"), (Key::Q, "q"), (Key::R, "r"), (Key::S, "s"), (Key::T, "t"),
            (Key::U, "u"), (Key::V, "v"), (Key::W, "w"), (Key::X, "x"), (Key::Y, "y"),
            (Key::Z, "z"),
            (Key::Num0, "0"), (Key::Num1, "1"), (Key::Num2, "2"), (Key::Num3, "3"),
            (Key::Num4, "4"), (Key::Num5, "5"), (Key::Num6, "6"), (Key::Num7, "7"),
            (Key::Num8, "8"), (Key::Num9, "9"),
            (Key::Equals, "equal"), (Key::Plus, "plus"), (Key::Minus, "minus"),
            (Key::F1, "f1"), (Key::F2, "f2"), (Key::F3, "f3"), (Key::F4, "f4"),
            (Key::F5, "f5"), (Key::F6, "f6"), (Key::F7, "f7"), (Key::F8, "f8"),
            (Key::F9, "f9"), (Key::F10, "f10"), (Key::F11, "f11"), (Key::F12, "f12"),
        ];
        for &(egui_key, name) in KEYS {
            engine.input.set_key(name, i.key_down(egui_key));
        }
        if i.key_down(Key::Equals) && i.modifiers.shift {
            engine.input.set_key("plus", true);
        }
        engine.input.set_key("shift", i.modifiers.shift);
        engine.input.set_key("ctrl", i.modifiers.ctrl || i.modifiers.command);
        engine.input.set_key("alt", i.modifiers.alt);
        crate::text_input::capture_egui_text_events(i, &mut engine.input);
        if let Some((wx, wy)) = mouse_world {
            engine.input.mouse_x = wx;
            engine.input.mouse_y = wy;
        }
        if let Some((gx, gy)) = mouse_gui {
            engine.input.gui_mouse_x = gx;
            engine.input.gui_mouse_y = gy;
        }
        engine.input.mouse_down = i.pointer.primary_down();
    });
}

pub enum HudAction {
    ToggleHitboxes,
    Restart,
    SetFps(FpsCap),
    ToggleVsync,
}

/// Panel flotante minimalista y semitransparente (`F3` o `engine_set_perf_hud`).
/// Nunca encoge ni desplaza el lienzo del juego; en `debugMode == true` incluye controles rápidos compactos.
#[allow(clippy::too_many_arguments)]
pub fn show_debug_hud(
    ctx: &egui::Context,
    perf: &PerfStats,
    engine: &RustiEngine,
    show_hitboxes: bool,
    fps_cap: FpsCap,
    vsync: bool,
    controls_open: &mut bool,
) -> Option<HudAction> {
    let mut action = None;
    let fps = if perf.fps.is_finite() && perf.fps >= 0.0 { perf.fps } else { 0.0 };
    let dt_ms = if perf.dt_ms.is_finite() && perf.dt_ms >= 0.0 { perf.dt_ms } else { 0.0 };
    let scale_pct = (engine.render_scale * 100.0).round() as u32;
    let vsync_txt = if vsync { "ON" } else { "OFF" };
    let hb_txt = if show_hitboxes { "ON" } else { "OFF" };
    let interactive = engine.debug_mode;

    egui::Area::new(Id::new("rusti_debug_floating_hud"))
        .order(Order::Tooltip)
        .fixed_pos(egui::pos2(8.0, 8.0))
        .interactable(interactive)
        .show(ctx, |ui| {
            Frame::none()
                .fill(Color32::from_rgba_unmultiplied(10, 14, 13, 198))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(92, 180, 138, 115)))
                .rounding(Rounding::same(5.0))
                .inner_margin(Vec2::new(8.0, 6.0))
                .show(ui, |ui| {
                    let metrics = format!(
                        "FPS:   {:5.1}  dt: {:5.1} ms\nVM:    {:5.2}  Rend: {:5.2} ms\nDC:    {:<5}  Inst: {}\nVSync: {:<5}  Escala: {}%\nHitbox:{}",
                        fps, dt_ms, perf.vm_ms, perf.render_ms, perf.draw_calls, perf.instances,
                        vsync_txt, scale_pct, format!(" {}", hb_txt)
                    );
                    ui.label(
                        RichText::new(metrics)
                            .monospace()
                            .size(10.5)
                            .color(Color32::from_rgb(220, 240, 228)),
                    );

                    if interactive {
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            let toggle_lbl = if *controls_open { "[-] Debug" } else { "[+] Debug" };
                            if ui.add(egui::Button::new(RichText::new(toggle_lbl).monospace().size(10.0)).frame(false)).clicked() {
                                *controls_open = !*controls_open;
                            }
                        });
                        if *controls_open {
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
                                let hb_lbl = if show_hitboxes { "HB: ON (H)" } else { "HB (H)" };
                                if ui.small_button(hb_lbl).clicked() {
                                    action = Some(HudAction::ToggleHitboxes);
                                }
                                if ui.small_button("Reset (R)").clicked() {
                                    action = Some(HudAction::Restart);
                                }
                                let vs_lbl = if vsync { "VSync: ON" } else { "VSync: OFF" };
                                if ui.small_button(vs_lbl).clicked() {
                                    action = Some(HudAction::ToggleVsync);
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(3.0, 2.0);
                                ui.label(RichText::new("FPS:").monospace().size(10.0).weak());
                                for &target in &[30u32, 60u32, 120u32] {
                                    let active = fps_cap == FpsCap::Fixed(target);
                                    if ui.selectable_label(active, RichText::new(format!("{}", target)).monospace().size(10.0)).clicked() {
                                        action = Some(HudAction::SetFps(FpsCap::Fixed(target)));
                                    }
                                }
                                let unlim = fps_cap == FpsCap::Unlimited;
                                if ui.selectable_label(unlim, RichText::new("Libre").monospace().size(10.0)).clicked() {
                                    action = Some(HudAction::SetFps(FpsCap::Unlimited));
                                }
                            });
                        }
                    }
                });
        });
    action
}
