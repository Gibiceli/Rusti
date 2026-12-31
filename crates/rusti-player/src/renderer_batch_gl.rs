use crate::bitmap_font_data::BitmapFont;
use crate::draw_2d::{build_world_triangles, BlendMode, DrawCommand, DrawItem, DrawKind};
use crate::draw_gui::gl_draw::{build_nineslice_view_verts, build_sprite_at_view_quad, SceneRenderAssets};
use crate::instances::Instance;
use crate::nineslice::{build_nineslice_instance_verts, resolve_instance_nineslice};
use crate::renderer_batch::{BatchList, BatchTextureKey, SceneBatchScratch, BATCH_VERTEX_FLOATS};
use crate::renderer_primitives::StageCameraView;
use crate::renderer_shaders::RawSpriteImage;
use crate::renderer_surfaces::{execute_surface_pass_gl, prepare_surface_pass};
use crate::renderer_text::build_text_view_verts;
use crate::surfaces::SurfaceManager;
use eframe::egui::{self, Color32, Mesh, PaintCallback, Pos2, Rect, Shape};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::Arc;

/// Estadísticas emitidas por el pase único de batching del frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BatchFrameStats { pub draw_calls: usize, pub triangles: usize }

pub(crate) fn push_instance_to_batch(batch: &mut BatchList, view: StageCameraView, sp: &Instance, assets: &SceneRenderAssets<'_>) {
    if sp.is_stage || !sp.visible || sp.alpha <= 0.001 { return; }
    let Some(m) = assets.costume_metrics.get(sp.template_idx).and_then(|v| v.get(sp.current_costume)) else { return; };
    if !m.has_texture { return; }
    let screen_pos = view.world_to_screen(sp.x, sp.y);
    let sprite_rot = match sp.rotation_style.as_str() {
        "don't rotate" | "left-right" => 0.0,
        _ => sp.direction - 90.0,
    };
    let flip_x_lr = sp.rotation_style == "left-right" && sp.direction < 0.0;
    let angle_rad = if sprite_rot == 0.0 && view.cam_dir_deg == 0.0 {
        0.0
    } else {
        (sprite_rot + view.cam_dir_deg).to_radians()
    };

    if sp.anim.active_atlas_frame.is_none() && (sp.nine_slice.is_some() || m.has_nine_slice) {
        let cref = assets.project.objects.get(sp.template_idx).and_then(|d| d.costumes.get(sp.current_costume));
        if let Some(slice) = resolve_instance_nineslice(sp, cref).filter(|s| s.is_active()) {
            let (piv_x, piv_y) = sp.active_pivot.unwrap_or((m.pivot_x, m.pivot_y));
            let verts = build_nineslice_instance_verts(
                m.world_w, m.world_h, piv_x, piv_y, sp.size_pct, sp.scale_x, sp.scale_y, flip_x_lr,
                slice, screen_pos.x, screen_pos.y, angle_rad, view.cam_scale, view.base_scale,
            );
            batch.push_verts_4f(
                BatchTextureKey::Sprite(sp.template_idx, sp.current_costume), sp.blend_mode, &verts,
                sp.tint, sp.alpha, sp.flash_color, sp.flash_amount,
            );
            return;
        }
    }
    batch.push_costumed_instance_quad(sp, m, screen_pos.x, screen_pos.y, angle_rad, flip_x_lr, view.cam_scale, view.base_scale);
}

pub(crate) fn push_draw_command_to_batch(
    batch: &mut BatchList,
    fonts: &mut HashMap<String, Arc<BitmapFont>>,
    cmd: &DrawCommand,
    view: StageCameraView,
    assets: &SceneRenderAssets<'_>,
) {
    if cmd.alpha <= 0.001 {
        return;
    }
    match &cmd.kind {
        DrawKind::NineSlice {
            x, y, w, h, template_idx, costume_idx, slice, tint, flash_color, flash_amount,
        } => {
            let Some((key, _, verts)) =
                build_nineslice_view_verts(*x, *y, *w, *h, *template_idx, *costume_idx, *slice, view, assets)
            else { return };
            batch.push_verts_4f(
                BatchTextureKey::Sprite(key.0, key.1), cmd.blend_mode, &verts,
                *tint, cmd.alpha, *flash_color, *flash_amount,
            );
        }
        DrawKind::SpriteAt {
            x, y, w, h, template_idx, costume_idx, tint, flash_color, flash_amount,
        } => {
            let key = (*template_idx, *costume_idx);
            if !assets.raw_images.contains_key(&key) { return; }
            let Some(quad) = build_sprite_at_view_quad(*x, *y, *w, *h, view) else { return };
            batch.push_quad(
                BatchTextureKey::Sprite(key.0, key.1), cmd.blend_mode, quad,
                *tint, cmd.alpha, *flash_color, *flash_amount,
            );
        }
        DrawKind::Surface {
            name, x, y, width, height, scale_x, scale_y, tint, flash_color, flash_amount,
        } => {
            let (hw, hh) = (width.abs() * 0.5 * scale_x, height.abs() * 0.5 * scale_y);
            if hw.abs() <= 1e-4 || hh.abs() <= 1e-4 { return; }
            let (a, b) = (view.world_to_screen(x - hw, y + hh), view.world_to_screen(x + hw, y + hh));
            let (c, d) = (view.world_to_screen(x + hw, y - hh), view.world_to_screen(x - hw, y - hh));
            batch.push_surface_quad(
                name.clone(), cmd.blend_mode, [(a.x, a.y), (b.x, b.y), (c.x, c.y), (d.x, d.y)],
                *tint, cmd.alpha, *flash_color, *flash_amount,
            );
        }
        DrawKind::ExternalAtlasQuad { tex_key, quad, tint, flash_color, flash_amount, fx } => {
            if !assets.external_atlases.contains_key(tex_key) { return; }
            let sq = quad.map(|(wx, wy, u, v)| { let p = view.world_to_screen(wx, wy); (p.x, p.y, u, v) });
            batch.push_quad_fx(BatchTextureKey::ExternalAtlas(tex_key.clone()), cmd.blend_mode, sq, *tint, cmd.alpha, *flash_color, *flash_amount, fx.as_deref().cloned());
        }
        DrawKind::Text(td) => {
            if td.text.is_empty() { return; }
            let font = {
                let Ok(mut tc) = assets.text_cache.lock() else { return };
                tc.resolve_font(&assets.project.root_path, &td.font)
            };
            let verts = build_text_view_verts(&font, td, view);
            if verts.len() < 12 { return; }
            let font_key = font.name.clone();
            fonts.entry(font_key.clone()).or_insert(font);
            batch.push_verts_4f(
                BatchTextureKey::Font(font_key), cmd.blend_mode, &verts,
                cmd.color, cmd.alpha, [0.0, 0.0, 0.0], 0.0,
            );
        }
        _ => {
            if crate::draw_part::gl_part::try_push_part_command(batch, cmd, view, assets) {
                return;
            }
            let world_tris = build_world_triangles(&cmd.kind);
            if world_tris.len() < 3 { return; }
            let screen_pts: Vec<[f32; 2]> = world_tris
                .into_iter()
                .map(|[wx, wy]| {
                    let p = view.world_to_screen(wx, wy);
                    [p.x, p.y]
                })
                .collect();
            batch.push_solid_triangles(cmd.blend_mode, &screen_pts, cmd.color, cmd.alpha);
        }
    }
}

pub(crate) fn emit_egui_fallback(
    painter: &egui::Painter,
    batch_list: &BatchList,
    fonts: &HashMap<String, Arc<BitmapFont>>,
    assets: &SceneRenderAssets<'_>,
) {
    for batch in &batch_list.batches {
        if batch.vert_count < 3 { continue; }
        let start = batch.vert_start * BATCH_VERTEX_FLOATS;
        let end = start + batch.vert_count * BATCH_VERTEX_FLOATS;
        let slice = &batch_list.vertices[start..end];
        let mut mesh = match &batch.key {
            BatchTextureKey::Sprite(si, ci) => {
                let Some(tex) = assets.textures.get(&(*si, *ci)) else { continue };
                Mesh::with_texture(tex.id())
            }
            BatchTextureKey::Font(name) => {
                let Some(font) = fonts.get(name) else { continue };
                let Ok(mut tc) = assets.text_cache.lock() else { continue };
                let tid = tc.ensure_egui_texture(painter.ctx(), font, font.effective_smooth(assets.smooth_textures));
                Mesh::with_texture(tid)
            }
            BatchTextureKey::Solid => Mesh::default(),
            BatchTextureKey::Surface(_) | BatchTextureKey::Background(_) | BatchTextureKey::Tilemap(_) | BatchTextureKey::ExternalAtlas(_) => continue,
        };
        for v in slice.chunks_exact(BATCH_VERTEX_FLOATS) {
            let col = Color32::from_rgba_unmultiplied(
                (v[4].clamp(0.0, 1.0) * 255.0).round() as u8,
                (v[5].clamp(0.0, 1.0) * 255.0).round() as u8,
                (v[6].clamp(0.0, 1.0) * 255.0).round() as u8,
                (v[7].clamp(0.0, 1.0) * 255.0).round() as u8,
            );
            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(v[0], v[1]),
                uv: Pos2::new(v[2], v[3]),
                color: col,
            });
        }
        let mut i = 0u32;
        while i + 2 < mesh.vertices.len() as u32 {
            mesh.add_triangle(i, i + 1, i + 2);
            i += 3;
        }
        painter.add(Shape::mesh(mesh));
    }
}

/// Construye y envía en un ÚNICO `egui_glow::CallbackFn` por frame reutilizando `scratch`.
#[allow(clippy::too_many_arguments)]
pub fn render_scene_batched(
    painter: &egui::Painter,
    stage_rect: Rect,
    surfaces: &mut SurfaceManager,
    instances: &HashMap<u64, Instance>,
    scratch: &mut SceneBatchScratch,
    world_cmds: &[DrawCommand],
    gui_cmds: &[DrawCommand],
    world_view: StageCameraView,
    gui_view: StageCameraView,
    assets: &SceneRenderAssets<'_>,
) -> BatchFrameStats {
    render_scene_batched_scaled(painter, stage_rect, surfaces, instances, scratch, world_cmds, gui_cmds, world_view, gui_view, assets, None)
}

#[allow(clippy::too_many_arguments)]
pub fn render_scene_batched_scaled(
    painter: &egui::Painter,
    stage_rect: Rect,
    surfaces: &mut SurfaceManager,
    instances: &HashMap<u64, Instance>,
    scratch: &mut SceneBatchScratch,
    world_cmds: &[DrawCommand],
    gui_cmds: &[DrawCommand],
    world_view: StageCameraView,
    gui_view: StageCameraView,
    assets: &SceneRenderAssets<'_>,
    scale_opt: Option<(&std::sync::Arc<std::sync::Mutex<crate::renderer_scale_gl::StageScaleGlCache>>, f32, f32)>,
) -> BatchFrameStats {
    let surf_pass = prepare_surface_pass(surfaces, assets, scratch.fx_time);

    let batch_arc = Arc::clone(&scratch.batch_list);
    let mut all_same_depth = world_cmds.is_empty();
    let mut first_depth: Option<i32> = None;
    if all_same_depth {
        for inst in instances.values() {
            if inst.is_stage || !inst.visible || inst.alpha <= 0.001 { continue; }
            match first_depth {
                None => first_depth = Some(inst.depth),
                Some(d) if d != inst.depth => { all_same_depth = false; break; }
                _ => {}
            }
        }
    }

    let (stats, used_raw, used_atlas, fonts_snapshot, gui_batch_start) = {
        let Ok(mut batch_list) = batch_arc.lock() else { return BatchFrameStats::default(); };
        batch_list.clear(); batch_list.fx_time = scratch.fx_time; scratch.font_keys.clear();
        if all_same_depth {
            for inst in instances.values() { push_instance_to_batch(&mut batch_list, world_view, inst, assets); }
        } else {
            scratch.order_ids.clear(); scratch.order_ids.extend(instances.keys().copied());
            scratch.order_ids.sort_by_key(|id| { let inst = &instances[id]; (inst.depth, inst.id) });
            scratch.draw_keys.clear(); scratch.draw_items.clear();
            for (i, &id) in scratch.order_ids.iter().enumerate() { if instances.contains_key(&id) { scratch.draw_keys.push((instances[&id].depth, 0, id, DrawItem::Sprite { index: i })); } }
            for (i, cmd) in world_cmds.iter().enumerate() { scratch.draw_keys.push((cmd.depth, 1, cmd.seq, DrawItem::Primitive { index: i })); }
            scratch.draw_keys.sort_by_key(|k| (k.0, k.1, k.2));
            scratch.draw_items.extend(scratch.draw_keys.iter().map(|k| k.3));
            for &item in &scratch.draw_items {
                match item {
                    DrawItem::Sprite { index } => if let Some(inst) = instances.get(&scratch.order_ids[index]) { push_instance_to_batch(&mut batch_list, world_view, inst, assets); },
                    DrawItem::Primitive { index } => push_draw_command_to_batch(&mut batch_list, &mut scratch.font_keys, &world_cmds[index], world_view, assets),
                }
            }
        }
        let gui_batch_start = batch_list.batches.len();
        for cmd in gui_cmds { push_draw_command_to_batch(&mut batch_list, &mut scratch.font_keys, cmd, gui_view, assets); }
        let stats = BatchFrameStats { draw_calls: batch_list.draw_calls(), triangles: batch_list.triangle_count() };
        let has_gl_pending = assets.gl_cache.lock().is_ok_and(|c| c.has_pending_clear()) || assets.text_cache.lock().is_ok_and(|c| c.has_pending_clear());
        if surf_pass.is_none() && batch_list.is_empty() && !has_gl_pending { return stats; }
        if assets.gl_cache.lock().is_ok_and(|c| c.failed) {
            if !batch_list.is_empty() { emit_egui_fallback(painter, &batch_list, &scratch.font_keys, assets); }
            return stats;
        }
        let mut used_raw: HashMap<(usize, usize), Arc<RawSpriteImage>> = HashMap::new();
        let mut used_atlas: HashMap<String, Arc<crate::runtime_atlas::ExternalImageData>> = HashMap::new();
        for b in &batch_list.batches {
            match &b.key {
                BatchTextureKey::Sprite(si, ci) => if !used_raw.contains_key(&(*si, *ci)) { if let Some(img) = assets.raw_images.get(&(*si, *ci)) { used_raw.insert((*si, *ci), Arc::clone(img)); } },
                BatchTextureKey::ExternalAtlas(k) => if !used_atlas.contains_key(k) { if let Some(img) = assets.external_atlases.get(k) { used_atlas.insert(k.clone(), Arc::clone(img)); } },
                _ => {}
            }
        }
        let fonts_snapshot = if scratch.font_keys.is_empty() { HashMap::new() } else { scratch.font_keys.clone() };
        (stats, used_raw, used_atlas, fonts_snapshot, gui_batch_start)
    };
    let (gl_cache, surf_cache, text_cache, smooth) = (Arc::clone(assets.gl_cache), Arc::clone(assets.surf_cache), Arc::clone(assets.text_cache), assets.smooth_textures);
    let sprite_smooth: Vec<bool> = (0..assets.project.objects.len()).map(|si| crate::vm_visuals::effective_sprite_smooth(assets.project, si, smooth)).collect();
    let scale_cb = scale_opt.map(|(c, rs, aa)| (Arc::clone(c), rs, aa));
    let post_fx = scratch.post_fx.clone();
    let cb = egui_glow::CallbackFn::new(move |info, gl_painter| {
        let gl = gl_painter.gl();
        unsafe {
            if let Some(ref pass) = surf_pass { execute_surface_pass_gl(gl, pass, &surf_cache, &gl_cache, &text_cache); }
            let (Ok(mut sc), Ok(mut tc), Ok(mut surfs)) = (gl_cache.lock(), text_cache.lock(), surf_cache.lock()) else { return };
            sc.flush_pending_clear(gl); tc.flush_pending_clear(gl); surfs.flush_pending_clear(gl);
            let Ok(batch_list) = batch_arc.lock() else { return };
            if batch_list.is_empty() { return; }
            let force_fbo = post_fx.as_ref().is_some_and(|p| p.screen.is_active());
            let vp = info.viewport;
            let cb_rect = [vp.min.x, vp.min.y, vp.width().max(1.0), vp.height().max(1.0)];
            let mut scaled_active = false;
            if let Some((ref sc_cache, rs, _)) = scale_cb { if let Ok(mut scl) = sc_cache.lock() { scaled_active = scl.begin_fx(gl, &info, rs, force_fbo); } }
            let mask_tex = post_fx.as_ref().and_then(|p| p.screen.rain_mask_surface.as_deref()).and_then(|n| surfs.ensure_filter_and_get_tex(gl, n, true));
            if !sc.prepare_batch_draw(gl, cb_rect, &batch_list.vertices) {
                if scaled_active { if let Some((ref sc_cache, _, aa)) = scale_cb { if let Ok(mut scl) = sc_cache.lock() { scl.end_and_composite_fx(gl, aa, post_fx.as_ref(), mask_tex, cb_rect, world_view); } } }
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
                        BatchTextureKey::Sprite(si, ci) => used_raw.get(&(*si, *ci)).map_or((None, [1.0, 1.0]), |img| (sc.ensure_texture(gl, (*si, *ci), img, sprite_smooth.get(*si).copied().unwrap_or(smooth)), [img.width as f32, img.height as f32])),
                        BatchTextureKey::ExternalAtlas(k) => used_atlas.get(k).map_or((None, [1.0, 1.0]), |img| (sc.ensure_atlas_texture(gl, k, img, smooth), [img.width as f32, img.height as f32])),
                        BatchTextureKey::Font(name) => (fonts_snapshot.get(name).and_then(|font| tc.ensure_gl_texture(gl, font, font.effective_smooth(smooth))), [1.0, 1.0]),
                        BatchTextureKey::Surface(name) => (surfs.ensure_filter_and_get_tex(gl, name, smooth), [1.0, 1.0]),
                        BatchTextureKey::Background(_) | BatchTextureKey::Tilemap(_) => (None, [1.0, 1.0]),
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
            if scaled_active { if let Some((ref sc_cache, _, aa)) = scale_cb { if let Ok(mut scl) = sc_cache.lock() { scl.end_and_composite_fx(gl, aa, post_fx.as_ref(), mask_tex, cb_rect, world_view); } } }
        }
    });
    painter.add(PaintCallback { rect: stage_rect, callback: Arc::new(cb) });
    stats
}

