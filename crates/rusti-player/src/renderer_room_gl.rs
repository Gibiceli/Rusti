//! GPU batch renderer for multi-scene `Room`s interleaving all 4 layer kinds by `depth`.

use crate::draw_2d::{BlendMode, DrawCommand};
use crate::draw_gui::gl_draw::SceneRenderAssets;
use crate::instances::{Instance, ObjectTemplate};
use crate::renderer_batch::{BatchTextureKey, SceneBatchScratch};
use crate::renderer_batch_gl::{emit_egui_fallback, push_draw_command_to_batch, push_instance_to_batch, BatchFrameStats};
use crate::renderer_primitives::StageCameraView;
use crate::renderer_shaders::RawSpriteImage;
use crate::renderer_surfaces::{execute_surface_pass_gl, prepare_surface_pass};
use crate::room_bg_gl::RoomBgGlCache;
use crate::room_render::{build_room_draw_order, push_room_layer_to_batch, RoomDrawItem, RoomView};
use crate::rooms::RoomDef;
use crate::surfaces::SurfaceManager;
use crate::tilemap::TilemapData;
use eframe::egui::{self, PaintCallback, Rect};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[allow(clippy::too_many_arguments)]
pub fn render_room_scene_batched(
    painter: &egui::Painter,
    stage_rect: Rect,
    room: &RoomDef,
    viewport_size: (f32, f32),
    room_size: (f32, f32),
    templates: &[ObjectTemplate],
    tilemaps: &[TilemapData],
    surfaces: &mut SurfaceManager,
    instances: &HashMap<u64, Instance>,
    scratch: &mut SceneBatchScratch,
    world_cmds: &[DrawCommand],
    gui_cmds: &[DrawCommand],
    world_view: StageCameraView,
    gui_view: StageCameraView,
    assets: &SceneRenderAssets<'_>,
    bg_cache: &Arc<Mutex<RoomBgGlCache>>,
) -> BatchFrameStats {
    render_room_scene_batched_scaled(painter, stage_rect, room, viewport_size, room_size, templates, tilemaps, surfaces, instances, scratch, world_cmds, gui_cmds, world_view, gui_view, assets, bg_cache, None)
}

#[allow(clippy::too_many_arguments)]
pub fn render_room_scene_batched_scaled(
    painter: &egui::Painter,
    stage_rect: Rect,
    room: &RoomDef,
    viewport_size: (f32, f32),
    room_size: (f32, f32),
    templates: &[ObjectTemplate],
    tilemaps: &[TilemapData],
    surfaces: &mut SurfaceManager,
    instances: &HashMap<u64, Instance>,
    scratch: &mut SceneBatchScratch,
    world_cmds: &[DrawCommand],
    gui_cmds: &[DrawCommand],
    world_view: StageCameraView,
    gui_view: StageCameraView,
    assets: &SceneRenderAssets<'_>,
    bg_cache: &Arc<Mutex<RoomBgGlCache>>,
    scale_opt: Option<(&Arc<Mutex<crate::renderer_scale_gl::StageScaleGlCache>>, f32, f32)>,
) -> BatchFrameStats {
    let surf_pass = prepare_surface_pass(surfaces, assets, scratch.fx_time);
    let bg_sizes = bg_cache.lock().ok().map(|mut c| c.sync_for_room_with_tilemaps(&assets.project.root_path, room, tilemaps));
    let batch_arc = Arc::clone(&scratch.batch_list);
    let rv = RoomView {
        cam_x: world_view.cam_x,
        cam_y: world_view.cam_y,
        cam_dir_deg: world_view.cam_dir_deg,
        cam_scale: world_view.cam_scale,
        center_x: world_view.center_x,
        center_y: world_view.center_y,
        base_scale: world_view.base_scale,
    };

    let (stats, used_raw, used_atlas, fonts_snapshot, gui_batch_start) = {
        let Ok(mut batch_list) = batch_arc.lock() else { return BatchFrameStats::default() };
        batch_list.clear();
        batch_list.fx_time = scratch.fx_time;
        scratch.font_keys.clear();

        let order = build_room_draw_order(room, instances, world_cmds);
        for (_, _, _, item) in order {
            match item {
                RoomDrawItem::RoomLayer(li) => {
                    push_room_layer_to_batch(
                        &mut batch_list,
                        &room.layers[li],
                        room_size,
                        viewport_size,
                        templates,
                        tilemaps,
                        assets.costume_metrics,
                        bg_sizes.as_ref(),
                        rv,
                    );
                }
                RoomDrawItem::Instance(id) => {
                    if let Some(inst) = instances.get(&id) {
                        push_instance_to_batch(&mut batch_list, world_view, inst, assets);
                    }
                }
                RoomDrawItem::Primitive(pi) => {
                    push_draw_command_to_batch(&mut batch_list, &mut scratch.font_keys, &world_cmds[pi], world_view, assets);
                }
            }
        }
        let gui_batch_start = batch_list.batches.len();
        for cmd in gui_cmds {
            push_draw_command_to_batch(&mut batch_list, &mut scratch.font_keys, cmd, gui_view, assets);
        }
        let stats = BatchFrameStats { draw_calls: batch_list.draw_calls(), triangles: batch_list.triangle_count() };
        let has_gl_pending = assets.gl_cache.lock().is_ok_and(|c| c.has_pending_clear())
            || bg_cache.lock().is_ok_and(|c| c.has_pending_clear()) || assets.text_cache.lock().is_ok_and(|c| c.has_pending_clear());
        if surf_pass.is_none() && batch_list.is_empty() && !has_gl_pending { return stats; }
        if assets.gl_cache.lock().is_ok_and(|c| c.failed) {
            if !batch_list.is_empty() { emit_egui_fallback(painter, &batch_list, &scratch.font_keys, assets); }
            return stats;
        }
        let mut used_raw: HashMap<(usize, usize), Arc<RawSpriteImage>> = HashMap::new();
        let mut used_atlas: HashMap<String, Arc<crate::runtime_atlas::ExternalImageData>> = HashMap::new();
        for b in &batch_list.batches {
            match &b.key {
                BatchTextureKey::Sprite(si, ci) => if !used_raw.contains_key(&(*si, *ci)) {
                    if let Some(img) = assets.raw_images.get(&(*si, *ci)) { used_raw.insert((*si, *ci), Arc::clone(img)); }
                },
                BatchTextureKey::ExternalAtlas(k) => if !used_atlas.contains_key(k) {
                    if let Some(img) = assets.external_atlases.get(k) { used_atlas.insert(k.clone(), Arc::clone(img)); }
                },
                _ => {}
            }
        }
        let fonts_snapshot = if scratch.font_keys.is_empty() { HashMap::new() } else { scratch.font_keys.clone() };
        (stats, used_raw, used_atlas, fonts_snapshot, gui_batch_start)
    };

    let (gl_cache, surf_cache, text_cache, bg_cache_gl, smooth) = (
        Arc::clone(assets.gl_cache), Arc::clone(assets.surf_cache),
        Arc::clone(assets.text_cache), Arc::clone(bg_cache), assets.smooth_textures,
    );
    let sprite_smooth: Vec<bool> = (0..assets.project.objects.len())
        .map(|si| crate::vm_visuals::effective_sprite_smooth(assets.project, si, smooth)).collect();
    let scale_cb = scale_opt.map(|(c, rs, aa)| (Arc::clone(c), rs, aa));
    let post_fx = scratch.post_fx.clone();
    let cb = egui_glow::CallbackFn::new(move |info, gl_painter| {
        let gl = gl_painter.gl();
        unsafe {
            if let Some(ref pass) = surf_pass { execute_surface_pass_gl(gl, pass, &surf_cache, &gl_cache, &text_cache); }
            let (Ok(mut sc), Ok(mut tc), Ok(mut surfs), Ok(mut bgc)) = (gl_cache.lock(), text_cache.lock(), surf_cache.lock(), bg_cache_gl.lock()) else { return };
            sc.flush_pending_clear(gl); tc.flush_pending_clear(gl); surfs.flush_pending_clear(gl); bgc.flush_pending_clear(gl);
            let Ok(batch_list) = batch_arc.lock() else { return };
            if batch_list.is_empty() { return; }
            let force_fbo = post_fx.as_ref().is_some_and(|p| p.screen.is_active());
            let vp = info.viewport;
            let cb_rect = [vp.min.x, vp.min.y, vp.width().max(1.0), vp.height().max(1.0)];
            let mut scaled_active = false;
            if let Some((ref sc_cache, rs, _)) = scale_cb {
                if let Ok(mut scl) = sc_cache.lock() { scaled_active = scl.begin_fx(gl, &info, rs, force_fbo); }
            }
            let mask_tex = post_fx.as_ref().and_then(|p| p.screen.rain_mask_surface.as_deref()).and_then(|n| surfs.ensure_filter_and_get_tex(gl, n, true));
            if !sc.prepare_batch_draw(gl, cb_rect, &batch_list.vertices) {
                if scaled_active {
                    if let Some((ref sc_cache, _, aa)) = scale_cb {
                        if let Ok(mut scl) = sc_cache.lock() { scl.end_and_composite_fx(gl, aa, post_fx.as_ref(), mask_tex, cb_rect, world_view); }
                    }
                }
                return;
            }
            let (mut cur_key, mut cur_blend, mut cur_tex, mut cur_ts, mut light_done) = (None::<&BatchTextureKey>, None::<BlendMode>, None::<glow::Texture>, [1.0_f32, 1.0_f32], false);
            for (bi, batch) in batch_list.batches.iter().enumerate() {
                if !light_done && bi >= gui_batch_start {
                    light_done = true;
                    if let (Some(ref pfx), Some((ref sc_cache, _, _))) = (&post_fx, &scale_cb) {
                        if pfx.lighting.is_active() { if let Ok(mut scl) = sc_cache.lock() {
                            scl.draw_lighting_multiply(gl, cb_rect, &pfx.lighting, world_view);
                            sc.rebind_batch_program(gl, cur_blend.unwrap_or(BlendMode::Normal)); cur_key = None;
                        } }
                    }
                }
                if batch.vert_count < 3 { continue; }
                if cur_key != Some(&batch.key) {
                    let (tex_opt, ts) = match &batch.key {
                        BatchTextureKey::Sprite(si, ci) => {
                            let sp_s = sprite_smooth.get(*si).copied().unwrap_or(smooth);
                            used_raw.get(&(*si, *ci)).map_or((None, [1.0, 1.0]), |img| (sc.ensure_texture(gl, (*si, *ci), img, sp_s), [img.width as f32, img.height as f32]))
                        }
                        BatchTextureKey::Background(name) | BatchTextureKey::Tilemap(name) => (bgc.ensure_texture(gl, name, smooth), [1.0, 1.0]),
                        BatchTextureKey::Font(name) => (fonts_snapshot.get(name).and_then(|font| tc.ensure_gl_texture(gl, font, font.effective_smooth(smooth))), [1.0, 1.0]),
                        BatchTextureKey::Surface(name) => (surfs.ensure_filter_and_get_tex(gl, name, smooth), [1.0, 1.0]),
                        BatchTextureKey::ExternalAtlas(k) => used_atlas.get(k).map_or((None, [1.0, 1.0]), |img| (sc.ensure_atlas_texture(gl, k, img, smooth), [img.width as f32, img.height as f32])),
                        BatchTextureKey::Solid => (sc.ensure_white_texture(gl), [1.0, 1.0]),
                    };
                    cur_key = Some(&batch.key); cur_tex = tex_opt; cur_ts = ts;
                    if let Some(tex) = tex_opt { gl.active_texture(glow::TEXTURE0); gl.bind_texture(glow::TEXTURE_2D, Some(tex)); }
                }
                let Some(tex) = cur_tex else { continue };
                if let Some(fx_i) = batch.fx_idx {
                    if let Some(draw) = batch_list.fx_items.get(fx_i) {
                        let ok = sc.fx_gl.draw_fx_range(gl, tex, cb_rect, batch.vert_start as i32, batch.vert_count as i32, draw, batch.blend_mode, batch_list.fx_time, cur_ts);
                        sc.rebind_batch_program(gl, cur_blend.unwrap_or(BlendMode::Normal));
                        if ok { continue; }
                    }
                }
                if cur_blend != Some(batch.blend_mode) { sc.set_blend_state(gl, batch.blend_mode); cur_blend = Some(batch.blend_mode); }
                gl.draw_arrays(glow::TRIANGLES, batch.vert_start as i32, batch.vert_count as i32);
            }
            if !light_done {
                if let (Some(ref pfx), Some((ref sc_cache, _, _))) = (&post_fx, &scale_cb) {
                    if pfx.lighting.is_active() { if let Ok(mut scl) = sc_cache.lock() { scl.draw_lighting_multiply(gl, cb_rect, &pfx.lighting, world_view); } }
                }
            }
            sc.finish_batch_draw(gl);
            if scaled_active {
                if let Some((ref sc_cache, _, aa)) = scale_cb {
                    if let Ok(mut scl) = sc_cache.lock() { scl.end_and_composite_fx(gl, aa, post_fx.as_ref(), mask_tex, cb_rect, world_view); }
                }
            }
        }
    });
    painter.add(PaintCallback { rect: stage_rect, callback: Arc::new(cb) });
    stats
}

