use crate::catalog::{BlockShape, BlockSpec};
use crate::inline_inputs::{tokenize_label, LabelSegment};
use crate::join_controls;
use crate::multi_branch::{self, BranchLayout};
use crate::multi_branch_paint;
use crate::shapes::{self, BlockMetrics};
use egui::epaint::Shape;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Stroke, Vec2};

/// Rama visual de vista previa para bloques `c_else` y `c_multi` en Paleta y Quick Add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewBranch {
    pub label: String,
    pub pill_default: Option<String>,
    pub is_boolean: bool,
}

/// Etiqueta de cabecera sin el sufijo `/ si no` en `control_if_else`.
pub fn effective_header_label(spec: &BlockSpec) -> &str {
    if spec.opcode == "control_if_else" {
        spec.label.split(" / ").next().unwrap_or(&spec.label)
    } else {
        &spec.label
    }
}

/// Badges de control (`[-]`, `[+]`, `[else]`) que muestra la cabecera en la vista previa.
pub fn preview_badges(opcode: &str) -> &'static [&'static str] {
    match opcode {
        "control_if_else_if" => &["-", "+", "else"],
        "control_switch" | "operator_join" => &["-", "+"],
        _ => &[],
    }
}

/// Ramas inferiores que dibuja la vista previa debajo de la cabecera principal.
pub fn preview_branches(spec: &BlockSpec) -> Vec<PreviewBranch> {
    match spec.opcode.as_str() {
        "control_if_else" => vec![PreviewBranch {
            label: "si no".to_string(),
            pill_default: None,
            is_boolean: false,
        }],
        "control_if_else_if" => vec![
            PreviewBranch {
                label: "si no si".to_string(),
                pill_default: Some(String::new()),
                is_boolean: true,
            },
            PreviewBranch {
                label: "si no".to_string(),
                pill_default: None,
                is_boolean: false,
            },
        ],
        "control_switch" => {
            let def = spec
                .inputs
                .iter()
                .find(|i| i.name == "CASE_1")
                .map(|i| i.default.clone())
                .unwrap_or_else(|| "1".to_string());
            vec![
                PreviewBranch {
                    label: "caso".to_string(),
                    pill_default: Some(def),
                    is_boolean: false,
                },
                PreviewBranch {
                    label: "por defecto".to_string(),
                    pill_default: None,
                    is_boolean: false,
                },
            ]
        }
        _ => Vec::new(),
    }
}

pub fn preview_badges_width(opcode: &str, zoom: f32) -> f32 {
    if multi_branch::is_multi_branch(opcode) {
        multi_branch::buttons_total_width(opcode, zoom)
    } else if join_controls::is_extensible_join(opcode) {
        join_controls::buttons_total_width(zoom)
    } else {
        0.0
    }
}

fn preview_branch_bar_h(zoom: f32) -> f32 {
    let m = BlockMetrics::scaled(zoom);
    m.mid_bar_h.max(20.0 * zoom)
}

fn preview_cavity_h(zoom: f32) -> f32 {
    (11.0 * zoom).max(8.5)
}

pub fn preview_total_height(spec: &BlockSpec, hdr_h: f32, zoom: f32) -> f32 {
    let m = BlockMetrics::scaled(zoom);
    let overhang = shapes::top_overhang(spec.shape, zoom);
    match spec.shape {
        BlockShape::CBlock => overhang + hdr_h + preview_cavity_h(zoom) + 3.0 + m.bottom_arm_h,
        BlockShape::CElse | BlockShape::CMulti => {
            let branches = preview_branches(spec);
            let cav = preview_cavity_h(zoom);
            let bar_h = preview_branch_bar_h(zoom);
            let mut h = overhang + hdr_h + cav;
            for _ in &branches {
                h += bar_h + cav;
            }
            h + m.bottom_arm_h
        }
        _ => overhang + hdr_h,
    }
}

fn spec_slot_info<'a>(spec: &'a BlockSpec, slot: &str) -> (&'a str, &'a str) {
    spec.inputs
        .iter()
        .find(|i| i.name == slot)
        .map(|i| (i.kind.as_str(), i.default.as_str()))
        .unwrap_or(("text", ""))
}

fn measure_branch_width(
    painter: &Painter,
    br: &PreviewBranch,
    font: &FontId,
    pill_font: &FontId,
    zoom: f32,
) -> f32 {
    let mut w = 10.0 * zoom;
    let g = painter.layout_no_wrap(br.label.clone(), font.clone(), Color32::WHITE);
    w += g.size().x + 6.0 * zoom;
    if let Some(def) = &br.pill_default {
        if br.is_boolean {
            w += 26.0 * zoom + 8.0 * zoom;
        } else {
            let disp = if def.is_empty() { " " } else { def.as_str() };
            let pg = painter.layout_no_wrap(disp.to_string(), pill_font.clone(), Color32::WHITE);
            w += (pg.size().x + 12.0 * zoom).max(24.0 * zoom) + 8.0 * zoom;
        }
    }
    w + 10.0 * zoom
}

pub fn measure_preview_width(
    painter: &Painter,
    spec: &BlockSpec,
    font: &FontId,
    pill_font: &FontId,
    zoom: f32,
) -> f32 {
    let mut x = 10.0 * zoom;
    for seg in tokenize_label(effective_header_label(spec)) {
        match seg {
            LabelSegment::Text(t) => {
                let text = t.trim();
                if text.is_empty() {
                    continue;
                }
                let g = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
                x += g.size().x + 5.0 * zoom;
            }
            LabelSegment::Slot(name) => {
                let (kind, default) = spec_slot_info(spec, &name);
                let pill_w = match kind {
                    "boolean" => 26.0 * zoom,
                    "field" | "menu" => {
                        let disp = if default.is_empty() { "..." } else { default };
                        let g = painter.layout_no_wrap(disp.to_string(), pill_font.clone(), Color32::WHITE);
                        (g.size().x + 20.0 * zoom).max(32.0 * zoom)
                    }
                    "color" => 22.0 * zoom,
                    _ => {
                        let disp = if default.is_empty() { " " } else { default };
                        let g = painter.layout_no_wrap(disp.to_string(), pill_font.clone(), Color32::WHITE);
                        (g.size().x + 12.0 * zoom).max(24.0 * zoom)
                    }
                };
                x += pill_w + 5.0 * zoom;
            }
        }
    }
    let mut total_w = x + preview_badges_width(&spec.opcode, zoom) + 10.0 * zoom;
    for br in preview_branches(spec) {
        total_w = total_w.max(measure_branch_width(painter, &br, font, pill_font, zoom));
    }
    total_w
}

pub fn draw_preview_block_shape(
    painter: &Painter,
    body_rect: Rect,
    spec: &BlockSpec,
    zoom: f32,
    fill: Color32,
    stroke: Stroke,
) {
    let is_cap_bottom = spec.shape == BlockShape::Cap || spec.opcode == "control_forever";
    match spec.shape {
        BlockShape::CBlock => {
            shapes::draw_c_block_shape(
                painter,
                body_rect,
                preview_cavity_h(zoom) + 3.0,
                None,
                is_cap_bottom,
                zoom,
                fill,
                stroke,
            );
        }
        BlockShape::CElse | BlockShape::CMulti => {
            let cav = preview_cavity_h(zoom);
            let bar_h = preview_branch_bar_h(zoom);
            let branches: Vec<BranchLayout> = preview_branches(spec)
                .into_iter()
                .map(|br| BranchLayout {
                    slot: String::new(),
                    label: br.label,
                    cond_slot: None,
                    is_boolean_cond: br.is_boolean,
                    bar_h,
                    cavity_h: cav,
                    blocks: Vec::new(),
                })
                .collect();
            multi_branch_paint::draw_multi_c_block_shape(
                painter,
                body_rect,
                cav,
                &branches,
                false,
                zoom,
                fill,
                stroke,
            );
        }
        _ => shapes::draw_block_shape(painter, body_rect, spec.shape, zoom, fill, stroke),
    }
}

pub fn paint_preview_badges(
    painter: &Painter,
    x: f32,
    cy: f32,
    opcode: &str,
    zoom: f32,
) {
    let badges = preview_badges(opcode);
    if badges.is_empty() {
        return;
    }
    let sz = (15.0 * zoom).clamp(11.0, 21.0);
    let gap = 3.0 * zoom;
    let sym_font = FontId::proportional((11.0 * zoom).clamp(8.5, 15.0));
    let txt_font = FontId::proportional((8.8 * zoom).clamp(7.0, 12.5));
    let mut cx = x + 2.0 * zoom;
    for &badge in badges {
        let bw = if badge.len() > 1 { 30.0 * zoom } else { sz };
        let r = Rect::from_min_size(Pos2::new(cx, cy - sz * 0.5), Vec2::new(bw, sz));
        let alpha = if badge == "-" { 52 } else { 98 };
        let fg = if badge == "-" {
            Color32::from_rgba_unmultiplied(255, 255, 255, 170)
        } else {
            Color32::WHITE
        };
        painter.rect_filled(r, Rounding::same(sz * 0.35), Color32::from_rgba_unmultiplied(0, 0, 0, alpha));
        let font = if badge.len() > 1 { txt_font.clone() } else { sym_font.clone() };
        painter.text(r.center(), Align2::CENTER_CENTER, badge, font, fg);
        cx += bw + gap;
    }
}

pub fn paint_preview_branches(
    painter: &Painter,
    body_rect: Rect,
    spec: &BlockSpec,
    font: &FontId,
    pill_font: &FontId,
    zoom: f32,
) {
    let branches = preview_branches(spec);
    if branches.is_empty() {
        return;
    }
    let cav = preview_cavity_h(zoom);
    let bar_h = preview_branch_bar_h(zoom);
    let pill_h = (15.5 * zoom).min(bar_h - 4.0 * zoom).max(11.0);
    let mut y = body_rect.max.y + cav;
    for br in branches {
        let cy = y + bar_h * 0.5;
        let mut x = body_rect.min.x + 10.0 * zoom;
        let g = painter.layout_no_wrap(br.label.clone(), font.clone(), Color32::WHITE);
        painter.text(Pos2::new(x, cy), Align2::LEFT_CENTER, &br.label, font.clone(), Color32::WHITE);
        x += g.size().x + 6.0 * zoom;
        if let Some(def) = br.pill_default {
            if br.is_boolean {
                let pr = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(26.0 * zoom, pill_h));
                let hex = join_controls::build_hex_rect(pr);
                painter.add(Shape::convex_polygon(
                    hex,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 74),
                    Stroke::NONE,
                ));
            } else {
                let disp = if def.is_empty() { " " } else { def.as_str() };
                let pg = painter.layout_no_wrap(disp.to_string(), pill_font.clone(), Color32::WHITE);
                let pw = (pg.size().x + 12.0 * zoom).max(24.0 * zoom);
                let pr = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(pw, pill_h));
                painter.rect_filled(pr, Rounding::same(pill_h * 0.5), Color32::from_rgb(248, 250, 249));
                painter.rect_stroke(
                    pr,
                    Rounding::same(pill_h * 0.5),
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 55)),
                );
                painter.text(pr.center(), Align2::CENTER_CENTER, disp, pill_font.clone(), Color32::from_rgb(32, 40, 36));
            }
        }
        y += bar_h + cav;
    }
}

