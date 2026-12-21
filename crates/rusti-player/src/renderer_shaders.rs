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
    failed: bool,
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

    unsafe fn flush_pending_clear(&mut self, gl: &glow::Context) {
        if !self.pending_clear {
            return;
        }
        for (_, tex) in self.textures.drain() {
            gl.delete_texture(tex);
        }
        self.pending_clear = false;
    }

    unsafe fn ensure_program(&mut self, gl: &glow::Context) -> bool {
        if self.program.is_some() {
            return true;
        }
        if self.failed {
            return false;
        }
        let compiled = compile_program(gl, VERT_140, FRAG_140)
            .or_else(|| compile_program(gl, VERT_120, FRAG_120));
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

    unsafe fn ensure_texture(
        &mut self,
        gl: &glow::Context,
        key: (usize, usize),
        img: &RawSpriteImage,
    ) -> Option<glow::Texture> {
        if let Some(&tex) = self.textures.get(&key) {
            return Some(tex);
        }
        let tex = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA as i32,
            img.width as i32,
            img.height as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&img.rgba)),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        self.textures.insert(key, tex);
        Some(tex)
    }
}

unsafe fn compile_program(gl: &glow::Context, vert_src: &str, frag_src: &str) -> Option<glow::Program> {
    let vs = gl.create_shader(glow::VERTEX_SHADER).ok()?;
    gl.shader_source(vs, vert_src);
    gl.compile_shader(vs);
    if !gl.get_shader_compile_status(vs) {
        gl.delete_shader(vs);
        return None;
    }
    let fs = gl.create_shader(glow::FRAGMENT_SHADER).ok()?;
    gl.shader_source(fs, frag_src);
    gl.compile_shader(fs);
    if !gl.get_shader_compile_status(fs) {
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        return None;
    }
    let prog = gl.create_program().ok()?;
    gl.attach_shader(prog, vs);
    gl.attach_shader(prog, fs);
    gl.link_program(prog);
    gl.delete_shader(vs);
    gl.delete_shader(fs);
    if !gl.get_program_link_status(prog) {
        gl.delete_program(prog);
        return None;
    }
    Some(prog)
}

/// Dibuja un sprite usando el shader OpenGL `glow` (con tinte RGB, flash/fog y alpha en GPU).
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
) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.001 {
        return;
    }
    let flash_amount = flash_amount.clamp(0.0, 1.0);
    // Si por alguna razón el shader GL falló, usamos fallback `egui::Mesh` con tint+alpha+flip.
    let use_fallback = cache.lock().is_ok_and(|c| c.failed);
    if use_fallback {
        if let Some(tid) = fallback_tex {
            let mut mesh = Mesh::with_texture(tid);
            let r = (tint[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            let g = (tint[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            let b = (tint[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            let a = (alpha * 255.0).round() as u8;
            let col = Color32::from_rgba_unmultiplied(r, g, b, a);
            for (px, py, u, v) in quad {
                mesh.vertices.push(egui::epaint::Vertex { pos: Pos2::new(px, py), uv: Pos2::new(u, v), color: col });
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            painter.add(Shape::mesh(mesh));
        }
        return;
    }

    let verts: [f32; 24] = [
        quad[0].0, quad[0].1, quad[0].2, quad[0].3,
        quad[1].0, quad[1].1, quad[1].2, quad[1].3,
        quad[2].0, quad[2].1, quad[2].2, quad[2].3,
        quad[0].0, quad[0].1, quad[0].2, quad[0].3,
        quad[2].0, quad[2].1, quad[2].2, quad[2].3,
        quad[3].0, quad[3].1, quad[3].2, quad[3].3,
    ];
    let cb = egui_glow::CallbackFn::new(move |info, gl_painter| {
        let gl = gl_painter.gl();
        let Ok(mut st) = cache.lock() else { return };
        unsafe {
            st.flush_pending_clear(gl);
            if !st.ensure_program(gl) {
                return;
            }
            let Some(tex) = st.ensure_texture(gl, tex_key, &raw_img) else { return };
            let (Some(prog), Some(vao), Some(vbo)) = (st.program, st.vao, st.vbo) else { return };
            let vp = info.viewport;
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::DEPTH_TEST);
            gl.enable(glow::BLEND);
            gl.blend_func_separate(
                glow::SRC_ALPHA,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );
            gl.use_program(Some(prog));
            gl.uniform_4_f32(
                st.u_cb_rect.as_ref(),
                vp.min.x,
                vp.min.y,
                vp.width().max(1.0),
                vp.height().max(1.0),
            );
            gl.uniform_3_f32(st.u_tint.as_ref(), tint[0], tint[1], tint[2]);
            gl.uniform_3_f32(st.u_flash_color.as_ref(), flash_color[0], flash_color[1], flash_color[2]);
            gl.uniform_1_f32(st.u_flash_amount.as_ref(), flash_amount);
            gl.uniform_1_f32(st.u_alpha.as_ref(), alpha);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.uniform_1_i32(st.u_tex.as_ref(), 0);

            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let bytes = std::slice::from_raw_parts(
                verts.as_ptr() as *const u8,
                std::mem::size_of_val(&verts),
            );
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::DYNAMIC_DRAW);
            gl.draw_arrays(glow::TRIANGLES, 0, 6);

            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
        }
    });
    painter.add(PaintCallback { rect: clip_rect, callback: Arc::new(cb) });
}

