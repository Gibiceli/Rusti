use crate::bitmap_font_data::{resolve_font, BitmapFont};
use crate::bitmap_text::{build_text_quads_with_font_valign, TextDraw};
use crate::renderer_primitives::StageCameraView;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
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
    pending_remove: Vec<String>,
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
            guard.pending_remove.clear();
            guard.pending_clear = true;
        }
    }

    pub fn request_invalidate_font(cache: &Arc<Mutex<Self>>, name: &str) {
        let key = name.trim();
        if key.is_empty() { return; }
        if let Ok(mut guard) = cache.lock() {
            guard.fonts.remove(key);
            guard.egui_textures.remove(key);
            guard.egui_smooth.remove(key);
            if !guard.pending_remove.iter().any(|k| k == key) {
                guard.pending_remove.push(key.to_string());
            }
        }
    }

    pub(crate) fn has_pending_clear(&self) -> bool {
        self.pending_clear || !self.pending_remove.is_empty()
    }

    pub(crate) fn resolve_font(&mut self, project_root: &Path, name: &str) -> Arc<BitmapFont> {
        resolve_font(&mut self.fonts, project_root, name)
    }

    pub(crate) unsafe fn flush_pending_clear(&mut self, gl: &glow::Context) {
        if self.pending_clear {
            for (_, tex) in self.gl_textures.drain() {
                gl.delete_texture(tex);
            }
            self.gl_smooth.clear();
            self.pending_remove.clear();
            self.pending_clear = false;
            return;
        }
        for key in self.pending_remove.drain(..) {
            if let Some(tex) = self.gl_textures.remove(&key) {
                gl.delete_texture(tex);
            }
            self.gl_smooth.remove(&key);
        }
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

    pub(crate) fn ensure_egui_texture(
        &mut self,
        ctx: &egui::Context,
        font: &BitmapFont,
        smooth: bool,
    ) -> egui::TextureId {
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

/// Construye todos los vértices `[x, y, u, v]` de un `TextDraw` proyectados bajo `view`.
pub(crate) fn build_text_view_verts(font: &BitmapFont, td: &TextDraw, view: StageCameraView) -> Vec<f32> {
    let quads = build_text_quads_with_font_valign(font, &td.text, td.x, td.y, td.size_px, td.align, td.valign, td.max_width);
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
