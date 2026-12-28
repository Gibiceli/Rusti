//! Shared hitbox presets, tight opaque-pixel fitting, and keyboard nudge helpers.

use crate::sprite_rml_io::round_half;
use eframe::egui::{self, Key, RichText, Ui};
use rusti_player::costume::load_costume_image;
use rusti_player::rml::RmlHitbox;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitboxPreset {
    Full,
    Body80,
    Feet,
    TopHalf,
    BottomHalf,
    CenterPivot,
}

/// Computes `(width, height, offset_x, offset_y)` relative to `(pivot_x, pivot_y)` (+Y world up).
pub fn preset_rect(preset: HitboxPreset, fw: f32, fh: f32, px: f32, py: f32) -> (f32, f32, f32, f32) {
    let (fw, fh) = (fw.max(2.0), fh.max(2.0));
    let (l, r, b, t) = match preset {
        HitboxPreset::Full => (0.0, fw, 0.0, fh),
        HitboxPreset::Body80 => (fw * 0.10, fw * 0.90, 0.0, fh * 0.92),
        HitboxPreset::Feet => (fw * 0.12, fw * 0.88, fh * 0.65, fh),
        HitboxPreset::TopHalf => (0.0, fw, 0.0, fh * 0.5),
        HitboxPreset::BottomHalf => (0.0, fw, fh * 0.5, fh),
        HitboxPreset::CenterPivot => {
            let hw = (fw * 0.4).max(2.0);
            let hh = (fh * 0.4).max(2.0);
            return (round_half(hw * 2.0), round_half(hh * 2.0), 0.0, 0.0);
        }
    };
    let w = round_half((r - l).max(2.0));
    let h = round_half((t - b).max(2.0));
    let ox = round_half((l + r) * 0.5 - px);
    let oy = round_half(py - (b + t) * 0.5);
    (w, h, ox, oy)
}

/// Scans non-transparent pixels (`alpha > 8`) in an image file to compute a tight hitbox rect
/// in logical sprite coords relative to `(px, py)` (+Y world up).
pub fn fit_rect_to_opaque_pixels(
    full_path: &Path,
    fw: f32,
    fh: f32,
    px: f32,
    py: f32,
) -> Option<(f32, f32, f32, f32)> {
    if !full_path.is_file() {
        return None;
    }
    let ext = full_path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    let img = load_costume_image(full_path, &ext);
    if img.width == 0 || img.height == 0 || img.rgba.len() < img.width * img.height * 4 {
        return None;
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (img.width, img.height, 0usize, 0usize);
    let mut found = false;
    for y in 0..img.height {
        for x in 0..img.width {
            let a = img.rgba[(y * img.width + x) * 4 + 3];
            if a > 8 {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !found {
        return None;
    }
    let sx = fw.max(1.0) / img.width as f32;
    let sy = fh.max(1.0) / img.height as f32;
    let l = min_x as f32 * sx;
    let r = (max_x + 1) as f32 * sx;
    let t = min_y as f32 * sy;
    let b = (max_y + 1) as f32 * sy;
    let w = round_half((r - l).max(2.0));
    let h = round_half((b - t).max(2.0));
    let ox = round_half((l + r) * 0.5 - px);
    let oy = round_half(py - (t + b) * 0.5);
    Some((w, h, ox, oy))
}

/// Applies a `(w, h, ox, oy)` rect to an `RmlHitbox` preserving `trigger`/`debug` flags.
pub fn apply_rect_to_rml_hitbox(current: &RmlHitbox, rect: (f32, f32, f32, f32)) -> RmlHitbox {
    let (w, h, ox, oy) = rect;
    match *current {
        RmlHitbox::Circle { trigger, debug, .. } => {
            RmlHitbox::Circle { r: round_half((w.min(h) * 0.5).max(1.0)), ox, oy, trigger, debug }
        }
        RmlHitbox::Rect { trigger, debug, .. } => {
            RmlHitbox::Rect { w, h, ox, oy, trigger, debug }
        }
        RmlHitbox::None => {
            RmlHitbox::Rect { w, h, ox, oy, trigger: false, debug: false }
        }
    }
}

/// Renders compact quick-preset buttons and returns the clicked preset, if any.
pub fn show_preset_buttons(ui: &mut Ui) -> Option<HitboxPreset> {
    let mut picked = None;
    ui.label(RichText::new("Presets rápidos").small().weak());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for (p, label, tip) in [
            (HitboxPreset::Full, "Completo", "Ajustar al 100% del frame"),
            (HitboxPreset::Body80, "Cuerpo", "80% ancho, 92% alto desde los pies"),
            (HitboxPreset::Feet, "Pies", "Franja inferior para suelo/plataformas"),
            (HitboxPreset::TopHalf, "Sup.", "Mitad superior"),
            (HitboxPreset::BottomHalf, "Inf.", "Mitad inferior"),
            (HitboxPreset::CenterPivot, "Pivote", "Centrar en el pivote (offset 0, 0)"),
        ] {
            if ui.small_button(label).on_hover_text(tip).clicked() {
                picked = Some(p);
            }
        }
    });
    picked
}

/// Reads arrow-key nudge delta (`1 px`, `Shift = 4 px`, `Alt = 0.5 px`).
pub fn read_nudge_delta(ctx: &egui::Context) -> Option<(f32, f32)> {
    if ctx.wants_keyboard_input() {
        return None;
    }
    ctx.input(|i| {
        let step = if i.modifiers.shift { 4.0 } else if i.modifiers.alt { 0.5 } else { 1.0 };
        let mut dx = 0.0;
        let mut dy = 0.0;
        if i.key_pressed(Key::ArrowLeft) { dx -= step; }
        if i.key_pressed(Key::ArrowRight) { dx += step; }
        if i.key_pressed(Key::ArrowUp) { dy += step; }
        if i.key_pressed(Key::ArrowDown) { dy -= step; }
        (dx != 0.0 || dy != 0.0).then_some((dx, dy))
    })
}

