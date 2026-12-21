use egui::{Context, Key, PointerButton, Pos2, Vec2};

pub const MIN_ZOOM: f32 = 0.45;
pub const MAX_ZOOM: f32 = 2.2;

/// Calcula `(new_pan, new_zoom)` para que el punto del mundo bajo `cursor_pos`
/// permanezca exactamente fijo al hacer zoom.
pub fn zoom_at_cursor(
    canvas_min: Pos2,
    pan: Vec2,
    zoom: f32,
    cursor_pos: Pos2,
    factor: f32,
) -> (Vec2, f32) {
    let old_z = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    let new_z = (old_z * factor).clamp(MIN_ZOOM, MAX_ZOOM);
    let local = cursor_pos - canvas_min;
    let world = (local - pan) / old_z;
    let new_pan = local - world * new_z;
    (new_pan, new_z)
}

/// Convierte una posición de pantalla a coordenadas del mundo del lienzo.
pub fn screen_to_world(canvas_min: Pos2, pan: Vec2, zoom: f32, screen_pos: Pos2) -> Pos2 {
    let z = zoom.max(0.1);
    let w = (screen_pos - canvas_min - pan) / z;
    Pos2::new(w.x, w.y)
}

/// Indica si el usuario mantiene `Espacio` para hacer pan en el lienzo
/// (respetando `ctx.wants_keyboard_input()` y la edición de inputs inline).
pub fn is_space_pan_held(ctx: &Context, inline_editing: bool) -> bool {
    if inline_editing || ctx.wants_keyboard_input() {
        return false;
    }
    ctx.input(|i| i.key_down(Key::Space))
}

/// Indica si el arrastre actual corresponde a pan cómodo (botón central o `Espacio + arrastrar`).
pub fn is_pan_gesture_active(ctx: &Context, inline_editing: bool) -> bool {
    let middle_down = ctx.input(|i| i.pointer.button_down(PointerButton::Middle));
    if middle_down {
        return true;
    }
    let space_pan = is_space_pan_held(ctx, inline_editing);
    space_pan && ctx.input(|i| i.pointer.button_down(PointerButton::Primary))
}

