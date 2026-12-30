//! Teselación vectorial pura (headless) en triángulos `Solid` para `draw_roundrect` y `pen_canvas`.

use crate::draw_2d::{BlendMode, DrawKind};
use crate::vm::RustiEngine;
use crate::vm_visuals::parse_color_rgb_unit;
use serde_json::Value;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const CORNER_SEGS: usize = 8;
const BEZIER_STEPS: usize = 20;
const DISC_SEGS: usize = 12;

#[inline]
fn fin(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// Normaliza opacidad aceptando tanto `0..=1` como `0..=100` (convención de bloques Scratch/Rusti).
#[inline]
pub fn parse_opacity_01(raw: f32) -> f32 {
    if !raw.is_finite() { return 0.0; }
    if raw <= 0.0 { return 0.0; }
    if raw <= 1.0 { raw } else { (raw / 100.0).clamp(0.0, 1.0) }
}

#[inline]
fn push_quad(out: &mut Vec<[f32; 2]>, a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) {
    out.extend_from_slice(&[a, b, c, a, c, d]);
}

/// Disco relleno centrado en `(cx, cy)` con radio `radius`.
pub fn disc_triangles(cx: f32, cy: f32, radius: f32, segments: usize) -> Vec<[f32; 2]> {
    let (cx, cy, r) = (fin(cx), fin(cy), fin(radius).abs());
    let segs = segments.clamp(6, 64);
    if r < 1e-4 { return Vec::new(); }
    let mut out = Vec::with_capacity(segs * 3);
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        out.push([cx, cy]);
        out.push([cx + r * a0.cos(), cy + r * a0.sin()]);
        out.push([cx + r * a1.cos(), cy + r * a1.sin()]);
    }
    out
}

/// Segmento con grosor real entre `(x1, y1)` y `(x2, y2)`.
pub fn line_ex_triangles(x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32) -> Vec<[f32; 2]> {
    let (x1, y1, x2, y2) = (fin(x1), fin(y1), fin(x2), fin(y2));
    let ht = fin(thickness).abs().max(0.5) * 0.5;
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = (dx * dx + dy * dy).sqrt();
    let mut out = Vec::with_capacity(6);
    if !len.is_finite() || len < 1e-4 {
        push_quad(&mut out, [x1 - ht, y1 - ht], [x1 + ht, y1 - ht], [x1 + ht, y1 + ht], [x1 - ht, y1 + ht]);
        return out;
    }
    let (nx, ny) = (-dy / len * ht, dx / len * ht);
    push_quad(&mut out, [x1 + nx, y1 + ny], [x2 + nx, y2 + ny], [x2 - nx, y2 - ny], [x1 - nx, y1 - ny]);
    out
}

/// Triángulo relleno arbitrario.
pub fn triangle_triangles(x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32) -> Vec<[f32; 2]> {
    vec![[fin(x1), fin(y1)], [fin(x2), fin(y2)], [fin(x3), fin(y3)]]
}

/// Cuadrilátero libre relleno `(p1, p2, p3, p4)` en orden perimetral.
pub fn quad_triangles(x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32, x4: f32, y4: f32) -> Vec<[f32; 2]> {
    let (p1, p2, p3, p4) = ([fin(x1), fin(y1)], [fin(x2), fin(y2)], [fin(x3), fin(y3)], [fin(x4), fin(y4)]);
    vec![p1, p2, p3, p1, p3, p4]
}

fn roundrect_ring_points(cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> Vec<[f32; 2]> {
    let r = r.clamp(0.0, hw.min(hh));
    let mut pts = Vec::with_capacity(4 * (CORNER_SEGS + 1));
    let corners = [
        (cx + hw - r, cy + hh - r, 0.0_f32),
        (cx - hw + r, cy + hh - r, FRAC_PI_2),
        (cx - hw + r, cy - hh + r, PI),
        (cx + hw - r, cy - hh + r, PI + FRAC_PI_2),
    ];
    if r < 1e-4 {
        pts.push([cx + hw, cy + hh]);
        pts.push([cx - hw, cy + hh]);
        pts.push([cx - hw, cy - hh]);
        pts.push([cx + hw, cy - hh]);
        return pts;
    }
    for (ox, oy, start) in corners {
        for i in 0..=CORNER_SEGS {
            let a = start + (i as f32 / CORNER_SEGS as f32) * FRAC_PI_2;
            pts.push([ox + r * a.cos(), oy + r * a.sin()]);
        }
    }
    pts
}

/// Rectángulo redondeado centrado en `(x, y)` (relleno o contorno con grosor real).
pub fn roundrect_triangles(x: f32, y: f32, w: f32, h: f32, radius: f32, thickness: f32, filled: bool) -> Vec<[f32; 2]> {
    let (cx, cy) = (fin(x), fin(y));
    let (hw, hh) = (fin(w).abs() * 0.5, fin(h).abs() * 0.5);
    let min_half = hw.min(hh);
    if hw < 1e-4 || hh < 1e-4 { return Vec::new(); }
    let r = fin(radius).clamp(0.0, min_half);
    let outer = roundrect_ring_points(cx, cy, hw, hh, r);
    if filled {
        let n = outer.len();
        let mut out = Vec::with_capacity(n * 3);
        for i in 0..n {
            out.push([cx, cy]);
            out.push(outer[i]);
            out.push(outer[(i + 1) % n]);
        }
        return out;
    }
    let t = fin(thickness).clamp(1.0, min_half.max(1.0));
    let (ihw, ihh) = ((hw - t).max(0.0), (hh - t).max(0.0));
    if ihw < 1e-4 || ihh < 1e-4 {
        return roundrect_triangles(x, y, w, h, radius, t, true);
    }
    let ir = (r - t).clamp(0.0, ihw.min(ihh));
    let inner = roundrect_ring_points(cx, cy, ihw, ihh, ir);
    if inner.len() == outer.len() {
        let n = outer.len();
        let mut out = Vec::with_capacity(n * 6);
        for i in 0..n {
            let j = (i + 1) % n;
            push_quad(&mut out, outer[i], outer[j], inner[j], inner[i]);
        }
        return out;
    }
    // Si el radio exterior era > 0 y el interior colapsó a 0, conecta cada esquina al vértice interior.
    let n = outer.len();
    let mut out = Vec::with_capacity(n * 6);
    for i in 0..n {
        let j = (i + 1) % n;
        let ci = ((i * inner.len()) / n) % inner.len();
        let cj = ((j * inner.len()) / n) % inner.len();
        push_quad(&mut out, outer[i], outer[j], inner[cj], inner[ci]);
    }
    out
}

/// Curva Bézier cuadrática con grosor y uniones circulares sin grietas.
#[allow(clippy::too_many_arguments)]
pub fn bezier_triangles(x1: f32, y1: f32, cx: f32, cy: f32, x2: f32, y2: f32, thickness: f32) -> Vec<[f32; 2]> {
    let (x1, y1, cx, cy, x2, y2) = (fin(x1), fin(y1), fin(cx), fin(cy), fin(x2), fin(y2));
    let th = fin(thickness).abs().max(1.0);
    let r = th * 0.5;
    let mut pts = Vec::with_capacity(BEZIER_STEPS + 1);
    for i in 0..=BEZIER_STEPS {
        let t = i as f32 / BEZIER_STEPS as f32;
        let omt = 1.0 - t;
        let px = omt * omt * x1 + 2.0 * omt * t * cx + t * t * x2;
        let py = omt * omt * y1 + 2.0 * omt * t * cy + t * t * y2;
        pts.push([px, py]);
    }
    let mut out = Vec::new();
    for i in 0..BEZIER_STEPS {
        let (a, b) = (pts[i], pts[i + 1]);
        out.extend(line_ex_triangles(a[0], a[1], b[0], b[1], th));
        if i > 0 {
            out.extend(disc_triangles(a[0], a[1], r, DISC_SEGS));
        }
    }
    out
}

/// Arco / anillo circular centrado en `(x, y)` entre `start_deg` y `end_deg`.
pub fn arc_triangles(x: f32, y: f32, radius: f32, thickness: f32, start_deg: f32, end_deg: f32) -> Vec<[f32; 2]> {
    let (cx, cy) = (fin(x), fin(y));
    let r = fin(radius).abs();
    let span = fin(end_deg) - fin(start_deg);
    if r < 1e-4 || span.abs() < 1e-3 { return Vec::new(); }
    let clamped_span = span.clamp(-360.0, 360.0);
    let steps = ((clamped_span.abs() / 360.0) * 48.0).ceil().clamp(6.0, 64.0) as usize;
    let ht = fin(thickness).abs().max(1.0) * 0.5;
    let (r_in, r_out) = ((r - ht).max(0.0), r + ht);
    let start_rad = fin(start_deg).to_radians();
    let span_rad = clamped_span.to_radians();
    let mut out = Vec::with_capacity(steps * 6);
    for i in 0..steps {
        let a0 = start_rad + span_rad * (i as f32 / steps as f32);
        let a1 = start_rad + span_rad * ((i + 1) as f32 / steps as f32);
        let (c0, s0, c1, s1) = (a0.cos(), a0.sin(), a1.cos(), a1.sin());
        push_quad(
            &mut out,
            [cx + r_in * c0, cy + r_in * s0],
            [cx + r_out * c0, cy + r_out * s0],
            [cx + r_out * c1, cy + r_out * s1],
            [cx + r_in * c1, cy + r_in * s1],
        );
    }
    out
}

/// Polígono regular de `3..=64` lados (relleno o contorno).
pub fn polygon_triangles(x: f32, y: f32, radius: f32, sides: f32, rot_deg: f32, filled: bool) -> Vec<[f32; 2]> {
    let (cx, cy, r) = (fin(x), fin(y), fin(radius).abs());
    let n = if sides.is_finite() { sides.round().clamp(3.0, 64.0) as usize } else { 6 };
    if r < 1e-4 { return Vec::new(); }
    let rot = fin(rot_deg).to_radians();
    let verts: Vec<[f32; 2]> = (0..n).map(|i| {
        let a = rot + (i as f32 / n as f32) * TAU;
        [cx + r * a.cos(), cy + r * a.sin()]
    }).collect();
    if filled {
        let mut out = Vec::with_capacity(n * 3);
        for i in 0..n {
            out.push([cx, cy]);
            out.push(verts[i]);
            out.push(verts[(i + 1) % n]);
        }
        out
    } else {
        let mut out = Vec::new();
        for i in 0..n {
            let (a, b) = (verts[i], verts[(i + 1) % n]);
            out.extend(line_ex_triangles(a[0], a[1], b[0], b[1], 2.0));
            out.extend(disc_triangles(a[0], a[1], 1.0, 8));
        }
        out
    }
}

fn parse_mode_filled(raw: &Value, default: bool) -> bool {
    match raw {
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "relleno" | "filled" | "solid" | "fill" | "si" | "sí" | "yes" | "true" | "1" => true,
            "contorno" | "outline" | "stroke" | "borde" | "no" | "false" | "0" => false,
            _ => crate::draw_2d::parse_bool_flag(raw, default),
        },
        _ => crate::draw_2d::parse_bool_flag(raw, default),
    }
}

impl RustiEngine {
    pub(crate) fn push_active_draw(&mut self, depth: i32, blend_mode: BlendMode, color: [f32; 3], alpha: f32, kind: DrawKind) {
        if self.surfaces.has_active_target() {
            self.surfaces.push_draw(depth, blend_mode, color, alpha, kind);
        } else if self.in_draw_gui {
            self.gui_draw_queue.push(depth, blend_mode, color, alpha, kind);
        } else {
            self.draw_queue.push(depth, blend_mode, color, alpha, kind);
        }
    }

    pub(crate) fn try_exec_vector_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        let is_vec = matches!(
            opcode,
            "draw_roundrect" | "vec_draw_line_ex" | "vec_draw_triangle"
                | "vec_draw_quad" | "vec_draw_bezier" | "vec_draw_arc" | "vec_draw_polygon"
        );
        if !is_vec { return false; }
        let Some((depth, blend_mode, inst_alpha)) = self
            .pool
            .items
            .get(&inst_id)
            .map(|sp| (sp.depth, sp.blend_mode, sp.alpha))
        else {
            return true;
        };
        let color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
        let opacity = if opcode == "draw_roundrect" {
            1.0
        } else {
            parse_opacity_01(self.eval_num_input(inst_id, inputs, "ALPHA", 100.0))
        };
        let tris = match opcode {
            "draw_roundrect" => {
                let (x, y) = (self.eval_num_input(inst_id, inputs, "X", 0.0), self.eval_num_input(inst_id, inputs, "Y", 0.0));
                let (w, h) = (self.eval_num_input(inst_id, inputs, "W", 120.0), self.eval_num_input(inst_id, inputs, "H", 48.0));
                let (r, th) = (self.eval_num_input(inst_id, inputs, "RADIUS", 10.0), self.eval_num_input(inst_id, inputs, "THICKNESS", 2.0));
                let filled = parse_mode_filled(&self.eval_value_input(inst_id, inputs, "FILLED"), true);
                roundrect_triangles(x, y, w, h, r, th, filled)
            }
            "vec_draw_line_ex" => {
                let (x1, y1) = (self.eval_num_input(inst_id, inputs, "X1", 0.0), self.eval_num_input(inst_id, inputs, "Y1", 0.0));
                let (x2, y2) = (self.eval_num_input(inst_id, inputs, "X2", 80.0), self.eval_num_input(inst_id, inputs, "Y2", 0.0));
                let th = self.eval_num_input(inst_id, inputs, "THICKNESS", 4.0);
                let mut t = line_ex_triangles(x1, y1, x2, y2, th);
                let r = th.abs().max(0.5) * 0.5;
                if r >= 1.5 { t.extend(disc_triangles(x1, y1, r, DISC_SEGS)); t.extend(disc_triangles(x2, y2, r, DISC_SEGS)); }
                t
            }
            "vec_draw_triangle" => triangle_triangles(
                self.eval_num_input(inst_id, inputs, "X1", 0.0), self.eval_num_input(inst_id, inputs, "Y1", 40.0),
                self.eval_num_input(inst_id, inputs, "X2", -40.0), self.eval_num_input(inst_id, inputs, "Y2", -25.0),
                self.eval_num_input(inst_id, inputs, "X3", 40.0), self.eval_num_input(inst_id, inputs, "Y3", -25.0),
            ),
            "vec_draw_quad" => quad_triangles(
                self.eval_num_input(inst_id, inputs, "X1", -40.0), self.eval_num_input(inst_id, inputs, "Y1", 30.0),
                self.eval_num_input(inst_id, inputs, "X2", 40.0), self.eval_num_input(inst_id, inputs, "Y2", 20.0),
                self.eval_num_input(inst_id, inputs, "X3", 30.0), self.eval_num_input(inst_id, inputs, "Y3", -30.0),
                self.eval_num_input(inst_id, inputs, "X4", -35.0), self.eval_num_input(inst_id, inputs, "Y4", -20.0),
            ),
            "vec_draw_bezier" => bezier_triangles(
                self.eval_num_input(inst_id, inputs, "X1", -60.0), self.eval_num_input(inst_id, inputs, "Y1", 0.0),
                self.eval_num_input(inst_id, inputs, "CX", 0.0), self.eval_num_input(inst_id, inputs, "CY", 60.0),
                self.eval_num_input(inst_id, inputs, "X2", 60.0), self.eval_num_input(inst_id, inputs, "Y2", 0.0),
                self.eval_num_input(inst_id, inputs, "THICKNESS", 4.0),
            ),
            "vec_draw_arc" => arc_triangles(
                self.eval_num_input(inst_id, inputs, "X", 0.0), self.eval_num_input(inst_id, inputs, "Y", 0.0),
                self.eval_num_input(inst_id, inputs, "RADIUS", 40.0), self.eval_num_input(inst_id, inputs, "THICKNESS", 6.0),
                self.eval_num_input(inst_id, inputs, "START_DEG", 0.0), self.eval_num_input(inst_id, inputs, "END_DEG", 270.0),
            ),
            "vec_draw_polygon" => {
                let (x, y) = (self.eval_num_input(inst_id, inputs, "X", 0.0), self.eval_num_input(inst_id, inputs, "Y", 0.0));
                let (radius, sides) = (self.eval_num_input(inst_id, inputs, "RADIUS", 40.0), self.eval_num_input(inst_id, inputs, "SIDES", 6.0));
                let rot = self.eval_num_input(inst_id, inputs, "ROT", 0.0);
                let filled = parse_mode_filled(&self.eval_value_input(inst_id, inputs, "MODE"), true);
                polygon_triangles(x, y, radius, sides, rot, filled)
            }
            _ => return false,
        };
        if tris.len() >= 3 {
            self.push_active_draw(depth, blend_mode, color, inst_alpha * opacity, DrawKind::Vector(tris));
        }
        true
    }
}
