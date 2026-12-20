use crate::costume::{load_costume_image, parse_hex_color};
use crate::physics::{self, HitboxShape};
use crate::vm::RustiEngine;
use eframe::egui::{
    self, Color32, ColorImage, Key, Mesh, Pos2, Rect, RichText, Shape, Stroke, TextureHandle,
    TextureOptions, Vec2,
};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FpsCap {
    Fixed(u32),
    Unlimited,
}

pub struct RustiPlayerApp {
    engine: RustiEngine,
    textures: HashMap<(usize, usize), TextureHandle>,
    textures_loaded: bool,
    show_all_hitboxes: bool,
    fps_cap: FpsCap,
    last_frame: Instant,
    smoothed_frame_ms: f32,
}

impl RustiPlayerApp {
    pub fn new(mut engine: RustiEngine, initial_fps: Option<u32>, show_all_hitboxes: bool) -> Self {
        let fps_cap = match initial_fps {
            Some(0) => FpsCap::Unlimited,
            Some(f) => {
                let c = f.clamp(10, 240);
                engine.target_fps = c;
                FpsCap::Fixed(c)
            }
            None => FpsCap::Fixed(engine.target_fps.clamp(10, 240)),
        };
        engine.start_green_flag();
        Self {
            engine,
            textures: HashMap::new(),
            textures_loaded: false,
            show_all_hitboxes,
            fps_cap,
            last_frame: Instant::now(),
            smoothed_frame_ms: 16.67,
        }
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
                    format!("rusti_{}_{}_{}", def.name, ci, c.name),
                    color_img,
                    TextureOptions::LINEAR,
                );
                self.textures.insert((si, ci), tex);
            }
        }
    }

    fn sync_input(&mut self, ctx: &egui::Context, stage_rect: Rect, base_scale: f32) {
        ctx.input(|i| {
            const KEYS: &[(Key, &str)] = &[
                (Key::ArrowRight, "right arrow"), (Key::ArrowLeft, "left arrow"),
                (Key::ArrowUp, "up arrow"), (Key::ArrowDown, "down arrow"),
                (Key::Space, "space"), (Key::Enter, "enter"), (Key::Tab, "tab"),
                (Key::Escape, "escape"), (Key::Backspace, "backspace"),
                (Key::A, "a"), (Key::B, "b"), (Key::C, "c"), (Key::D, "d"), (Key::E, "e"),
                (Key::F, "f"), (Key::G, "g"), (Key::H, "h"), (Key::I, "i"), (Key::J, "j"),
                (Key::K, "k"), (Key::L, "l"), (Key::M, "m"), (Key::N, "n"), (Key::O, "o"),
                (Key::P, "p"), (Key::Q, "q"), (Key::R, "r"), (Key::S, "s"), (Key::T, "t"),
                (Key::U, "u"), (Key::V, "v"), (Key::W, "w"), (Key::X, "x"), (Key::Y, "y"),
                (Key::Z, "z"),
                (Key::Num0, "0"), (Key::Num1, "1"), (Key::Num2, "2"), (Key::Num3, "3"),
                (Key::Num4, "4"), (Key::Num5, "5"), (Key::Num6, "6"), (Key::Num7, "7"),
                (Key::Num8, "8"), (Key::Num9, "9"),
                (Key::F1, "f1"), (Key::F2, "f2"), (Key::F3, "f3"), (Key::F4, "f4"),
                (Key::F5, "f5"), (Key::F6, "f6"), (Key::F7, "f7"), (Key::F8, "f8"),
                (Key::F9, "f9"), (Key::F10, "f10"), (Key::F11, "f11"), (Key::F12, "f12"),
            ];
            for &(egui_key, name) in KEYS {
                self.engine.input.set_key(name, i.key_down(egui_key));
            }
            self.engine.input.set_key("shift", i.modifiers.shift);
            self.engine.input.set_key("ctrl", i.modifiers.ctrl || i.modifiers.command);
            self.engine.input.set_key("alt", i.modifiers.alt);
            if let Some(pos) = i.pointer.hover_pos() {
                let cx = stage_rect.center().x;
                let cy = stage_rect.center().y;
                let (wx, wy) = self.screen_to_world(pos, Pos2::new(cx, cy), base_scale);
                self.engine.input.mouse_x = wx;
                self.engine.input.mouse_y = wy;
            }
            self.engine.input.mouse_down = i.pointer.primary_down();
        });
    }

    fn world_to_screen(&self, wx: f32, wy: f32, stage_center: Pos2, base_scale: f32) -> Pos2 {
        let cam = &self.engine.camera;
        let dx = wx - cam.x;
        let dy = wy - cam.y;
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
        let rx = (sp.x - stage_center.x) * inv;
        let ry = -(sp.y - stage_center.y) * inv;
        let rad = cam.dir.to_radians();
        let wx = rx * rad.cos() - ry * rad.sin() + cam.x;
        let wy = rx * rad.sin() + ry * rad.cos() + cam.y;
        (wx, wy)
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
        let hw = w * 0.5;
        let hh = h * 0.5;
        let cos = angle_rad.cos();
        let sin = angle_rad.sin();
        let rot = |lx: f32, ly: f32| -> Pos2 {
            Pos2::new(center.x + lx * cos - ly * sin, center.y + lx * sin + ly * cos)
        };
        let pts = vec![
            rot(-hw, -hh),
            rot(hw, -hh),
            rot(hw, hh),
            rot(-hw, hh),
        ];
        painter.add(Shape::convex_polygon(pts, fill, stroke.unwrap_or(Stroke::NONE)));
    }

    fn draw_tilemap(&self, painter: &egui::Painter, stage_center: Pos2, base_scale: f32) {
        let Some(map) = self.engine.tilemaps.get(self.engine.active_tilemap) else {
            return;
        };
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
                    let idx = row * map.cols + col;
                    let tile_id = layer.data.get(idx).copied().unwrap_or(0);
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
                        painter,
                        pos,
                        ts_screen + 0.5,
                        ts_screen + 0.5,
                        angle_rad,
                        color,
                        Some(Stroke::new(0.75_f32, subtle_border)),
                    );

                    // Top highlight for solid blocks (lofi pixel-crisp feel)
                    if layer.solid {
                        let highlight = Color32::from_rgba_unmultiplied(255, 255, 255, 36);
                        let hh = ts_screen * 0.16;
                        let offset_y = -(ts_screen * 0.5 - hh * 0.5);
                        let hpos = Pos2::new(
                            pos.x - offset_y * angle_rad.sin(),
                            pos.y + offset_y * angle_rad.cos(),
                        );
                        self.draw_rotated_quad(
                            painter,
                            hpos,
                            ts_screen,
                            hh,
                            angle_rad,
                            highlight,
                            None,
                        );
                    }
                }
            }
        }
    }

    fn draw_sprite_textured(
        &self,
        painter: &egui::Painter,
        si: usize,
        stage_center: Pos2,
        base_scale: f32,
    ) {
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

        let cam = &self.engine.camera;
        let tex_size = tex.size_vec2();
        // World logical size of costume (respecting bitmapResolution)
        let world_w = if cref.data_format == "svg" {
            // SVG coordinates match Scratch logical pixels (dango.svg is 88x88)
            if cref.rotation_center_x > 1.0 && cref.rotation_center_y > 1.0 {
                (cref.rotation_center_x * 2.0).max(16.0)
            } else {
                tex_size.x / cref.bitmap_resolution.max(1.0)
            }
        } else {
            tex_size.x / cref.bitmap_resolution.max(1.0)
        };
        let aspect = if tex_size.x > 0.0 {
            tex_size.y / tex_size.x
        } else {
            1.0
        };
        let world_h = world_w * aspect;

        let scale = (sp.size / 100.0) * cam.scale * base_scale;
        let draw_w = world_w * scale;
        let draw_h = world_h * scale;

        // Pivot offset relative to sprite origin
        let pivot_x = if cref.rotation_center_x > 0.0 {
            (cref.rotation_center_x / world_w.max(1.0)) * draw_w
        } else {
            draw_w * 0.5
        };
        let pivot_y = if cref.rotation_center_y > 0.0 {
            (cref.rotation_center_y / world_h.max(1.0)) * draw_h
        } else {
            draw_h * 0.5
        };

        let screen_pos = self.world_to_screen(sp.x, sp.y, stage_center, base_scale);
        let sprite_rot = if sp.rotation_style == "don't rotate" || sp.rotation_style == "left-right"
        {
            0.0
        } else {
            sp.direction - 90.0
        };
        let flip_x = sp.rotation_style == "left-right" && sp.direction < 0.0;
        let angle_rad = (sprite_rot + cam.dir).to_radians();
        let cos = angle_rad.cos();
        let sin = angle_rad.sin();

        let local_pts = [
            (-pivot_x, -pivot_y, 0.0f32, 0.0f32),
            (draw_w - pivot_x, -pivot_y, 1.0, 0.0),
            (draw_w - pivot_x, draw_h - pivot_y, 1.0, 1.0),
            (-pivot_x, draw_h - pivot_y, 0.0, 1.0),
        ];

        let mut mesh = Mesh::with_texture(tex.id());
        for (lx, ly, u, v) in local_pts {
            let ux = if flip_x { 1.0 - u } else { u };
            let px = screen_pos.x + lx * cos - ly * sin;
            let py = screen_pos.y + lx * sin + ly * cos;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(px, py),
                uv: Pos2::new(ux, v),
                color: Color32::WHITE,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
    }

    fn draw_hitbox_overlay(
        &self,
        painter: &egui::Painter,
        si: usize,
        stage_center: Pos2,
        base_scale: f32,
    ) {
        let sp = &self.engine.sprites[si];
        if sp.is_stage || !sp.visible {
            return;
        }
        if !sp.hitbox.debug_visible && !self.show_all_hitboxes {
            return;
        }
        let Some(hw) = physics::get_hitbox_world(sp.x, sp.y, sp.size, &sp.hitbox) else {
            return;
        };

        let fill = Color32::from_rgba_unmultiplied(235, 70, 70, 76); // ~0.30 opacity
        let stroke = Stroke::new(1.8_f32, Color32::from_rgba_unmultiplied(235, 70, 70, 230));
        let cam = &self.engine.camera;
        let center = self.world_to_screen(hw.cx, hw.cy, stage_center, base_scale);
        let px_scale = cam.scale * base_scale;

        match hw.shape {
            HitboxShape::Circle => {
                let r = hw.radius * px_scale;
                painter.circle(center, r, fill, stroke);
            }
            HitboxShape::Box | HitboxShape::PixelPerfect => {
                self.draw_rotated_quad(
                    painter,
                    center,
                    hw.hw * 2.0 * px_scale,
                    hw.hh * 2.0 * px_scale,
                    cam.dir.to_radians(),
                    fill,
                    Some(stroke),
                );
            }
            HitboxShape::Capsule => {
                let w = hw.hw * 2.0 * px_scale;
                let h = hw.hh * 2.0 * px_scale;
                let rect = Rect::from_center_size(center, Vec2::new(w, h));
                let rounding = (w.min(h) * 0.5).max(1.0);
                painter.rect(rect, rounding, fill, stroke);
            }
        }
        painter.circle_filled(center, 2.5, Color32::from_rgb(255, 220, 220));
    }

    fn restart(&mut self) {
        self.engine.reset();
        self.engine.start_green_flag();
    }
}

impl eframe::App for RustiPlayerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ensure_textures(ctx);

        // Hotkeys for live testing
        ctx.input(|i| {
            if i.key_pressed(Key::Escape) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if i.key_pressed(Key::H) {
                self.show_all_hitboxes = !self.show_all_hitboxes;
            }
            if i.key_pressed(Key::R) {
                self.restart();
            }
            if i.key_pressed(Key::Num1) {
                self.fps_cap = FpsCap::Fixed(30);
                self.engine.target_fps = 30;
            }
            if i.key_pressed(Key::Num2) {
                self.fps_cap = FpsCap::Fixed(60);
                self.engine.target_fps = 60;
            }
            if i.key_pressed(Key::Num3) {
                self.fps_cap = FpsCap::Fixed(120);
                self.engine.target_fps = 120;
            }
            if i.key_pressed(Key::Num4) {
                self.fps_cap = FpsCap::Unlimited;
            }
        });

        // Measure real Delta Time
        let now = Instant::now();
        let raw_dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        self.smoothed_frame_ms = self.smoothed_frame_ms * 0.85 + (raw_dt * 1000.0) * 0.15;

        // Lofi Dark Rusti palette
        let bg_bar = Color32::from_rgb(20, 25, 23); // #141917
        let bg_canvas = Color32::from_rgb(15, 19, 17);
        let accent = Color32::from_rgb(92, 141, 118); // #5c8d76
        let text_main = Color32::from_rgb(232, 240, 235);
        let text_muted = Color32::from_rgb(154, 174, 163);

        // Top HUD Bar
        egui::TopBottomPanel::top("rusti_hud_top")
            .frame(
                egui::Frame::none()
                    .fill(bg_bar)
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(40, 52, 46))),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("🦀 Rusti Native Engine")
                            .strong()
                            .color(accent),
                    );
                    ui.label(RichText::new("· OpenGL GPU (glow)").color(text_muted));
                    ui.separator();
                    ui.label(
                        RichText::new(&self.engine.project.name)
                            .strong()
                            .color(text_main),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Reiniciar (R)").clicked() {
                            self.restart();
                        }
                        let hb_label = if self.show_all_hitboxes {
                            "Hitboxes: ON (H)"
                        } else {
                            "Hitboxes (H)"
                        };
                        if ui.selectable_label(self.show_all_hitboxes, hb_label).clicked() {
                            self.show_all_hitboxes = !self.show_all_hitboxes;
                        }
                        ui.separator();

                        // Live FPS selector to demonstrate Delta Time invariance
                        let is_unlim = self.fps_cap == FpsCap::Unlimited;
                        if ui.selectable_label(is_unlim, "Libre").clicked() {
                            self.fps_cap = FpsCap::Unlimited;
                        }
                        for &target in &[120u32, 60u32, 30u32] {
                            let active = self.fps_cap == FpsCap::Fixed(target);
                            if ui.selectable_label(active, format!("{}", target)).clicked() {
                                self.fps_cap = FpsCap::Fixed(target);
                                self.engine.target_fps = target;
                            }
                        }
                        ui.label(RichText::new("FPS obj:").small().color(text_muted));

                        ui.separator();
                        let fps_now = self.engine.smooth_fps.round() as u32;
                        let dt_ms = self.engine.dt * 1000.0;
                        ui.label(
                            RichText::new(format!("{:>3} FPS · dt {:.1} ms", fps_now, dt_ms))
                                .monospace()
                                .color(Color32::from_rgb(166, 211, 136)),
                        );
                    });
                });
            });

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("rusti_hud_bottom")
            .frame(
                egui::Frame::none()
                    .fill(bg_bar)
                    .inner_margin(egui::Margin::symmetric(12.0, 6.0))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(40, 52, 46))),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(
                            "WASD / Flechas: Mover · H: Hitboxes · R: Reiniciar · 1/2/3/4: FPS 30/60/120/Libre · Esc: Salir",
                        )
                        .small()
                        .color(text_muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let player_info = self
                            .engine
                            .sprites
                            .iter()
                            .find(|s| !s.is_stage)
                            .map(|s| format!("{}: ({:.0}, {:.0})", s.name, s.x, s.y))
                            .unwrap_or_default();
                        let stage_vars = self
                            .engine
                            .sprites
                            .iter()
                            .find(|s| s.is_stage)
                            .map(|st| {
                                let mut pairs: Vec<(&String, &serde_json::Value)> =
                                    st.variables.iter().collect();
                                pairs.sort_by(|a, b| a.0.cmp(b.0));
                                pairs
                                    .into_iter()
                                    .map(|(k, v)| format!("{}: {}", k, v))
                                    .collect::<Vec<_>>()
                                    .join(" · ")
                            })
                            .unwrap_or_default();
                        if !stage_vars.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "{}  |  Cam: ({:.0}, {:.0}) {:.0}%  |  {}",
                                    stage_vars,
                                    self.engine.camera.x,
                                    self.engine.camera.y,
                                    self.engine.camera.scale * 100.0,
                                    player_info
                                ))
                                .monospace()
                                .small()
                                .color(Color32::from_rgb(255, 217, 131)),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "Cam: ({:.0}, {:.0}) {:.0}%  |  {}",
                                    self.engine.camera.x,
                                    self.engine.camera.y,
                                    self.engine.camera.scale * 100.0,
                                    player_info
                                ))
                                .monospace()
                                .small()
                                .color(text_main),
                            );
                        }
                    });
                });
            });

        // Central GPU Viewport
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(bg_canvas))
            .show(ctx, |ui| {
                let avail = ui.available_size();
                let aspect = self.engine.stage_w / self.engine.stage_h;
                let (view_w, view_h) = if avail.x / avail.y.max(1.0) > aspect {
                    let h = (avail.y - 20.0).max(120.0);
                    (h * aspect, h)
                } else {
                    let w = (avail.x - 20.0).max(160.0);
                    (w, w / aspect)
                };
                let base_scale = view_w / self.engine.stage_w;
                let stage_rect = Rect::from_center_size(
                    ui.max_rect().center(),
                    Vec2::new(view_w, view_h),
                );
                let stage_center = stage_rect.center();

                // Sync keyboard & mouse before stepping simulation
                self.sync_input(ctx, stage_rect, base_scale);
                self.engine.step(raw_dt);

                let painter = ui.painter_at(stage_rect);

                // Stage background (soft lofi sage-cream night sky)
                painter.rect_filled(stage_rect, 6.0, Color32::from_rgb(31, 41, 37));

                // Stage boundary indicator (world [-240..240, -180..180])
                let tl = self.world_to_screen(-240.0, 180.0, stage_center, base_scale);
                let br = self.world_to_screen(240.0, -180.0, stage_center, base_scale);
                let world_bounds_center = Pos2::new((tl.x + br.x) * 0.5, (tl.y + br.y) * 0.5);
                self.draw_rotated_quad(
                    &painter,
                    world_bounds_center,
                    480.0 * self.engine.camera.scale * base_scale,
                    360.0 * self.engine.camera.scale * base_scale,
                    self.engine.camera.dir.to_radians(),
                    Color32::from_rgb(38, 50, 45),
                    Some(Stroke::new(
                        1.5_f32,
                        Color32::from_rgba_unmultiplied(92, 141, 118, 120),
                    )),
                );

                // Tilemap layer rendering (GPU batched quads)
                self.draw_tilemap(&painter, stage_center, base_scale);

                // Render sprites sorted by layer_order
                let mut order: Vec<usize> = (0..self.engine.sprites.len()).collect();
                order.sort_by_key(|&i| self.engine.sprites[i].layer_order);

                for &si in &order {
                    if self.engine.sprites[si].is_stage {
                        continue;
                    }
                    self.draw_sprite_textured(&painter, si, stage_center, base_scale);
                }

                // Render debug hitboxes (red 0.30 opacity)
                for &si in &order {
                    self.draw_hitbox_overlay(&painter, si, stage_center, base_scale);
                }

                // Outer frame border
                painter.rect_stroke(
                    stage_rect,
                    6.0,
                    Stroke::new(2.0_f32, Color32::from_rgb(56, 74, 65)),
                );
            });

        // Schedule next frame based on chosen FPS mode
        match self.fps_cap {
            FpsCap::Unlimited => {
                ctx.request_repaint();
            }
            FpsCap::Fixed(fps) => {
                let target = Duration::from_secs_f64(1.0 / (fps as f64));
                ctx.request_repaint_after(target.saturating_sub(Duration::from_millis(1)));
            }
        }
    }
}

