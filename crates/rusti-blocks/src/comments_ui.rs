use crate::canvas_drag::find_block_screen_rect;
use crate::comments::{
    sync_orphaned_comments, CommentUiState, ScriptComment, COMMENT_COLORS, COMMENT_HEADER_H,
    MIN_COMMENT_HEIGHT, MIN_COMMENT_WIDTH,
};
use crate::layout::BlockLayout;
use crate::reporters::EmbeddedExprHit;
use crate::viewport_nav;
use egui::epaint::CubicBezierShape;
use egui::{
    Align2, Color32, CursorIcon, FontId, Id, Painter, Pos2, Rect, Rounding, Sense, Stroke,
    TextEdit, Ui, UiBuilder, Vec2,
};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

pub fn parse_hex_color(hex: &str) -> Color32 {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    Color32::from_rgb(0xEA, 0xB3, 0x08)
}

fn header_text_color(bg: Color32) -> Color32 {
    let lum = 0.299 * (bg.r() as f32) + 0.587 * (bg.g() as f32) + 0.114 * (bg.b() as f32);
    if lum > 155.0 { Color32::from_rgb(24, 24, 27) } else { Color32::from_rgb(248, 250, 252) }
}

fn draw_connector(painter: &Painter, blk: Rect, cmt: Rect, hdr_h: f32, color: Color32, zoom: f32) {
    let cmt_y = cmt.min.y + hdr_h * 0.5;
    let (p0, p3, dir) = if cmt.max.x < blk.min.x {
        (Pos2::new(blk.min.x, blk.center().y), Pos2::new(cmt.max.x, cmt_y), -1.0_f32)
    } else {
        (Pos2::new(blk.max.x, blk.center().y), Pos2::new(cmt.min.x, cmt_y), 1.0_f32)
    };
    let span = ((p3.x - p0.x).abs() * 0.45).clamp(24.0 * zoom, 90.0 * zoom);
    let p1 = Pos2::new(p0.x + dir * span, p0.y);
    let p2 = Pos2::new(p3.x - dir * span, p3.y);
    let line_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 195);
    painter.add(CubicBezierShape::from_points_stroke(
        [p0, p1, p2, p3],
        false,
        Color32::TRANSPARENT,
        Stroke::new((1.8 * zoom).clamp(1.2, 3.0), line_col),
    ));
    painter.circle_filled(p0, (3.2 * zoom).clamp(2.0, 5.0), line_col);
    painter.circle_filled(p3, (3.2 * zoom).clamp(2.0, 5.0), line_col);
}

#[allow(clippy::too_many_arguments)]
pub fn show_comments_layer(
    ui: &mut Ui,
    painter: &Painter,
    canvas_rect: Rect,
    pan: Vec2,
    zoom: f32,
    comments: &mut HashMap<String, ScriptComment>,
    ui_state: &mut CommentUiState,
    blocks: &HashMap<String, BlockDef>,
    layouts_by_stack: &[(String, Vec<BlockLayout>)],
    embedded_hits: &[EmbeddedExprHit],
    dropped_positions: &HashMap<String, Pos2>,
) -> bool {
    let mut modified = sync_orphaned_comments(comments, blocks);
    ui_state.last_rects.clear();
    ui_state.last_block_anchors.retain(|cid, _| comments.get(cid).is_some_and(|c| c.block_id.is_some()));
    if comments.is_empty() { return modified; }

    let mut ids: Vec<String> = comments.keys().cloned().collect();
    ids.sort();
    let mut block_rects: HashMap<String, Rect> = HashMap::new();
    for id in &ids {
        let Some(bid) = comments[id].block_id.clone() else { continue };
        let screen_r = find_block_screen_rect(&bid, layouts_by_stack, embedded_hits)
            .map(|(r, _)| r)
            .or_else(|| {
                dropped_positions.get(&bid).map(|wp| {
                    Rect::from_min_size(
                        canvas_rect.min + pan + wp.to_vec2() * zoom,
                        Vec2::new(140.0 * zoom, 30.0 * zoom),
                    )
                })
            });
        if let Some(sr) = screen_r {
            let anchor_w = viewport_nav::screen_to_world(canvas_rect.min, pan, zoom, sr.min);
            if ui_state.dragging_id.as_deref() != Some(id.as_str()) {
                if let Some(prev) = ui_state.last_block_anchors.get(id).copied() {
                    let delta = anchor_w - prev;
                    if delta.length_sq() > 0.001 {
                        if let Some(c) = comments.get_mut(id) { c.x += delta.x; c.y += delta.y; }
                        modified = true;
                    }
                }
            }
            ui_state.last_block_anchors.insert(id.clone(), anchor_w);
            block_rects.insert(id.clone(), sr);
        }
    }

    for id in &ids {
        if let Some(br) = block_rects.get(id) {
            let c = &comments[id];
            let srect = Rect::from_min_size(
                canvas_rect.min + pan + Vec2::new(c.x, c.y) * zoom,
                Vec2::new(c.width, c.display_height()) * zoom,
            );
            draw_connector(painter, *br, srect, COMMENT_HEADER_H * zoom, parse_hex_color(&c.color), zoom);
        }
    }

    let mut delete_id: Option<String> = None;
    let body_bg = Color32::from_rgb(0x1E, 0x22, 0x2B);
    let rounding = Rounding::same((6.0 * zoom).clamp(3.0, 9.0));
    let hdr_h = (COMMENT_HEADER_H * zoom).clamp(16.0, 34.0);
    let mut active_editing = None;

    for id in &ids {
        let Some(c) = comments.get_mut(id) else { continue };
        let size = Vec2::new(c.width.max(MIN_COMMENT_WIDTH), c.display_height()) * zoom;
        let srect = Rect::from_min_size(canvas_rect.min + pan + Vec2::new(c.x, c.y) * zoom, size);
        if !srect.intersects(canvas_rect.expand(40.0)) { continue; }
        ui_state.last_rects.push(srect);
        let col = parse_hex_color(&c.color);
        let fg = header_text_color(col);
        let hdr_rect = Rect::from_min_size(srect.min, Vec2::new(srect.width(), hdr_h));
        painter.rect_filled(srect.translate(Vec2::new(0.0, 2.0 * zoom)), rounding, Color32::from_rgba_unmultiplied(0, 0, 0, 72));
        painter.rect_filled(srect, rounding, body_bg);
        let h_round = if c.minimized { rounding } else { Rounding { nw: rounding.nw, ne: rounding.ne, sw: 0.0, se: 0.0 } };
        painter.rect_filled(hdr_rect, h_round, col);
        painter.rect_stroke(srect, rounding, Stroke::new(1.1_f32, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 200)));
        painter.text(Pos2::new(hdr_rect.min.x + 8.0 * zoom, hdr_rect.center().y), Align2::LEFT_CENTER, "//", FontId::monospace((11.5 * zoom).clamp(8.5, 16.0)), fg);

        let btn_w = (16.0 * zoom).clamp(12.0, 24.0);
        let del_r = Rect::from_min_size(Pos2::new(hdr_rect.max.x - btn_w - 3.0 * zoom, hdr_rect.center().y - btn_w * 0.5), Vec2::splat(btn_w));
        let min_r = Rect::from_min_size(Pos2::new(del_r.min.x - btn_w - 2.0 * zoom, del_r.min.y), Vec2::splat(btn_w));
        let del_resp = ui.interact(del_r, Id::new(("cmt_del", id)), Sense::click());
        let min_resp = ui.interact(min_r, Id::new(("cmt_min", id)), Sense::click());
        painter.text(del_r.center(), Align2::CENTER_CENTER, "×", FontId::proportional((13.0 * zoom).clamp(9.0, 18.0)), fg);
        painter.text(min_r.center(), Align2::CENTER_CENTER, if c.minimized { "+" } else { "−" }, FontId::proportional((13.0 * zoom).clamp(9.0, 18.0)), fg);
        if del_resp.clicked() { delete_id = Some(id.clone()); continue; }
        if min_resp.clicked() { c.minimized = !c.minimized; modified = true; }

        let dot_step = (11.5 * zoom).clamp(9.0, 17.0);
        let dot_r = (3.8 * zoom).clamp(2.8, 5.8);
        let dots_right = min_r.min.x - 6.0 * zoom;
        let mut dot_hit = false;
        for (i, (cname, hex)) in COMMENT_COLORS.iter().enumerate() {
            let cx = dots_right - ((COMMENT_COLORS.len() - 1 - i) as f32) * dot_step - dot_r;
            let center = Pos2::new(cx, hdr_rect.center().y);
            if center.x < hdr_rect.min.x + 28.0 * zoom { continue; }
            let drect = Rect::from_center_size(center, Vec2::splat(dot_step));
            let dcol = parse_hex_color(hex);
            painter.circle_filled(center, dot_r, dcol);
            let ring = if c.color.eq_ignore_ascii_case(hex) { Color32::WHITE } else { Color32::from_rgba_unmultiplied(0, 0, 0, 120) };
            painter.circle_stroke(center, dot_r + 0.8, Stroke::new(1.1_f32, ring));
            let dresp = ui.interact(drect, Id::new(("cmt_col", id, i)), Sense::click()).on_hover_text(*cname);
            if dresp.clicked() { c.color = (*hex).to_string(); modified = true; dot_hit = true; }
        }

        let drag_r = Rect::from_min_max(hdr_rect.min, Pos2::new((dots_right - 5.0 * dot_step).max(hdr_rect.min.x + 24.0 * zoom), hdr_rect.max.y));
        let hresp = ui.interact(drag_r, Id::new(("cmt_hdr", id)), Sense::drag());
        if hresp.hovered() && !dot_hit { ui.ctx().set_cursor_icon(CursorIcon::Grab); }
        if hresp.drag_started() {
            if let Some(p) = ui.ctx().pointer_interact_pos() {
                ui_state.dragging_id = Some(id.clone());
                ui_state.drag_offset = viewport_nav::screen_to_world(canvas_rect.min, pan, zoom, p) - Pos2::new(c.x, c.y);
            }
        }
        if ui_state.dragging_id.as_deref() == Some(id.as_str()) {
            if let Some(p) = ui.ctx().pointer_hover_pos().or_else(|| ui.ctx().pointer_interact_pos()) {
                let wp = viewport_nav::screen_to_world(canvas_rect.min, pan, zoom, p) - ui_state.drag_offset;
                c.x = wp.x; c.y = wp.y; modified = true;
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
            if ui.ctx().input(|i| i.pointer.any_released()) { ui_state.dragging_id = None; }
        }

        if !c.minimized {
            let pad = (6.0 * zoom).clamp(3.0, 10.0);
            let body_r = Rect::from_min_max(Pos2::new(srect.min.x + pad, hdr_rect.max.y + pad * 0.7), Pos2::new(srect.max.x - pad, srect.max.y - pad - 4.0 * zoom));
            if body_r.is_positive() {
                let mut child = ui.new_child(UiBuilder::new().max_rect(body_r).id_salt(("cmt_body", id)));
                child.set_clip_rect(canvas_rect.intersect(body_r));
                let ed = TextEdit::multiline(&mut c.text).id(Id::new(("cmt_edit", id))).frame(false).desired_width(f32::INFINITY)
                    .font(FontId::proportional((12.0 * zoom).clamp(9.0, 18.0))).text_color(Color32::from_rgb(235, 240, 248)).hint_text("Nota // ...");
                let eresp = child.add_sized(body_r.size(), ed);
                if ui_state.focus_request_id.as_deref() == Some(id.as_str()) { eresp.request_focus(); ui_state.focus_request_id = None; }
                if eresp.changed() { modified = true; }
                if eresp.has_focus() { active_editing = Some(id.clone()); }
            }
            let grip = (14.0 * zoom).clamp(10.0, 20.0);
            let rz_r = Rect::from_min_max(Pos2::new(srect.max.x - grip, srect.max.y - grip), srect.max);
            let gc = Color32::from_rgba_unmultiplied(200, 210, 224, 150);
            painter.line_segment([Pos2::new(rz_r.max.x - 4.0, rz_r.max.y - 2.0), Pos2::new(rz_r.max.x - 2.0, rz_r.max.y - 4.0)], Stroke::new(1.2_f32, gc));
            painter.line_segment([Pos2::new(rz_r.max.x - 9.0, rz_r.max.y - 2.0), Pos2::new(rz_r.max.x - 2.0, rz_r.max.y - 9.0)], Stroke::new(1.2_f32, gc));
            let rz_resp = ui.interact(rz_r, Id::new(("cmt_rz", id)), Sense::drag());
            if rz_resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe); }
            if rz_resp.drag_started() {
                if let Some(p) = ui.ctx().pointer_interact_pos() {
                    ui_state.resizing_id = Some(id.clone()); ui_state.resize_start_ptr = p; ui_state.resize_start_size = Vec2::new(c.width, c.height);
                }
            }
            if ui_state.resizing_id.as_deref() == Some(id.as_str()) {
                if let Some(p) = ui.ctx().pointer_hover_pos().or_else(|| ui.ctx().pointer_interact_pos()) {
                    let d = (p - ui_state.resize_start_ptr) / zoom.max(0.1);
                    c.width = (ui_state.resize_start_size.x + d.x).max(MIN_COMMENT_WIDTH);
                    c.height = (ui_state.resize_start_size.y + d.y).max(MIN_COMMENT_HEIGHT);
                    modified = true;
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
                }
                if ui.ctx().input(|i| i.pointer.any_released()) { ui_state.resizing_id = None; }
            }
        }
    }
    ui_state.editing_text_id = active_editing;
    if let Some(did) = delete_id {
        comments.remove(&did);
        ui_state.last_block_anchors.remove(&did);
        if ui_state.editing_text_id.as_deref() == Some(did.as_str()) { ui_state.editing_text_id = None; }
        modified = true;
    }
    modified
}
