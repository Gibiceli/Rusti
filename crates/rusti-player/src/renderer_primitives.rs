use crate::draw_2d::{build_world_triangles, BlendMode, DrawCommand};
use eframe::egui::{self, Color32, Mesh, PaintCallback, Pos2, Rect, Shape};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::sync::{Arc, Mutex};

const PRIM_VERT_140: &str = r#"#version 140
in vec2 a_pos;
uniform vec4 u_cb_rect;
void main() {
    vec2 ndc = vec2(
        ((a_pos.x - u_cb_rect.x) / u_cb_rect.z) * 2.0 - 1.0,
        1.0 - ((a_pos.y - u_cb_rect.y) / u_cb_rect.w) * 2.0
    );
    gl_Position = vec4(ndc, 0.0, 1.0);
}
"#;

const PRIM_FRAG_140: &str = r#"#version 140
uniform vec4 u_color;
out vec4 frag_color;
void main() {
    frag_color = u_color;
}
"#;

const PRIM_VERT_120: &str = r#"#version 120
attribute vec2 a_pos;
uniform vec4 u_cb_rect;
void main() {
    vec2 ndc = vec2(
        ((a_pos.x - u_cb_rect.x) / u_cb_rect.z) * 2.0 - 1.0,
        1.0 - ((a_pos.y - u_cb_rect.y) / u_cb_rect.w) * 2.0
    );
    gl_Position = vec4(ndc, 0.0, 1.0);
}
"#;

const PRIM_FRAG_120: &str = r#"#version 120
uniform vec4 u_color;
void main() {
    gl_FragColor = u_color;
}
"#;

#[derive(Debug, Clone, Copy)]
pub struct StageCameraView {
    pub cam_x: f32,
    pub cam_y: f32,
    pub cam_dir_deg: f32,
    pub cam_scale: f32,
    pub center_x: f32,
    pub center_y: f32,
    pub base_scale: f32,
}

impl StageCameraView {
    pub fn neutral_gui(center_x: f32, center_y: f32, base_scale: f32) -> Self {
        Self {
            cam_x: 0.0,
            cam_y: 0.0,
            cam_dir_deg: 0.0,
            cam_scale: 1.0,
            center_x,
            center_y,
            base_scale,
        }
    }

    pub fn world_to_screen(&self, wx: f32, wy: f32) -> Pos2 {
        let (dx, dy) = (wx - self.cam_x, wy - self.cam_y);
        let rad = (-self.cam_dir_deg).to_radians();
        let (rx, ry) = (dx * rad.cos() - dy * rad.sin(), dx * rad.sin() + dy * rad.cos());
        let s = self.cam_scale * self.base_scale;
        Pos2::new(self.center_x + rx * s, self.center_y - ry * s)
    }
}

/// Aplica el modo de mezcla solicitado en OpenGL `glow`.
///
/// # Safety
/// Requiere un contexto OpenGL activo.
pub unsafe fn apply_blend_mode(gl: &glow::Context, mode: BlendMode) {
    gl.enable(glow::BLEND);
    match mode {
        BlendMode::Normal => {
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func_separate(
                glow::SRC_ALPHA,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );
        }
        BlendMode::Add => {
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE, glow::ONE, glow::ONE);
        }
        BlendMode::Subtract => {
            gl.blend_equation(glow::FUNC_REVERSE_SUBTRACT);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE, glow::ONE, glow::ONE);
        }
    }
}

/// Restaura `FUNC_ADD` y blend `Normal` al final de cada draw para no corromper `egui`.
///
/// # Safety
/// Requiere un contexto OpenGL activo.
pub unsafe fn restore_blend_state(gl: &glow::Context) {
    gl.blend_equation(glow::FUNC_ADD);
    gl.blend_func_separate(
        glow::SRC_ALPHA,
        glow::ONE_MINUS_SRC_ALPHA,
        glow::ONE,
        glow::ONE_MINUS_SRC_ALPHA,
    );
}

/// Compila y enlaza un programa GLSL desde sus fuentes de vertex y fragment shader.
///
/// # Safety
/// Requiere un contexto OpenGL activo.
pub(crate) unsafe fn compile_gl_program(
    gl: &glow::Context,
    vert_src: &str,
    frag_src: &str,
) -> Option<glow::Program> {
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

#[derive(Default)]
pub struct PrimitiveGlCache {
    program: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    vbo: Option<glow::Buffer>,
    u_cb_rect: Option<glow::UniformLocation>,
    u_color: Option<glow::UniformLocation>,
    failed: bool,
}

impl PrimitiveGlCache {
    pub fn new_shared() -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self::default()))
    }

    unsafe fn ensure_program(&mut self, gl: &glow::Context) -> bool {
        if self.program.is_some() {
            return true;
        }
        if self.failed {
            return false;
        }
        let compiled = compile_gl_program(gl, PRIM_VERT_140, PRIM_FRAG_140)
            .or_else(|| compile_gl_program(gl, PRIM_VERT_120, PRIM_FRAG_120));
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
        let stride = (2 * std::mem::size_of::<f32>()) as i32;
        if let Some(loc) = gl.get_attrib_location(prog, "a_pos") {
            gl.enable_vertex_attrib_array(loc);
            gl.vertex_attrib_pointer_f32(loc, 2, glow::FLOAT, false, stride, 0);
        }
        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        self.u_cb_rect = gl.get_uniform_location(prog, "u_cb_rect");
        self.u_color = gl.get_uniform_location(prog, "u_color");
        self.program = Some(prog);
        self.vao = Some(vao);
        self.vbo = Some(vbo);
        true
    }

    pub(crate) unsafe fn draw_solid_verts(
        &mut self,
        gl: &glow::Context,
        cb_rect: [f32; 4],
        verts: &[f32],
        color: [f32; 4],
        blend_mode: BlendMode,
    ) {
        let vert_count = (verts.len() / 2) as i32;
        if vert_count < 3 || !self.ensure_program(gl) { return; }
        let (Some(prog), Some(vao), Some(vbo)) = (self.program, self.vao, self.vbo) else { return };
        gl.disable(glow::CULL_FACE);
        gl.disable(glow::DEPTH_TEST);
        apply_blend_mode(gl, blend_mode);
        gl.use_program(Some(prog));
        gl.uniform_4_f32(self.u_cb_rect.as_ref(), cb_rect[0], cb_rect[1], cb_rect[2].max(1.0), cb_rect[3].max(1.0));
        gl.uniform_4_f32(self.u_color.as_ref(), color[0], color[1], color[2], color[3]);
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        let bytes = std::slice::from_raw_parts(verts.as_ptr() as *const u8, verts.len() * std::mem::size_of::<f32>());
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::DYNAMIC_DRAW);
        gl.draw_arrays(glow::TRIANGLES, 0, vert_count);
        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        gl.use_program(None);
        restore_blend_state(gl);
    }
}

/// Dibuja una primitiva 2D (`DrawCommand`) en GPU `glow` usando la misma proyección NDC `u_cb_rect`.
pub fn push_draw_command_glow(
    painter: &egui::Painter,
    clip_rect: Rect,
    cache: Arc<Mutex<PrimitiveGlCache>>,
    cmd: &DrawCommand,
    view: StageCameraView,
) {
    let alpha = cmd.alpha.clamp(0.0, 1.0);
    if alpha <= 0.001 {
        return;
    }
    let world_tris = build_world_triangles(&cmd.kind);
    if world_tris.len() < 3 {
        return;
    }
    let color = [
        cmd.color[0].clamp(0.0, 1.0),
        cmd.color[1].clamp(0.0, 1.0),
        cmd.color[2].clamp(0.0, 1.0),
        alpha,
    ];
    let screen_pts: Vec<Pos2> = world_tris
        .into_iter()
        .map(|[wx, wy]| view.world_to_screen(wx, wy))
        .collect();

    if cache.lock().is_ok_and(|c| c.failed) {
        let mut mesh = Mesh::default();
        let col = Color32::from_rgba_unmultiplied(
            (color[0] * 255.0).round() as u8,
            (color[1] * 255.0).round() as u8,
            (color[2] * 255.0).round() as u8,
            (color[3] * 255.0).round() as u8,
        );
        for &p in &screen_pts {
            mesh.colored_vertex(p, col);
        }
        let mut i = 0u32;
        while (i + 2) < screen_pts.len() as u32 {
            mesh.add_triangle(i, i + 1, i + 2);
            i += 3;
        }
        painter.add(Shape::mesh(mesh));
        return;
    }

    let mut verts: Vec<f32> = Vec::with_capacity(screen_pts.len() * 2);
    for p in &screen_pts {
        if p.x.is_finite() && p.y.is_finite() {
            verts.push(p.x);
            verts.push(p.y);
        }
    }
    let vert_count = (verts.len() / 2) as i32;
    if vert_count < 3 {
        return;
    }
    let blend_mode = cmd.blend_mode;
    let cb = egui_glow::CallbackFn::new(move |info, gl_painter| {
        let gl = gl_painter.gl();
        let Ok(mut st) = cache.lock() else { return };
        unsafe {
            if !st.ensure_program(gl) {
                return;
            }
            let (Some(prog), Some(vao), Some(vbo)) = (st.program, st.vao, st.vbo) else { return };
            let vp = info.viewport;
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::DEPTH_TEST);
            apply_blend_mode(gl, blend_mode);
            gl.use_program(Some(prog));
            gl.uniform_4_f32(
                st.u_cb_rect.as_ref(),
                vp.min.x,
                vp.min.y,
                vp.width().max(1.0),
                vp.height().max(1.0),
            );
            gl.uniform_4_f32(st.u_color.as_ref(), color[0], color[1], color[2], color[3]);
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let bytes = std::slice::from_raw_parts(
                verts.as_ptr() as *const u8,
                verts.len() * std::mem::size_of::<f32>(),
            );
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::DYNAMIC_DRAW);
            gl.draw_arrays(glow::TRIANGLES, 0, vert_count);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.use_program(None);
            restore_blend_state(gl);
        }
    });
    painter.add(PaintCallback { rect: clip_rect, callback: Arc::new(cb) });
}

