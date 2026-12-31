use eframe::egui::{self, Color32, Mesh, Pos2, Rect, RichText, Shape, Stroke, TextureHandle, Ui, Vec2};
use rusti_player::costume::parse_hex_color;
use rusti_player::draw_gui::gl_draw::SceneRenderAssets;
use rusti_player::svg_dynamic::{gui_sync::{sync_costumes_with_dynamic_svg, tick_dynamic_svgs}, DynamicSvgCache};
use rusti_player::perf_stats::PerfStats;
use rusti_player::physics::{self, HitboxShape};
use rusti_player::renderer_batch::SceneBatchScratch;
use rusti_player::renderer_batch_gl::render_scene_batched_scaled;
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
    room_bg_cache: Arc<Mutex<rusti_player::room_bg_gl::RoomBgGlCache>>,
    scale_cache: Arc<Mutex<rusti_player::renderer_scale_gl::StageScaleGlCache>>,
    svg_cache: DynamicSvgCache, batch_scratch: SceneBatchScratch,
    textures_loaded: bool, last_egui_smooth: Option<bool>,
    perf: PerfStats, last_tick: Instant,
}

impl StageViewport {
    pub fn from_project(project: RustiProject) -> Self {
        Self {
            engine: RustiEngine::from_project(project), playing: false, show_all_hitboxes: false,
            textures: HashMap::new(), raw_images: HashMap::new(), gl_cache: SpriteGlCache::new_shared(),
            surf_cache: SurfaceGlCache::new_shared(), text_cache: TextGlCache::new_shared(),
            room_bg_cache: rusti_player::room_bg_gl::RoomBgGlCache::new_shared(), scale_cache: rusti_player::renderer_scale_gl::StageScaleGlCache::new_shared(), svg_cache: DynamicSvgCache::new(),
            batch_scratch: SceneBatchScratch::new(), textures_loaded: false, last_egui_smooth: None,
            perf: PerfStats::new(), last_tick: Instant::now(),
        }
    }

    pub fn reload_project(&mut self, project: RustiProject) {
        self.playing = false;
        // Conserva el AudioManager, reloj de sincronización y caché SFX entre recargas del editor.
        let mut kept_audio = std::mem::take(&mut self.engine.audio);
        kept_audio.stop_all();
        kept_audio.set_project_root(project.root_path.clone());
        kept_audio.set_registry(&project.sounds);
        self.engine = RustiEngine::from_project(project);
        self.engine.audio = kept_audio;
        self.textures.clear(); self.raw_images.clear(); self.last_egui_smooth = None;
        SpriteGlCache::request_clear(&self.gl_cache); SurfaceGlCache::request_clear(&self.surf_cache); TextGlCache::request_clear(&self.text_cache); rusti_player::room_bg_gl::RoomBgGlCache::request_clear(&self.room_bg_cache);
        self.svg_cache.clear(); self.textures_loaded = false; self.perf.reset(); self.sync_all_previews_when_stopped();
    }

    pub fn invalidate_font(&mut self, name: &str) {
        self.engine.invalidate_font(name); TextGlCache::request_invalidate_font(&self.text_cache, name);
    }
    pub fn set_smooth_textures(&mut self, ctx: &egui::Context, smooth: bool) {
        self.engine.set_smooth_textures(smooth);
        self.sync_egui_texture_filters(ctx);
    }

    fn sync_egui_texture_filters(&mut self, ctx: &egui::Context) {
        let smooth = self.engine.smooth_textures_runtime;
        if !self.textures_loaded || self.last_egui_smooth == Some(smooth) { return; }
        self.last_egui_smooth = Some(smooth);
        for (&(si, ci), raw) in &self.raw_images {
            let sp_smooth = rusti_player::vm_visuals::effective_sprite_smooth(&self.engine.project, si, smooth);
            let opts = if sp_smooth { egui::TextureOptions::LINEAR } else { egui::TextureOptions::NEAREST };
            let img = egui::ColorImage::from_rgba_unmultiplied([raw.width, raw.height], &raw.rgba);
            if let Some(h) = self.textures.get_mut(&(si, ci)) { h.set(img, opts); }
        }
        ctx.request_repaint();
    }

    pub fn start(&mut self) {
        self.engine.reset(); self.engine.start_green_flag(); self.playing = true; self.perf.reset(); self.last_tick = Instant::now();
    }

    pub fn stop(&mut self) {
        self.playing = false; self.engine.reset(); self.perf.reset(); self.sync_all_previews_when_stopped();
    }

    /// Synchronizes templates, sprites, instances and stopped-mode atlas preview frame for object `si`.
    pub fn sync_object_preview(&mut self, si: usize) {
        let Some(obj) = self.engine.project.objects.get(si).cloned() else { return };
        let ci = obj.current_costume.min(obj.costumes.len().saturating_sub(1));
        if let Some(tpl) = self.engine.templates.get_mut(si) {
            tpl.current_costume = ci; tpl.costumes = obj.costumes.clone(); tpl.animations = obj.animations.clone();
            tpl.uses_rml = obj.rml_sprite.is_some(); tpl.category_defs = obj.category_defs.clone();
            tpl.x = obj.x; tpl.y = obj.y; tpl.size_pct = obj.size; tpl.direction = obj.direction; tpl.visible = obj.visible;
            tpl.hitbox = obj.hitbox.clone(); tpl.hitboxes = obj.hitboxes.clone(); tpl.tags = obj.tags.clone();
        }
        if let Some(sp) = self.engine.sprites.get_mut(si) {
            sp.current_costume = ci; sp.hitbox = obj.hitbox.clone();
            sp.x = obj.x; sp.y = obj.y; sp.size = obj.size; sp.direction = obj.direction; sp.visible = obj.visible;
        }
        if let Some(tex) = self.textures.get(&(si, ci)) {
            let [tw, th] = tex.size();
            self.engine.set_costume_texture_metrics(si, ci, tw, th);
        }
        if !self.playing {
            let atlas_preview = obj.animations.iter().find_map(|a| {
                (a.costume_index == ci).then(|| a.frames.first()).flatten().and_then(|f| match f {
                    rusti_player::animation::AnimFrameRef::Atlas(af) => Some((a.name.clone(), *af)),
                    _ => None,
                })
            });
            let ns = obj.costumes.get(ci).and_then(|c| c.nine_slice);
            let rml_init_cat = obj.rml_sprite.as_ref().and_then(|_| {
                obj.category_defs.iter().find(|c| c.name.eq_ignore_ascii_case("default")).or_else(|| obj.category_defs.first())
            });
            for inst in self.engine.pool.items.values_mut().filter(|i| i.template_idx == si) {
                inst.x = obj.x; inst.y = obj.y; inst.size_pct = obj.size; inst.direction = obj.direction; inst.visible = obj.visible;
                inst.hitbox = obj.hitbox.clone(); inst.hitboxes = obj.hitboxes.clone(); inst.tags = obj.tags.clone();
                inst.current_costume = ci; inst.nine_slice = ns;
                if let Some(cd) = rml_init_cat {
                    inst.active_pivot = Some(cd.pivot);
                    inst.hitbox = cd.hitbox.clone();
                    inst.hitboxes = cd.sensors.clone();
                    inst.anim.current_anim = Some(cd.name.clone());
                    inst.anim.active_atlas_frame = None;
                } else {
                    inst.active_pivot = None;
                    match &atlas_preview {
                        Some((name, af)) => { inst.anim.current_anim = Some(name.clone()); inst.anim.active_atlas_frame = Some(*af); }
                        None => { inst.anim.current_anim = None; inst.anim.active_atlas_frame = None; }
                    }
                }
            }
        }
    }

    pub fn sync_all_previews_when_stopped(&mut self) {
        if self.playing { return; }
        for si in 0..self.engine.project.objects.len() { self.sync_object_preview(si); }
    }

    /// Invalidates and reloads textures, raw images, SVG cache, metrics and GL textures for ONLY object `si`.
    pub fn reload_object_textures_now(&mut self, ctx: &egui::Context, si: usize) {
        if !self.textures_loaded { self.ensure_textures(ctx); return; }
        rusti_player::svg_dynamic::gui_sync::reload_object_costumes_with_dynamic_svg(ctx, &mut self.engine, si, &mut self.textures, &mut self.raw_images, &self.gl_cache, &mut self.svg_cache, "ed_tex");
        self.sync_object_preview(si);
    }

    pub fn ensure_textures(&mut self, ctx: &egui::Context) {
        let was_loaded = self.textures_loaded;
        sync_costumes_with_dynamic_svg(ctx, &mut self.engine, &mut self.textures, &mut self.raw_images, &mut self.svg_cache, &mut self.textures_loaded, "ed_tex");
        if !was_loaded && self.textures_loaded && !self.playing { self.sync_all_previews_when_stopped(); }
        self.sync_egui_texture_filters(ctx);
    }

    pub fn request_dynamic_svg_upgrade(&mut self, ctx: &egui::Context, key: (usize, usize), needed_px: f32) {
        tick_dynamic_svgs(ctx, &mut self.engine, &mut self.textures, &mut self.raw_images, &self.gl_cache, &mut self.svg_cache, 1.0, 1.0, "ed_tex", Some((key, needed_px)));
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
        let (final_w, view_h) = if avail_w / max_h > aspect { (max_h * aspect, max_h) } else { (avail_w, avail_w / aspect) };
        let box_h = view_h.max(if aspect < 1.0 { max_h } else { view_h });
        let base_scale = final_w / sw;
        let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, box_h), egui::Sense::click());
        let stage_rect = Rect::from_center_size(outer_rect.center(), Vec2::new(final_w, view_h));
        let center = stage_rect.center();
        let (raw_dt, vm_ms) = if self.playing {
            let now = Instant::now(); let dt = now.duration_since(self.last_tick).as_secs_f32(); self.last_tick = now;
            self.sync_input(&ctx, stage_rect, base_scale);
            let t0 = Instant::now(); self.engine.step(dt); let ms = t0.elapsed().as_secs_f32() * 1000.0;
            ctx.request_repaint(); (dt, ms)
        } else { (0.0, 0.0) };
        let cam_scale = self.engine.camera.scale;
        tick_dynamic_svgs(&ctx, &mut self.engine, &mut self.textures, &mut self.raw_images, &self.gl_cache, &mut self.svg_cache, cam_scale, base_scale, "ed_tex", None);

        let render_t0 = Instant::now();
        let outer_painter = ui.painter_at(outer_rect);
        outer_painter.rect_filled(outer_rect, 6.0, Color32::from_rgb(10, 14, 12));

        let painter = ui.painter_at(stage_rect);
        let stage_bg = self.engine.active_room().and_then(|r| r.background_color)
            .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a)).unwrap_or(Color32::from_rgb(31, 41, 37));
        painter.rect_filled(stage_rect, 4.0, stage_bg);
        if self.engine.active_room().is_none() { self.draw_tilemap(&painter, center, base_scale); }

        let cam = &self.engine.camera;
        let view = StageCameraView {
            cam_x: cam.x, cam_y: cam.y, cam_dir_deg: cam.dir, cam_scale: cam.scale,
            center_x: center.x, center_y: center.y, base_scale,
        };
        let gui_view = StageCameraView::neutral_gui_zoomed(center.x, center.y, base_scale, self.engine.gui_zoom);
        SpriteGlCache::request_delete_atlas(&self.gl_cache, self.engine.atlases.take_pending_gl_free());
        self.batch_scratch.fx_time = self.engine.elapsed;
        self.batch_scratch.post_fx = self.engine.post_fx_snapshot();
        let scale_opt = self.batch_scratch.post_fx.as_ref().map(|_| (&self.scale_cache, 1.0_f32, 1.0_f32));
        let assets = SceneRenderAssets {
            project: &self.engine.project, costume_metrics: &self.engine.costume_metrics,
            textures: &self.textures, raw_images: &self.raw_images,
            gl_cache: &self.gl_cache, surf_cache: &self.surf_cache, text_cache: &self.text_cache,
            external_atlases: &self.engine.atlases.images, smooth_textures: self.engine.smooth_textures_runtime,
        };
        let batch_stats = if let Some(room) = self.engine.room_state.active_room_idx.and_then(|i| self.engine.project.rooms.get(i)) {
            let (vp_sz, rm_sz) = ((self.engine.stage_w, self.engine.stage_h), (self.engine.room_width(), self.engine.room_height()));
            rusti_player::renderer_room_gl::render_room_scene_batched_scaled(
                &painter, stage_rect, room, vp_sz, rm_sz, &self.engine.templates, &self.engine.tilemaps, &mut self.engine.surfaces,
                &self.engine.pool.items, &mut self.batch_scratch, self.engine.draw_queue.commands(), self.engine.gui_draw_queue.commands(),
                view, gui_view, &assets, &self.room_bg_cache, scale_opt,
            )
        } else {
            render_scene_batched_scaled(
                &painter, stage_rect, &mut self.engine.surfaces, &self.engine.pool.items, &mut self.batch_scratch,
                self.engine.draw_queue.commands(), self.engine.gui_draw_queue.commands(), view, gui_view, &assets, scale_opt,
            )
        };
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
        self.engine.perf_snapshot = self.perf.snapshot(raw_dt);

        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} · {:.0}×{:.0} · {} · Cam ({:.0}, {:.0})", if self.playing { "En vivo" } else { "Vista previa" }, self.engine.stage_w, self.engine.stage_h, self.perf.format_viewport_summary(self.playing), self.engine.camera.x, self.engine.camera.y)).monospace().small().weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.checkbox(&mut self.show_all_hitboxes, "Ver hitboxes"); });
        });
    }

    fn sync_input(&mut self, ctx: &egui::Context, stage_rect: Rect, base_scale: f32) {
        ctx.input(|i| {
            rusti_blocks::key_picker::sync_egui_keys(i, &mut self.engine.input);
            rusti_player::text_input::capture_egui_text_events(i, &mut self.engine.input);
            if let Some(pos) = i.pointer.hover_pos() {
                let c = stage_rect.center();
                let (dx, dy) = (pos.x - c.x, -(pos.y - c.y));
                let inv_base = 1.0 / base_scale.max(0.0001);
                let inv_gui = inv_base / self.engine.gui_zoom.clamp(0.1, 8.0);
                self.engine.input.gui_mouse_x = dx * inv_gui;
                self.engine.input.gui_mouse_y = dy * inv_gui;
                let inv = inv_base / self.engine.camera.scale.max(0.0001);
                let rad = self.engine.camera.dir.to_radians();
                let (rx, ry) = (dx * inv, dy * inv);
                self.engine.input.mouse_x = rx * rad.cos() - ry * rad.sin() + self.engine.camera.x;
                self.engine.input.mouse_y = rx * rad.sin() + ry * rad.cos() + self.engine.camera.y;
            }
            self.engine.input.mouse_down = i.pointer.primary_down();
        });
    }

    fn world_to_screen(&self, wx: f32, wy: f32, center: Pos2, base_scale: f32) -> Pos2 {
        let cam = &self.engine.camera;
        let (dx, dy, rad) = (wx - cam.x, wy - cam.y, (-cam.dir).to_radians());
        let (rx, ry) = (dx * rad.cos() - dy * rad.sin(), dx * rad.sin() + dy * rad.cos());
        Pos2::new(center.x + rx * cam.scale * base_scale, center.y - ry * cam.scale * base_scale)
    }

    fn draw_tilemap(&self, painter: &egui::Painter, center: Pos2, base_scale: f32) {
        let Some(map) = self.engine.tilemaps.get(self.engine.active_tilemap) else { return; };
        let ts = map.tile_size * self.engine.camera.scale * base_scale;
        for layer in &map.layers {
            if !layer.visible { continue; }
            for r in 0..map.rows {
                for c in 0..map.cols {
                    let tid = layer.data.get(r * map.cols + c).copied().unwrap_or(0);
                    if tid == 0 { continue; }
                    let col = map.palette_entry(tid).and_then(|p| p.color.as_deref()).and_then(parse_hex_color)
                        .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a)).unwrap_or(Color32::from_rgb(92, 141, 118));
                    let (wx, wy) = physics::tile_to_world(c as isize, r as isize, map);
                    painter.rect_filled(Rect::from_center_size(self.world_to_screen(wx, wy, center, base_scale), Vec2::splat(ts + 0.5)), 0.0, col);
                }
            }
        }
    }

    fn draw_tilemap_hitboxes(&self, painter: &egui::Painter, center: Pos2, base_scale: f32) {
        if !self.show_all_hitboxes { return; }
        let fill = Color32::from_rgba_unmultiplied(92, 210, 170, 32);
        let stroke = Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(118, 240, 198, 185));
        for (map, ox, oy) in self.engine.active_room_tilemaps() {
            let ts = map.tile_size * self.engine.camera.scale * base_scale;
            for r in 0..map.rows { for c in 0..map.cols {
                if physics::is_tile_cell_solid(map, c as isize, r as isize) {
                    let (wx, wy) = physics::tile_to_world(c as isize, r as isize, map);
                    let rect = Rect::from_center_size(self.world_to_screen(wx + ox, wy + oy, center, base_scale), Vec2::splat(ts));
                    painter.rect_filled(rect, 0.0, fill); painter.rect_stroke(rect, 0.0, stroke);
                }
            } }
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
        let eff_hb = inst.map(physics::effective_hitbox_for_instance);
        let primary_ref = eff_hb.as_deref().unwrap_or(&sp.hitbox);
        let active = physics::active_hitboxes_world(
            sp.x, sp.y, sp.size, primary_ref, primary_en && show_primary, extras,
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
