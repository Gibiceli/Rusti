use crate::draw_2d::BlendMode;
use crate::renderer_batch::BATCH_VERTEX_FLOATS;
use crate::renderer_primitives::{apply_blend_mode, compile_gl_program_attribs, restore_blend_state};
use eframe::egui::{Pos2, Rect};
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const BATCH_ATTRIBS: &[(u32, &str)] = &[
    (0, "a_pos"),
    (1, "a_uv"),
    (2, "a_tint_alpha"),
    (3, "a_flash"),
];

const VERT_140: &str = r#"#version 140
in vec2 a_pos;
in vec2 a_uv;
in vec4 a_tint_alpha;
in vec4 a_flash;
uniform vec4 u_cb_rect;
out vec2 v_uv;
out vec4 v_tint_alpha;
out vec4 v_flash;
void main() {
    vec2 ndc = vec2(
        ((a_pos.x - u_cb_rect.x) / u_cb_rect.z) * 2.0 - 1.0,
        1.0 - ((a_pos.y - u_cb_rect.y) / u_cb_rect.w) * 2.0
    );
    gl_Position = vec4(ndc, 0.0, 1.0);
    v_uv = a_uv;
    v_tint_alpha = a_tint_alpha;
    v_flash = a_flash;
}
"#;

const FRAG_140: &str = r#"#version 140
in vec2 v_uv; in vec4 v_tint_alpha; in vec4 v_flash;
uniform sampler2D u_tex; uniform int u_blend_kind;
out vec4 frag_color;
void main() {
    vec4 tex = texture(u_tex, v_uv);
    vec3 final_rgb = mix(tex.rgb * v_tint_alpha.rgb, v_flash.rgb, v_flash.a);
    float final_a = tex.a * v_tint_alpha.a;
    if (u_blend_kind == 1) frag_color = vec4(mix(vec3(1.0), final_rgb, final_a), final_a);
    else if (u_blend_kind == 2) frag_color = vec4(final_rgb * final_a, final_a);
    else frag_color = vec4(final_rgb, final_a);
}
"#;

const VERT_120: &str = r#"#version 120
attribute vec2 a_pos;
attribute vec2 a_uv;
attribute vec4 a_tint_alpha;
attribute vec4 a_flash;
uniform vec4 u_cb_rect;
varying vec2 v_uv;
varying vec4 v_tint_alpha;
varying vec4 v_flash;
void main() {
    vec2 ndc = vec2(
        ((a_pos.x - u_cb_rect.x) / u_cb_rect.z) * 2.0 - 1.0,
        1.0 - ((a_pos.y - u_cb_rect.y) / u_cb_rect.w) * 2.0
    );
    gl_Position = vec4(ndc, 0.0, 1.0);
    v_uv = a_uv;
    v_tint_alpha = a_tint_alpha;
    v_flash = a_flash;
}
"#;

const FRAG_120: &str = r#"#version 120
varying vec2 v_uv; varying vec4 v_tint_alpha; varying vec4 v_flash;
uniform sampler2D u_tex; uniform int u_blend_kind;
void main() {
    vec4 tex = texture2D(u_tex, v_uv);
    vec3 final_rgb = mix(tex.rgb * v_tint_alpha.rgb, v_flash.rgb, v_flash.a);
    float final_a = tex.a * v_tint_alpha.a;
    if (u_blend_kind == 1) gl_FragColor = vec4(mix(vec3(1.0), final_rgb, final_a), final_a);
    else if (u_blend_kind == 2) gl_FragColor = vec4(final_rgb * final_a, final_a);
    else gl_FragColor = vec4(final_rgb, final_a);
}
"#;

/// Convierte una posición lógica `egui::Pos2` a NDC OpenGL `[-1, 1]` dentro de `cb_rect` (`info.viewport`).
pub fn egui_pos_to_ndc(pos: Pos2, cb_rect: Rect) -> [f32; 2] {
    let w = cb_rect.width().max(1.0);
    let h = cb_rect.height().max(1.0);
    [
        ((pos.x - cb_rect.min.x) / w) * 2.0 - 1.0,
        1.0 - ((pos.y - cb_rect.min.y) / h) * 2.0,
    ]
}

/// Imagen RGBA cruda (no premultiplicada) cacheada una sola vez por disfraz para subir a GPU.
#[derive(Debug, Clone)]
pub struct RawSpriteImage {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Caché GPU del shader unificado de 4 atributos (`a_pos`, `a_uv`, `a_tint_alpha`, `a_flash`).
#[derive(Default)]
pub struct SpriteGlCache {
    program: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    vbo: Option<glow::Buffer>,
    u_cb_rect: Option<glow::UniformLocation>, u_tex: Option<glow::UniformLocation>, u_blend_kind: Option<glow::UniformLocation>,
    white_tex: Option<glow::Texture>,
    pub(crate) fx_gl: crate::renderer_sprite_fx::SpriteFxGlCache,
    textures: HashMap<(usize, usize), glow::Texture>,
    tex_smooth: HashMap<(usize, usize), bool>,
    atlas_textures: HashMap<String, (u64, glow::Texture, bool)>,
    pub(crate) failed: bool,
    pending_clear: bool,
    pending_delete: Vec<(usize, usize)>,
    pending_delete_objects: Vec<usize>,
    pending_delete_atlas: Vec<String>,
}

impl SpriteGlCache {
    pub fn new_shared() -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self::default()))
    }

    pub fn has_pending_clear(&self) -> bool {
        self.pending_clear || !self.pending_delete.is_empty() || !self.pending_delete_objects.is_empty() || !self.pending_delete_atlas.is_empty()
    }
    pub fn request_delete_atlas(cache: &Arc<Mutex<Self>>, keys: Vec<String>) {
        if keys.is_empty() { return; }
        if let Ok(mut g) = cache.lock() { g.pending_delete_atlas.extend(keys); }
    }

    pub fn request_clear(cache: &Arc<Mutex<Self>>) {
        if let Ok(mut guard) = cache.lock() {
            guard.pending_clear = true;
            guard.pending_delete.clear();
            guard.pending_delete_objects.clear();
        }
    }

    /// Schedules deletion of all OpenGL textures belonging to one object (`template_idx`).
    pub fn request_delete_object(cache: &Arc<Mutex<Self>>, template_idx: usize) {
        if let Ok(mut guard) = cache.lock() {
            if !guard.pending_delete_objects.contains(&template_idx) {
                guard.pending_delete_objects.push(template_idx);
            }
        }
    }

    /// Schedules deletion of a single OpenGL texture (e.g. before uploading a higher dynamic SVG bucket).
    pub fn request_replace_texture(cache: &Arc<Mutex<Self>>, key: (usize, usize)) {
        if let Ok(mut guard) = cache.lock() {
            if !guard.pending_delete.contains(&key) {
                guard.pending_delete.push(key);
            }
        }
    }

    pub(crate) unsafe fn flush_pending_clear(&mut self, gl: &glow::Context) {
        if self.pending_clear {
            for (_, tex) in self.textures.drain() { gl.delete_texture(tex); }
            for (_, (_, tex, _)) in self.atlas_textures.drain() { gl.delete_texture(tex); }
            self.fx_gl.clear(gl);
            self.tex_smooth.clear(); self.pending_delete.clear(); self.pending_delete_objects.clear(); self.pending_delete_atlas.clear();
            self.pending_clear = false;
            return;
        }
        for k in self.pending_delete_atlas.drain(..) {
            if let Some((_, tex, _)) = self.atlas_textures.remove(&k) { gl.delete_texture(tex); }
        }
        for tpl_idx in self.pending_delete_objects.drain(..) {
            let keys: Vec<(usize, usize)> = self.textures.keys().copied().filter(|k| k.0 == tpl_idx).collect();
            for key in keys {
                if let Some(tex) = self.textures.remove(&key) { gl.delete_texture(tex); }
                self.tex_smooth.remove(&key);
            }
        }
        for key in self.pending_delete.drain(..) {
            if let Some(tex) = self.textures.remove(&key) { gl.delete_texture(tex); }
            self.tex_smooth.remove(&key);
        }
    }

    unsafe fn ensure_program(&mut self, gl: &glow::Context) -> bool {
        if self.program.is_some() {
            return true;
        }
        if self.failed {
            return false;
        }
        let compiled = compile_gl_program_attribs(gl, VERT_140, FRAG_140, BATCH_ATTRIBS)
            .or_else(|| compile_gl_program_attribs(gl, VERT_120, FRAG_120, BATCH_ATTRIBS));
        let Some(prog) = compiled else {
            self.failed = true;
            return false;
        };
        let (Some(vao), Some(vbo)) = (gl.create_vertex_array().ok(), gl.create_buffer().ok()) else {
            gl.delete_program(prog);
            self.failed = true;
            return false;
        };
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        let stride = (BATCH_VERTEX_FLOATS * std::mem::size_of::<f32>()) as i32;
        gl.enable_vertex_attrib_array(0); gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1); gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, stride, 8);
        gl.enable_vertex_attrib_array(2); gl.vertex_attrib_pointer_f32(2, 4, glow::FLOAT, false, stride, 16);
        gl.enable_vertex_attrib_array(3); gl.vertex_attrib_pointer_f32(3, 4, glow::FLOAT, false, stride, 32);
        gl.bind_vertex_array(None); gl.bind_buffer(glow::ARRAY_BUFFER, None);
        self.u_cb_rect = gl.get_uniform_location(prog, "u_cb_rect");
        self.u_tex = gl.get_uniform_location(prog, "u_tex");
        self.u_blend_kind = gl.get_uniform_location(prog, "u_blend_kind");
        self.program = Some(prog); self.vao = Some(vao); self.vbo = Some(vbo); true
    }

    pub(crate) unsafe fn ensure_white_texture(&mut self, gl: &glow::Context) -> Option<glow::Texture> {
        if let Some(tex) = self.white_tex { return Some(tex); }
        let tex = gl.create_texture().ok()?; let px = [255u8, 255, 255, 255];
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA as i32, 1, 1, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&px)));
        gl.bind_texture(glow::TEXTURE_2D, None); self.white_tex = Some(tex); Some(tex)
    }

    pub(crate) unsafe fn ensure_atlas_texture(&mut self, gl: &glow::Context, key: &str, img: &crate::runtime_atlas::ExternalImageData, smooth: bool) -> Option<glow::Texture> {
        if let Some(&mut (rev, tex, ref mut sm)) = self.atlas_textures.get_mut(key) {
            if rev == img.rev {
                if *sm != smooth { gl.bind_texture(glow::TEXTURE_2D, Some(tex)); apply_tex_filter(gl, smooth); gl.bind_texture(glow::TEXTURE_2D, None); *sm = smooth; }
                return Some(tex);
            }
        }
        if let Some((_, old, _)) = self.atlas_textures.remove(key) { gl.delete_texture(old); }
        let tex = upload_rgba_mip(gl, img.width, img.height, &img.rgba, smooth)?;
        self.atlas_textures.insert(key.to_string(), (img.rev, tex, smooth));
        Some(tex)
    }

    pub(crate) unsafe fn ensure_texture(&mut self, gl: &glow::Context, key: (usize, usize), img: &RawSpriteImage, smooth: bool) -> Option<glow::Texture> {
        if let Some(&tex) = self.textures.get(&key) {
            if self.tex_smooth.get(&key) != Some(&smooth) {
                gl.bind_texture(glow::TEXTURE_2D, Some(tex)); apply_tex_filter(gl, smooth); gl.bind_texture(glow::TEXTURE_2D, None);
                self.tex_smooth.insert(key, smooth);
            }
            return Some(tex);
        }
        let tex = upload_rgba_mip(gl, img.width, img.height, &img.rgba, smooth)?;
        self.textures.insert(key, tex); self.tex_smooth.insert(key, smooth); Some(tex)
    }

    /// Prepara el programa, VAO/VBO y sube todo el buffer de vértices en una sola llamada GPU.
    pub(crate) unsafe fn prepare_batch_draw(
        &mut self,
        gl: &glow::Context,
        cb_rect: [f32; 4],
        vertices_12f: &[f32],
    ) -> bool {
        if vertices_12f.len() < BATCH_VERTEX_FLOATS * 3 || !self.ensure_program(gl) {
            return false;
        }
        let (Some(prog), Some(vao), Some(vbo)) = (self.program, self.vao, self.vbo) else {
            return false;
        };
        gl.disable(glow::CULL_FACE);
        gl.disable(glow::DEPTH_TEST);
        gl.use_program(Some(prog));
        gl.uniform_4_f32(self.u_cb_rect.as_ref(), cb_rect[0], cb_rect[1], cb_rect[2].max(1.0), cb_rect[3].max(1.0));
        gl.active_texture(glow::TEXTURE0);
        gl.uniform_1_i32(self.u_tex.as_ref(), 0);
        gl.uniform_1_i32(self.u_blend_kind.as_ref(), 0);
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        let bytes = std::slice::from_raw_parts(
            vertices_12f.as_ptr() as *const u8,
            vertices_12f.len() * std::mem::size_of::<f32>(),
        );
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::DYNAMIC_DRAW);
        true
    }

    /// Restaura siempre el estado OpenGL al terminar un pase para no corromper `egui`.
    pub(crate) unsafe fn finish_batch_draw(&self, gl: &glow::Context) {
        gl.bind_vertex_array(None); gl.bind_buffer(glow::ARRAY_BUFFER, None);
        gl.active_texture(glow::TEXTURE0); gl.bind_texture(glow::TEXTURE_2D, None);
        gl.use_program(None); restore_blend_state(gl);
    }

    #[inline]
    pub(crate) unsafe fn set_blend_state(&self, gl: &glow::Context, blend_mode: BlendMode) {
        apply_blend_mode(gl, blend_mode);
        gl.uniform_1_i32(self.u_blend_kind.as_ref(), crate::renderer_primitives::blend_kind_id(blend_mode));
    }

    #[inline]
    pub(crate) unsafe fn rebind_batch_program(&self, gl: &glow::Context, blend_mode: BlendMode) {
        if let Some(prog) = self.program {
            gl.use_program(Some(prog));
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_1_i32(self.u_tex.as_ref(), 0);
            if let Some(vao) = self.vao { gl.bind_vertex_array(Some(vao)); }
            if let Some(vbo) = self.vbo { gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo)); }
            self.set_blend_state(gl, blend_mode);
        }
    }

    /// Dibuja vértices ya empaquetados en 12 floats por vértice (usado por pases internos FBO).
    pub(crate) unsafe fn draw_batch_verts(
        &mut self,
        gl: &glow::Context,
        tex: glow::Texture,
        cb_rect: [f32; 4],
        vertices_12f: &[f32],
        blend_mode: BlendMode,
    ) {
        let vert_count = (vertices_12f.len() / BATCH_VERTEX_FLOATS) as i32;
        if vert_count < 3 || !self.prepare_batch_draw(gl, cb_rect, vertices_12f) {
            return;
        }
        self.set_blend_state(gl, blend_mode);
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.draw_arrays(glow::TRIANGLES, 0, vert_count);
        self.finish_batch_draw(gl);
    }
}

unsafe fn upload_rgba_mip(gl: &glow::Context, w: usize, h: usize, rgba: &[u8], smooth: bool) -> Option<glow::Texture> {
    let tex = gl.create_texture().ok()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA as i32, w as i32, h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(rgba)));
    gl.generate_mipmap(glow::TEXTURE_2D);
    apply_tex_filter(gl, smooth);
    gl.bind_texture(glow::TEXTURE_2D, None);
    Some(tex)
}

pub(crate) unsafe fn apply_tex_filter(gl: &glow::Context, smooth: bool) {
    let (min_f, mag_f) = if smooth {
        (glow::LINEAR_MIPMAP_LINEAR as i32, glow::LINEAR as i32)
    } else {
        (glow::NEAREST as i32, glow::NEAREST as i32)
    };
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, min_f);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, mag_f);
}
