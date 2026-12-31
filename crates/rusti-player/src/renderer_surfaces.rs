use crate::bitmap_font_data::BitmapFont;
use crate::draw_2d::{build_world_triangles, BlendMode, DrawKind};
use crate::draw_gui::gl_draw::{build_nineslice_view_verts, build_sprite_at_view_quad, SceneRenderAssets};
use crate::renderer_batch::{pack_solid_verts_12f, pack_tex_verts_12f, BATCH_VERTEX_FLOATS};
use crate::renderer_primitives::{restore_blend_state, StageCameraView};
use crate::renderer_shaders::{RawSpriteImage, SpriteGlCache};
use crate::renderer_text::{build_text_view_verts, TextGlCache};
use crate::surfaces::{SurfaceManager, SurfacePassOp};
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};

struct GlSurfaceEntry { fbo: glow::Framebuffer, tex: glow::Texture, width: u32, height: u32, smooth: bool }

#[derive(Default)]
pub struct SurfaceGlCache { entries: HashMap<String, GlSurfaceEntry>, pending_clear: bool }

impl SurfaceGlCache {
    pub fn new_shared() -> Arc<Mutex<Self>> { Arc::new(Mutex::new(Self::default())) }
    pub fn request_clear(cache: &Arc<Mutex<Self>>) { if let Ok(mut guard) = cache.lock() { guard.pending_clear = true; } }
    pub(crate) unsafe fn flush_pending_clear(&mut self, gl: &glow::Context) { if self.pending_clear { self.clear_all(gl); } }
    unsafe fn clear_all(&mut self, gl: &glow::Context) {
        for (_, entry) in self.entries.drain() { gl.delete_framebuffer(entry.fbo); gl.delete_texture(entry.tex); }
        self.pending_clear = false;
    }
    unsafe fn remove_entry(&mut self, gl: &glow::Context, name: &str) {
        if let Some(entry) = self.entries.remove(name) { gl.delete_framebuffer(entry.fbo); gl.delete_texture(entry.tex); }
    }

    pub(crate) unsafe fn ensure_filter_and_get_tex(
        &mut self,
        gl: &glow::Context,
        name: &str,
        smooth: bool,
    ) -> Option<glow::Texture> {
        let entry = self.entries.get_mut(name)?;
        if entry.smooth != smooth {
            gl.bind_texture(glow::TEXTURE_2D, Some(entry.tex));
            apply_surface_filter(gl, smooth);
            gl.bind_texture(glow::TEXTURE_2D, None);
            entry.smooth = smooth;
        }
        Some(entry.tex)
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
    DrawSolid { name: String, verts_12f: Vec<f32>, blend_mode: BlendMode },
    DrawTextured { name: String, tex_key: (usize, usize), raw_img: Arc<RawSpriteImage>, verts_12f: Vec<f32>, blend_mode: BlendMode },
    DrawAtlas { name: String, atlas_key: String, img: Arc<crate::runtime_atlas::ExternalImageData>, verts_12f: Vec<f32>, blend_mode: BlendMode, fx: Option<Box<crate::sprite_fx::SpriteFxDraw>> },
    DrawText { name: String, font: Arc<BitmapFont>, verts_12f: Vec<f32>, blend_mode: BlendMode },
    Free { name: String },
}

/// Pase off-screen preparado en CPU para ejecutarse dentro del callback OpenGL único del frame.
pub(crate) struct PreparedSurfacePass { clear_all: bool, smooth: bool, fx_time: f32, ops: Vec<PreparedOp> }

#[cfg(test)]
impl PreparedSurfacePass {
    pub(crate) fn fx_time(&self) -> f32 { self.fx_time }
    pub(crate) fn atlas_fx_draws(&self) -> Vec<Option<&crate::sprite_fx::SpriteFxDraw>> {
        self.ops.iter().filter_map(|op| match op {
            PreparedOp::DrawAtlas { fx, .. } => Some(fx.as_deref()),
            _ => None,
        }).collect()
    }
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
                        x, y, w: tw, h: th, template_idx, costume_idx, slice, tint, flash_color, flash_amount,
                    } => {
                        let Some((tex_key, raw_img, verts)) =
                            build_nineslice_view_verts(x, y, tw, th, template_idx, costume_idx, slice, view, assets)
                        else { continue };
                        let verts_12f = pack_tex_verts_12f(&verts, tint, cmd.alpha, flash_color, flash_amount);
                        if verts_12f.len() >= BATCH_VERTEX_FLOATS * 3 {
                            out.push(PreparedOp::DrawTextured { name, tex_key, raw_img, verts_12f, blend_mode: cmd.blend_mode });
                        }
                    }
                    DrawKind::SpriteAt {
                        x, y, w: tw, h: th, template_idx, costume_idx, tint, flash_color, flash_amount,
                    } => {
                        let key = (template_idx, costume_idx);
                        let (Some(raw), Some(q)) = (assets.raw_images.get(&key), build_sprite_at_view_quad(x, y, tw, th, view)) else { continue };
                        let verts = [
                            q[0].0, q[0].1, q[0].2, q[0].3, q[1].0, q[1].1, q[1].2, q[1].3,
                            q[2].0, q[2].1, q[2].2, q[2].3, q[0].0, q[0].1, q[0].2, q[0].3,
                            q[2].0, q[2].1, q[2].2, q[2].3, q[3].0, q[3].1, q[3].2, q[3].3,
                        ];
                        let verts_12f = pack_tex_verts_12f(&verts, tint, cmd.alpha, flash_color, flash_amount);
                        if verts_12f.len() >= BATCH_VERTEX_FLOATS * 3 {
                            out.push(PreparedOp::DrawTextured { name, tex_key: key, raw_img: Arc::clone(raw), verts_12f, blend_mode: cmd.blend_mode });
                        }
                    }
                    DrawKind::SpritePart {
                        x, y, w: tw, h: th, sx, sy, sw, sh, template_idx, costume_idx, tint, flash_color, flash_amount,
                    } => {
                        let key = (template_idx, costume_idx);
                        let (Some(raw), Some((src_w, src_h))) = (
                            assets.raw_images.get(&key),
                            crate::draw_part::gl_part::sprite_logical_size(template_idx, costume_idx, assets),
                        ) else { continue };
                        let Some(q) = crate::draw_part::gl_part::build_sprite_part_view_quad(
                            x, y, tw, th, sx, sy, sw, sh, src_w, src_h, view,
                        ) else { continue };
                        let verts = [
                            q[0].0, q[0].1, q[0].2, q[0].3, q[1].0, q[1].1, q[1].2, q[1].3,
                            q[2].0, q[2].1, q[2].2, q[2].3, q[0].0, q[0].1, q[0].2, q[0].3,
                            q[2].0, q[2].1, q[2].2, q[2].3, q[3].0, q[3].1, q[3].2, q[3].3,
                        ];
                        let verts_12f = pack_tex_verts_12f(&verts, tint, cmd.alpha, flash_color, flash_amount);
                        if verts_12f.len() >= BATCH_VERTEX_FLOATS * 3 {
                            out.push(PreparedOp::DrawTextured { name, tex_key: key, raw_img: Arc::clone(raw), verts_12f, blend_mode: cmd.blend_mode });
                        }
                    }
                    DrawKind::Text(td) => {
                        let Some(font) = assets.text_cache.lock().ok().map(|mut tc| tc.resolve_font(&assets.project.root_path, &td.font)) else { continue };
                        let verts = build_text_view_verts(&font, &td, view);
                        let verts_12f = pack_tex_verts_12f(&verts, cmd.color, cmd.alpha, [0.0, 0.0, 0.0], 0.0);
                        if verts_12f.len() >= BATCH_VERTEX_FLOATS * 3 {
                            out.push(PreparedOp::DrawText { name, font, verts_12f, blend_mode: cmd.blend_mode });
                        }
                    }
                    DrawKind::ExternalAtlasQuad { tex_key, quad, tint, flash_color, flash_amount, fx } => {
                        let Some(img) = assets.external_atlases.get(&tex_key) else { continue };
                        let q = quad.map(|(wx, wy, u, v)| { let p = view.world_to_screen(wx, wy); (p.x, p.y, u, v) });
                        let verts = [q[0].0, q[0].1, q[0].2, q[0].3, q[1].0, q[1].1, q[1].2, q[1].3, q[2].0, q[2].1, q[2].2, q[2].3, q[0].0, q[0].1, q[0].2, q[0].3, q[2].0, q[2].1, q[2].2, q[2].3, q[3].0, q[3].1, q[3].2, q[3].3];
                        let verts_12f = pack_tex_verts_12f(&verts, tint, cmd.alpha, flash_color, flash_amount);
                        if verts_12f.len() >= BATCH_VERTEX_FLOATS * 3 { out.push(PreparedOp::DrawAtlas { name, atlas_key: tex_key, img: Arc::clone(img), verts_12f, blend_mode: cmd.blend_mode, fx }); }
                    }
                    DrawKind::Surface { .. } | DrawKind::SurfacePart { .. } => {}
                    _ => {
                        let tris = build_world_triangles(&cmd.kind);
                        let pts: Vec<[f32; 2]> = tris.into_iter().map(|[wx, wy]| {
                            let p = view.world_to_screen(wx, wy);
                            [p.x, p.y]
                        }).collect();
                        let verts_12f = pack_solid_verts_12f(&pts, cmd.color, cmd.alpha);
                        if verts_12f.len() >= BATCH_VERTEX_FLOATS * 3 {
                            out.push(PreparedOp::DrawSolid { name, verts_12f, blend_mode: cmd.blend_mode });
                        }
                    }
                }
            }
        }
    }
    out
}

pub(crate) fn prepare_surface_pass(manager: &mut SurfaceManager, assets: &SceneRenderAssets<'_>, fx_time: f32) -> Option<PreparedSurfacePass> {
    let force_clear = assets.surf_cache.lock().is_ok_and(|c| c.pending_clear);
    if !manager.has_pending() && !force_clear { return None; }
    let (clear_all, raw_ops) = manager.take_pending();
    let mut size_map: HashMap<String, (u32, u32)> = assets.surf_cache.lock()
        .map(|c| c.entries.iter().map(|(k, v)| (k.clone(), (v.width, v.height))).collect()).unwrap_or_default();
    let ops = prepare_ops(raw_ops, &mut size_map, assets);
    Some(PreparedSurfacePass { clear_all, smooth: assets.smooth_textures, fx_time, ops })
}

/// Ejecuta los pases FBO off-screen usando el shader unificado de 4 atributos,
/// guardando y restaurando `DRAW_FRAMEBUFFER_BINDING`, `VIEWPORT`, `SCISSOR_TEST` y estado de `BLEND`.
pub(crate) unsafe fn execute_surface_pass_gl(
    gl: &glow::Context,
    pass: &PreparedSurfacePass,
    surf_cache: &Arc<Mutex<SurfaceGlCache>>,
    sprite_cache: &Arc<Mutex<SpriteGlCache>>,
    text_cache: &Arc<Mutex<TextGlCache>>,
) {
    let Ok(mut surfs) = surf_cache.lock() else { return };
    let prev_fbo_raw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
    let prev_fbo = if prev_fbo_raw > 0 { NonZeroU32::new(prev_fbo_raw as u32).map(glow::NativeFramebuffer) } else { None };
    let mut prev_vp = [0i32; 4];
    gl.get_parameter_i32_slice(glow::VIEWPORT, &mut prev_vp);
    let prev_scissor = gl.is_enabled(glow::SCISSOR_TEST);
    gl.disable(glow::SCISSOR_TEST); gl.disable(glow::DEPTH_TEST); gl.disable(glow::CULL_FACE);
    if pass.clear_all || surfs.pending_clear { surfs.clear_all(gl); }
    for op in &pass.ops {
        match op {
            PreparedOp::CreateOrResize { name, width, height } => {
                surfs.create_or_resize(gl, name, *width, *height, pass.smooth);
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
            PreparedOp::DrawSolid { name, verts_12f, blend_mode } => {
                if let Some(entry) = surfs.entries.get(name) {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(entry.fbo));
                    gl.viewport(0, 0, entry.width as i32, entry.height as i32);
                    let cb_rect = [0.0, 0.0, entry.width as f32, entry.height as f32];
                    if let Ok(mut sc) = sprite_cache.lock() {
                        if let Some(tex) = sc.ensure_white_texture(gl) {
                            sc.draw_batch_verts(gl, tex, cb_rect, verts_12f, *blend_mode);
                        }
                    }
                }
            }
            PreparedOp::DrawText { name, font, verts_12f, blend_mode } => {
                if let Some(entry) = surfs.entries.get(name) {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(entry.fbo));
                    gl.viewport(0, 0, entry.width as i32, entry.height as i32);
                    let cb_rect = [0.0, 0.0, entry.width as f32, entry.height as f32];
                    if let (Ok(mut tc), Ok(mut sc)) = (text_cache.lock(), sprite_cache.lock()) {
                        tc.flush_pending_clear(gl);
                        sc.flush_pending_clear(gl);
                        if let Some(tex) = tc.ensure_gl_texture(gl, font, font.effective_smooth(pass.smooth)) {
                            sc.draw_batch_verts(gl, tex, cb_rect, verts_12f, *blend_mode);
                        }
                    }
                }
            }
            PreparedOp::DrawAtlas { name, atlas_key, img, verts_12f, blend_mode, fx } => {
                if let Some(entry) = surfs.entries.get(name) {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(entry.fbo)); gl.viewport(0, 0, entry.width as i32, entry.height as i32);
                    if let Ok(mut sc) = sprite_cache.lock() {
                        sc.flush_pending_clear(gl);
                        if let Some(tex) = sc.ensure_atlas_texture(gl, atlas_key, img, pass.smooth) {
                            let cb = [0.0, 0.0, entry.width as f32, entry.height as f32];
                            let vc = (verts_12f.len() / BATCH_VERTEX_FLOATS) as i32;
                            if let Some(draw) = fx.as_deref() {
                                if sc.prepare_batch_draw(gl, cb, verts_12f) {
                                    let ok = sc.fx_gl.draw_fx_range(gl, tex, cb, 0, vc, draw, *blend_mode, pass.fx_time, [img.width as f32, img.height as f32]);
                                    if !ok { sc.rebind_batch_program(gl, *blend_mode); gl.bind_texture(glow::TEXTURE_2D, Some(tex)); gl.draw_arrays(glow::TRIANGLES, 0, vc); }
                                    sc.finish_batch_draw(gl);
                                }
                            } else { sc.draw_batch_verts(gl, tex, cb, verts_12f, *blend_mode); }
                        }
                    }
                }
            }
            PreparedOp::DrawTextured { name, tex_key, raw_img, verts_12f, blend_mode } => {
                if let Some(entry) = surfs.entries.get(name) {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(entry.fbo));
                    gl.viewport(0, 0, entry.width as i32, entry.height as i32);
                    let cb_rect = [0.0, 0.0, entry.width as f32, entry.height as f32];
                    if let Ok(mut sc) = sprite_cache.lock() {
                        sc.flush_pending_clear(gl);
                        if let Some(tex) = sc.ensure_texture(gl, *tex_key, raw_img, pass.smooth) {
                            sc.draw_batch_verts(gl, tex, cb_rect, verts_12f, *blend_mode);
                        }
                    }
                }
            }
        }
    }
    gl.bind_texture(glow::TEXTURE_2D, None); gl.use_program(None); gl.bind_vertex_array(None); gl.bind_buffer(glow::ARRAY_BUFFER, None);
    gl.bind_framebuffer(glow::FRAMEBUFFER, prev_fbo); gl.viewport(prev_vp[0], prev_vp[1], prev_vp[2], prev_vp[3]);
    if prev_scissor { gl.enable(glow::SCISSOR_TEST); } else { gl.disable(glow::SCISSOR_TEST); }
    restore_blend_state(gl);
}
