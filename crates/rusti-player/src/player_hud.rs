use crate::renderer::FpsCap;
use crate::vm::RustiEngine;
use crate::RUSTI_VERSION;
use eframe::egui::{self, Color32, Key, Pos2, RichText, Stroke};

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
            (Key::F1, "f1"), (Key::F2, "f2"), (Key::F3, "f3"), (Key::F4, "f4"),
            (Key::F5, "f5"), (Key::F6, "f6"), (Key::F7, "f7"), (Key::F8, "f8"),
            (Key::F9, "f9"), (Key::F10, "f10"), (Key::F11, "f11"), (Key::F12, "f12"),
        ];
        for &(egui_key, name) in KEYS {
            engine.input.set_key(name, i.key_down(egui_key));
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
    let _ = Pos2::ZERO;
}

pub enum HudAction {
    ToggleHitboxes,
    Restart,
    SetFps(FpsCap),
}

pub fn show_top_hud(
    ctx: &egui::Context,
    engine: &RustiEngine,
    show_all_hitboxes: bool,
    fps_cap: FpsCap,
) -> Option<HudAction> {
    let mut action = None;
    let bg_bar = Color32::from_rgb(20, 25, 23);
    let accent = Color32::from_rgb(92, 141, 118);
    let text_main = Color32::from_rgb(232, 240, 235);
    let text_muted = Color32::from_rgb(154, 174, 163);

    egui::TopBottomPanel::top("rusti_hud_top")
        .frame(
            egui::Frame::none()
                .fill(bg_bar)
                .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(40, 52, 46))),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("🦀 Rusti Player").strong().color(accent));
                ui.label(RichText::new(RUSTI_VERSION).small().color(text_muted));
                ui.label(RichText::new("· OpenGL GPU (glow)").color(text_muted));
                ui.separator();
                ui.label(RichText::new(&engine.project.name).strong().color(text_main));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Reiniciar (R)").clicked() {
                        action = Some(HudAction::Restart);
                    }
                    let hb_label = if show_all_hitboxes {
                        "Hitboxes: ON (H)"
                    } else {
                        "Hitboxes (H)"
                    };
                    if ui.selectable_label(show_all_hitboxes, hb_label).clicked() {
                        action = Some(HudAction::ToggleHitboxes);
                    }
                    ui.separator();

                    let is_unlim = fps_cap == FpsCap::Unlimited;
                    if ui.selectable_label(is_unlim, "Libre").clicked() {
                        action = Some(HudAction::SetFps(FpsCap::Unlimited));
                    }
                    for &target in &[120u32, 60u32, 30u32] {
                        let active = fps_cap == FpsCap::Fixed(target);
                        if ui.selectable_label(active, format!("{}", target)).clicked() {
                            action = Some(HudAction::SetFps(FpsCap::Fixed(target)));
                        }
                    }
                    ui.label(RichText::new("FPS obj:").small().color(text_muted));

                    ui.separator();
                    let fps_now = engine.smooth_fps.round() as u32;
                    let dt_ms = engine.dt * 1000.0;
                    ui.label(
                        RichText::new(format!("{:>3} FPS · dt {:.1} ms", fps_now, dt_ms))
                            .monospace()
                            .color(Color32::from_rgb(166, 211, 136)),
                    );
                });
            });
        });
    action
}

pub fn show_bottom_hud(ctx: &egui::Context, engine: &RustiEngine) {
    let bg_bar = Color32::from_rgb(20, 25, 23);
    let text_main = Color32::from_rgb(232, 240, 235);
    let text_muted = Color32::from_rgb(154, 174, 163);

    egui::TopBottomPanel::bottom("rusti_hud_bottom")
        .frame(
            egui::Frame::none()
                .fill(bg_bar)
                .inner_margin(egui::Margin::symmetric(12.0, 6.0))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(40, 52, 46))),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(
                        "WASD / Flechas: Mover · H: Hitboxes · R: Reiniciar · 1/2/3/4: FPS 30/60/120/Libre · Esc: Salir",
                    )
                    .small()
                    .color(text_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let player_info = engine
                        .sprites
                        .iter()
                        .find(|s| !s.is_stage && s.visible)
                        .or_else(|| engine.sprites.iter().find(|s| !s.is_stage))
                        .map(|s| format!("{}: ({:.0}, {:.0})", s.name, s.x, s.y))
                        .unwrap_or_default();
                    let stage_vars = engine
                        .sprites
                        .iter()
                        .find(|s| s.is_stage)
                        .map(|st| {
                            const MAX_VARS: usize = 6;
                            let mut pairs: Vec<(&String, &serde_json::Value)> =
                                st.variables.iter().collect();
                            let total = pairs.len();
                            pairs.sort_by(|a, b| a.0.cmp(b.0));
                            let mut summary = pairs
                                .into_iter()
                                .take(MAX_VARS)
                                .map(|(k, v)| format!("{}: {}", k, v))
                                .collect::<Vec<_>>()
                                .join(" · ");
                            if total > MAX_VARS {
                                summary.push_str(&format!(" · (+{} más)", total - MAX_VARS));
                            }
                            summary
                        })
                        .unwrap_or_default();
                    let cam_str = format!(
                        "Cam: ({:.0}, {:.0}) {:.0}%  |  {}",
                        engine.camera.x,
                        engine.camera.y,
                        engine.camera.scale * 100.0,
                        player_info
                    );
                    let label_text = if !stage_vars.is_empty() {
                        RichText::new(format!("{}  |  {}", stage_vars, cam_str))
                            .monospace()
                            .small()
                            .color(Color32::from_rgb(255, 217, 131))
                    } else {
                        RichText::new(cam_str).monospace().small().color(text_main)
                    };
                    ui.add(egui::Label::new(label_text).truncate());
                });
            });
        });
}

