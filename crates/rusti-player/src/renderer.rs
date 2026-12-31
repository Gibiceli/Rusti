use crate::draw_gui::gl_draw::SceneRenderAssets;
use crate::svg_dynamic::{gui_sync::{sync_costumes_with_dynamic_svg, tick_dynamic_svgs}, DynamicSvgCache};
use crate::perf_stats::{pace_frame_deadline, PerfStats};
use crate::player_hud::{show_debug_hud, sync_keyboard_and_mouse, HudAction};
use crate::renderer_batch::SceneBatchScratch;
use crate::renderer_batch_gl::render_scene_batched_scaled;
use crate::renderer_overlays::draw_loading_screen_overlay;
use crate::renderer_primitives::StageCameraView;
use crate::renderer_scale_gl::StageScaleGlCache;
use crate::renderer_shaders::{RawSpriteImage, SpriteGlCache};
use crate::renderer_surfaces::SurfaceGlCache;
use crate::renderer_text::TextGlCache;
use crate::vm::RustiEngine;
use eframe::egui::{self, Color32, Key, Pos2, Rect, Shape, Stroke, TextureHandle, Vec2};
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
    pub show_perf: bool,
    pub debug_controls_open: bool,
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
        engine.vsync_enabled = vsync;
        engine.show_hitboxes_runtime = show_all_hitboxes;
        engine.start_green_flag();
        let show_perf = engine.perf_hud_visible;
        let show_all_hitboxes = engine.show_hitboxes_runtime;
        let now = Instant::now();
        let next_deadline = match fps_cap {
            FpsCap::Fixed(f) => now + Duration::from_secs_f64(1.0 / (f as f64)),
            FpsCap::Unlimited => now,
        };
        Self { engine, textures: HashMap::new(), raw_images: HashMap::new(), gl_cache: SpriteGlCache::new_shared(), surf_cache: SurfaceGlCache::new_shared(), text_cache: TextGlCache::new_shared(), room_bg_cache: crate::room_bg_gl::RoomBgGlCache::new_shared(), scale_cache: StageScaleGlCache::new_shared(), svg_cache: DynamicSvgCache::new(), batch_scratch: SceneBatchScratch::new(), textures_loaded: false, show_all_hitboxes, show_perf, debug_controls_open: true, perf: PerfStats::new(), maximize_on_start: false, vsync, startup_frames: 0, fps_cap, last_frame: now, next_deadline }
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        sync_costumes_with_dynamic_svg(ctx, &mut self.engine, &mut self.textures, &mut self.raw_images, &mut self.svg_cache, &mut self.textures_loaded, "rusti");
    }

    fn sync_input(&mut self, ctx: &egui::Context, stage_rect: Rect, base_scale: f32) {
        let hover = ctx.input(|i| i.pointer.hover_pos());
        let c = stage_rect.center();
        let z = self.engine.gui_zoom.clamp(0.1, 8.0);
        let inv_gui = 1.0 / (base_scale * z).max(0.0001);
        let mw = hover.map(|p| self.screen_to_world(p, c, base_scale));
        let mg = hover.map(|p| ((p.x - c.x) * inv_gui, -(p.y - c.y) * inv_gui));
        sync_keyboard_and_mouse(ctx, &mut self.engine, mw, mg);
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

    pub(crate) fn draw_rotated_quad(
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

    fn apply_hud_action(&mut self, action: HudAction) {
        match action {
            HudAction::ToggleHitboxes => {
                self.show_all_hitboxes = !self.show_all_hitboxes;
                self.engine.show_hitboxes_runtime = self.show_all_hitboxes;
            }
            HudAction::Restart => {
                crate::room_bg_gl::RoomBgGlCache::request_clear(&self.room_bg_cache);
                let (keep_perf, keep_hb, keep_vs) = (self.show_perf, self.show_all_hitboxes, self.vsync);
                self.engine.reset();
                self.engine.perf_hud_visible = keep_perf;
                self.engine.show_hitboxes_runtime = keep_hb;
                self.engine.vsync_enabled = keep_vs;
                self.engine.start_green_flag();
                self.show_perf = self.engine.perf_hud_visible;
                self.show_all_hitboxes = self.engine.show_hitboxes_runtime;
            }
            HudAction::SetFps(cap) => {
                self.fps_cap = cap;
                match cap {
                    FpsCap::Fixed(f) => {
                        self.engine.target_fps = f;
                        self.next_deadline = Instant::now() + Duration::from_secs_f64(1.0 / (f as f64));
                    }
                    FpsCap::Unlimited => self.engine.target_fps = 0,
                }
            }
            HudAction::ToggleVsync => {
                self.vsync = !self.vsync;
                self.engine.vsync_enabled = self.vsync;
                self.next_deadline = Instant::now();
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
            self.engine.vsync_enabled = v;
            self.next_deadline = Instant::now();
        }
        if let Some(p) = self.engine.pending_perf_hud.take() {
            self.show_perf = p;
            self.engine.perf_hud_visible = p;
        }
        if let Some(h) = self.engine.pending_show_hitboxes.take() {
            self.show_all_hitboxes = h;
            self.engine.show_hitboxes_runtime = h;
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

        let (mut pending, mut toggle_perf, mut toggle_fs) = (None, false, false);
        let (typing, block_keys) = (self.engine.input.text_input_active, self.engine.input.text_input_block_game_keys);
        let (debug_keys, debug_mode) = (self.engine.debug_keys_enabled, self.engine.debug_mode);
        ctx.input(|i| {
            if !i.modifiers.ctrl && !i.modifiers.command {
                if i.key_pressed(Key::F11) { toggle_fs = true; }
                else if debug_keys && i.key_pressed(Key::F3) { toggle_perf = true; }
                else if !(typing && block_keys) {
                    if debug_keys && i.key_pressed(Key::H) { pending = Some(HudAction::ToggleHitboxes); }
                    else if debug_mode && i.key_pressed(Key::R) { pending = Some(HudAction::Restart); }
                    else if debug_mode && i.key_pressed(Key::Num1) { pending = Some(HudAction::SetFps(FpsCap::Fixed(30))); }
                    else if debug_mode && i.key_pressed(Key::Num2) { pending = Some(HudAction::SetFps(FpsCap::Fixed(60))); }
                    else if debug_mode && i.key_pressed(Key::Num3) { pending = Some(HudAction::SetFps(FpsCap::Fixed(120))); }
                    else if debug_mode && i.key_pressed(Key::Num4) { pending = Some(HudAction::SetFps(FpsCap::Unlimited)); }
                }
            }
        });
        if toggle_perf {
            self.show_perf = !self.show_perf;
            self.engine.perf_hud_visible = self.show_perf;
        }
        if toggle_fs {
            self.engine.fullscreen_runtime = !self.engine.fullscreen_runtime;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.engine.fullscreen_runtime));
        }
        if let Some(act) = pending { self.apply_hud_action(act); }
        let now = Instant::now();
        let raw_dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::BLACK))
            .show(ctx, |ui| {
                let avail = ui.available_size();
                let aspect = self.engine.stage_w / self.engine.stage_h.max(1.0);
                let (aw, ah) = (avail.x.max(1.0), avail.y.max(1.0));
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
                painter.rect_filled(stage_rect, 0.0, Color32::from_rgb(31, 41, 37));

                let (rw, rh) = if self.engine.active_room().is_some() { (self.engine.room_width(), self.engine.room_height()) } else { (self.engine.stage_w, self.engine.stage_h) };
                let (hw, hh) = (rw * 0.5, rh * 0.5);
                let tl = self.world_to_screen(-hw, hh, stage_center, base_scale);
                let br = self.world_to_screen(hw, -hh, stage_center, base_scale);
                let room_bg = self.engine.active_room().and_then(|r| r.background_color)
                    .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a))
                    .unwrap_or(Color32::from_rgb(38, 50, 45));
                if self.engine.active_room().is_some() { painter.rect_filled(stage_rect, 0.0, room_bg); }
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
                let gui_view = StageCameraView::neutral_gui_zoomed(stage_center.x, stage_center.y, base_scale, self.engine.gui_zoom);
                SpriteGlCache::request_delete_atlas(&self.gl_cache, self.engine.atlases.take_pending_gl_free());
                self.batch_scratch.fx_time = self.engine.elapsed;
                self.batch_scratch.post_fx = self.engine.post_fx_snapshot();
                let assets = SceneRenderAssets {
                    project: &self.engine.project, costume_metrics: &self.engine.costume_metrics,
                    textures: &self.textures, raw_images: &self.raw_images,
                    gl_cache: &self.gl_cache, surf_cache: &self.surf_cache, text_cache: &self.text_cache,
                    external_atlases: &self.engine.atlases.images, smooth_textures: self.engine.smooth_textures_runtime,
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
                let render_ms = render_t0.elapsed().as_secs_f32() * 1000.0;
                self.perf.set_frame(raw_dt, vm_ms, render_ms, self.engine.pool.items.len(), batch_stats.draw_calls, batch_stats.triangles);
                self.engine.perf_snapshot = self.perf.snapshot(raw_dt);
            });
        if self.show_perf {
            if let Some(act) = show_debug_hud(ctx, &self.perf, &self.engine, self.show_all_hitboxes, self.fps_cap, self.vsync, &mut self.debug_controls_open) {
                self.apply_hud_action(act);
            }
        }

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
