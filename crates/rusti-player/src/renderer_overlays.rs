use crate::costume::parse_hex_color;
use crate::instances::Instance;
use crate::physics::{self, HitboxShape};
use crate::renderer::RustiPlayerApp;
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Shape, Stroke, Vec2};

impl RustiPlayerApp {
    pub(crate) fn draw_tilemap(&self, painter: &egui::Painter, stage_center: Pos2, base_scale: f32) {
        let Some(map) = self.engine.tilemaps.get(self.engine.active_tilemap) else { return };
        let cam = &self.engine.camera;
        let ts_screen = map.tile_size * cam.scale * base_scale;
        let angle_rad = cam.dir.to_radians();
        let subtle_border = Color32::from_rgba_unmultiplied(20, 28, 24, 90);
        for layer in &map.layers {
            if !layer.visible {
                continue;
            }
            for row in 0..map.rows {
                for col in 0..map.cols {
                    let tile_id = layer.data.get(row * map.cols + col).copied().unwrap_or(0);
                    if tile_id == 0 {
                        continue;
                    }
                    let color = map
                        .palette_entry(tile_id)
                        .and_then(|p| p.color.as_deref())
                        .and_then(parse_hex_color)
                        .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a))
                        .unwrap_or(Color32::from_rgb(92, 141, 118));
                    let (wx, wy) = physics::tile_to_world(col as isize, row as isize, map);
                    let pos = self.world_to_screen(wx, wy, stage_center, base_scale);
                    self.draw_rotated_quad(
                        painter, pos, ts_screen + 0.5, ts_screen + 0.5, angle_rad, color,
                        Some(Stroke::new(0.75_f32, subtle_border)),
                    );
                }
            }
        }
    }

    pub(crate) fn draw_tilemap_hitboxes(&self, painter: &egui::Painter, stage_center: Pos2, base_scale: f32) {
        if !self.show_all_hitboxes { return; }
        let angle_rad = self.engine.camera.dir.to_radians();
        let fill = Color32::from_rgba_unmultiplied(92, 210, 170, 32);
        let stroke = Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(118, 240, 198, 185));
        for (map, ox, oy) in self.engine.active_room_tilemaps() {
            let ts_scr = map.tile_size * self.engine.camera.scale * base_scale;
            for row in 0..map.rows { for col in 0..map.cols {
                if physics::is_tile_cell_solid(map, col as isize, row as isize) {
                    let (wx, wy) = physics::tile_to_world(col as isize, row as isize, map);
                    let pos = self.world_to_screen(wx + ox, wy + oy, stage_center, base_scale);
                    self.draw_rotated_quad(painter, pos, ts_scr, ts_scr, angle_rad, fill, Some(stroke));
                }
            } }
        }
    }

    pub(crate) fn draw_hitbox_overlay(&self, painter: &egui::Painter, sp: &Instance, stage_center: Pos2, base_scale: f32) -> bool {
        if sp.is_stage || !sp.visible || (!self.show_all_hitboxes && !sp.hitbox.debug_visible && sp.hitboxes.is_empty()) { return false; }
        let show_primary = sp.hitbox.debug_visible || self.show_all_hitboxes;
        let hb_eff = physics::effective_hitbox_for_instance(sp);
        let active = crate::physics_scale::active_hitboxes_world_scaled(
            sp.x, sp.y, sp.size_pct, sp.scale_x, sp.scale_y, sp.flip_x_lr(),
            &hb_eff, sp.hitbox_enabled && show_primary, &sp.hitboxes,
        );
        let mut drew = false;
        for (name, is_primary, is_trigger, hw) in active {
            if !is_primary && !self.show_all_hitboxes && !sp.hitboxes.iter().any(|h| h.name == name && h.config.debug_visible) {
                continue;
            }
            let outline = physics::hitbox_world_outline(hw);
            if outline.len() < 3 { continue; }
            let center_scr = self.world_to_screen(hw.cx, hw.cy, stage_center, base_scale);
            let pts: Vec<Pos2> = outline.into_iter().map(|(wx, wy)| self.world_to_screen(wx, wy, stage_center, base_scale)).collect();
            let (fill, border_col) = if is_primary {
                (Color32::from_rgba_unmultiplied(235, 65, 65, 86), if hw.shape == HitboxShape::PixelPerfect { Color32::from_rgba_unmultiplied(255, 200, 92, 245) } else { Color32::from_rgba_unmultiplied(255, 102, 102, 248) })
            } else if is_trigger {
                (Color32::from_rgba_unmultiplied(245, 170, 50, 72), Color32::from_rgba_unmultiplied(255, 198, 86, 245))
            } else {
                (Color32::from_rgba_unmultiplied(70, 205, 225, 72), Color32::from_rgba_unmultiplied(104, 232, 248, 245))
            };
            let mut mesh = Mesh::default();
            mesh.colored_vertex(center_scr, fill);
            for &p in &pts { mesh.colored_vertex(p, fill); }
            let n = pts.len() as u32;
            for i in 0..n { mesh.add_triangle(0, 1 + i, 1 + ((i + 1) % n)); }
            painter.add(Shape::mesh(mesh));
            painter.add(Shape::closed_line(pts.clone(), Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(18, 10, 10, 165))));
            painter.add(Shape::closed_line(pts, Stroke::new(1.8_f32, border_col)));
            painter.circle_filled(center_scr, 2.6, Color32::from_rgb(255, 232, 232));
            if self.show_all_hitboxes && !is_primary {
                painter.text(center_scr - Vec2::new(0.0, 10.0), egui::Align2::CENTER_CENTER, name, egui::FontId::monospace(9.5), border_col);
            }
            drew = true;
        }
        drew
    }
}

pub(crate) fn draw_loading_screen_overlay(
    painter: &egui::Painter,
    stage_rect: Rect,
    ls: &crate::loading_screen::LoadingScreenState,
) {
    let bg = Color32::from_rgb(ls.bg_color[0], ls.bg_color[1], ls.bg_color[2]);
    let bar = Color32::from_rgb(ls.bar_color[0], ls.bar_color[1], ls.bar_color[2]);
    painter.rect_filled(stage_rect, 0.0, bg);
    let c = stage_rect.center();
    painter.text(
        c - Vec2::new(0.0, 42.0), egui::Align2::CENTER_CENTER,
        &ls.title, egui::FontId::proportional(24.0), Color32::WHITE,
    );
    if !ls.subtitle.is_empty() {
        painter.text(
            c - Vec2::new(0.0, 14.0), egui::Align2::CENTER_CENTER,
            &ls.subtitle, egui::FontId::proportional(14.0), Color32::from_rgb(190, 200, 208),
        );
    }
    let bw = (stage_rect.width() * 0.56).clamp(180.0, 520.0);
    let track = Rect::from_center_size(c + Vec2::new(0.0, 20.0), Vec2::new(bw, 16.0));
    painter.rect_filled(track, 6.0, Color32::from_rgba_unmultiplied(255, 255, 255, 32));
    let frac = (ls.progress / 100.0).clamp(0.0, 1.0);
    let fill = Rect::from_min_size(track.min, Vec2::new(track.width() * frac, track.height()));
    if fill.width() > 1.0 { painter.rect_filled(fill, 6.0, bar); }
    let pct_txt = if ls.status_label.is_empty() {
        format!("{:.0}%", ls.progress)
    } else {
        format!("{} ({:.0}%)", ls.status_label, ls.progress)
    };
    painter.text(
        c + Vec2::new(0.0, 48.0), egui::Align2::CENTER_CENTER,
        pct_txt, egui::FontId::proportional(12.5), Color32::from_rgb(210, 218, 224),
    );
}
