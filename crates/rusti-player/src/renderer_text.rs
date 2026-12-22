use crate::bitmap_font_data::{resolve_font, BitmapFont};
use crate::bitmap_text::{build_text_quads_with_font, TextDraw};
use crate::draw_2d::BlendMode;
use crate::renderer_primitives::StageCameraView;
use crate::renderer_shaders::SpriteGlCache;
use eframe::egui::{self, Color32, ColorImage, Mesh, PaintCallback, Pos2, Rect, Shape, TextureHandle, TextureOptions};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Caché GPU (`glow` + fallback `egui::TextureHandle`) para atlas de fuentes bitmap.
#[derive(Default)]
pub struct TextGlCache {
    fonts: HashMap<String, Arc<BitmapFont>>,
    gl_textures: HashMap<String, glow::Texture>,
    gl_smooth: HashMap<String, bool>,
    egui_textures: HashMap<String, TextureHandle>,
    egui_smooth: HashMap<String, bool>,
    pending_clear: bool,
}

impl TextGlCache {
    pub fn new_shared() -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self::default()))
    }

    pub fn request_clear(cache: &Arc<Mutex<Self>>) {
        if let Ok(mut guard) = cache.lock() {
            guard.fonts.clear();
            guard.egui_textures.clear();
            guard.egui_smooth.clear();
            guard.pending_clear = true;
        }
    }

    pub(crate) fn resolve_font(&mut self, project_root: &Path, name: &str) -> Arc<BitmapFont> {
        resolve_font(&mut self.fonts, project_root, name)
    }

    pub(crate) unsafe fn flush_pending_clear(&mut self, gl: &glow::Context) {
        if !self.pending_clear {
            return;
        }
        for (_, tex) in self.gl_textures.drain() {
            gl.delete_texture(tex);
        }
        self.gl_smooth.clear();
        self.pending_clear = false;
    }

    pub(crate) unsafe fn ensure_gl_texture(
        &mut self,
        gl: &glow::Context,
        font: &BitmapFont,
        smooth: bool,
    ) -> Option<glow::Texture> {
        let key = font.name.as_str();
        if let Some(&tex) = self.gl_textures.get(key) {
            if self.gl_smooth.get(key) != Some(&smooth) {
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                apply_font_filter(gl, smooth);
                gl.bind_texture(glow::TEXTURE_2D, None);
                self.gl_smooth.insert(key.to_string(), smooth);
            }
            return Some(tex);
        }
        let tex = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        apply_font_filter(gl, smooth);
        gl.tex_image_2d(
            glow::TEXTURE_2D, 0, glow::RGBA as i32,
            font.atlas_w as i32, font.atlas_h as i32, 0,
            glow::RGBA, glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&font.rgba)),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        self.gl_textures.insert(key.to_string(), tex);
        self.gl_smooth.insert(key.to_string(), smooth);
        Some(tex)
    }

    fn ensure_egui_texture(&mut self, ctx: &egui::Context, font: &BitmapFont, smooth: bool) -> egui::TextureId {
        let key = font.name.as_str();
        if let Some(tex) = self.egui_textures.get(key) {
            if self.egui_smooth.get(key) == Some(&smooth) {
                return tex.id();
            }
        }
        let img = ColorImage::from_rgba_unmultiplied([font.atlas_w, font.atlas_h], &font.rgba);
        let opts = if smooth { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
        let tex = ctx.load_texture(format!("rusti_font_{}", key), img, opts);
        let id = tex.id();
        self.egui_textures.insert(key.to_string(), tex);
        self.egui_smooth.insert(key.to_string(), smooth);
        id
    }
}

unsafe fn apply_font_filter(gl: &glow::Context, smooth: bool) {
    let f = if smooth { glow::LINEAR } else { glow::NEAREST } as i32;
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, f);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, f);
}

/// Construye todos los vértices `[x, y, u, v]` de un `TextDraw` proyectados bajo `view` para 1 solo draw call.
pub(crate) fn build_text_view_verts(font: &BitmapFont, td: &TextDraw, view: StageCameraView) -> Vec<f32> {
    let quads = build_text_quads_with_font(font, &td.text, td.x, td.y, td.size_px, td.align, td.max_width);
    if quads.is_empty() {
        return Vec::new();
    }
    let mut verts = Vec::with_capacity(quads.len() * 24);
    for q in quads {
        let [x0, y0, x1, y1] = q.pos_rect;
        let [u0, v0, u1, v1] = q.uv_rect;
        let (a, b) = (view.world_to_screen(x0, y1), view.world_to_screen(x1, y1));
        let (c, d) = (view.world_to_screen(x1, y0), view.world_to_screen(x0, y0));
        verts.extend_from_slice(&[
            a.x, a.y, u0, v0, b.x, b.y, u1, v0, c.x, c.y, u1, v1,
            a.x, a.y, u0, v0, c.x, c.y, u1, v1, d.x, d.y, u0, v1,
        ]);
    }
    verts
}

/// Dibuja todos los glifos de un `TextDraw` en un único draw call GPU (`glow`) reutilizando el shader de sprites,
/// con fallback seguro a `egui::Mesh`.
#[allow(clippy::too_many_arguments)]
pub fn push_text_draw_glow(
    painter: &egui::Painter,
    clip_rect: Rect,
    text_cache: Arc<Mutex<TextGlCache>>,
    sprite_cache: Arc<Mutex<SpriteGlCache>>,
    project_root: &Path,
    td: &TextDraw,
    view: StageCameraView,
    color: [f32; 3],
    alpha: f32,
    blend_mode: BlendMode,
    smooth_textures: bool,
) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.001 || td.text.is_empty() {
        return;
    }
    let font = {
        let Ok(mut tc) = text_cache.lock() else { return };
        tc.resolve_font(project_root, &td.font)
    };
    let verts = build_text_view_verts(&font, td, view);
    if verts.len() < 12 {
        return;
    }
    let sprite_failed = sprite_cache.lock().is_ok_and(|c| c.failed);
    if sprite_failed {
        let tid = {
            let Ok(mut tc) = text_cache.lock() else { return };
            tc.ensure_egui_texture(painter.ctx(), &font, smooth_textures)
        };
        let mut mesh = Mesh::with_texture(tid);
        let col = Color32::from_rgba_unmultiplied(
            (color[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (color[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (color[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            (alpha * 255.0).round() as u8,
        );
        for chunk in verts.chunks_exact(4) {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(chunk[0], chunk[1]),
                uv: Pos2::new(chunk[2], chunk[3]),
                color: col,
            });
        }
        let mut i = 0u32;
        while i + 2 < mesh.vertices.len() as u32 {
            mesh.add_triangle(i, i + 1, i + 2);
            i += 3;
        }
        painter.add(Shape::mesh(mesh));
        return;
    }
    let cb = egui_glow::CallbackFn::new(move |info, gl_painter| {
        let gl = gl_painter.gl();
        let (Ok(mut tc), Ok(mut sc)) = (text_cache.lock(), sprite_cache.lock()) else { return };
        unsafe {
            tc.flush_pending_clear(gl);
            sc.flush_pending_clear(gl);
            let Some(tex) = tc.ensure_gl_texture(gl, &font, smooth_textures) else { return };
            let vp = info.viewport;
            let cb_rect = [vp.min.x, vp.min.y, vp.width().max(1.0), vp.height().max(1.0)];
            sc.draw_raw_tex_verts(
                gl, tex, cb_rect, &verts, color, [0.0, 0.0, 0.0], 0.0, alpha, blend_mode,
            );
        }
    });
    painter.add(PaintCallback { rect: clip_rect, callback: Arc::new(cb) });
}

