use eframe::egui::{
    self, Color32, ColorImage, Mesh, Pos2, Rect, RichText, Shape, Stroke, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use rusti_player::costume::{load_costume_image, parse_hex_color};
use rusti_player::costume_metrics::costume_world_metrics;
use rusti_player::draw_2d::{build_draw_order, DrawItem};
use rusti_player::physics::{self, HitboxShape};
use rusti_player::renderer_primitives::{push_draw_command_glow, PrimitiveGlCache, StageCameraView};
use rusti_player::renderer_shaders::{self, RawSpriteImage, SpriteGlCache};
use rusti_player::vm_visuals::compute_sprite_quad;
use rusti_player::{RustiEngine, RustiProject};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub struct StageViewport {
    pub engine: RustiEngine,
    pub playing: bool,
    pub show_all_hitboxes: bool,
    textures: HashMap<(usize, usize), TextureHandle>,
    raw_images: HashMap<(usize, usize), Arc<RawSpriteImage>>,
    gl_cache: Arc<Mutex<SpriteGlCache>>,
    prim_cache: Arc<Mutex<PrimitiveGlCache>>,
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
            raw_images: HashMap::new(),
            gl_cache: SpriteGlCache::new_shared(),
            prim_cache: PrimitiveGlCache::new_shared(),
            textures_loaded: false,
            last_tick: Instant::now(),
        }
    }

    pub fn reload_project(&mut self, project: RustiProject) {
        self.playing = false;
        self.engine = RustiEngine::from_project(project);
        self.textures.clear();
        self.raw_images.clear();
        SpriteGlCache::request_clear(&self.gl_cache);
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

    pub fn ensure_textures(&mut self, ctx: &egui::Context) {
        if self.textures_loaded {
            return;
        }
        self.textures_loaded = true;
        let opts = if self.engine.smooth_textures { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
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
                    opts,
                );
                self.textures.insert((si, ci), tex);
                self.raw_images.insert((si, ci), Arc::new(RawSpriteImage { width: img.width, height: img.height, rgba: img.rgba }));
            }
        }
    }

    pub fn first_costume_texture(&self, si: usize) -> Option<&TextureHandle> {
        self.textures.get(&(si, 0))
    }

    pub fn costume_texture(&self, si: usize, ci: usize) -> Option<&TextureHandle> {
        self.textures.get(&(si, ci))
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.ensure_textures(&ctx);

        let avail_w = ui.available_width().max(260.0);
        let max_h = (ui.available_height() * 0.50).clamp(220.0, 340.0);
        let sw = self.engine.stage_w.max(1.0);
        let sh = self.engine.stage_h.max(1.0);
        let aspect = sw / sh;
        let (final_w, view_h) = if avail_w / max_h > aspect {
            (max_h * aspect, max_h)
        } else {
            (avail_w, avail_w / aspect)
        };
        let box_h = view_h.max(if aspect < 1.0 { max_h } else { view_h });
        let base_scale = final_w / sw;

        let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, box_h), egui::Sense::click());
        let stage_rect = Rect::from_center_size(outer_rect.center(), Vec2::new(final_w, view_h));
        let center = stage_rect.center();

        if self.playing {
            let now = Instant::now();
            let raw_dt = now.duration_since(self.last_tick).as_secs_f32();
            self.last_tick = now;
            self.sync_input(&ctx, stage_rect, base_scale);
            self.engine.step(raw_dt);
            ctx.request_repaint();
        }

        let outer_painter = ui.painter_at(outer_rect);
        outer_painter.rect_filled(outer_rect, 6.0, Color32::from_rgb(10, 14, 12));

        let painter = ui.painter_at(stage_rect);
        painter.rect_filled(stage_rect, 4.0, Color32::from_rgb(31, 41, 37));

        self.draw_tilemap(&painter, center, base_scale);

        let mut order: Vec<usize> = (0..self.engine.sprites.len()).collect();
        order.sort_by_key(|&i| (self.engine.sprites[i].layer_order, self.engine.sprites[i].instance_id));
        let view = StageCameraView {
            cam_x: self.engine.camera.x, cam_y: self.engine.camera.y,
            cam_dir_deg: self.engine.camera.dir, cam_scale: self.engine.camera.scale,
            center_x: center.x, center_y: center.y, base_scale,
        };
        let draw_cmds = self.engine.draw_queue.commands();
        let items = build_draw_order(
            order.iter().map(|&si| (si, self.engine.sprites[si].layer_order, self.engine.sprites[si].instance_id)),
            draw_cmds,
        );
        for item in items {
            match item {
                DrawItem::Sprite { index } => {
                    if !self.engine.sprites[index].is_stage {
                        self.draw_sprite(&painter, index, stage_rect, center, base_scale);
                    }
                }
                DrawItem::Primitive { index } => {
                    push_draw_command_glow(&painter, stage_rect, Arc::clone(&self.prim_cache), &draw_cmds[index], view);
                }
            }
        }
        self.draw_tilemap_hitboxes(&painter, center, base_scale);
        for &si in &order {
            self.draw_hitbox(&painter, si, center, base_scale);
        }

        painter.rect_stroke(
            stage_rect,
            4.0,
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
                    "{} · {:.0}×{:.0} · {} FPS · Cam ({:.0}, {:.0})",
                    if self.playing { "En vivo" } else { "Vista previa" },
                    self.engine.stage_w,
                    self.engine.stage_h,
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
            rusti_blocks::key_picker::sync_egui_keys(i, &mut self.engine.input);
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

    fn draw_tilemap_hitboxes(&self, painter: &egui::Painter, center: Pos2, base_scale: f32) {
        if !self.show_all_hitboxes { return; }
        let Some(map) = self.engine.tilemaps.get(self.engine.active_tilemap) else { return };
        let ts = map.tile_size * self.engine.camera.scale * base_scale;
        let fill = Color32::from_rgba_unmultiplied(92, 210, 170, 32);
        let stroke = Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(118, 240, 198, 185));
        for r in 0..map.rows {
            for c in 0..map.cols {
                if physics::is_tile_cell_solid(map, c as isize, r as isize) {
                    let (wx, wy) = physics::tile_to_world(c as isize, r as isize, map);
                    let pos = self.world_to_screen(wx, wy, center, base_scale);
                    let rect = Rect::from_center_size(pos, Vec2::splat(ts));
                    painter.rect_filled(rect, 0.0, fill);
                    painter.rect_stroke(rect, 0.0, stroke);
                }
            }
        }
    }

    fn draw_sprite(&self, painter: &egui::Painter, si: usize, stage_rect: Rect, center: Pos2, base_scale: f32) {
        let sp = &self.engine.sprites[si];
        let tpl_idx = self.engine.pool.items.get(&sp.instance_id).map(|i| i.template_idx).unwrap_or(si);
        let def = &self.engine.project.objects[tpl_idx];
        if !sp.visible || sp.alpha <= 0.001 { return; }
        let key = (tpl_idx, sp.current_costume);
        let (Some(raw), Some(cref)) = (self.raw_images.get(&key), def.costumes.get(sp.current_costume)) else { return };
        let (world_w, world_h, px, py) = costume_world_metrics(cref, Some((raw.width as f32, raw.height as f32)));
        let pos = self.world_to_screen(sp.x, sp.y, center, base_scale);
        let rot = if sp.rotation_style == "don't rotate" || sp.rotation_style == "left-right" { 0.0 } else { sp.direction - 90.0 };
        let flip_x_lr = sp.rotation_style == "left-right" && sp.direction < 0.0;
        let rad = (rot + self.engine.camera.dir).to_radians();
        let quad = compute_sprite_quad(
            world_w, world_h, px, py, sp.size, sp.scale_x, sp.scale_y, flip_x_lr,
            pos.x, pos.y, rad, self.engine.camera.scale, base_scale,
        );
        renderer_shaders::push_sprite_draw_glow(
            painter, stage_rect, Arc::clone(&self.gl_cache), key, Arc::clone(raw),
            self.textures.get(&key).map(TextureHandle::id), quad,
            sp.tint, sp.flash_color, sp.flash_amount, sp.alpha,
            sp.blend_mode, self.engine.smooth_textures,
        );
    }

    fn draw_hitbox(&self, painter: &egui::Painter, si: usize, center: Pos2, base_scale: f32) {
        let sp = &self.engine.sprites[si];
        if sp.is_stage || !sp.visible { return; }
        let inst = self.engine.pool.items.get(&sp.instance_id);
        let (primary_en, extras): (bool, &[rusti_player::NamedHitbox]) = match inst {
            Some(i) => (i.hitbox_enabled, &i.hitboxes),
            None => (true, &[]),
        };
        let show_primary = sp.hitbox.debug_visible || self.show_all_hitboxes;
        let active = physics::active_hitboxes_world(
            sp.x, sp.y, sp.size, &sp.hitbox, primary_en && show_primary, extras,
        );
        for (name, is_primary, is_trigger, hw) in active {
            if !is_primary && !self.show_all_hitboxes && !extras.iter().any(|h| h.name == name && h.config.debug_visible) {
                continue;
            }
            let outline = physics::hitbox_world_outline(hw);
            if outline.len() < 3 { continue; }
            let center_scr = self.world_to_screen(hw.cx, hw.cy, center, base_scale);
            let pts: Vec<Pos2> = outline.into_iter().map(|(wx, wy)| self.world_to_screen(wx, wy, center, base_scale)).collect();
            let (fill, stroke_col) = if is_primary {
                (Color32::from_rgba_unmultiplied(235, 65, 65, 82), if hw.shape == HitboxShape::PixelPerfect { Color32::from_rgba_unmultiplied(255, 200, 92, 240) } else { Color32::from_rgba_unmultiplied(255, 98, 98, 240) })
            } else if is_trigger {
                (Color32::from_rgba_unmultiplied(245, 170, 50, 72), Color32::from_rgba_unmultiplied(255, 198, 86, 240))
            } else {
                (Color32::from_rgba_unmultiplied(70, 205, 225, 72), Color32::from_rgba_unmultiplied(104, 232, 248, 240))
            };
            let mut mesh = Mesh::default();
            mesh.colored_vertex(center_scr, fill);
            for &p in &pts { mesh.colored_vertex(p, fill); }
            let n = pts.len() as u32;
            for i in 0..n { mesh.add_triangle(0, 1 + i, 1 + ((i + 1) % n)); }
            painter.add(Shape::mesh(mesh));
            painter.add(Shape::closed_line(pts, Stroke::new(1.6_f32, stroke_col)));
        }
    }
}
