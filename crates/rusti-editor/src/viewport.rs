use eframe::egui::{
    self, Color32, ColorImage, Key, Mesh, Pos2, Rect, RichText, Shape, Stroke, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use rusti_player::costume::{load_costume_image, parse_hex_color};
use rusti_player::physics::{self, HitboxShape};
use rusti_player::{RustiEngine, RustiProject};
use std::collections::HashMap;
use std::time::Instant;

pub struct StageViewport {
    pub engine: RustiEngine,
    pub playing: bool,
    pub show_all_hitboxes: bool,
    textures: HashMap<(usize, usize), TextureHandle>,
    textures_loaded: bool,
    last_tick: Instant,
}

impl StageViewport {
    pub fn from_project(project: RustiProject) -> Self {
        Self {
            engine: RustiEngine::from_project(project),
            playing: false,
            show_all_hitboxes: false,
            textures: HashMap::new(),
            textures_loaded: false,
            last_tick: Instant::now(),
        }
    }

    pub fn reload_project(&mut self, project: RustiProject) {
        self.playing = false;
        self.engine = RustiEngine::from_project(project);
        self.textures.clear();
        self.textures_loaded = false;
    }

    pub fn start(&mut self) {
        self.engine.reset();
        self.engine.start_green_flag();
        self.playing = true;
        self.last_tick = Instant::now();
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.engine.reset();
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        if self.textures_loaded {
            return;
        }
        self.textures_loaded = true;
        for (si, def) in self.engine.project.objects.iter().enumerate() {
            for (ci, c) in def.costumes.iter().enumerate() {
                if def.is_stage && !c.full_path.is_file() {
                    continue;
                }
                let img = load_costume_image(&c.full_path, &c.data_format);
                let color_img =
                    ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
                let tex = ctx.load_texture(
                    format!("ed_tex_{}_{}_{}", def.name, ci, c.name),
                    color_img,
                    TextureOptions::LINEAR,
                );
                self.textures.insert((si, ci), tex);
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.ensure_textures(&ctx);

        let avail_w = ui.available_width().max(260.0);
        let aspect = self.engine.stage_w / self.engine.stage_h;
        let view_w = avail_w;
        let view_h = (view_w / aspect).min(ui.available_height().max(180.0));
        let final_w = view_h * aspect;
        let base_scale = final_w / self.engine.stage_w;

        let (stage_rect, _) = ui.allocate_exact_size(Vec2::new(final_w, view_h), egui::Sense::click());
        let center = stage_rect.center();

        if self.playing {
            let now = Instant::now();
            let raw_dt = now.duration_since(self.last_tick).as_secs_f32();
            self.last_tick = now;
            self.sync_input(&ctx, stage_rect, base_scale);
            self.engine.step(raw_dt);
            ctx.request_repaint();
        }

        let painter = ui.painter_at(stage_rect);
        painter.rect_filled(stage_rect, 6.0, Color32::from_rgb(31, 41, 37));

        self.draw_tilemap(&painter, center, base_scale);

        let mut order: Vec<usize> = (0..self.engine.sprites.len()).collect();
        order.sort_by_key(|&i| self.engine.sprites[i].layer_order);
        for &si in &order {
            if !self.engine.sprites[si].is_stage {
                self.draw_sprite(&painter, si, center, base_scale);
            }
        }
        for &si in &order {
            self.draw_hitbox(&painter, si, center, base_scale);
        }

        painter.rect_stroke(
            stage_rect,
            6.0,
            Stroke::new(1.5_f32, Color32::from_rgb(56, 74, 65)),
        );

        ui.horizontal(|ui| {
            let fps = if self.playing {
                self.engine.smooth_fps.round() as u32
            } else {
                0
            };
            ui.label(
                RichText::new(format!(
                    "{} · {} FPS · Cam ({:.0}, {:.0})",
                    if self.playing { "En vivo" } else { "Vista previa" },
                    fps,
                    self.engine.camera.x,
                    self.engine.camera.y
                ))
                .monospace()
                .small()
                .weak(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.show_all_hitboxes, "Ver hitboxes");
            });
        });
    }

    fn sync_input(&mut self, ctx: &egui::Context, stage_rect: Rect, base_scale: f32) {
        ctx.input(|i| {
            let keys: &[(Key, &str)] = &[
                (Key::ArrowRight, "right arrow"),
                (Key::ArrowLeft, "left arrow"),
                (Key::ArrowUp, "up arrow"),
                (Key::ArrowDown, "down arrow"),
                (Key::D, "d"),
                (Key::A, "a"),
                (Key::W, "w"),
                (Key::S, "s"),
                (Key::Space, "space"),
                (Key::E, "e"),
                (Key::Q, "q"),
                (Key::C, "c"),
            ];
            for (k, name) in keys {
                self.engine.input.set_key(name, i.key_down(*k));
            }
            if let Some(pos) = i.pointer.hover_pos() {
                let c = stage_rect.center();
                let inv = 1.0 / (self.engine.camera.scale * base_scale).max(0.0001);
                self.engine.input.mouse_x = (pos.x - c.x) * inv + self.engine.camera.x;
                self.engine.input.mouse_y = -(pos.y - c.y) * inv + self.engine.camera.y;
            }
            self.engine.input.mouse_down = i.pointer.primary_down();
        });
    }

    fn world_to_screen(&self, wx: f32, wy: f32, center: Pos2, base_scale: f32) -> Pos2 {
        let cam = &self.engine.camera;
        let dx = wx - cam.x;
        let dy = wy - cam.y;
        let rad = (-cam.dir).to_radians();
        let rx = dx * rad.cos() - dy * rad.sin();
        let ry = dx * rad.sin() + dy * rad.cos();
        Pos2::new(
            center.x + rx * cam.scale * base_scale,
            center.y - ry * cam.scale * base_scale,
        )
    }

    fn draw_tilemap(&self, painter: &egui::Painter, center: Pos2, base_scale: f32) {
        let Some(map) = self.engine.tilemaps.get(self.engine.active_tilemap) else {
            return;
        };
        let ts = map.tile_size * self.engine.camera.scale * base_scale;
        for layer in &map.layers {
            if !layer.visible {
                continue;
            }
            for r in 0..map.rows {
                for c in 0..map.cols {
                    let tid = layer.data.get(r * map.cols + c).copied().unwrap_or(0);
                    if tid == 0 {
                        continue;
                    }
                    let col = map
                        .palette_entry(tid)
                        .and_then(|p| p.color.as_deref())
                        .and_then(parse_hex_color)
                        .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a))
                        .unwrap_or(Color32::from_rgb(92, 141, 118));
                    let (wx, wy) = physics::tile_to_world(c as isize, r as isize, map);
                    let pos = self.world_to_screen(wx, wy, center, base_scale);
                    painter.rect_filled(Rect::from_center_size(pos, Vec2::splat(ts + 0.5)), 0.0, col);
                }
            }
        }
    }

    fn draw_sprite(&self, painter: &egui::Painter, si: usize, center: Pos2, base_scale: f32) {
        let sp = &self.engine.sprites[si];
        let def = &self.engine.project.objects[si];
        if !sp.visible {
            return;
        }
        let Some(tex) = self.textures.get(&(si, sp.current_costume)) else {
            return;
        };
        let Some(cref) = def.costumes.get(sp.current_costume) else {
            return;
        };
        let tsz = tex.size_vec2();
        let world_w = if cref.data_format == "svg" && cref.rotation_center_x > 1.0 {
            (cref.rotation_center_x * 2.0).max(16.0)
        } else {
            tsz.x / cref.bitmap_resolution.max(1.0)
        };
        let world_h = world_w * if tsz.x > 0.0 { tsz.y / tsz.x } else { 1.0 };
        let scale = (sp.size / 100.0) * self.engine.camera.scale * base_scale;
        let (dw, dh) = (world_w * scale, world_h * scale);
        let px_off = if cref.rotation_center_x > 0.0 {
            (cref.rotation_center_x / world_w.max(1.0)) * dw
        } else {
            dw * 0.5
        };
        let py_off = if cref.rotation_center_y > 0.0 {
            (cref.rotation_center_y / world_h.max(1.0)) * dh
        } else {
            dh * 0.5
        };

        let pos = self.world_to_screen(sp.x, sp.y, center, base_scale);
        let rot = if sp.rotation_style == "don't rotate" {
            0.0
        } else {
            sp.direction - 90.0
        };
        let rad = (rot + self.engine.camera.dir).to_radians();
        let (cos, sin) = (rad.cos(), rad.sin());
        let mut mesh = Mesh::with_texture(tex.id());
        for (lx, ly, u, v) in [
            (-px_off, -py_off, 0.0, 0.0),
            (dw - px_off, -py_off, 1.0, 0.0),
            (dw - px_off, dh - py_off, 1.0, 1.0),
            (-px_off, dh - py_off, 0.0, 1.0),
        ] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(pos.x + lx * cos - ly * sin, pos.y + lx * sin + ly * cos),
                uv: Pos2::new(u, v),
                color: Color32::WHITE,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
    }

    fn draw_hitbox(&self, painter: &egui::Painter, si: usize, center: Pos2, base_scale: f32) {
        let sp = &self.engine.sprites[si];
        if sp.is_stage || !sp.visible || (!sp.hitbox.debug_visible && !self.show_all_hitboxes) {
            return;
        }
        let Some(hw) = physics::get_hitbox_world(sp.x, sp.y, sp.size, &sp.hitbox) else {
            return;
        };
        let fill = Color32::from_rgba_unmultiplied(235, 70, 70, 76);
        let stroke = Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(235, 70, 70, 225));
        let pos = self.world_to_screen(hw.cx, hw.cy, center, base_scale);
        let sc = self.engine.camera.scale * base_scale;
        match hw.shape {
            HitboxShape::Circle => {
                painter.circle(pos, hw.radius * sc, fill, stroke);
            }
            HitboxShape::Capsule => {
                let sz = Vec2::new(hw.hw * 2.0 * sc, hw.hh * 2.0 * sc);
                painter.rect(Rect::from_center_size(pos, sz), sz.x.min(sz.y) * 0.5, fill, stroke);
            }
            _ => {
                let sz = Vec2::new(hw.hw * 2.0 * sc, hw.hh * 2.0 * sc);
                painter.rect(Rect::from_center_size(pos, sz), 0.0, fill, stroke);
            }
        }
    }
}
