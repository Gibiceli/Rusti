use crate::bitmap_font_data::BitmapFont;
use crate::draw_2d::{build_draw_order, build_world_triangles, BlendMode, DrawCommand, DrawItem, DrawKind};
use crate::draw_gui::gl_draw::{build_nineslice_view_verts, build_sprite_at_view_quad, SceneRenderAssets};
use crate::instances::Instance;
use crate::nineslice::{build_nineslice_instance_verts, resolve_instance_nineslice};
use crate::renderer_batch::{BatchList, BatchTextureKey, BATCH_VERTEX_FLOATS};
use crate::renderer_primitives::{apply_blend_mode, StageCameraView};
use crate::renderer_shaders::RawSpriteImage;
use crate::renderer_surfaces::{execute_surface_pass_gl, prepare_surface_pass};
use crate::renderer_text::build_text_view_verts;
use crate::surfaces::SurfaceManager;
use crate::vm_visuals::compute_sprite_quad;
use eframe::egui::{self, Color32, Mesh, PaintCallback, Pos2, Rect, Shape};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::Arc;

/// Estadísticas emitidas por el pase único de batching del frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BatchFrameStats {
    pub draw_calls: usize,
    pub triangles: usize,
}

fn push_instance_to_batch(
    batch: &mut BatchList,
    view: StageCameraView,
    sp: &Instance,
    assets: &SceneRenderAssets<'_>,
) {
    if sp.is_stage || !sp.visible || sp.alpha <= 0.001 {
        return;
    }
    let Some(def) = assets.project.objects.get(sp.template_idx) else { return };
    let key = (sp.template_idx, sp.current_costume);
    let (Some(raw), Some(cref)) = (assets.raw_images.get(&key), def.costumes.get(sp.current_costume)) else {
        return;
    };
    let (world_w, world_h, px, py) =
        crate::costume_metrics::costume_world_metrics(cref, Some((raw.width as f32, raw.height as f32)));
    let screen_pos = view.world_to_screen(sp.x, sp.y);
    let sprite_rot = if sp.rotation_style == "don't rotate" || sp.rotation_style == "left-right" {
        0.0
    } else {
        sp.direction - 90.0
    };
    let flip_x_lr = sp.rotation_style == "left-right" && sp.direction < 0.0;
    let angle_rad = (sprite_rot + view.cam_dir_deg).to_radians();

    if let Some(slice) = resolve_instance_nineslice(sp, Some(cref)).filter(|s| s.is_active()) {
        let verts = build_nineslice_instance_verts(
            world_w, world_h, px, py, sp.size_pct, sp.scale_x, sp.scale_y, flip_x_lr,
            slice, screen_pos.x, screen_pos.y, angle_rad, view.cam_scale, view.base_scale,
        );
        batch.push_verts_4f(
            BatchTextureKey::Sprite(key.0, key.1), sp.blend_mode, &verts,
            sp.tint, sp.alpha, sp.flash_color, sp.flash_amount,
        );
        return;
    }
    let quad = compute_sprite_quad(
        world_w, world_h, px, py, sp.size_pct, sp.scale_x, sp.scale_y, flip_x_lr,
        screen_pos.x, screen_pos.y, angle_rad, view.cam_scale, view.base_scale,
    );
    batch.push_quad(
        BatchTextureKey::Sprite(key.0, key.1), sp.blend_mode, quad,
        sp.tint, sp.alpha, sp.flash_color, sp.flash_amount,
    );
}

fn push_draw_command_to_batch(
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

fn emit_egui_fallback(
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
                let tid = tc.ensure_egui_texture(painter.ctx(), font, assets.smooth_textures);
                Mesh::with_texture(tid)
            }
            BatchTextureKey::Solid => Mesh::default(),
            BatchTextureKey::Surface(_) => continue,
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

/// Construye y envía en un ÚNICO `egui_glow::CallbackFn` por frame: pases FBO pendientes + Mundo + GUI.
#[allow(clippy::too_many_arguments)]
pub fn render_scene_batched(
    painter: &egui::Painter,
    stage_rect: Rect,
    surfaces: &mut SurfaceManager,
    instances: &HashMap<u64, Instance>,
    order: &[u64],
    world_cmds: &[DrawCommand],
    gui_cmds: &[DrawCommand],
    world_view: StageCameraView,
    gui_view: StageCameraView,
    assets: &SceneRenderAssets<'_>,
) -> BatchFrameStats {
    let surf_pass = prepare_surface_pass(surfaces, assets);

    let mut batch_list = BatchList::new();
    let mut fonts: HashMap<String, Arc<BitmapFont>> = HashMap::new();
    let items = build_draw_order(
        order.iter().enumerate().filter_map(|(i, &id)| instances.get(&id).map(|inst| (i, inst.depth, id))),
        world_cmds,
    );
    for item in items {
        match item {
            DrawItem::Sprite { index } => {
                if let Some(inst) = instances.get(&order[index]) {
                    push_instance_to_batch(&mut batch_list, world_view, inst, assets);
                }
            }
            DrawItem::Primitive { index } => {
                push_draw_command_to_batch(&mut batch_list, &mut fonts, &world_cmds[index], world_view, assets);
            }
        }
    }
    for cmd in gui_cmds {
        push_draw_command_to_batch(&mut batch_list, &mut fonts, cmd, gui_view, assets);
    }

    let stats = BatchFrameStats {
        draw_calls: batch_list.draw_calls(),
        triangles: batch_list.triangle_count(),
    };

    if surf_pass.is_none() && batch_list.is_empty() {
        return stats;
    }

    let shader_failed = assets.gl_cache.lock().is_ok_and(|c| c.failed);
    if shader_failed {
        if !batch_list.is_empty() {
            emit_egui_fallback(painter, &batch_list, &fonts, assets);
        }
        return stats;
    }

    let mut used_raw: HashMap<(usize, usize), Arc<RawSpriteImage>> = HashMap::new();
    for b in &batch_list.batches {
        if let BatchTextureKey::Sprite(si, ci) = b.key {
            if !used_raw.contains_key(&(si, ci)) {
                if let Some(img) = assets.raw_images.get(&(si, ci)) {
                    used_raw.insert((si, ci), Arc::clone(img));
                }
            }
        }
    }

    let gl_cache = Arc::clone(assets.gl_cache);
    let surf_cache = Arc::clone(assets.surf_cache);
    let text_cache = Arc::clone(assets.text_cache);
    let smooth = assets.smooth_textures;

    let cb = egui_glow::CallbackFn::new(move |info, gl_painter| {
        let gl = gl_painter.gl();
        unsafe {
            if let Some(ref pass) = surf_pass {
                execute_surface_pass_gl(gl, pass, &surf_cache, &gl_cache, &text_cache);
            }
            if batch_list.is_empty() {
                return;
            }
            let (Ok(mut sc), Ok(mut tc), Ok(mut surfs)) = (gl_cache.lock(), text_cache.lock(), surf_cache.lock()) else {
                return;
            };
            sc.flush_pending_clear(gl);
            tc.flush_pending_clear(gl);
            surfs.flush_pending_clear(gl);
            let vp = info.viewport;
            let cb_rect = [vp.min.x, vp.min.y, vp.width().max(1.0), vp.height().max(1.0)];
            if !sc.prepare_batch_draw(gl, cb_rect, &batch_list.vertices) {
                return;
            }
            let mut cur_key: Option<&BatchTextureKey> = None;
            let mut cur_blend: Option<BlendMode> = None;
            let mut bound_valid = false;
            for batch in &batch_list.batches {
                if batch.vert_count < 3 { continue; }
                if cur_key != Some(&batch.key) {
                    let tex_opt = match &batch.key {
                        BatchTextureKey::Sprite(si, ci) => {
                            used_raw.get(&(*si, *ci)).and_then(|img| sc.ensure_texture(gl, (*si, *ci), img, smooth))
                        }
                        BatchTextureKey::Font(name) => {
                            fonts.get(name).and_then(|font| tc.ensure_gl_texture(gl, font, smooth))
                        }
                        BatchTextureKey::Surface(name) => surfs.ensure_filter_and_get_tex(gl, name, smooth),
                        BatchTextureKey::Solid => sc.ensure_white_texture(gl),
                    };
                    cur_key = Some(&batch.key);
                    if let Some(tex) = tex_opt {
                        gl.active_texture(glow::TEXTURE0);
                        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                        bound_valid = true;
                    } else {
                        bound_valid = false;
                    }
                }
                if !bound_valid { continue; }
                if cur_blend != Some(batch.blend_mode) {
                    apply_blend_mode(gl, batch.blend_mode);
                    cur_blend = Some(batch.blend_mode);
                }
                gl.draw_arrays(glow::TRIANGLES, batch.vert_start as i32, batch.vert_count as i32);
            }
            sc.finish_batch_draw(gl);
        }
    });
    painter.add(PaintCallback { rect: stage_rect, callback: Arc::new(cb) });
    stats
}

