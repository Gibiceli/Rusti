use crate::costume::parse_hex_color;
use crate::draw_gui::gl_draw::SceneRenderAssets;
use crate::svg_dynamic::{gui_sync::{sync_costumes_with_dynamic_svg, tick_dynamic_svgs}, DynamicSvgCache};
use crate::instances::Instance;
use crate::perf_stats::{pace_frame_deadline, PerfStats};
use crate::physics::{self, HitboxShape};
use crate::player_hud::{show_bottom_hud, show_top_hud, sync_keyboard_and_mouse, HudAction};
use crate::renderer_batch::SceneBatchScratch;
use crate::renderer_batch_gl::render_scene_batched_scaled;
use crate::renderer_primitives::StageCameraView;
use crate::renderer_scale_gl::StageScaleGlCache;
use crate::renderer_shaders::{RawSpriteImage, SpriteGlCache};
use crate::renderer_surfaces::SurfaceGlCache;
use crate::renderer_text::TextGlCache;
use crate::vm::RustiEngine;
use eframe::egui::{self, Color32, Key, Mesh, Pos2, Rect, Shape, Stroke, TextureHandle, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpsCap {
    Fixed(u32),
    Unlimited,
}

pub struct RustiPlayerApp {
    pub engine: RustiEngine,
    textures: HashMap<(usize, usize), TextureHandle>,
    raw_images: HashMap<(usize, usize), Arc<RawSpriteImage>>,
    gl_cache: Arc<Mutex<SpriteGlCache>>,
    surf_cache: Arc<Mutex<SurfaceGlCache>>,
    text_cache: Arc<Mutex<TextGlCache>>,
    room_bg_cache: Arc<Mutex<crate::room_bg_gl::RoomBgGlCache>>,
    scale_cache: Arc<Mutex<StageScaleGlCache>>,
    svg_cache: DynamicSvgCache,
    batch_scratch: SceneBatchScratch,
    textures_loaded: bool,
    pub show_all_hitboxes: bool,
    pub show_hud: bool,
    pub show_perf: bool,
    pub perf: PerfStats,
    pub maximize_on_start: bool,
    pub vsync: bool,
    startup_frames: u8,
    fps_cap: FpsCap,
    last_frame: Instant,
    next_deadline: Instant,
}

impl RustiPlayerApp {
    pub fn new(mut engine: RustiEngine, initial_fps: Option<u32>, show_all_hitboxes: bool) -> Self {
        let fps_cap = match initial_fps {
            Some(0) => { engine.target_fps = 0; FpsCap::Unlimited }
            Some(f) => { let c = f.clamp(10, 240); engine.target_fps = c; FpsCap::Fixed(c) }
            None if engine.target_fps == 0 => FpsCap::Unlimited,
            None => FpsCap::Fixed(engine.target_fps.clamp(10, 240)),
        };
        let vsync = engine.project.settings.vsync;
        engine.start_green_flag();
        let now = Instant::now();
        let next_deadline = match fps_cap {
            FpsCap::Fixed(f) => now + Duration::from_secs_f64(1.0 / (f as f64)),
            FpsCap::Unlimited => now,
        };
        Self { engine, textures: HashMap::new(), raw_images: HashMap::new(), gl_cache: SpriteGlCache::new_shared(), surf_cache: SurfaceGlCache::new_shared(), text_cache: TextGlCache::new_shared(), room_bg_cache: crate::room_bg_gl::RoomBgGlCache::new_shared(), scale_cache: StageScaleGlCache::new_shared(), svg_cache: DynamicSvgCache::new(), batch_scratch: SceneBatchScratch::new(), textures_loaded: false, show_all_hitboxes, show_hud: true, show_perf: false, perf: PerfStats::new(), maximize_on_start: false, vsync, startup_frames: 0, fps_cap, last_frame: now, next_deadline }
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        sync_costumes_with_dynamic_svg(ctx, &mut self.engine, &mut self.textures, &mut self.raw_images, &mut self.svg_cache, &mut self.textures_loaded, "rusti");
    }

    fn sync_input(&mut self, ctx: &egui::Context, stage_rect: Rect, base_scale: f32) {
        let hover = ctx.input(|i| i.pointer.hover_pos());
        let mw = hover.map(|p| self.screen_to_world(p, stage_rect.center(), base_scale));
        sync_keyboard_and_mouse(ctx, &mut self.engine, mw);
    }

    pub fn world_to_screen(&self, wx: f32, wy: f32, stage_center: Pos2, base_scale: f32) -> Pos2 {
        let cam = &self.engine.camera;
        let (dx, dy) = (wx - cam.x, wy - cam.y);
        let rad = (-cam.dir).to_radians();
        let rx = dx * rad.cos() - dy * rad.sin();
        let ry = dx * rad.sin() + dy * rad.cos();
        Pos2::new(
            stage_center.x + rx * cam.scale * base_scale,
            stage_center.y - ry * cam.scale * base_scale,
        )
    }

    fn screen_to_world(&self, sp: Pos2, stage_center: Pos2, base_scale: f32) -> (f32, f32) {
        let cam = &self.engine.camera;
        let inv = 1.0 / (cam.scale * base_scale).max(0.0001);
        let (rx, ry) = ((sp.x - stage_center.x) * inv, -(sp.y - stage_center.y) * inv);
        let rad = cam.dir.to_radians();
        (rx * rad.cos() - ry * rad.sin() + cam.x, rx * rad.sin() + ry * rad.cos() + cam.y)
    }

    fn draw_rotated_quad(
        &self,
        painter: &egui::Painter,
        center: Pos2,
        w: f32,
        h: f32,
        angle_rad: f32,
        fill: Color32,
        stroke: Option<Stroke>,
    ) {
        let (hw, hh, cos, sin) = (w * 0.5, h * 0.5, angle_rad.cos(), angle_rad.sin());
        let rot = |lx: f32, ly: f32| Pos2::new(center.x + lx * cos - ly * sin, center.y + lx * sin + ly * cos);
        let pts = vec![rot(-hw, -hh), rot(hw, -hh), rot(hw, hh), rot(-hw, hh)];
        painter.add(Shape::convex_polygon(pts, fill, stroke.unwrap_or(Stroke::NONE)));
    }

    fn draw_tilemap(&self, painter: &egui::Painter, stage_center: Pos2, base_scale: f32) {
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

    fn draw_tilemap_hitboxes(&self, painter: &egui::Painter, stage_center: Pos2, base_scale: f32) {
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

    fn draw_hitbox_overlay(&self, painter: &egui::Painter, sp: &Instance, stage_center: Pos2, base_scale: f32) -> bool {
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

    fn apply_hud_action(&mut self, action: HudAction) {
        match action {
            HudAction::ToggleHitboxes => self.show_all_hitboxes = !self.show_all_hitboxes,
            HudAction::Restart => { crate::room_bg_gl::RoomBgGlCache::request_clear(&self.room_bg_cache); self.engine.reset(); self.engine.start_green_flag(); }
            HudAction::SetFps(cap) => {
                self.fps_cap = cap;
                if let FpsCap::Fixed(f) = cap {
                    self.engine.target_fps = f;
                    self.next_deadline = Instant::now() + Duration::from_secs_f64(1.0 / (f as f64));
                }
            }
        }
    }
    pub fn render_frame(&mut self, ctx: &egui::Context) {
        if self.startup_frames < 4 {
            if self.startup_frames == 3 {
                if self.engine.fullscreen_runtime {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                } else if self.maximize_on_start {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            } else if self.maximize_on_start || self.engine.fullscreen_runtime {
                ctx.request_repaint();
            }
            self.startup_frames += 1;
        }
        if let Some(fps) = self.engine.pending_fps_cap.take() {
            let cap = if fps == 0 { FpsCap::Unlimited } else { FpsCap::Fixed(fps.clamp(10, 240)) };
            self.apply_hud_action(HudAction::SetFps(cap));
        }
        if let Some(fs) = self.engine.pending_fullscreen.take() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(fs));
        }
        if let Some(v) = self.engine.pending_vsync.take() {
            self.vsync = v;
        }
        if let Some(p) = self.engine.pending_perf_hud.take() {
            self.show_perf = p;
        }
        self.ensure_textures(ctx);
        // Upload at most 1 pre-decoded costume image per frame (avoids frame hitches on big rooms).
        if let Some((key, img)) = self.engine.loading_screen.take_one_preloaded_costume() {
            if img.width > 0 && img.height > 0 {
                let sp_smooth = crate::vm_visuals::effective_sprite_smooth(&self.engine.project, key.0, self.engine.smooth_textures_runtime);
                let opts = if sp_smooth { egui::TextureOptions::LINEAR } else { egui::TextureOptions::NEAREST };
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
                let handle = ctx.load_texture(format!("rusti_preload_{}_{}", key.0, key.1), ci, opts);
                self.engine.set_costume_texture_metrics(key.0, key.1, img.width, img.height);
                self.raw_images.insert(key, Arc::new(RawSpriteImage { width: img.width, height: img.height, rgba: img.rgba }));
                self.textures.insert(key, handle);
            }
        }

        let mut pending = None;
        let mut toggle_perf = false;
        ctx.input(|i| {
            if i.key_pressed(Key::Escape) { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
            if !i.modifiers.ctrl && !i.modifiers.command {
                if i.key_pressed(Key::F3) { toggle_perf = true; }
                else if i.key_pressed(Key::H) { pending = Some(HudAction::ToggleHitboxes); }
                else if i.key_pressed(Key::R) { pending = Some(HudAction::Restart); }
                else if i.key_pressed(Key::Num1) { pending = Some(HudAction::SetFps(FpsCap::Fixed(30))); }
                else if i.key_pressed(Key::Num2) { pending = Some(HudAction::SetFps(FpsCap::Fixed(60))); }
                else if i.key_pressed(Key::Num3) { pending = Some(HudAction::SetFps(FpsCap::Fixed(120))); }
                else if i.key_pressed(Key::Num4) { pending = Some(HudAction::SetFps(FpsCap::Unlimited)); }
            }
        });
        if toggle_perf { self.show_perf = !self.show_perf; }
        if let Some(act) = pending { self.apply_hud_action(act); }
        let now = Instant::now();
        let raw_dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        if self.show_hud {
            if let Some(act) = show_top_hud(ctx, &self.engine, self.show_all_hitboxes, self.fps_cap) { self.apply_hud_action(act); }
            show_bottom_hud(ctx, &self.engine);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::BLACK))
            .show(ctx, |ui| {
                let avail = ui.available_size();
                let aspect = self.engine.stage_w / self.engine.stage_h.max(1.0);
                let margin = if self.show_hud { 12.0 } else { 0.0 };
                let (aw, ah) = ((avail.x - margin).max(160.0), (avail.y - margin).max(120.0));
                let (view_w, view_h) = if aw / ah > aspect { (ah * aspect, ah) } else { (aw, aw / aspect) };
                let base_scale = view_w / self.engine.stage_w.max(1.0);
                let stage_rect = Rect::from_center_size(ui.max_rect().center(), Vec2::new(view_w, view_h));
                let stage_center = stage_rect.center();

                self.sync_input(ctx, stage_rect, base_scale);
                let vm_t0 = Instant::now();
                self.engine.step(raw_dt);
                let vm_ms = vm_t0.elapsed().as_secs_f32() * 1000.0;
                let cam_scale = self.engine.camera.scale;
                tick_dynamic_svgs(ctx, &mut self.engine, &mut self.textures, &mut self.raw_images, &self.gl_cache, &mut self.svg_cache, cam_scale, base_scale, "rusti", None);

                let render_t0 = Instant::now();
                let painter = ui.painter_at(stage_rect);
                let rounding = if self.show_hud { 6.0 } else { 0.0 };
                painter.rect_filled(stage_rect, rounding, Color32::from_rgb(31, 41, 37));

                let (rw, rh) = if self.engine.active_room().is_some() { (self.engine.room_width(), self.engine.room_height()) } else { (self.engine.stage_w, self.engine.stage_h) };
                let (hw, hh) = (rw * 0.5, rh * 0.5);
                let tl = self.world_to_screen(-hw, hh, stage_center, base_scale);
                let br = self.world_to_screen(hw, -hh, stage_center, base_scale);
                let room_bg = self.engine.active_room().and_then(|r| r.background_color)
                    .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a))
                    .unwrap_or(Color32::from_rgb(38, 50, 45));
                if self.engine.active_room().is_some() { painter.rect_filled(stage_rect, rounding, room_bg); }
                self.draw_rotated_quad(
                    &painter,
                    Pos2::new((tl.x + br.x) * 0.5, (tl.y + br.y) * 0.5),
                    rw * self.engine.camera.scale * base_scale,
                    rh * self.engine.camera.scale * base_scale,
                    self.engine.camera.dir.to_radians(),
                    room_bg,
                    Some(Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(92, 141, 118, 120))),
                );

                if self.engine.active_room().is_none() { self.draw_tilemap(&painter, stage_center, base_scale); }

                let cam = &self.engine.camera;
                let view = StageCameraView {
                    cam_x: cam.x, cam_y: cam.y, cam_dir_deg: cam.dir, cam_scale: cam.scale,
                    center_x: stage_center.x, center_y: stage_center.y, base_scale,
                };
                let gui_view = StageCameraView::neutral_gui(stage_center.x, stage_center.y, base_scale);
                let assets = SceneRenderAssets {
                    project: &self.engine.project, costume_metrics: &self.engine.costume_metrics,
                    textures: &self.textures, raw_images: &self.raw_images,
                    gl_cache: &self.gl_cache, surf_cache: &self.surf_cache, text_cache: &self.text_cache, smooth_textures: self.engine.smooth_textures_runtime,
                };
                let scale_opt = Some((&self.scale_cache, self.engine.render_scale, self.engine.antialiasing_strength));
                let batch_stats = if let Some(room) = self.engine.room_state.active_room_idx.and_then(|i| self.engine.project.rooms.get(i)) {
                    let vp_sz = (self.engine.stage_w, self.engine.stage_h);
                    let rm_sz = (self.engine.room_width(), self.engine.room_height());
                    crate::renderer_room_gl::render_room_scene_batched_scaled(
                        &painter, stage_rect, room, vp_sz, rm_sz, &self.engine.templates, &self.engine.tilemaps,
                        &mut self.engine.surfaces, &self.engine.pool.items, &mut self.batch_scratch,
                        self.engine.draw_queue.commands(), self.engine.gui_draw_queue.commands(),
                        view, gui_view, &assets, &self.room_bg_cache, scale_opt,
                    )
                } else {
                    render_scene_batched_scaled(
                        &painter, stage_rect, &mut self.engine.surfaces, &self.engine.pool.items, &mut self.batch_scratch,
                        self.engine.draw_queue.commands(), self.engine.gui_draw_queue.commands(),
                        view, gui_view, &assets, scale_opt,
                    )
                };
                self.draw_tilemap_hitboxes(&painter, stage_center, base_scale);
                if self.show_all_hitboxes || self.engine.pool.items.values().any(|s| s.hitbox.debug_visible || !s.hitboxes.is_empty()) {
                    let order = self.engine.pool.render_order_ids();
                    for &id in &order {
                        self.draw_hitbox_overlay(&painter, &self.engine.pool.items[&id], stage_center, base_scale);
                    }
                }
                if self.engine.loading_screen.overlay_active {
                    draw_loading_screen_overlay(&painter, stage_rect, &self.engine.loading_screen);
                }
                if self.show_hud {
                    painter.rect_stroke(stage_rect, rounding, Stroke::new(2.0_f32, Color32::from_rgb(56, 74, 65)));
                }
                let render_ms = render_t0.elapsed().as_secs_f32() * 1000.0;
                self.perf.set_frame(raw_dt, vm_ms, render_ms, self.engine.pool.items.len(), batch_stats.draw_calls, batch_stats.triangles);
            });
        if self.show_perf { self.perf.show_overlay(ctx); }

        if let FpsCap::Fixed(fps) = self.fps_cap {
            if !self.vsync || fps < 60 {
                pace_frame_deadline(&mut self.next_deadline, fps);
            }
        }
        ctx.request_repaint();
    }
}

impl eframe::App for RustiPlayerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render_frame(ctx);
    }
}

fn draw_loading_screen_overlay(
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
