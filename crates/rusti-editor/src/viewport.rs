use eframe::egui::{
    self, Color32, ColorImage, Mesh, Pos2, Rect, RichText, Shape, Stroke, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use rusti_player::costume::{load_costume_image, parse_hex_color};
use rusti_player::draw_gui::gl_draw::SceneRenderAssets;
use rusti_player::perf_stats::PerfStats;
use rusti_player::physics::{self, HitboxShape};
use rusti_player::renderer_batch::SceneBatchScratch;
use rusti_player::renderer_batch_gl::render_scene_batched;
use rusti_player::renderer_primitives::StageCameraView;
use rusti_player::renderer_shaders::{RawSpriteImage, SpriteGlCache};
use rusti_player::renderer_surfaces::SurfaceGlCache;
use rusti_player::renderer_text::TextGlCache;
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
    surf_cache: Arc<Mutex<SurfaceGlCache>>,
    text_cache: Arc<Mutex<TextGlCache>>,
    batch_scratch: SceneBatchScratch,
    textures_loaded: bool,
    perf: PerfStats,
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
            surf_cache: SurfaceGlCache::new_shared(),
            text_cache: TextGlCache::new_shared(),
            batch_scratch: SceneBatchScratch::new(),
            textures_loaded: false,
            perf: PerfStats::new(),
            last_tick: Instant::now(),
        }
    }

    pub fn reload_project(&mut self, project: RustiProject) {
        self.playing = false;
        self.engine = RustiEngine::from_project(project);
        self.textures.clear();
        self.raw_images.clear();
        SpriteGlCache::request_clear(&self.gl_cache);
        SurfaceGlCache::request_clear(&self.surf_cache);
        TextGlCache::request_clear(&self.text_cache);
        self.textures_loaded = false;
        self.perf.reset();
    }

    pub fn start(&mut self) {
        self.engine.reset();
        self.engine.start_green_flag();
        self.playing = true;
        self.perf.reset();
        self.last_tick = Instant::now();
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.engine.reset();
        self.perf.reset();
    }

    pub fn ensure_textures(&mut self, ctx: &egui::Context) {
        if self.textures_loaded {
            let missing: Vec<((usize, usize), usize, usize)> = self
                .raw_images
                .iter()
                .filter(|((si, ci), _)| {
                    !self
                        .engine
                        .costume_metrics
                        .get(*si)
                        .and_then(|v| v.get(*ci))
                        .is_some_and(|m| m.has_texture)
                })
                .map(|(k, img)| (*k, img.width, img.height))
                .collect();
            for ((si, ci), w, h) in missing {
                self.engine.set_costume_texture_metrics(si, ci, w, h);
            }
            return;
        }
        self.textures_loaded = true;
        let opts = if self.engine.smooth_textures { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
        let mut metric_updates = Vec::new();
        for (si, def) in self.engine.project.objects.iter().enumerate() {
            for (ci, c) in def.costumes.iter().enumerate() {
                if def.is_stage && !c.full_path.is_file() {
                    continue;
                }
                let img = load_costume_image(&c.full_path, &c.data_format);
                metric_updates.push((si, ci, img.width, img.height));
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
        for (si, ci, w, h) in metric_updates { self.engine.set_costume_texture_metrics(si, ci, w, h); }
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

        let (raw_dt, vm_ms) = if self.playing {
            let now = Instant::now();
            let dt = now.duration_since(self.last_tick).as_secs_f32();
            self.last_tick = now;
            self.sync_input(&ctx, stage_rect, base_scale);
            let t0 = Instant::now();
            self.engine.step(dt);
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            ctx.request_repaint();
            (dt, ms)
        } else {
            (0.0, 0.0)
        };

        let render_t0 = Instant::now();
        let outer_painter = ui.painter_at(outer_rect);
        outer_painter.rect_filled(outer_rect, 6.0, Color32::from_rgb(10, 14, 12));

        let painter = ui.painter_at(stage_rect);
        painter.rect_filled(stage_rect, 4.0, Color32::from_rgb(31, 41, 37));

        self.draw_tilemap(&painter, center, base_scale);

        let cam = &self.engine.camera;
        let view = StageCameraView {
            cam_x: cam.x, cam_y: cam.y, cam_dir_deg: cam.dir, cam_scale: cam.scale,
            center_x: center.x, center_y: center.y, base_scale,
        };
        let gui_view = StageCameraView::neutral_gui(center.x, center.y, base_scale);
        let assets = SceneRenderAssets {
            project: &self.engine.project, costume_metrics: &self.engine.costume_metrics,
            textures: &self.textures, raw_images: &self.raw_images,
            gl_cache: &self.gl_cache, surf_cache: &self.surf_cache, text_cache: &self.text_cache, smooth_textures: self.engine.smooth_textures,
        };
        let batch_stats = render_scene_batched(
            &painter, stage_rect, &mut self.engine.surfaces, &self.engine.pool.items, &mut self.batch_scratch,
            self.engine.draw_queue.commands(), self.engine.gui_draw_queue.commands(),
            view, gui_view, &assets,
        );
        self.draw_tilemap_hitboxes(&painter, center, base_scale);
        if self.show_all_hitboxes || self.engine.sprites.iter().any(|s| s.hitbox.debug_visible) || self.engine.pool.items.values().any(|i| !i.hitboxes.is_empty()) {
            let mut s_order: Vec<usize> = (0..self.engine.sprites.len()).collect();
            s_order.sort_by_key(|&i| (self.engine.sprites[i].layer_order, self.engine.sprites[i].instance_id));
            for &si in &s_order {
                self.draw_hitbox(&painter, si, center, base_scale);
            }
        }
        painter.rect_stroke(stage_rect, 4.0, Stroke::new(1.5_f32, Color32::from_rgb(56, 74, 65)));
        let render_ms = if self.playing { render_t0.elapsed().as_secs_f32() * 1000.0 } else { 0.0 };
        self.perf.set_frame(raw_dt, vm_ms, render_ms, self.engine.pool.items.len(), batch_stats.draw_calls, batch_stats.triangles);

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} · {:.0}×{:.0} · {} · Cam ({:.0}, {:.0})",
                    if self.playing { "En vivo" } else { "Vista previa" },
                    self.engine.stage_w,
                    self.engine.stage_h,
                    self.perf.format_viewport_summary(self.playing),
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
