use crate::bitmap_font_data::BitmapFont;
use crate::draw_2d::{build_world_triangles, BlendMode, DrawKind};
use crate::draw_gui::gl_draw::{build_nineslice_view_verts, build_sprite_at_view_quad, SceneRenderAssets};
use crate::renderer_primitives::{restore_blend_state, StageCameraView};
use crate::renderer_shaders::{RawSpriteImage, SpriteGlCache};
use crate::renderer_text::build_text_view_verts;
use crate::surfaces::{SurfaceManager, SurfacePassOp};
use eframe::egui::{self, PaintCallback, Rect};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};

struct GlSurfaceEntry {
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    width: u32,
    height: u32,
    smooth: bool,
}

#[derive(Default)]
pub struct SurfaceGlCache {
    entries: HashMap<String, GlSurfaceEntry>,
    pending_clear: bool,
}

impl SurfaceGlCache {
    pub fn new_shared() -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self::default()))
    }

    pub fn request_clear(cache: &Arc<Mutex<Self>>) {
        if let Ok(mut guard) = cache.lock() {
            guard.pending_clear = true;
        }
    }

    unsafe fn clear_all(&mut self, gl: &glow::Context) {
        for (_, entry) in self.entries.drain() {
            gl.delete_framebuffer(entry.fbo);
            gl.delete_texture(entry.tex);
        }
        self.pending_clear = false;
    }

    unsafe fn remove_entry(&mut self, gl: &glow::Context, name: &str) {
        if let Some(entry) = self.entries.remove(name) {
            gl.delete_framebuffer(entry.fbo);
            gl.delete_texture(entry.tex);
        }
    }

    unsafe fn create_or_resize(&mut self, gl: &glow::Context, name: &str, w: u32, h: u32, smooth: bool) {
        if let Some(ex) = self.entries.get_mut(name) {
            if ex.width == w && ex.height == h {
                if ex.smooth != smooth {
                    gl.bind_texture(glow::TEXTURE_2D, Some(ex.tex));
                    apply_surface_filter(gl, smooth);
                    gl.bind_texture(glow::TEXTURE_2D, None);
                    ex.smooth = smooth;
                }
                return;
            }
        }
        self.remove_entry(gl, name);
        let (Ok(tex), Ok(fbo)) = (gl.create_texture(), gl.create_framebuffer()) else { return };
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        apply_surface_filter(gl, smooth);
        gl.tex_image_2d(
            glow::TEXTURE_2D, 0, glow::RGBA as i32, w as i32, h as i32, 0,
            glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            gl.delete_framebuffer(fbo);
            gl.delete_texture(tex);
            return;
        }
        gl.viewport(0, 0, w as i32, h as i32);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
        self.entries.insert(name.to_string(), GlSurfaceEntry { fbo, tex, width: w, height: h, smooth });
    }
}

unsafe fn apply_surface_filter(gl: &glow::Context, smooth: bool) {
    let f = if smooth { glow::LINEAR } else { glow::NEAREST } as i32;
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, f);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, f);
}

enum PreparedOp {
    CreateOrResize { name: String, width: u32, height: u32 },
    Clear { name: String, rgba: [f32; 4] },
    DrawSolid { name: String, verts: Vec<f32>, color: [f32; 4], blend_mode: BlendMode },
    DrawTextured {
        name: String, tex_key: (usize, usize), raw_img: Arc<RawSpriteImage>, verts: Vec<f32>,
        tint: [f32; 3], flash_color: [f32; 3], flash_amount: f32, alpha: f32, blend_mode: BlendMode,
    },
    DrawText { name: String, font: Arc<BitmapFont>, verts: Vec<f32>, tint: [f32; 3], alpha: f32, blend_mode: BlendMode },
    Free { name: String },
}

fn prepare_ops(
    ops: Vec<SurfacePassOp>,
    sizes: &mut HashMap<String, (u32, u32)>,
    assets: &SceneRenderAssets<'_>,
) -> Vec<PreparedOp> {
    let mut out = Vec::with_capacity(ops.len());
    for op in ops {
        match op {
            SurfacePassOp::CreateOrResize { name, width, height } => {
                sizes.insert(name.clone(), (width, height));
                out.push(PreparedOp::CreateOrResize { name, width, height });
            }
            SurfacePassOp::Clear { name, rgba } => out.push(PreparedOp::Clear { name, rgba }),
            SurfacePassOp::Free { name } => {
                sizes.remove(&name);
                out.push(PreparedOp::Free { name });
            }
            SurfacePassOp::Draw { name, cmd } => {
                let Some(&(w, h)) = sizes.get(&name) else { continue };
                let view = StageCameraView::neutral_gui(w as f32 * 0.5, h as f32 * 0.5, 1.0);
                match cmd.kind {
                    DrawKind::NineSlice {
                        x, y, w: tw, h: th, template_idx, costume_idx, slice,
                        tint, flash_color, flash_amount,
                    } => {
                        let Some((tex_key, raw_img, verts)) =
                            build_nineslice_view_verts(x, y, tw, th, template_idx, costume_idx, slice, view, assets)
                        else { continue };
                        out.push(PreparedOp::DrawTextured {
                            name, tex_key, raw_img, verts, tint, flash_color,
                            flash_amount: flash_amount.clamp(0.0, 1.0), alpha: cmd.alpha, blend_mode: cmd.blend_mode,
                        });
                    }
                    DrawKind::SpriteAt {
                        x, y, w: tw, h: th, template_idx, costume_idx,
                        tint, flash_color, flash_amount,
                    } => {
                        let key = (template_idx, costume_idx);
                        let (Some(raw), Some(q)) =
                            (assets.raw_images.get(&key), build_sprite_at_view_quad(x, y, tw, th, view))
                        else { continue };
                        let verts = vec![
                            q[0].0, q[0].1, q[0].2, q[0].3, q[1].0, q[1].1, q[1].2, q[1].3,
                            q[2].0, q[2].1, q[2].2, q[2].3, q[0].0, q[0].1, q[0].2, q[0].3,
                            q[2].0, q[2].1, q[2].2, q[2].3, q[3].0, q[3].1, q[3].2, q[3].3,
                        ];
                        out.push(PreparedOp::DrawTextured {
                            name, tex_key: key, raw_img: Arc::clone(raw), verts, tint, flash_color,
                            flash_amount: flash_amount.clamp(0.0, 1.0), alpha: cmd.alpha, blend_mode: cmd.blend_mode,
                        });
                    }
                    DrawKind::Text(td) => {
                        let Some(font) = assets.text_cache.lock().ok().map(|mut tc| tc.resolve_font(&assets.project.root_path, &td.font)) else { continue };
                        let verts = build_text_view_verts(&font, &td, view);
                        if verts.len() >= 12 { out.push(PreparedOp::DrawText { name, font, verts, tint: cmd.color, alpha: cmd.alpha, blend_mode: cmd.blend_mode }); }
                    }
                    DrawKind::Surface { .. } => {}
                    _ => {
                        let tris = build_world_triangles(&cmd.kind);
                        let mut verts = Vec::with_capacity(tris.len() * 2);
                        for [wx, wy] in tris {
                            let p = view.world_to_screen(wx, wy);
                            if p.x.is_finite() && p.y.is_finite() { verts.push(p.x); verts.push(p.y); }
                        }
                        if verts.len() >= 6 {
                            out.push(PreparedOp::DrawSolid {
                                name, verts, color: [cmd.color[0], cmd.color[1], cmd.color[2], cmd.alpha],
                                blend_mode: cmd.blend_mode,
                            });
                        }
                    }
                }
            }
        }
    }
    out
}

/// Drena las operaciones pendientes de `SurfaceManager` y las ejecuta en FBOs off-screen antes de la escena.
pub fn flush_surfaces_glow(
    painter: &egui::Painter,
    stage_rect: Rect,
    manager: &mut SurfaceManager,
    assets: &SceneRenderAssets<'_>,
) {
    let force_clear = assets.surf_cache.lock().is_ok_and(|c| c.pending_clear);
    if !manager.has_pending() && !force_clear {
        return;
    }
    let (clear_all, raw_ops) = manager.take_pending();
    let mut size_map: HashMap<String, (u32, u32)> = assets
        .surf_cache
        .lock()
        .map(|c| c.entries.iter().map(|(k, v)| (k.clone(), (v.width, v.height))).collect())
        .unwrap_or_default();
    let prepared = prepare_ops(raw_ops, &mut size_map, assets);
    let surf_cache = Arc::clone(assets.surf_cache); let sprite_cache = Arc::clone(assets.gl_cache);
    let prim_cache = Arc::clone(assets.prim_cache); let text_cache = Arc::clone(assets.text_cache);
    let smooth = assets.smooth_textures;

    let cb = egui_glow::CallbackFn::new(move |_info, gl_painter| {
        let gl = gl_painter.gl();
        let Ok(mut surfs) = surf_cache.lock() else { return };
        unsafe {
            let prev_fbo_raw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
            let prev_fbo = if prev_fbo_raw > 0 {
                NonZeroU32::new(prev_fbo_raw as u32).map(glow::NativeFramebuffer)
            } else {
                None
            };
            let mut prev_vp = [0i32; 4];
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut prev_vp);
            let prev_scissor = gl.is_enabled(glow::SCISSOR_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);

            if clear_all || surfs.pending_clear {
                surfs.clear_all(gl);
            }
            for op in &prepared {
                match op {
                    PreparedOp::CreateOrResize { name, width, height } => {
                        surfs.create_or_resize(gl, name, *width, *height, smooth);
                    }
                    PreparedOp::Clear { name, rgba } => {
                        if let Some(entry) = surfs.entries.get(name) {
                            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(entry.fbo));
                            gl.viewport(0, 0, entry.width as i32, entry.height as i32);
                            gl.clear_color(rgba[0], rgba[1], rgba[2], rgba[3]);
                            gl.clear(glow::COLOR_BUFFER_BIT);
                        }
                    }
                    PreparedOp::Free { name } => surfs.remove_entry(gl, name),
                    PreparedOp::DrawSolid { name, verts, color, blend_mode } => {
                        if let Some(entry) = surfs.entries.get(name) {
                            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(entry.fbo));
                            gl.viewport(0, 0, entry.width as i32, entry.height as i32);
                            let cb_rect = [0.0, 0.0, entry.width as f32, entry.height as f32];
                            if let Ok(mut pc) = prim_cache.lock() {
                                pc.draw_solid_verts(gl, cb_rect, verts, *color, *blend_mode);
                            }
                        }
                    }
                    PreparedOp::DrawText { name, font, verts, tint, alpha, blend_mode } => {
                        if let Some(entry) = surfs.entries.get(name) {
                            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(entry.fbo)); gl.viewport(0, 0, entry.width as i32, entry.height as i32);
                            let cb_rect = [0.0, 0.0, entry.width as f32, entry.height as f32];
                            if let (Ok(mut tc), Ok(mut sc)) = (text_cache.lock(), sprite_cache.lock()) {
                                tc.flush_pending_clear(gl); sc.flush_pending_clear(gl);
                                if let Some(tex) = tc.ensure_gl_texture(gl, font, smooth) { sc.draw_raw_tex_verts(gl, tex, cb_rect, verts, *tint, [0.0, 0.0, 0.0], 0.0, *alpha, *blend_mode); }
                            }
                        }
                    }
                    PreparedOp::DrawTextured {
                        name, tex_key, raw_img, verts, tint, flash_color, flash_amount, alpha, blend_mode,
                    } => {
                        if let Some(entry) = surfs.entries.get(name) {
                            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(entry.fbo));
                            gl.viewport(0, 0, entry.width as i32, entry.height as i32);
                            let cb_rect = [0.0, 0.0, entry.width as f32, entry.height as f32];
                            if let Ok(mut sc) = sprite_cache.lock() {
                                sc.flush_pending_clear(gl);
                                if let Some(tex) = sc.ensure_texture(gl, *tex_key, raw_img, smooth) {
                                    sc.draw_raw_tex_verts(
                                        gl, tex, cb_rect, verts, *tint, *flash_color, *flash_amount, *alpha, *blend_mode,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, prev_fbo); gl.viewport(prev_vp[0], prev_vp[1], prev_vp[2], prev_vp[3]);
            if prev_scissor { gl.enable(glow::SCISSOR_TEST); } else { gl.disable(glow::SCISSOR_TEST); } restore_blend_state(gl);
        }
    });
    painter.add(PaintCallback { rect: stage_rect, callback: Arc::new(cb) });
}

/// Dibuja la textura de una surface FBO en pantalla corrigiendo la inversión vertical UV de OpenGL (`v=1` arriba).
#[allow(clippy::too_many_arguments)]
pub fn push_surface_draw_glow(
    painter: &egui::Painter,
    clip_rect: Rect,
    surf_cache: Arc<Mutex<SurfaceGlCache>>,
    sprite_cache: Arc<Mutex<SpriteGlCache>>,
    name: String,
    quad_screen: [(f32, f32); 4],
    tint: [f32; 3],
    flash_color: [f32; 3],
    flash_amount: f32,
    alpha: f32,
    blend_mode: BlendMode,
    smooth_textures: bool,
) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.001 { return; }
    let flash_amount = flash_amount.clamp(0.0, 1.0);
    let [a, b, c, d] = quad_screen;
    // OpenGL FBO: v=1.0 es arriba y v=0.0 es abajo.
    let verts = vec![
        a.0, a.1, 0.0, 1.0, b.0, b.1, 1.0, 1.0, c.0, c.1, 1.0, 0.0,
        a.0, a.1, 0.0, 1.0, c.0, c.1, 1.0, 0.0, d.0, d.1, 0.0, 0.0,
    ];
    let cb = egui_glow::CallbackFn::new(move |info, gl_painter| {
        let gl = gl_painter.gl();
        let Ok(mut surfs) = surf_cache.lock() else { return };
        unsafe {
            if surfs.pending_clear { surfs.clear_all(gl); }
            let Some(entry) = surfs.entries.get_mut(&name) else { return };
            if entry.smooth != smooth_textures {
                gl.bind_texture(glow::TEXTURE_2D, Some(entry.tex));
                apply_surface_filter(gl, smooth_textures);
                gl.bind_texture(glow::TEXTURE_2D, None);
                entry.smooth = smooth_textures;
            }
            let tex = entry.tex;
            drop(surfs);
            let Ok(mut sc) = sprite_cache.lock() else { return };
            let vp = info.viewport;
            let cb_rect = [vp.min.x, vp.min.y, vp.width().max(1.0), vp.height().max(1.0)];
            sc.draw_raw_tex_verts(gl, tex, cb_rect, &verts, tint, flash_color, flash_amount, alpha, blend_mode);
            restore_blend_state(gl);
        }
    });
    painter.add(PaintCallback { rect: clip_rect, callback: Arc::new(cb) });
}
