use crate::catalog::BlockShape;
use egui::epaint::{Mesh, PathShape, Shape};
use egui::{Color32, Painter, Pos2, Rect, Rounding, Stroke};
use std::f32::consts::FRAC_PI_2;

/// Dimensiones proporcionales de la geometría Scratch 3.0 escaladas por `zoom`.
#[derive(Debug, Clone, Copy)]
pub struct BlockMetrics {
    pub corner_r: f32,
    pub notch_x: f32,
    pub notch_w: f32,
    pub notch_slope: f32,
    pub notch_depth: f32,
    pub hat_h: f32,
    pub c_col_w: f32,
    pub mid_bar_h: f32,
    pub bottom_arm_h: f32,
    pub min_cavity_h: f32,
}

impl BlockMetrics {
    pub fn scaled(zoom: f32) -> Self {
        let z = zoom.max(0.25);
        Self {
            corner_r: 4.0 * z,
            notch_x: 12.0 * z,
            notch_w: 28.0 * z,
            notch_slope: 4.0 * z,
            notch_depth: 4.5 * z,
            hat_h: 12.0 * z,
            c_col_w: 16.0 * z,
            mid_bar_h: 20.0 * z,
            bottom_arm_h: 16.0 * z,
            min_cavity_h: 24.0 * z,
        }
    }
}

/// Calcula los bordes superior e inferior (ambos ordenados de izquierda a derecha)
/// para bloques con muescas (`Hat`, `Stack`, `Cap`).
pub fn build_block_edges(rect: Rect, shape: BlockShape, zoom: f32) -> (Vec<Pos2>, Vec<Pos2>) {
    let m = BlockMetrics::scaled(zoom);
    let r = m.corner_r.min(rect.height() * 0.25).min(rect.width() * 0.1);
    let (x0, x1, y0, y1) = (rect.min.x, rect.max.x, rect.min.y, rect.max.y);

    let top = match shape {
        BlockShape::Hat => build_hat_top_edge(x0, x1, y0, r, &m),
        BlockShape::Stack | BlockShape::Cap | BlockShape::CBlock | BlockShape::CElse | BlockShape::CMulti => {
            build_notched_edge(x0, x1, y0, r, &m, true, x0)
        }
        BlockShape::Reporter | BlockShape::Boolean => vec![Pos2::new(x0, y0), Pos2::new(x1, y0)],
    };
    let bottom = match shape {
        BlockShape::Cap => build_flat_bottom_edge(x0, x1, y1, r),
        BlockShape::Hat | BlockShape::Stack | BlockShape::CBlock | BlockShape::CElse | BlockShape::CMulti => {
            build_notched_edge(x0, x1, y1, r, &m, false, x0)
        }
        BlockShape::Reporter | BlockShape::Boolean => vec![Pos2::new(x0, y1), Pos2::new(x1, y1)],
    };
    (top, bottom)
}

/// Devuelve el contorno cerrado en sentido horario para trazar el borde del bloque.
pub fn build_block_outline(rect: Rect, shape: BlockShape, zoom: f32) -> Vec<Pos2> {
    let (top, bottom) = build_block_edges(rect, shape, zoom);
    let mut outline = Vec::with_capacity(top.len() + bottom.len());
    outline.extend(top);
    push_reversed_dedup(&mut outline, &bottom);
    outline
}

/// Dibuja la silueta Scratch real de un bloque simple (`Hat`, `Stack`, `Cap`, `Reporter`, `Boolean`).
pub fn draw_block_shape(
    painter: &Painter,
    rect: Rect,
    shape: BlockShape,
    zoom: f32,
    fill: Color32,
    stroke: Stroke,
) {
    match shape {
        BlockShape::Reporter => {
            painter.rect(rect, Rounding::same(rect.height() * 0.5), fill, stroke);
        }
        BlockShape::Boolean => {
            let pts = build_boolean_hexagon(rect);
            painter.add(Shape::Path(PathShape::convex_polygon(pts, fill, stroke)));
        }
        _ => {
            let (top, bottom) = build_block_edges(rect, shape, zoom);
            draw_filled_monotone(painter, &top, &bottom, fill);
            let outline = build_block_outline(rect, shape, zoom);
            painter.add(Shape::Path(PathShape::closed_line(outline, stroke)));
        }
    }
}

/// Dibuja una forma C (o E para `control_if_else`) unificada con columna izquierda sólida,
/// muescas internas desplazadas a `x + c_col_w + notch_x` y base plana opcional (`control_forever`).
#[allow(clippy::too_many_arguments)]
pub fn draw_c_block_shape(
    painter: &Painter,
    header_rect: Rect,
    sub1_h: f32,
    sub2_h: Option<f32>,
    is_cap_bottom: bool,
    zoom: f32,
    fill: Color32,
    stroke: Stroke,
) {
    let m = BlockMetrics::scaled(zoom);
    let r = m
        .corner_r
        .min(header_rect.height() * 0.25)
        .min(header_rect.width() * 0.1);
    let (x0, x1) = (header_rect.min.x, header_rect.max.x);
    let x_in = (x0 + m.c_col_w).min(x1 - r - 8.0 * zoom);
    let (y0, y_h) = (header_rect.min.y, header_rect.max.y);

    // 1. Barra superior (con muesca superior externa y muesca inferior interna en x_in + notch_x)
    let hdr_top = build_notched_edge(x0, x1, y0, r, &m, true, x0);
    let hdr_bot = build_inner_bottom_edge(x0, x_in, x1, y_h, r, &m);
    draw_filled_monotone(painter, &hdr_top, &hdr_bot, fill);

    // 2. Brazo intermedio opcional (control_if_else)
    let y_bot = match sub2_h {
        Some(h2) => y_h + sub1_h + m.mid_bar_h + h2,
        None => y_h + sub1_h,
    };
    let y_end = y_bot + m.bottom_arm_h;

    // 3. Columna izquierda sólida continua (solape 0.5px para evitar costuras antialias)
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(x0, y_h - 0.5), Pos2::new(x_in, y_bot + 0.5)),
        0.0,
        fill,
    );

    let mid_edges = sub2_h.map(|_| {
        let y_mid = y_h + sub1_h;
        let mt = build_inner_top_edge(x0, x1, y_mid, r);
        let mb = build_inner_bottom_edge(x0, x_in, x1, y_mid + m.mid_bar_h, r, &m);
        draw_filled_monotone(painter, &mt, &mb, fill);
        (mt, mb)
    });

    // 4. Brazo inferior cerrando el bloque (plano si control_forever, con muesca si control_if/if_else)
    let bot_top = build_inner_top_edge(x0, x1, y_bot, r);
    let bot_edge = if is_cap_bottom {
        build_flat_bottom_edge(x0, x1, y_end, r)
    } else {
        build_notched_edge(x0, x1, y_end, r, &m, false, x0)
    };
    draw_filled_monotone(painter, &bot_top, &bot_edge, fill);

    // 5. Contorno exterior único en sentido horario (sin líneas internas en la columna)
    let mut outline = Vec::with_capacity(64);
    outline.extend(hdr_top);
    push_reversed_dedup(&mut outline, &hdr_bot[1..]); // termina en (x_in, y_h)
    if let Some((mt, mb)) = &mid_edges {
        let y_mid = y_h + sub1_h;
        outline.push(Pos2::new(x_in, y_mid));
        outline.extend(mt[1..].iter().copied());
        push_reversed_dedup(&mut outline, &mb[1..]); // termina en (x_in, y_mid + mid_bar_h)
    }
    outline.push(Pos2::new(x_in, y_bot));
    outline.extend(bot_top[1..].iter().copied());
    push_reversed_dedup(&mut outline, &bot_edge);
    painter.add(Shape::Path(PathShape::closed_line(outline, stroke)));
}

/// Devuelve cuánto espacio extra superior necesita un bloque (sombrero de `Hat`).
pub fn top_overhang(shape: BlockShape, zoom: f32) -> f32 {
    if shape == BlockShape::Hat {
        BlockMetrics::scaled(zoom).hat_h
    } else {
        0.0
    }
}

fn build_hat_top_edge(x0: f32, x1: f32, y0: f32, r: f32, m: &BlockMetrics) -> Vec<Pos2> {
    let hat_w = ((x1 - x0) * 0.58).clamp(80.0 * (m.corner_r / 4.0), (x1 - x0 - r).max(20.0));
    let hat_end_x = (x0 + hat_w).min(x1 - r);
    let segments = 18usize;
    let mut pts = Vec::with_capacity(segments + 6);
    let p0 = Pos2::new(x0, y0 + r * 0.35);
    let p1 = Pos2::new(x0 + (hat_end_x - x0) * 0.22, y0 - m.hat_h * 1.35);
    let p2 = Pos2::new(x0 + (hat_end_x - x0) * 0.78, y0 - m.hat_h * 1.35);
    let p3 = Pos2::new(hat_end_x, y0);
    for i in 0..=segments {
        pts.push(cubic_bezier(p0, p1, p2, p3, (i as f32) / (segments as f32)));
    }
    push_corner_arc(&mut pts, x1 - r, y0 + r, r, -FRAC_PI_2, FRAC_PI_2);
    pts
}

pub(crate) fn build_notched_edge(
    x0: f32,
    x1: f32,
    y: f32,
    r: f32,
    m: &BlockMetrics,
    is_top: bool,
    notch_origin_x: f32,
) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(14);
    if is_top {
        push_corner_arc(&mut pts, x0 + r, y + r, r, std::f32::consts::PI, FRAC_PI_2);
    } else {
        push_corner_arc(&mut pts, x0 + r, y - r, r, std::f32::consts::PI, -FRAC_PI_2);
    }
    push_notch(&mut pts, notch_origin_x, x1, y, r, m);
    if is_top {
        push_corner_arc(&mut pts, x1 - r, y + r, r, -FRAC_PI_2, FRAC_PI_2);
    } else {
        push_corner_arc(&mut pts, x1 - r, y - r, r, FRAC_PI_2, -FRAC_PI_2);
    }
    pts
}

/// Borde inferior de una barra de bloque C: plano sobre la columna y muesca en `x_in + notch_x`.
pub(crate) fn build_inner_bottom_edge(
    x0: f32,
    x_in: f32,
    x1: f32,
    y: f32,
    r: f32,
    m: &BlockMetrics,
) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(12);
    pts.push(Pos2::new(x0, y));
    pts.push(Pos2::new(x_in, y));
    push_notch(&mut pts, x_in, x1, y, r, m);
    push_corner_arc(&mut pts, x1 - r, y - r, r, FRAC_PI_2, -FRAC_PI_2);
    pts
}

pub(crate) fn build_inner_top_edge(x0: f32, x1: f32, y: f32, r: f32) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(6);
    pts.push(Pos2::new(x0, y));
    push_corner_arc(&mut pts, x1 - r, y + r, r, -FRAC_PI_2, FRAC_PI_2);
    pts
}

fn push_notch(pts: &mut Vec<Pos2>, origin_x: f32, x1: f32, y: f32, r: f32, m: &BlockMetrics) {
    let nx = origin_x + m.notch_x;
    let nw = m.notch_w;
    if x1 - nx > nw + r + 2.0 {
        let slope = m.notch_slope.min(nw * 0.35);
        let depth = m.notch_depth;
        pts.push(Pos2::new(nx, y));
        pts.push(Pos2::new(nx + slope, y + depth));
        pts.push(Pos2::new(nx + nw - slope, y + depth));
        pts.push(Pos2::new(nx + nw, y));
    }
}

pub(crate) fn build_flat_bottom_edge(x0: f32, x1: f32, y1: f32, r: f32) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(10);
    push_corner_arc(&mut pts, x0 + r, y1 - r, r, std::f32::consts::PI, -FRAC_PI_2);
    push_corner_arc(&mut pts, x1 - r, y1 - r, r, FRAC_PI_2, -FRAC_PI_2);
    pts
}

fn push_corner_arc(pts: &mut Vec<Pos2>, cx: f32, cy: f32, r: f32, start: f32, delta: f32) {
    for i in 0..=3usize {
        let angle = start + ((i as f32) / 3.0) * delta;
        pts.push(Pos2::new(cx + r * angle.cos(), cy + r * angle.sin()));
    }
}

pub(crate) fn push_reversed_dedup(dst: &mut Vec<Pos2>, src: &[Pos2]) {
    for &pt in src.iter().rev() {
        if dst
            .last()
            .is_some_and(|l| (l.x - pt.x).abs() < 0.01 && (l.y - pt.y).abs() < 0.01)
        {
            continue;
        }
        dst.push(pt);
    }
}

fn build_boolean_hexagon(rect: Rect) -> Vec<Pos2> {
    let tip = (rect.height() * 0.5).min(rect.width() * 0.35);
    let cy = rect.center().y;
    vec![
        Pos2::new(rect.min.x, cy),
        Pos2::new(rect.min.x + tip, rect.min.y),
        Pos2::new(rect.max.x - tip, rect.min.y),
        Pos2::new(rect.max.x, cy),
        Pos2::new(rect.max.x - tip, rect.max.y),
        Pos2::new(rect.min.x + tip, rect.max.y),
    ]
}

fn cubic_bezier(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    let (tt, uu) = (t * t, u * u);
    Pos2::new(
        uu * u * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + tt * t * p3.x,
        uu * u * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + tt * t * p3.y,
    )
}

/// Rellena una región monótona en X mediante franjas verticales (sin artefactos en muescas).
pub(crate) fn draw_filled_monotone(painter: &Painter, top: &[Pos2], bottom: &[Pos2], fill: Color32) {
    if top.len() < 2 || bottom.len() < 2 {
        return;
    }
    let mut xs: Vec<f32> = top.iter().chain(bottom.iter()).map(|p| p.x).collect();
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.05);
    if xs.len() < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    let (mut prev_top, mut prev_bot): (Option<u32>, Option<u32>) = (None, None);
    for &x in &xs {
        let it = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x, sample_y_at_x(top, x)), fill);
        let ib = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x, sample_y_at_x(bottom, x)), fill);
        if let (Some(pt), Some(pb)) = (prev_top, prev_bot) {
            mesh.add_triangle(pt, it, pb);
            mesh.add_triangle(it, ib, pb);
        }
        prev_top = Some(it);
        prev_bot = Some(ib);
    }
    painter.add(Shape::mesh(mesh));
}

fn sample_y_at_x(edge: &[Pos2], x: f32) -> f32 {
    if x <= edge[0].x {
        return edge[0].y;
    }
    for pair in edge.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if x <= b.x {
            let dx = b.x - a.x;
            return if dx.abs() < 1e-4 {
                b.y
            } else {
                a.y + (b.y - a.y) * ((x - a.x) / dx).clamp(0.0, 1.0)
            };
        }
    }
    edge[edge.len() - 1].y
}

pub fn draw_dot_grid(painter: &Painter, rect: Rect, pan: egui::Vec2, zoom: f32, color: Color32) {
    let step = (24.0 * zoom).clamp(12.0, 64.0);
    let (ox, oy) = (pan.x.rem_euclid(step), pan.y.rem_euclid(step));
    let dot_color = color.gamma_multiply(0.55);
    let mut y = rect.min.y + oy;
    while y < rect.max.y {
        let mut x = rect.min.x + ox;
        while x < rect.max.x {
            painter.circle_filled(Pos2::new(x, y), 1.2, dot_color);
            x += step;
        }
        y += step;
    }
}
