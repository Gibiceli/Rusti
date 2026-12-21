use crate::costume::{load_costume_image, parse_hex_color};
use crate::costume_metrics::costume_world_metrics;
use crate::draw_2d::{build_draw_order, DrawItem};
use crate::instances::Instance;
use crate::physics::{self, HitboxShape};
use crate::player_hud::{show_bottom_hud, show_top_hud, sync_keyboard_and_mouse, HudAction};
use crate::renderer_primitives::{push_draw_command_glow, PrimitiveGlCache, StageCameraView};
use crate::renderer_shaders::{self, RawSpriteImage, SpriteGlCache};
use crate::vm::RustiEngine;
use crate::vm_visuals::compute_sprite_quad;
use eframe::egui::{
    self, Color32, ColorImage, Key, Mesh, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions,
    Vec2,
};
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
    prim_cache: Arc<Mutex<PrimitiveGlCache>>,
    textures_loaded: bool,
    pub show_all_hitboxes: bool,
    pub show_hud: bool,
    pub maximize_on_start: bool,
    startup_frames: u8,
    fps_cap: FpsCap,
    last_frame: Instant,
}

impl RustiPlayerApp {
    pub fn new(mut engine: RustiEngine, initial_fps: Option<u32>, show_all_hitboxes: bool) -> Self {
        let fps_cap = match initial_fps {
            Some(0) => FpsCap::Unlimited,
            Some(f) => { let c = f.clamp(10, 240); engine.target_fps = c; FpsCap::Fixed(c) }
            None => FpsCap::Fixed(engine.target_fps.clamp(10, 240)),
        };
        engine.start_green_flag();
        Self { engine, textures: HashMap::new(), raw_images: HashMap::new(), gl_cache: SpriteGlCache::new_shared(), prim_cache: PrimitiveGlCache::new_shared(), textures_loaded: false, show_all_hitboxes, show_hud: true, maximize_on_start: false, startup_frames: 0, fps_cap, last_frame: Instant::now() }
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        if self.textures_loaded { return; }
        self.textures_loaded = true;
        let opts = if self.engine.smooth_textures { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
        for (si, def) in self.engine.project.objects.iter().enumerate() {
            for (ci, c) in def.costumes.iter().enumerate() {
                if def.is_stage && !c.full_path.is_file() { continue; }
                let img = load_costume_image(&c.full_path, &c.data_format);
                let color_img = ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
                let tex = ctx.load_texture(format!("rusti_{}_{}_{}", def.name, ci, c.name), color_img, opts);
                self.textures.insert((si, ci), tex);
                self.raw_images.insert((si, ci), Arc::new(RawSpriteImage { width: img.width, height: img.height, rgba: img.rgba }));
            }
        }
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
        let Some(map) = self.engine.tilemaps.get(self.engine.active_tilemap) else { return };
        let ts_scr = map.tile_size * self.engine.camera.scale * base_scale;
        let angle_rad = self.engine.camera.dir.to_radians();
        let fill = Color32::from_rgba_unmultiplied(92, 210, 170, 32);
        let stroke = Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(118, 240, 198, 185));
        for row in 0..map.rows {
            for col in 0..map.cols {
                if physics::is_tile_cell_solid(map, col as isize, row as isize) {
                    let (wx, wy) = physics::tile_to_world(col as isize, row as isize, map);
                    let pos = self.world_to_screen(wx, wy, stage_center, base_scale);
                    self.draw_rotated_quad(painter, pos, ts_scr, ts_scr, angle_rad, fill, Some(stroke));
                }
            }
        }
    }

    fn draw_sprite_textured(&self, painter: &egui::Painter, sp: &Instance, stage_rect: Rect, stage_center: Pos2, base_scale: f32) {
        let def = &self.engine.project.objects[sp.template_idx];
        if !sp.visible || sp.alpha <= 0.001 {
            return;
        }
        let key = (sp.template_idx, sp.current_costume);
        let (Some(raw), Some(cref)) = (self.raw_images.get(&key), def.costumes.get(sp.current_costume)) else {
            return;
        };
        let (world_w, world_h, px, py) = costume_world_metrics(cref, Some((raw.width as f32, raw.height as f32)));
        let cam = &self.engine.camera;
        let screen_pos = self.world_to_screen(sp.x, sp.y, stage_center, base_scale);
        let sprite_rot = if sp.rotation_style == "don't rotate" || sp.rotation_style == "left-right" { 0.0 } else { sp.direction - 90.0 };
        let flip_x_lr = sp.rotation_style == "left-right" && sp.direction < 0.0;
        let angle_rad = (sprite_rot + cam.dir).to_radians();
        let quad = compute_sprite_quad(
            world_w, world_h, px, py, sp.size_pct, sp.scale_x, sp.scale_y, flip_x_lr,
            screen_pos.x, screen_pos.y, angle_rad, cam.scale, base_scale,
        );
        renderer_shaders::push_sprite_draw_glow(
            painter, stage_rect, Arc::clone(&self.gl_cache), key, Arc::clone(raw),
            self.textures.get(&key).map(TextureHandle::id), quad,
            sp.tint, sp.flash_color, sp.flash_amount, sp.alpha,
            sp.blend_mode, self.engine.smooth_textures,
        );
    }

    pub fn draw_hitbox_overlay(&self, painter: &egui::Painter, sp: &Instance, stage_center: Pos2, base_scale: f32) -> bool {
        if sp.is_stage || !sp.visible { return false; }
        let show_primary = sp.hitbox.debug_visible || self.show_all_hitboxes;
        let active = physics::active_hitboxes_world(
            sp.x, sp.y, sp.size_pct, &sp.hitbox, sp.hitbox_enabled && show_primary, &sp.hitboxes,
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
            HudAction::Restart => {
                self.engine.reset();
                self.engine.start_green_flag();
            }
            HudAction::SetFps(cap) => {
                self.fps_cap = cap;
                if let FpsCap::Fixed(f) = cap {
                    self.engine.target_fps = f;
                }
            }
        }
    }
    pub fn render_frame(&mut self, ctx: &egui::Context) {
        if self.maximize_on_start && self.startup_frames < 2 {
            if self.startup_frames == 1 { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true)); }
            else { ctx.request_repaint(); }
            self.startup_frames += 1;
        }
        self.ensure_textures(ctx);

        let mut pending = None;
        let mut toggle_hud = false;
        ctx.input(|i| {
            if i.key_pressed(Key::Escape) { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
            if !i.modifiers.ctrl && !i.modifiers.command {
                if i.key_pressed(Key::F3) { toggle_hud = true; }
                else if i.key_pressed(Key::H) { pending = Some(HudAction::ToggleHitboxes); }
                else if i.key_pressed(Key::R) { pending = Some(HudAction::Restart); }
                else if i.key_pressed(Key::Num1) { pending = Some(HudAction::SetFps(FpsCap::Fixed(30))); }
                else if i.key_pressed(Key::Num2) { pending = Some(HudAction::SetFps(FpsCap::Fixed(60))); }
                else if i.key_pressed(Key::Num3) { pending = Some(HudAction::SetFps(FpsCap::Fixed(120))); }
                else if i.key_pressed(Key::Num4) { pending = Some(HudAction::SetFps(FpsCap::Unlimited)); }
            }
        });
        if toggle_hud { self.show_hud = !self.show_hud; }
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
                self.engine.step(raw_dt);

                let painter = ui.painter_at(stage_rect);
                let rounding = if self.show_hud { 6.0 } else { 0.0 };
                painter.rect_filled(stage_rect, rounding, Color32::from_rgb(31, 41, 37));

                let (hw, hh) = (self.engine.stage_w * 0.5, self.engine.stage_h * 0.5);
                let tl = self.world_to_screen(-hw, hh, stage_center, base_scale);
                let br = self.world_to_screen(hw, -hh, stage_center, base_scale);
                self.draw_rotated_quad(
                    &painter,
                    Pos2::new((tl.x + br.x) * 0.5, (tl.y + br.y) * 0.5),
                    self.engine.stage_w * self.engine.camera.scale * base_scale,
                    self.engine.stage_h * self.engine.camera.scale * base_scale,
                    self.engine.camera.dir.to_radians(),
                    Color32::from_rgb(38, 50, 45),
                    Some(Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(92, 141, 118, 120))),
                );

                self.draw_tilemap(&painter, stage_center, base_scale);

                let order = self.engine.pool.render_order_ids();
                let view = StageCameraView {
                    cam_x: self.engine.camera.x, cam_y: self.engine.camera.y,
                    cam_dir_deg: self.engine.camera.dir, cam_scale: self.engine.camera.scale,
                    center_x: stage_center.x, center_y: stage_center.y, base_scale,
                };
                let draw_cmds = self.engine.draw_queue.commands();
                let items = build_draw_order(order.iter().enumerate().map(|(i, &id)| (i, self.engine.pool.items[&id].depth, id)), draw_cmds);
                for item in items {
                    match item {
                        DrawItem::Sprite { index } => { let sp = &self.engine.pool.items[&order[index]]; if !sp.is_stage { self.draw_sprite_textured(&painter, sp, stage_rect, stage_center, base_scale); } }
                        DrawItem::Primitive { index } => push_draw_command_glow(&painter, stage_rect, Arc::clone(&self.prim_cache), &draw_cmds[index], view),
                    }
                }
                self.draw_tilemap_hitboxes(&painter, stage_center, base_scale);
                for &id in &order {
                    self.draw_hitbox_overlay(&painter, &self.engine.pool.items[&id], stage_center, base_scale);
                }
                if self.show_hud {
                    painter.rect_stroke(stage_rect, rounding, Stroke::new(2.0_f32, Color32::from_rgb(56, 74, 65)));
                }
            });

        match self.fps_cap {
            FpsCap::Unlimited => ctx.request_repaint(),
            FpsCap::Fixed(fps) => {
                let target = Duration::from_secs_f64(1.0 / (fps as f64));
                ctx.request_repaint_after(target.saturating_sub(Duration::from_millis(1)));
            }
        }
    }
}

impl eframe::App for RustiPlayerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render_frame(ctx);
    }
}
