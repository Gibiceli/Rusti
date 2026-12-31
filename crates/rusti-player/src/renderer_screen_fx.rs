//! OpenGL `glow` executors for `lighting_2d` (`Multiply` pass) and `screen_fx` (FBO composite + `uMask`).

use crate::lighting_2d::{LightKind, Lighting2DState, MAX_LIGHTS_GPU};
use crate::renderer_primitives::{compile_gl_program_attribs, restore_blend_state, StageCameraView};
use crate::renderer_screen_fx_glsl::{
    screen_frag_140, FS_VERT_120, FS_VERT_140, LIGHT_FRAG_120, LIGHT_FRAG_140, SCREEN_FRAG_120,
};
use crate::screen_fx::PostFxSnapshot;
use eframe::glow::{self, HasContext};

const FS_ATTRIBS: &[(u32, &str)] = &[(0, "a_pos"), (1, "a_uv")];

#[derive(Default)]
pub(crate) struct LightingGlCache {
    prog: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    vbo: Option<glow::Buffer>,
    failed: bool,
}

impl LightingGlCache {
    unsafe fn ensure(&mut self, gl: &glow::Context) -> bool {
        if self.prog.is_some() && self.vbo.is_some() { return true; }
        if self.failed { return false; }
        let Some(prog) = compile_gl_program_attribs(gl, FS_VERT_140, LIGHT_FRAG_140, FS_ATTRIBS)
            .or_else(|| compile_gl_program_attribs(gl, FS_VERT_120, LIGHT_FRAG_120, FS_ATTRIBS))
        else { self.failed = true; return false; };
        let Ok(vbo) = gl.create_buffer() else { gl.delete_program(prog); self.failed = true; return false; };
        let vao = gl.create_vertex_array().ok();
        let verts: [f32; 24] = [
            -1.0, -1.0, 0.0, 0.0,  1.0, -1.0, 1.0, 0.0,  1.0,  1.0, 1.0, 1.0,
            -1.0, -1.0, 0.0, 0.0,  1.0,  1.0, 1.0, 1.0, -1.0,  1.0, 0.0, 1.0,
        ];
        if let Some(va) = vao { gl.bind_vertex_array(Some(va)); }
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, std::slice::from_raw_parts(verts.as_ptr() as *const u8, verts.len() * 4), glow::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0); gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
        gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);
        if vao.is_some() { gl.bind_vertex_array(None); }
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        self.prog = Some(prog); self.vao = vao; self.vbo = Some(vbo); true
    }

    /// Multiplies the active render target by `ambient + lights` without darkening `Draw GUI`.
    pub(crate) unsafe fn draw_multiply(
        &mut self,
        gl: &glow::Context,
        vp_rect: [f32; 4],
        lighting: &Lighting2DState,
        view: StageCameraView,
    ) {
        if !lighting.is_active() || !self.ensure(gl) { return; }
        let (Some(prog), Some(vbo)) = (self.prog, self.vbo) else { return };
        let (vw, vh) = (vp_rect[2].max(1.0), vp_rect[3].max(1.0));
        let s = lighting.ambient_strength.clamp(0.0, 1.0);
        let amb = [
            1.0 + (lighting.ambient_color[0] - 1.0) * s,
            1.0 + (lighting.ambient_color[1] - 1.0) * s,
            1.0 + (lighting.ambient_color[2] - 1.0) * s,
        ];
        gl.use_program(Some(prog));
        if let Some(u) = gl.get_uniform_location(prog, "u_vp_size") { gl.uniform_2_f32(Some(&u), vw, vh); }
        if let Some(u) = gl.get_uniform_location(prog, "u_ambient") { gl.uniform_3_f32(Some(&u), amb[0], amb[1], amb[2]); }
        let mut count = 0usize;
        for (_, lk) in lighting.lights.iter().rev().take(MAX_LIGHTS_GPU) {
            let (wx, wy, rad, col, inten, cone_ang, cone_cos) = match *lk {
                LightKind::Point { x, y, radius, color, intensity } => (x, y, radius, color, intensity, 0.0_f32, -2.0_f32),
                LightKind::Cone { x, y, angle_deg, spread_deg, radius, color, intensity } => {
                    let a = (angle_deg + view.cam_dir_deg).to_radians();
                    (x, y, radius, color, intensity, a, (spread_deg * 0.5).to_radians().cos())
                }
            };
            let sp = view.world_to_screen(wx, wy);
            let px = sp.x - vp_rect[0];
            let py = vh - (sp.y - vp_rect[1]);
            let r_px = (rad * view.cam_scale * view.base_scale).max(1.0);
            if let Some(u) = gl.get_uniform_location(prog, &format!("u_l_pos[{}]", count)) { gl.uniform_4_f32(Some(&u), px, py, r_px, inten); }
            if let Some(u) = gl.get_uniform_location(prog, &format!("u_l_cone[{}]", count)) { gl.uniform_2_f32(Some(&u), cone_ang, cone_cos); }
            if let Some(u) = gl.get_uniform_location(prog, &format!("u_l_col[{}]", count)) { gl.uniform_3_f32(Some(&u), col[0], col[1], col[2]); }
            count += 1;
        }
        if let Some(u) = gl.get_uniform_location(prog, "u_num_lights") { gl.uniform_1_i32(Some(&u), count as i32); }
        gl.enable(glow::BLEND);
        gl.blend_equation(glow::FUNC_ADD);
        gl.blend_func_separate(glow::DST_COLOR, glow::ZERO, glow::ZERO, glow::ONE);
        if let Some(va) = self.vao { gl.bind_vertex_array(Some(va)); }
        else {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.enable_vertex_attrib_array(0); gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);
        }
        gl.draw_arrays(glow::TRIANGLES, 0, 6);
        if self.vao.is_some() { gl.bind_vertex_array(None); }
        else { gl.disable_vertex_attrib_array(0); gl.disable_vertex_attrib_array(1); gl.bind_buffer(glow::ARRAY_BUFFER, None); }
        gl.use_program(None);
        restore_blend_state(gl);
    }
}

#[derive(Default)]
pub(crate) struct ScreenFxGlCache {
    prog: Option<glow::Program>,
    failed: bool,
}

impl ScreenFxGlCache {
    unsafe fn ensure(&mut self, gl: &glow::Context) -> Option<glow::Program> {
        if self.prog.is_some() { return self.prog; }
        if self.failed { return None; }
        let frag_140 = screen_frag_140();
        match compile_gl_program_attribs(gl, FS_VERT_140, &frag_140, FS_ATTRIBS)
            .or_else(|| compile_gl_program_attribs(gl, FS_VERT_120, SCREEN_FRAG_120, FS_ATTRIBS))
        {
            Some(p) => { self.prog = Some(p); Some(p) }
            None => { self.failed = true; None }
        }
    }

    /// Uploads `PostFxSnapshot` uniforms (including refractive rain, wet lens, and optional `uMask`) and composites `tex`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn composite_fx(
        &mut self,
        gl: &glow::Context,
        tex: glow::Texture,
        mask_tex: Option<glow::Texture>,
        tex_size: [f32; 2],
        vao: Option<glow::VertexArray>,
        vbo: glow::Buffer,
        aa_strength: f32,
        fx: &PostFxSnapshot,
        vp_rect: [f32; 4],
        view: StageCameraView,
    ) -> bool {
        let Some(prog) = self.ensure(gl) else { return false };
        let s = &fx.screen;
        let (vw, vh) = (vp_rect[2].max(1.0), vp_rect[3].max(1.0));
        gl.use_program(Some(prog));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        if let Some(u) = gl.get_uniform_location(prog, "u_tex") { gl.uniform_1_i32(Some(&u), 0); }
        gl.active_texture(glow::TEXTURE1);
        if let Some(mt) = mask_tex {
            gl.bind_texture(glow::TEXTURE_2D, Some(mt));
            if let Some(u) = gl.get_uniform_location(prog, "u_mask") { gl.uniform_1_i32(Some(&u), 1); }
            if let Some(u) = gl.get_uniform_location(prog, "u_has_mask") { gl.uniform_1_i32(Some(&u), 1); }
        } else {
            gl.bind_texture(glow::TEXTURE_2D, None);
            if let Some(u) = gl.get_uniform_location(prog, "u_has_mask") { gl.uniform_1_i32(Some(&u), 0); }
        }
        gl.active_texture(glow::TEXTURE0);
        if let Some(u) = gl.get_uniform_location(prog, "u_tex_size") { gl.uniform_2_f32(Some(&u), tex_size[0], tex_size[1]); }
        if let Some(u) = gl.get_uniform_location(prog, "u_aspect") { gl.uniform_1_f32(Some(&u), vw / vh); }
        if let Some(u) = gl.get_uniform_location(prog, "u_aa") { gl.uniform_1_f32(Some(&u), aa_strength.clamp(0.0, 1.0)); }
        if let Some(u) = gl.get_uniform_location(prog, "u_time") { gl.uniform_1_f32(Some(&u), fx.time_secs); }
        if let Some(u) = gl.get_uniform_location(prog, "u_hsbc") { gl.uniform_4_f32(Some(&u), s.brightness, s.hue, s.contrast, s.saturation); }
        if let Some(u) = gl.get_uniform_location(prog, "u_misc") { gl.uniform_4_f32(Some(&u), s.grayscale, s.blur, s.chromatic, s.mosaic); }
        if let Some(u) = gl.get_uniform_location(prog, "u_vignette") { gl.uniform_4_f32(Some(&u), s.vignette_strength, s.vignette_radius, s.tint_amount, s.rain_intensity); }
        if let Some(u) = gl.get_uniform_location(prog, "u_rain_cfg") { gl.uniform_4_f32(Some(&u), s.rain_scale, s.rain_speed, s.rain_slant, s.rain_refract); }
        if let Some(u) = gl.get_uniform_location(prog, "u_wet_cfg") { gl.uniform_4_f32(Some(&u), s.wet_amount, s.wet_scale, s.wet_speed, s.wet_distort); }
        if let Some(u) = gl.get_uniform_location(prog, "u_wet_extra") { gl.uniform_2_f32(Some(&u), s.wet_fog, s.wet_light_react); }
        if let Some(u) = gl.get_uniform_location(prog, "u_tint") { gl.uniform_3_f32(Some(&u), s.tint_color[0], s.tint_color[1], s.tint_color[2]); }
        if let Some(u) = gl.get_uniform_location(prog, "u_rain_col") { gl.uniform_3_f32(Some(&u), s.rain_color[0], s.rain_color[1], s.rain_color[2]); }
        if let Some(u) = gl.get_uniform_location(prog, "u_wipe") { gl.uniform_4_f32(Some(&u), s.wipe_mode as f32, s.wipe_progress, 0.0, 0.0); }
        if let Some(u) = gl.get_uniform_location(prog, "u_wipe_col") { gl.uniform_3_f32(Some(&u), s.wipe_color[0], s.wipe_color[1], s.wipe_color[2]); }
        let mut cnt = 0usize;
        for (_, lk) in fx.lighting.lights.iter().rev().take(8) {
            let (wx, wy, rad, col, inten) = match *lk {
                LightKind::Point { x, y, radius, color, intensity }
                | LightKind::Cone { x, y, radius, color, intensity, .. } => (x, y, radius, color, intensity),
            };
            let sp = view.world_to_screen(wx, wy);
            let lu = (sp.x - vp_rect[0]) / vw;
            let lv = 1.0 - (sp.y - vp_rect[1]) / vh;
            let lr = (rad * view.cam_scale * view.base_scale) / vh;
            if let Some(u) = gl.get_uniform_location(prog, &format!("u_light_pos[{}]", cnt)) { gl.uniform_4_f32(Some(&u), lu, lv, lr, inten); }
            if let Some(u) = gl.get_uniform_location(prog, &format!("u_light_col[{}]", cnt)) { gl.uniform_3_f32(Some(&u), col[0], col[1], col[2]); }
            cnt += 1;
        }
        if let Some(u) = gl.get_uniform_location(prog, "u_num_lights") { gl.uniform_1_i32(Some(&u), cnt as i32); }
        gl.enable(glow::BLEND); gl.blend_equation(glow::FUNC_ADD);
        gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        if let Some(va) = vao { gl.bind_vertex_array(Some(va)); }
        else {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.enable_vertex_attrib_array(0); gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);
        }
        gl.draw_arrays(glow::TRIANGLES, 0, 6);
        if vao.is_some() { gl.bind_vertex_array(None); }
        else { gl.disable_vertex_attrib_array(0); gl.disable_vertex_attrib_array(1); gl.bind_buffer(glow::ARRAY_BUFFER, None); }
        gl.active_texture(glow::TEXTURE1); gl.bind_texture(glow::TEXTURE_2D, None);
        gl.active_texture(glow::TEXTURE0); gl.bind_texture(glow::TEXTURE_2D, None);
        gl.use_program(None);
        restore_blend_state(gl);
        true
    }
}
