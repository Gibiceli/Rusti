//! Hit-testing, shape/layer operations, and bounded Undo/Redo history.

use crate::svg_doc::{PathCmd, SvgDocument, SvgLayer, SvgShape, SvgShapeKind, SvgStyle, Transform2D};

pub const DEFAULT_HISTORY_LIMIT: usize = 80;

pub fn shape_bounds(shape: &SvgShape) -> Option<(f32, f32, f32, f32)> {
    let pad = if shape.style.stroke.is_some() && shape.style.stroke_width.is_finite() && shape.style.stroke_width > 0.0 {
        shape.style.stroke_width * 0.5
    } else {
        0.0
    };
    if let SvgShapeKind::Ellipse { cx, cy, rx, ry } = shape.kind {
        let (tcx, tcy) = shape.transform.apply_point(cx, cy);
        let (sin, cos) = shape.transform.rot_deg.to_radians().sin_cos();
        let hx = (shape.transform.sx * cos * rx).hypot(-shape.transform.sy * sin * ry);
        let hy = (shape.transform.sx * sin * rx).hypot(shape.transform.sy * cos * ry);
        if !(tcx.is_finite() && tcy.is_finite() && hx.is_finite() && hy.is_finite()) {
            return None;
        }
        return Some((tcx - hx - pad, tcy - hy - pad, tcx + hx + pad, tcy + hy + pad));
    }
    let mut pts = Vec::new();
    match &shape.kind {
        SvgShapeKind::Rect { x, y, w, h, .. } => {
            pts.extend([(*x, *y), (*x + *w, *y), (*x + *w, *y + *h), (*x, *y + *h)]);
        }
        SvgShapeKind::Ellipse { .. } => unreachable!(),
        SvgShapeKind::Line { x1, y1, x2, y2 } => pts.extend([(*x1, *y1), (*x2, *y2)]),
        SvgShapeKind::Path { commands } => {
            for cmd in commands {
                match *cmd {
                    PathCmd::MoveTo(x, y) | PathCmd::LineTo(x, y) => pts.push((x, y)),
                    PathCmd::QuadTo(qx, qy, x, y) => pts.extend([(qx, qy), (x, y)]),
                    PathCmd::CubicTo(a, b, c, d, x, y) => pts.extend([(a, b), (c, d), (x, y)]),
                    PathCmd::Close => {}
                }
            }
        }
    }
    if pts.is_empty() {
        return None;
    }
    let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
    let (mut max_x, mut max_y) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for (x, y) in pts {
        let (tx, ty) = shape.transform.apply_point(x, y);
        if !tx.is_finite() || !ty.is_finite() { return None; }
        min_x = min_x.min(tx);
        min_y = min_y.min(ty);
        max_x = max_x.max(tx);
        max_y = max_y.max(ty);
    }
    Some((min_x - pad, min_y - pad, max_x + pad, max_y + pad))
}

/// Top-to-bottom hit-test skipping hidden or locked layers and hidden shapes.
pub fn pick_shape_at(doc: &SvgDocument, x: f32, y: f32, tolerance: f32) -> Option<(usize, usize)> {
    if !x.is_finite() || !y.is_finite() { return None; }
    let tol = if tolerance.is_finite() { tolerance.max(0.0) } else { 0.0 };
    for (li, layer) in doc.layers.iter().enumerate().rev() {
        if !layer.visible || layer.locked {
            continue;
        }
        for (si, shape) in layer.shapes.iter().enumerate().rev() {
            if shape.visible && hit_test_shape(shape, x, y, tol) {
                return Some((li, si));
            }
        }
    }
    None
}

fn hit_test_shape(shape: &SvgShape, wx: f32, wy: f32, tol: f32) -> bool {
    let Some((lx, ly)) = shape.transform.inverse_apply_point(wx, wy) else { return false };
    let pad = if shape.style.stroke.is_some() { shape.style.stroke_width.max(0.0) * 0.5 } else { 0.0 };
    let eff = tol + pad;
    match &shape.kind {
        SvgShapeKind::Rect { x, y, w, h, .. } => {
            let (min_x, max_x) = (x.min(x + w), x.max(x + w));
            let (min_y, max_y) = (y.min(y + h), y.max(y + h));
            let inside = lx >= min_x - tol && lx <= max_x + tol && ly >= min_y - tol && ly <= max_y + tol;
            if shape.style.fill.is_some() { return inside; }
            let near_v = (lx - min_x).abs() <= eff || (lx - max_x).abs() <= eff;
            let near_h = (ly - min_y).abs() <= eff || (ly - max_y).abs() <= eff;
            inside && ((near_v && ly >= min_y - eff && ly <= max_y + eff)
                || (near_h && lx >= min_x - eff && lx <= max_x + eff))
        }
        SvgShapeKind::Ellipse { cx, cy, rx, ry } => {
            let (rx_e, ry_e) = (rx.abs() + eff, ry.abs() + eff);
            if rx_e <= 1e-6 || ry_e <= 1e-6 { return false; }
            let dist_sq = ((lx - cx) / rx_e).powi(2) + ((ly - cy) / ry_e).powi(2);
            if shape.style.fill.is_some() { return dist_sq <= 1.0; }
            let (irx, iry) = ((rx.abs() - eff).max(0.0), (ry.abs() - eff).max(0.0));
            let inside_inner = irx > 1e-6 && iry > 1e-6 && ((lx - cx) / irx).powi(2) + ((ly - cy) / iry).powi(2) < 1.0;
            dist_sq <= 1.0 && !inside_inner
        }
        SvgShapeKind::Line { x1, y1, x2, y2 } => seg_dist(lx, ly, *x1, *y1, *x2, *y2) <= eff,
        SvgShapeKind::Path { commands } => hit_test_path(commands, lx, ly, eff, shape.style.fill.is_some()),
    }
}

fn hit_test_path(cmds: &[PathCmd], px: f32, py: f32, tol: f32, check_fill: bool) -> bool {
    let mut segs: Vec<((f32, f32), (f32, f32))> = Vec::new();
    let (mut cx, mut cy, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo(x, y) => { cx = x; cy = y; sx = x; sy = y; }
            PathCmd::LineTo(x, y) => { segs.push(((cx, cy), (x, y))); cx = x; cy = y; }
            PathCmd::QuadTo(qx, qy, x, y) => {
                segs.extend([((cx, cy), (qx, qy)), ((qx, qy), (x, y))]);
                cx = x; cy = y;
            }
            PathCmd::CubicTo(a, b, c, d, x, y) => {
                segs.extend([((cx, cy), (a, b)), ((a, b), (c, d)), ((c, d), (x, y))]);
                cx = x; cy = y;
            }
            PathCmd::Close => { segs.push(((cx, cy), (sx, sy))); cx = sx; cy = sy; }
        }
    }
    if segs.iter().any(|&((x1, y1), (x2, y2))| seg_dist(px, py, x1, y1, x2, y2) <= tol) {
        return true;
    }
    if !check_fill || segs.is_empty() { return false; }
    let mut inside = false;
    for &((x1, y1), (x2, y2)) in &segs {
        if (y1 > py) != (y2 > py) && px < (x2 - x1) * (py - y1) / (y2 - y1) + x1 {
            inside = !inside;
        }
    }
    inside
}

fn seg_dist(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-8 { return (px - x1).hypot(py - y1); }
    let t = (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0, 1.0);
    (px - (x1 + t * dx)).hypot(py - (y1 + t * dy))
}

pub fn add_shape(
    doc: &mut SvgDocument,
    layer_idx: usize,
    name: impl Into<String>,
    style: SvgStyle,
    kind: SvgShapeKind,
) -> Option<u64> {
    if layer_idx >= doc.layers.len() { return None; }
    let id = doc.alloc_id();
    doc.layers[layer_idx].shapes.push(SvgShape {
        id, name: name.into(), visible: true, style, transform: Transform2D::default(), kind,
    });
    Some(id)
}

pub fn delete_shape(doc: &mut SvgDocument, layer_idx: usize, shape_idx: usize) -> Option<SvgShape> {
    let layer = doc.layers.get_mut(layer_idx)?;
    (shape_idx < layer.shapes.len()).then(|| layer.shapes.remove(shape_idx))
}

pub fn duplicate_shape(doc: &mut SvgDocument, layer_idx: usize, shape_idx: usize, dx: f32, dy: f32) -> Option<u64> {
    let mut copy = doc.layers.get(layer_idx)?.shapes.get(shape_idx)?.clone();
    let id = doc.alloc_id();
    copy.id = id;
    copy.name = format!("{} copia", copy.name);
    copy.transform.tx += dx;
    copy.transform.ty += dy;
    doc.layers[layer_idx].shapes.insert(shape_idx + 1, copy);
    Some(id)
}

pub fn translate_shape(doc: &mut SvgDocument, layer_idx: usize, shape_idx: usize, dx: f32, dy: f32) -> bool {
    let Some(s) = doc.layers.get_mut(layer_idx).and_then(|l| l.shapes.get_mut(shape_idx)) else { return false };
    s.transform.tx += dx;
    s.transform.ty += dy;
    true
}

pub fn scale_shape(doc: &mut SvgDocument, layer_idx: usize, shape_idx: usize, fx: f32, fy: f32) -> bool {
    if fx.abs() < 1e-6 || fy.abs() < 1e-6 { return false; }
    let Some(s) = doc.layers.get_mut(layer_idx).and_then(|l| l.shapes.get_mut(shape_idx)) else { return false };
    s.transform.sx *= fx;
    s.transform.sy *= fy;
    true
}

pub fn rotate_shape(doc: &mut SvgDocument, layer_idx: usize, shape_idx: usize, delta_deg: f32) -> bool {
    let Some(s) = doc.layers.get_mut(layer_idx).and_then(|l| l.shapes.get_mut(shape_idx)) else { return false };
    s.transform.rot_deg += delta_deg;
    true
}

pub fn move_shape_order(doc: &mut SvgDocument, layer_idx: usize, shape_idx: usize, new_idx: usize) -> Option<usize> {
    let layer = doc.layers.get_mut(layer_idx)?;
    if shape_idx >= layer.shapes.len() { return None; }
    let shape = layer.shapes.remove(shape_idx);
    let target = new_idx.min(layer.shapes.len());
    layer.shapes.insert(target, shape);
    Some(target)
}

pub fn add_layer(doc: &mut SvgDocument, name: impl Into<String>) -> usize {
    let id = doc.alloc_id();
    doc.layers.push(SvgLayer { id, name: name.into(), visible: true, locked: false, shapes: Vec::new() });
    doc.layers.len() - 1
}

/// Removes a layer safely; preserves at least one layer in the document.
pub fn delete_layer(doc: &mut SvgDocument, layer_idx: usize) -> Option<SvgLayer> {
    (doc.layers.len() > 1 && layer_idx < doc.layers.len()).then(|| doc.layers.remove(layer_idx))
}

pub fn reorder_layer(doc: &mut SvgDocument, from_idx: usize, to_idx: usize) -> Option<usize> {
    if from_idx >= doc.layers.len() { return None; }
    let layer = doc.layers.remove(from_idx);
    let target = to_idx.min(doc.layers.len());
    doc.layers.insert(target, layer);
    Some(target)
}

#[derive(Clone, Debug)]
pub struct CanvasHistory<T: Clone + PartialEq> {
    undo_stack: Vec<T>,
    redo_stack: Vec<T>,
    max_steps: usize,
}

impl<T: Clone + PartialEq> Default for CanvasHistory<T> {
    fn default() -> Self { Self::new() }
}

impl<T: Clone + PartialEq> CanvasHistory<T> {
    pub fn new() -> Self { Self::with_limit(DEFAULT_HISTORY_LIMIT) }
    pub fn with_limit(max_steps: usize) -> Self {
        Self { undo_stack: Vec::new(), redo_stack: Vec::new(), max_steps: max_steps.max(1) }
    }

    pub fn push_if_changed(&mut self, snapshot: T) -> bool {
        if self.undo_stack.last() == Some(&snapshot) { return false; }
        if self.undo_stack.len() >= self.max_steps { self.undo_stack.remove(0); }
        self.undo_stack.push(snapshot);
        self.redo_stack.clear();
        true
    }

    pub fn undo(&mut self, current: &T) -> Option<T> {
        let prev = self.undo_stack.pop()?;
        if self.redo_stack.len() >= self.max_steps { self.redo_stack.remove(0); }
        self.redo_stack.push(current.clone());
        Some(prev)
    }

    pub fn redo(&mut self, current: &T) -> Option<T> {
        let next = self.redo_stack.pop()?;
        if self.undo_stack.len() >= self.max_steps { self.undo_stack.remove(0); }
        self.undo_stack.push(current.clone());
        Some(next)
    }

    pub fn can_undo(&self) -> bool { !self.undo_stack.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo_stack.is_empty() }
    pub fn undo_len(&self) -> usize { self.undo_stack.len() }
    pub fn redo_len(&self) -> usize { self.redo_stack.len() }
    pub fn clear(&mut self) { self.undo_stack.clear(); self.redo_stack.clear(); }
}
