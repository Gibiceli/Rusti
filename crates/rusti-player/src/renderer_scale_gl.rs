//! Offscreen OpenGL `glow` render-scale helper (`renderScale` GTA-4-style + `antialiasingStrength`).
//!
//! Zero-cost bypass when `render_scale >= 0.99`. When `render_scale < 0.99`, renders the scene
//! into a smaller RGBA framebuffer (`W*scale x H*scale`) and composites it back over the stage
//! viewport using a tiny nearest/linear mix shader controlled by `antialiasing_strength` (`0..=1`).

use crate::renderer_primitives::{compile_gl_program_attribs, restore_blend_state};
use eframe::egui::PaintCallbackInfo;
use eframe::glow::{self, HasContext};
use std::sync::{Arc, Mutex};

const VERT_140: &str = r#"#version 140
in vec2 a_pos;
in vec2 a_uv;
out vec2 v_uv;
void main() {
    v_uv = a_uv;
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
"#;

const FRAG_140: &str = r#"#version 140
in vec2 v_uv;
uniform sampler2D u_tex;
uniform vec2 u_tex_size;
uniform float u_aa;
out vec4 frag_color;
void main() {
    vec2 nearest_uv = (floor(v_uv * u_tex_size) + 0.5) / u_tex_size;
    vec4 c_near = texture(u_tex, nearest_uv);
    vec4 c_lin  = texture(u_tex, v_uv);
    frag_color = mix(c_near, c_lin, u_aa);
}
"#;

const VERT_120: &str = r#"#version 120
attribute vec2 a_pos;
attribute vec2 a_uv;
varying vec2 v_uv;
void main() {
    v_uv = a_uv;
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
"#;

const FRAG_120: &str = r#"#version 120
varying vec2 v_uv;
uniform sampler2D u_tex;
uniform vec2 u_tex_size;
uniform float u_aa;
void main() {
    vec2 nearest_uv = (floor(v_uv * u_tex_size) + 0.5) / u_tex_size;
    vec4 c_near = texture2D(u_tex, nearest_uv);
    vec4 c_lin  = texture2D(u_tex, v_uv);
    gl_FragColor = mix(c_near, c_lin, u_aa);
}
"#;

pub struct StageScaleGlCache {
    fbo: Option<glow::Framebuffer>,
    tex: Option<glow::Texture>,
    width: i32,
    height: i32,
    prog: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    vbo: Option<glow::Buffer>,
    u_tex: Option<glow::UniformLocation>,
    u_tex_size: Option<glow::UniformLocation>,
    u_aa: Option<glow::UniformLocation>,
    saved_fbo: i32,
    saved_vp: [i32; 4],
    saved_scissor: [i32; 4],
    saved_scissor_on: bool,
    active: bool,
    failed: bool,
    screen_fx_gl: crate::renderer_screen_fx::ScreenFxGlCache,
    light_gl: crate::renderer_screen_fx::LightingGlCache,
}

impl Default for StageScaleGlCache {
    fn default() -> Self {
        Self {
            fbo: None, tex: None, width: 0, height: 0,
            prog: None, vao: None, vbo: None,
            u_tex: None, u_tex_size: None, u_aa: None,
            saved_fbo: 0, saved_vp: [0; 4], saved_scissor: [0; 4],
            saved_scissor_on: false, active: false, failed: false,
            screen_fx_gl: Default::default(), light_gl: Default::default(),
        }
    }
}

impl StageScaleGlCache {
    pub fn new_shared() -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self::default()))
    }

    unsafe fn ensure_program(&mut self, gl: &glow::Context) -> bool {
        if self.prog.is_some() && self.vbo.is_some() {
            return true;
        }
        if self.failed {
            return false;
        }
        let attribs = &[(0, "a_pos"), (1, "a_uv")];
        let Some(prog) = compile_gl_program_attribs(gl, VERT_140, FRAG_140, attribs)
            .or_else(|| compile_gl_program_attribs(gl, VERT_120, FRAG_120, attribs))
        else {
            self.failed = true;
            return false;
        };
        let Ok(vbo) = gl.create_buffer() else {
            gl.delete_program(prog);
            self.failed = true;
            return false;
        };
        let vao = gl.create_vertex_array().ok();
        let verts: [f32; 24] = [
            -1.0, -1.0, 0.0, 0.0,  1.0, -1.0, 1.0, 0.0,  1.0,  1.0, 1.0, 1.0,
            -1.0, -1.0, 0.0, 0.0,  1.0,  1.0, 1.0, 1.0, -1.0,  1.0, 0.0, 1.0,
        ];
        if let Some(va) = vao { gl.bind_vertex_array(Some(va)); }
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        let bytes = std::slice::from_raw_parts(verts.as_ptr() as *const u8, verts.len() * 4);
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
        gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);
        if vao.is_some() { gl.bind_vertex_array(None); }
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        self.u_tex = gl.get_uniform_location(prog, "u_tex");
        self.u_tex_size = gl.get_uniform_location(prog, "u_tex_size");
        self.u_aa = gl.get_uniform_location(prog, "u_aa");
        self.prog = Some(prog);
        self.vao = vao;
        self.vbo = Some(vbo);
        true
    }

    unsafe fn ensure_target(&mut self, gl: &glow::Context, w: i32, h: i32) -> bool {
        if self.fbo.is_some() && self.tex.is_some() && self.width == w && self.height == h {
            return true;
        }
        if let Some(f) = self.fbo.take() { gl.delete_framebuffer(f); }
        if let Some(t) = self.tex.take() { gl.delete_texture(t); }
        let (Ok(tex), Ok(fbo)) = (gl.create_texture(), gl.create_framebuffer()) else {
            self.failed = true;
            return false;
        };
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_image_2d(
            glow::TEXTURE_2D, 0, glow::RGBA as i32, w, h, 0,
            glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            gl.delete_framebuffer(fbo);
            gl.delete_texture(tex);
            self.failed = true;
            return false;
        }
        self.fbo = Some(fbo);
        self.tex = Some(tex);
        self.width = w;
        self.height = h;
        true
    }

    /// Redirects scene rendering into the offscreen FBO if `render_scale < 0.99` or `force_fbo` (screen FX).
    /// # Safety
    /// Requires an active OpenGL context.
    pub unsafe fn begin(&mut self, gl: &glow::Context, info: &PaintCallbackInfo, render_scale: f32) -> bool {
        self.begin_fx(gl, info, render_scale, false)
    }

    /// # Safety
    /// Requires an active OpenGL context.
    pub unsafe fn begin_fx(&mut self, gl: &glow::Context, info: &PaintCallbackInfo, render_scale: f32, force_fbo: bool) -> bool {
        self.active = false;
        if (render_scale >= 0.99 && !force_fbo) || self.failed {
            return false;
        }
        let vp_px = info.viewport_in_pixels();
        let scale = render_scale.clamp(0.25, 1.0);
        let target_w = ((vp_px.width_px as f32) * scale).round().max(16.0) as i32;
        let target_h = ((vp_px.height_px as f32) * scale).round().max(16.0) as i32;
        if !force_fbo && target_w >= vp_px.width_px && target_h >= vp_px.height_px {
            return false;
        }
        if !self.ensure_program(gl) {
            return false;
        }
        self.saved_fbo = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
        gl.get_parameter_i32_slice(glow::VIEWPORT, &mut self.saved_vp);
        gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut self.saved_scissor);
        self.saved_scissor_on = gl.is_enabled(glow::SCISSOR_TEST);
        if !self.ensure_target(gl, target_w, target_h) {
            let fbo = std::num::NonZeroU32::new(self.saved_fbo as u32).map(glow::NativeFramebuffer);
            gl.bind_framebuffer(glow::FRAMEBUFFER, fbo);
            return false;
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, self.fbo);
        gl.viewport(0, 0, target_w, target_h);
        gl.disable(glow::SCISSOR_TEST);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
        self.active = true;
        true
    }

    /// Multiplies the active render target by `ambient + lights` without darkening `Draw GUI`.
    /// # Safety
    /// Requires an active OpenGL context.
    pub unsafe fn draw_lighting_multiply(&mut self, gl: &glow::Context, vp_rect: [f32; 4], lighting: &crate::lighting_2d::Lighting2DState, view: crate::renderer_primitives::StageCameraView) {
        self.light_gl.draw_multiply(gl, vp_rect, lighting, view);
    }

    /// Restores the main framebuffer and composites the scaled texture with `aa_strength` (`0..=1`).
    /// # Safety
    /// Requires an active OpenGL context and a prior `begin()` returning `true`.
    pub unsafe fn end_and_composite(&mut self, gl: &glow::Context, aa_strength: f32) {
        self.end_and_composite_fx(gl, aa_strength, None, None, [0.0, 0.0, 1.0, 1.0], crate::renderer_primitives::StageCameraView::neutral_gui(0.0, 0.0, 1.0));
    }

    /// Restores the main framebuffer and composites with optional `screen_fx` post-processing.
    /// # Safety
    /// Requires an active OpenGL context and a prior `begin_fx()` returning `true`.
    pub unsafe fn end_and_composite_fx(&mut self, gl: &glow::Context, aa_strength: f32, fx_opt: Option<&crate::screen_fx::PostFxSnapshot>, mask_tex: Option<glow::Texture>, vp_rect: [f32; 4], view: crate::renderer_primitives::StageCameraView) {
        if !self.active { return; }
        self.active = false;
        let restore_fbo = std::num::NonZeroU32::new(self.saved_fbo as u32).map(glow::NativeFramebuffer);
        gl.bind_framebuffer(glow::FRAMEBUFFER, restore_fbo);
        gl.viewport(self.saved_vp[0], self.saved_vp[1], self.saved_vp[2], self.saved_vp[3]);
        if self.saved_scissor_on {
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(self.saved_scissor[0], self.saved_scissor[1], self.saved_scissor[2], self.saved_scissor[3]);
        } else {
            gl.disable(glow::SCISSOR_TEST);
        }
        let (Some(prog), Some(vbo), Some(tex)) = (self.prog, self.vbo, self.tex) else { return };
        if let Some(fx) = fx_opt.filter(|f| f.screen.is_active()) {
            if self.screen_fx_gl.composite_fx(gl, tex, mask_tex, [self.width as f32, self.height as f32], self.vao, vbo, aa_strength, fx, vp_rect, view) {
                return;
            }
        }
        gl.use_program(Some(prog));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        if let Some(ref u) = self.u_tex { gl.uniform_1_i32(Some(u), 0); }
        if let Some(ref u) = self.u_tex_size { gl.uniform_2_f32(Some(u), self.width as f32, self.height as f32); }
        if let Some(ref u) = self.u_aa { gl.uniform_1_f32(Some(u), aa_strength.clamp(0.0, 1.0)); }
        gl.enable(glow::BLEND);
        gl.blend_equation(glow::FUNC_ADD);
        gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        if let Some(va) = self.vao {
            gl.bind_vertex_array(Some(va));
        } else {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.enable_vertex_attrib_array(0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);
        }
        gl.draw_arrays(glow::TRIANGLES, 0, 6);
        if self.vao.is_some() {
            gl.bind_vertex_array(None);
        } else {
            gl.disable_vertex_attrib_array(0);
            gl.disable_vertex_attrib_array(1);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
        }
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.use_program(None);
        restore_blend_state(gl);
    }
}
