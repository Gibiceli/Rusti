use crate::draw_2d::BlendMode;
use crate::renderer_primitives::{apply_blend_mode, compile_gl_program, restore_blend_state};
use eframe::egui::{self, Color32, Mesh, PaintCallback, Pos2, Rect, Shape, TextureId};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const VERT_140: &str = r#"#version 140
in vec2 a_pos;
in vec2 a_uv;
uniform vec4 u_cb_rect;
out vec2 v_uv;
void main() {
    vec2 ndc = vec2(
        ((a_pos.x - u_cb_rect.x) / u_cb_rect.z) * 2.0 - 1.0,
        1.0 - ((a_pos.y - u_cb_rect.y) / u_cb_rect.w) * 2.0
    );
    gl_Position = vec4(ndc, 0.0, 1.0);
    v_uv = a_uv;
}
"#;

const FRAG_140: &str = r#"#version 140
in vec2 v_uv;
uniform sampler2D u_tex;
uniform vec3 u_tint;
uniform vec3 u_flash_color;
uniform float u_flash_amount;
uniform float u_alpha;
out vec4 frag_color;
void main() {
    vec4 tex = texture(u_tex, v_uv);
    vec3 tinted = tex.rgb * u_tint;
    vec3 final_rgb = mix(tinted, u_flash_color, u_flash_amount);
    float final_a = tex.a * u_alpha;
    frag_color = vec4(final_rgb, final_a);
}
"#;

const VERT_120: &str = r#"#version 120
attribute vec2 a_pos;
attribute vec2 a_uv;
uniform vec4 u_cb_rect;
varying vec2 v_uv;
void main() {
    vec2 ndc = vec2(
        ((a_pos.x - u_cb_rect.x) / u_cb_rect.z) * 2.0 - 1.0,
        1.0 - ((a_pos.y - u_cb_rect.y) / u_cb_rect.w) * 2.0
    );
    gl_Position = vec4(ndc, 0.0, 1.0);
    v_uv = a_uv;
}
"#;

const FRAG_120: &str = r#"#version 120
varying vec2 v_uv;
uniform sampler2D u_tex;
uniform vec3 u_tint;
uniform vec3 u_flash_color;
uniform float u_flash_amount;
uniform float u_alpha;
void main() {
    vec4 tex = texture2D(u_tex, v_uv);
    vec3 tinted = tex.rgb * u_tint;
    vec3 final_rgb = mix(tinted, u_flash_color, u_flash_amount);
    float final_a = tex.a * u_alpha;
    gl_FragColor = vec4(final_rgb, final_a);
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

#[derive(Default)]
pub struct SpriteGlCache {
    program: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    vbo: Option<glow::Buffer>,
    u_cb_rect: Option<glow::UniformLocation>,
    u_tex: Option<glow::UniformLocation>,
    u_tint: Option<glow::UniformLocation>,
    u_flash_color: Option<glow::UniformLocation>,
    u_flash_amount: Option<glow::UniformLocation>,
    u_alpha: Option<glow::UniformLocation>,
    textures: HashMap<(usize, usize), glow::Texture>,
    tex_smooth: HashMap<(usize, usize), bool>,
    pub(crate) failed: bool,
    pending_clear: bool,
}

impl SpriteGlCache {
    pub fn new_shared() -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self::default()))
    }

    pub fn request_clear(cache: &Arc<Mutex<Self>>) {
        if let Ok(mut guard) = cache.lock() {
            guard.pending_clear = true;
        }
    }

    pub(crate) unsafe fn flush_pending_clear(&mut self, gl: &glow::Context) {
        if !self.pending_clear {
            return;
        }
        for (_, tex) in self.textures.drain() {
            gl.delete_texture(tex);
        }
        self.tex_smooth.clear();
        self.pending_clear = false;
    }

    unsafe fn ensure_program(&mut self, gl: &glow::Context) -> bool {
        if self.program.is_some() {
            return true;
        }
        if self.failed {
            return false;
        }
        let compiled = compile_gl_program(gl, VERT_140, FRAG_140)
            .or_else(|| compile_gl_program(gl, VERT_120, FRAG_120));
        let Some(prog) = compiled else {
            self.failed = true;
            return false;
        };
        let vao = gl.create_vertex_array().ok();
        let vbo = gl.create_buffer().ok();
        let (Some(vao), Some(vbo)) = (vao, vbo) else {
            gl.delete_program(prog);
            self.failed = true;
            return false;
        };
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        let stride = (4 * std::mem::size_of::<f32>()) as i32;
        if let Some(loc) = gl.get_attrib_location(prog, "a_pos") {
            gl.enable_vertex_attrib_array(loc);
            gl.vertex_attrib_pointer_f32(loc, 2, glow::FLOAT, false, stride, 0);
        }
        if let Some(loc) = gl.get_attrib_location(prog, "a_uv") {
            gl.enable_vertex_attrib_array(loc);
            gl.vertex_attrib_pointer_f32(loc, 2, glow::FLOAT, false, stride, 8);
        }
        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);

        self.u_cb_rect = gl.get_uniform_location(prog, "u_cb_rect");
        self.u_tex = gl.get_uniform_location(prog, "u_tex");
        self.u_tint = gl.get_uniform_location(prog, "u_tint");
        self.u_flash_color = gl.get_uniform_location(prog, "u_flash_color");
        self.u_flash_amount = gl.get_uniform_location(prog, "u_flash_amount");
        self.u_alpha = gl.get_uniform_location(prog, "u_alpha");
        self.program = Some(prog);
        self.vao = Some(vao);
        self.vbo = Some(vbo);
        true
    }

    pub(crate) unsafe fn ensure_texture(
        &mut self,
        gl: &glow::Context,
        key: (usize, usize),
        img: &RawSpriteImage,
        smooth: bool,
    ) -> Option<glow::Texture> {
        if let Some(&tex) = self.textures.get(&key) {
            if self.tex_smooth.get(&key) != Some(&smooth) {
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                apply_tex_filter(gl, smooth);
                gl.bind_texture(glow::TEXTURE_2D, None);
                self.tex_smooth.insert(key, smooth);
            }
            return Some(tex);
        }
        let tex = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        gl.tex_image_2d(
            glow::TEXTURE_2D, 0, glow::RGBA as i32,
            img.width as i32, img.height as i32, 0,
            glow::RGBA, glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&img.rgba)),
        );
        gl.generate_mipmap(glow::TEXTURE_2D);
        apply_tex_filter(gl, smooth);
        gl.bind_texture(glow::TEXTURE_2D, None);
        self.textures.insert(key, tex);
        self.tex_smooth.insert(key, smooth);
        Some(tex)
    }
    pub(crate) unsafe fn draw_raw_tex_verts(
        &mut self,
        gl: &glow::Context,
        tex: glow::Texture,
        cb_rect: [f32; 4],
        verts: &[f32],
        tint: [f32; 3],
        flash_color: [f32; 3],
        flash_amount: f32,
        alpha: f32,
        blend_mode: BlendMode,
    ) {
        let vert_count = (verts.len() / 4) as i32;
        if vert_count < 3 || !self.ensure_program(gl) { return; }
        let (Some(prog), Some(vao), Some(vbo)) = (self.program, self.vao, self.vbo) else { return };
        gl.disable(glow::CULL_FACE);
        gl.disable(glow::DEPTH_TEST);
        apply_blend_mode(gl, blend_mode);
        gl.use_program(Some(prog));
        gl.uniform_4_f32(self.u_cb_rect.as_ref(), cb_rect[0], cb_rect[1], cb_rect[2].max(1.0), cb_rect[3].max(1.0));
        gl.uniform_3_f32(self.u_tint.as_ref(), tint[0], tint[1], tint[2]);
        gl.uniform_3_f32(self.u_flash_color.as_ref(), flash_color[0], flash_color[1], flash_color[2]);
        gl.uniform_1_f32(self.u_flash_amount.as_ref(), flash_amount);
        gl.uniform_1_f32(self.u_alpha.as_ref(), alpha);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.uniform_1_i32(self.u_tex.as_ref(), 0);
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        let bytes = std::slice::from_raw_parts(verts.as_ptr() as *const u8, verts.len() * std::mem::size_of::<f32>());
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::DYNAMIC_DRAW);
        gl.draw_arrays(glow::TRIANGLES, 0, vert_count);
        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.use_program(None);
        restore_blend_state(gl);
    }
}

unsafe fn apply_tex_filter(gl: &glow::Context, smooth: bool) {
    let (min_f, mag_f) = if smooth {
        (glow::LINEAR_MIPMAP_LINEAR as i32, glow::LINEAR as i32)
    } else {
        (glow::NEAREST as i32, glow::NEAREST as i32)
    };
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, min_f);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, mag_f);
}

/// Dibuja un sprite usando el shader OpenGL `glow` (tinte RGB, flash/fog, alpha, blend mode y filtro).
#[allow(clippy::too_many_arguments)]
pub fn push_sprite_draw_glow(
    painter: &egui::Painter,
    clip_rect: Rect,
    cache: Arc<Mutex<SpriteGlCache>>,
    tex_key: (usize, usize),
    raw_img: Arc<RawSpriteImage>,
    fallback_tex: Option<TextureId>,
    quad: [(f32, f32, f32, f32); 4],
    tint: [f32; 3],
    flash_color: [f32; 3],
    flash_amount: f32,
    alpha: f32,
    blend_mode: BlendMode,
    smooth_textures: bool,
) {
    let verts = vec![
        quad[0].0, quad[0].1, quad[0].2, quad[0].3,
        quad[1].0, quad[1].1, quad[1].2, quad[1].3,
        quad[2].0, quad[2].1, quad[2].2, quad[2].3,
        quad[0].0, quad[0].1, quad[0].2, quad[0].3,
        quad[2].0, quad[2].1, quad[2].2, quad[2].3,
        quad[3].0, quad[3].1, quad[3].2, quad[3].3,
    ];
    push_textured_tris_glow(
        painter, clip_rect, cache, tex_key, raw_img, fallback_tex, verts,
        tint, flash_color, flash_amount, alpha, blend_mode, smooth_textures,
    );
}

/// Dibuja triángulos texturizados (`[x, y, u, v]` por vértice) en un solo draw call `glow` (fallback `egui::Mesh`).
#[allow(clippy::too_many_arguments)]
pub fn push_textured_tris_glow(
    painter: &egui::Painter,
    clip_rect: Rect,
    cache: Arc<Mutex<SpriteGlCache>>,
    tex_key: (usize, usize),
    raw_img: Arc<RawSpriteImage>,
    fallback_tex: Option<TextureId>,
    verts: Vec<f32>,
    tint: [f32; 3],
    flash_color: [f32; 3],
    flash_amount: f32,
    alpha: f32,
    blend_mode: BlendMode,
    smooth_textures: bool,
) {
    let alpha = alpha.clamp(0.0, 1.0);
    let vert_count = (verts.len() / 4) as i32;
    if alpha <= 0.001 || vert_count < 3 { return; }
    let flash_amount = flash_amount.clamp(0.0, 1.0);
    if cache.lock().is_ok_and(|c| c.failed) {
        if let Some(tid) = fallback_tex {
            let mut mesh = Mesh::with_texture(tid);
            let col = Color32::from_rgba_unmultiplied(
                (tint[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                (tint[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                (tint[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                (alpha * 255.0).round() as u8,
            );
            for chunk in verts.chunks_exact(4) {
                mesh.vertices.push(egui::epaint::Vertex { pos: Pos2::new(chunk[0], chunk[1]), uv: Pos2::new(chunk[2], chunk[3]), color: col });
            }
            let mut i = 0u32;
            while i + 2 < mesh.vertices.len() as u32 { mesh.add_triangle(i, i + 1, i + 2); i += 3; }
            painter.add(Shape::mesh(mesh));
        }
        return;
    }
    let cb = egui_glow::CallbackFn::new(move |info, gl_painter| {
        let gl = gl_painter.gl();
        let Ok(mut st) = cache.lock() else { return };
        unsafe {
            st.flush_pending_clear(gl);
            let Some(tex) = st.ensure_texture(gl, tex_key, &raw_img, smooth_textures) else { return };
            let vp = info.viewport;
            let cb_rect = [vp.min.x, vp.min.y, vp.width().max(1.0), vp.height().max(1.0)];
            st.draw_raw_tex_verts(gl, tex, cb_rect, &verts, tint, flash_color, flash_amount, alpha, blend_mode);
        }
    });
    painter.add(PaintCallback { rect: clip_rect, callback: Arc::new(cb) });
}

