use crate::draw_2d::BlendMode;
use eframe::egui::Pos2;
use eframe::glow::{self, HasContext};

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

    /// Proyección fija de capa GUI con zoom centrado en `(0, 0)` (sin coste extra de draw calls).
    pub fn neutral_gui_zoomed(center_x: f32, center_y: f32, base_scale: f32, gui_zoom: f32) -> Self {
        let z = if gui_zoom.is_finite() { gui_zoom.clamp(0.1, 8.0) } else { 1.0 };
        Self {
            cam_x: 0.0,
            cam_y: 0.0,
            cam_dir_deg: 0.0,
            cam_scale: z,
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

/// Devuelve el identificador de modo de empaquetado alfa para el shader (`0`=normal/add/sub, `1`=multiply, `2`=screen).
#[inline]
pub fn blend_kind_id(mode: BlendMode) -> i32 {
    match mode { BlendMode::Multiply => 1, BlendMode::Screen => 2, _ => 0 }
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
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        }
        BlendMode::Add => {
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE, glow::ONE, glow::ONE);
        }
        BlendMode::Subtract => {
            gl.blend_equation(glow::FUNC_REVERSE_SUBTRACT);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE, glow::ONE, glow::ONE);
        }
        BlendMode::Multiply => {
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func_separate(glow::DST_COLOR, glow::ZERO, glow::ZERO, glow::ONE);
        }
        BlendMode::Screen => {
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func_separate(glow::ONE, glow::ONE_MINUS_SRC_COLOR, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        }
    }
}

/// Restaura `FUNC_ADD` y blend `Normal` al final de cada pase para no corromper `egui`.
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

/// Compila y enlaza un programa GLSL vinculando explícitamente las ubicaciones de atributos antes de `link_program`.
///
/// # Safety
/// Requiere un contexto OpenGL activo.
pub(crate) unsafe fn compile_gl_program_attribs(
    gl: &glow::Context,
    vert_src: &str,
    frag_src: &str,
    attribs: &[(u32, &str)],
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
    for &(loc, name) in attribs {
        gl.bind_attrib_location(prog, loc, name);
    }
    gl.link_program(prog);
    gl.delete_shader(vs);
    gl.delete_shader(fs);
    if !gl.get_program_link_status(prog) {
        gl.delete_program(prog);
        return None;
    }
    Some(prog)
}
