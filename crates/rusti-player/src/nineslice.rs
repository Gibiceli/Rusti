use crate::instances::Instance;
use crate::project_types::CostumeRef;
use serde::{Deserialize, Serialize};

/// Márgenes Nine-Slice en píxeles lógicos del disfraz.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct NineSlice {
    #[serde(default)]
    pub l: f32,
    #[serde(default)]
    pub r: f32,
    #[serde(default)]
    pub t: f32,
    #[serde(default)]
    pub b: f32,
}

impl NineSlice {
    pub fn new(l: f32, r: f32, t: f32, b: f32) -> Self {
        Self { l, r, t, b }.sanitized()
    }

    pub fn sanitized(self) -> Self {
        let clean = |v: f32| if v.is_finite() && v > 0.0 { v } else { 0.0 };
        Self {
            l: clean(self.l),
            r: clean(self.r),
            t: clean(self.t),
            b: clean(self.b),
        }
    }

    pub fn is_active(self) -> bool {
        let s = self.sanitized();
        s.l > 0.0 || s.r > 0.0 || s.t > 0.0 || s.b > 0.0
    }
}

/// Sub-quad Nine-Slice con coordenadas en espacio local/mundo (`+Y` arriba) y UVs `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NineSliceQuad {
    /// `[x0, y0, x1, y1]` donde `x0 <= x1` y `y0 <= y1` (`y1` es borde superior).
    pub pos_rect: [f32; 4],
    /// `[u0, v0, u1, v1]` donde `v0` es borde superior de la textura y `v1` el inferior.
    pub uv_rect: [f32; 4],
}

impl NineSliceQuad {
    pub fn width(&self) -> f32 {
        self.pos_rect[2] - self.pos_rect[0]
    }

    pub fn height(&self) -> f32 {
        self.pos_rect[3] - self.pos_rect[1]
    }

    pub fn area(&self) -> f32 {
        self.width().max(0.0) * self.height().max(0.0)
    }
}

/// Resuelve el `NineSlice` efectivo para una instancia (override runtime > metadato del disfraz).
pub fn resolve_instance_nineslice(inst: &Instance, costume: Option<&CostumeRef>) -> Option<NineSlice> {
    inst.nine_slice
        .or_else(|| costume.and_then(|c| c.nine_slice))
        .map(NineSlice::sanitized)
}

/// Genera hasta 9 sub-quads `(pos_rect, uv_rect)` en coordenadas centradas en `center` (`+Y` arriba).
///
/// - Las 4 esquinas conservan `(l, t)`, `(r, t)`, `(l, b)`, `(r, b)` cuando cabe en `target_w × target_h`.
/// - Los bordes se estiran únicamente en su eje longitudinal; el centro se estira en ambos ejes.
/// - Si `target_w < l + r` o `target_h < t + b` (o los márgenes exceden `logical_w`/`logical_h`),
///   escala proporcionalmente los márgenes para evitar UVs invertidas, solapamientos o `NaN`.
pub fn build_nineslice_quads(
    center: (f32, f32),
    target_w: f32,
    target_h: f32,
    logical_w: f32,
    logical_h: f32,
    slice: NineSlice,
) -> Vec<NineSliceQuad> {
    if !logical_w.is_finite() || !logical_h.is_finite() || logical_w <= 1e-4 || logical_h <= 1e-4 {
        return Vec::new();
    }
    let tw = if target_w.is_finite() { target_w.abs() } else { 0.0 };
    let th = if target_h.is_finite() { target_h.abs() } else { 0.0 };
    if tw <= 1e-4 || th <= 1e-4 {
        return Vec::new();
    }
    let cx = if center.0.is_finite() { center.0 } else { 0.0 };
    let cy = if center.1.is_finite() { center.1 } else { 0.0 };

    let s = slice.sanitized();
    let (mut sl, mut sr, mut st, mut sb) = (s.l, s.r, s.t, s.b);
    if sl + sr > logical_w {
        let k = logical_w / (sl + sr);
        sl *= k;
        sr *= k;
    }
    if st + sb > logical_h {
        let k = logical_h / (st + sb);
        st *= k;
        sb *= k;
    }

    let u0 = 0.0_f32;
    let u1 = (sl / logical_w).clamp(0.0, 1.0);
    let u2 = ((logical_w - sr) / logical_w).clamp(u1, 1.0);
    let u3 = 1.0_f32;

    let v0 = 0.0_f32;
    let v1 = (st / logical_h).clamp(0.0, 1.0);
    let v2 = ((logical_h - sb) / logical_h).clamp(v1, 1.0);
    let v3 = 1.0_f32;

    let (mut dl, mut dr) = (sl, sr);
    if dl + dr > tw && (dl + dr) > 0.0 {
        let k = tw / (dl + dr);
        dl *= k;
        dr *= k;
    }
    let (mut dt, mut db) = (st, sb);
    if dt + db > th && (dt + db) > 0.0 {
        let k = th / (dt + db);
        dt *= k;
        db *= k;
    }

    let x_l = cx - tw * 0.5;
    let x_1 = x_l + dl;
    let x_r = cx + tw * 0.5;
    let x_2 = (x_r - dr).max(x_1);

    let y_bot = cy - th * 0.5;
    let y_b = y_bot + db;
    let y_top = cy + th * 0.5;
    let y_t = (y_top - dt).max(y_b);

    let xs = [(x_l, x_1, u0, u1), (x_1, x_2, u1, u2), (x_2, x_r, u2, u3)];
    // Filas de arriba hacia abajo: v0..v1 corresponde a y_t..y_top.
    let ys = [(y_t, y_top, v0, v1), (y_b, y_t, v1, v2), (y_bot, y_b, v2, v3)];

    let mut out = Vec::with_capacity(9);
    for &(y0, y1, va, vb) in &ys {
        if (y1 - y0) <= 1e-5 || (vb - va) <= 1e-6 {
            continue;
        }
        for &(x0, x1, ua, ub) in &xs {
            if (x1 - x0) <= 1e-5 || (ub - ua) <= 1e-6 {
                continue;
            }
            out.push(NineSliceQuad {
                pos_rect: [x0, y0, x1, y1],
                uv_rect: [ua, va, ub, vb],
            });
        }
    }
    out
}

/// Convierte una lista de `NineSliceQuad` (espacio de instancia/mundo centrado) a vértices `(sx, sy, u, v)`
/// en pantalla (2 triángulos = 6 vértices por parche) aplicando pivote, flip, rotación y cámara.
#[allow(clippy::too_many_arguments)]
pub fn build_nineslice_instance_verts(
    world_w: f32,
    world_h: f32,
    pivot_x: f32,
    pivot_y: f32,
    size_pct: f32,
    scale_x: f32,
    scale_y: f32,
    flip_x_lr: bool,
    slice: NineSlice,
    screen_x: f32,
    screen_y: f32,
    angle_rad: f32,
    cam_scale: f32,
    base_scale: f32,
) -> Vec<f32> {
    let target_w = world_w * (size_pct / 100.0) * scale_x.abs();
    let target_h = world_h * (size_pct / 100.0) * scale_y.abs();
    let quads = build_nineslice_quads((0.0, 0.0), target_w, target_h, world_w, world_h, slice);
    if quads.is_empty() {
        return Vec::new();
    }
    let sx_sign = if (scale_x < 0.0) ^ flip_x_lr { -1.0 } else { 1.0 };
    let sy_sign = if scale_y < 0.0 { -1.0 } else { 1.0 };
    let flip = if flip_x_lr { -1.0 } else { 1.0 };
    let dx_scr = (world_w * 0.5 - pivot_x) * (size_pct / 100.0) * scale_x * flip;
    let dy_scr = (world_h * 0.5 - pivot_y) * (size_pct / 100.0) * scale_y;
    let (cos, sin) = (angle_rad.cos(), angle_rad.sin());
    let proj = |wx: f32, wy: f32| -> (f32, f32) {
        let lx = (wx * sx_sign + dx_scr) * cam_scale * base_scale;
        let ly = (-wy * sy_sign + dy_scr) * cam_scale * base_scale;
        (screen_x + lx * cos - ly * sin, screen_y + lx * sin + ly * cos)
    };
    let mut verts = Vec::with_capacity(quads.len() * 24);
    for q in quads {
        let [x0, y0, x1, y1] = q.pos_rect;
        let [u0, v0, u1, v1] = q.uv_rect;
        let (ax, ay) = proj(x0, y1);
        let (bx, by) = proj(x1, y1);
        let (cx, cy) = proj(x1, y0);
        let (dx, dy) = proj(x0, y0);
        verts.extend_from_slice(&[
            ax, ay, u0, v0,
            bx, by, u1, v0,
            cx, cy, u1, v1,
            ax, ay, u0, v0,
            cx, cy, u1, v1,
            dx, dy, u0, v1,
        ]);
    }
    verts
}
