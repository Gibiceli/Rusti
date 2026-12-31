//! OpenGL `glow` renderer for per-sprite `sprite_fx` shaders (uber shader + cached custom GLSL).

use crate::draw_2d::BlendMode;
use crate::renderer_batch::BATCH_VERTEX_FLOATS;
use crate::renderer_primitives::{apply_blend_mode, blend_kind_id, compile_gl_program_attribs, restore_blend_state};
use crate::renderer_sprite_fx_glsl::{FX_FRAG_120, FX_FRAG_140, FX_VERT_120, FX_VERT_140};
use crate::sprite_fx::SpriteFxDraw;
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

const FX_ATTRIBS: &[(u32, &str)] = &[
    (0, "a_pos"),
    (1, "a_uv"),
    (2, "a_tint_alpha"),
    (3, "a_flash"),
];

struct FxProgramEntry {
    prog: glow::Program,
    u_cb_rect: Option<glow::UniformLocation>,
    u_tex: Option<glow::UniformLocation>,
    u_mode: Option<glow::UniformLocation>,
    u_blend_kind: Option<glow::UniformLocation>,
    u_tex_size: Option<glow::UniformLocation>,
    u_frame_bounds: Option<glow::UniformLocation>,
    u_rotated: Option<glow::UniformLocation>,
    u_p0: Option<glow::UniformLocation>,
    u_p1: Option<glow::UniformLocation>,
    u_color: Option<glow::UniformLocation>,
    u_time: Option<glow::UniformLocation>,
}

impl FxProgramEntry {
    unsafe fn from_program(gl: &glow::Context, prog: glow::Program) -> Self {
        Self {
            prog,
            u_cb_rect: gl.get_uniform_location(prog, "u_cb_rect"),
            u_tex: gl.get_uniform_location(prog, "u_tex"),
            u_mode: gl.get_uniform_location(prog, "u_mode"),
            u_blend_kind: gl.get_uniform_location(prog, "u_blend_kind"),
            u_tex_size: gl.get_uniform_location(prog, "u_tex_size"),
            u_frame_bounds: gl.get_uniform_location(prog, "u_frame_bounds"),
            u_rotated: gl.get_uniform_location(prog, "u_rotated"),
            u_p0: gl.get_uniform_location(prog, "u_p0"),
            u_p1: gl.get_uniform_location(prog, "u_p1"),
            u_color: gl.get_uniform_location(prog, "u_color"),
            u_time: gl.get_uniform_location(prog, "u_time"),
        }
    }
}

fn hash_str(s: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

#[derive(Default)]
pub(crate) struct SpriteFxGlCache {
    uber: Option<FxProgramEntry>,
    uber_failed: bool,
    custom: HashMap<String, (u64, Option<FxProgramEntry>)>,
}

impl SpriteFxGlCache {
    pub(crate) unsafe fn clear(&mut self, gl: &glow::Context) {
        if let Some(u) = self.uber.take() {
            gl.delete_program(u.prog);
        }
        for (_, (_, opt)) in self.custom.drain() {
            if let Some(e) = opt {
                gl.delete_program(e.prog);
            }
        }
        self.uber_failed = false;
    }

    unsafe fn ensure_uber(&mut self, gl: &glow::Context) -> Option<&FxProgramEntry> {
        if self.uber.is_none() && !self.uber_failed {
            let compiled = compile_gl_program_attribs(gl, FX_VERT_140, FX_FRAG_140, FX_ATTRIBS)
                .or_else(|| compile_gl_program_attribs(gl, FX_VERT_120, FX_FRAG_120, FX_ATTRIBS));
            match compiled {
                Some(p) => self.uber = Some(FxProgramEntry::from_program(gl, p)),
                None => self.uber_failed = true,
            }
        }
        self.uber.as_ref()
    }

    unsafe fn ensure_custom(&mut self, gl: &glow::Context, key: &str, frag_src: &str) -> Option<&FxProgramEntry> {
        let sig = hash_str(frag_src);
        let needs_compile = match self.custom.get(key) {
            Some((prev, _)) => *prev != sig,
            None => true,
        };
        if needs_compile {
            if let Some((_, Some(old))) = self.custom.remove(key) {
                gl.delete_program(old.prog);
            }
            let compiled = compile_gl_program_attribs(gl, FX_VERT_140, frag_src, FX_ATTRIBS)
                .or_else(|| compile_gl_program_attribs(gl, FX_VERT_120, frag_src, FX_ATTRIBS));
            self.custom.insert(key.to_string(), (sig, compiled.map(|p| FxProgramEntry::from_program(gl, p))));
        }
        self.custom.get(key).and_then(|(_, opt)| opt.as_ref())
    }

    /// Draws a single `fx` batch reusing the caller's already-bound VAO/VBO (offset `vert_start`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn draw_fx_range(
        &mut self,
        gl: &glow::Context,
        tex: glow::Texture,
        cb_rect: [f32; 4],
        vert_start: i32,
        vert_count: i32,
        draw: &SpriteFxDraw,
        blend_mode: BlendMode,
        time_secs: f32,
        tex_size: [f32; 2],
    ) -> bool {
        if vert_count < 3 {
            return false;
        }
        let entry = if draw.mode_id == 9 {
            let (Some(k), Some(f)) = (draw.custom_key.as_deref(), draw.custom_frag.as_deref()) else { return false };
            match self.ensure_custom(gl, k, f) {
                Some(e) => e,
                None => return false,
            }
        } else {
            match self.ensure_uber(gl) {
                Some(e) => e,
                None => return false,
            }
        };
        let _ = BATCH_VERTEX_FLOATS;
        gl.use_program(Some(entry.prog));
        gl.uniform_4_f32(entry.u_cb_rect.as_ref(), cb_rect[0], cb_rect[1], cb_rect[2].max(1.0), cb_rect[3].max(1.0));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.uniform_1_i32(entry.u_tex.as_ref(), 0);
        gl.uniform_1_i32(entry.u_mode.as_ref(), draw.mode_id);
        gl.uniform_1_i32(entry.u_blend_kind.as_ref(), blend_kind_id(blend_mode));
        gl.uniform_2_f32(entry.u_tex_size.as_ref(), tex_size[0].max(1.0), tex_size[1].max(1.0));
        gl.uniform_4_f32(entry.u_frame_bounds.as_ref(), draw.frame_bounds[0], draw.frame_bounds[1], draw.frame_bounds[2], draw.frame_bounds[3]);
        gl.uniform_1_i32(entry.u_rotated.as_ref(), if draw.rotated { 1 } else { 0 });
        gl.uniform_4_f32(entry.u_p0.as_ref(), draw.p0[0], draw.p0[1], draw.p0[2], draw.p0[3]);
        gl.uniform_4_f32(entry.u_p1.as_ref(), draw.p1[0], draw.p1[1], draw.p1[2], draw.p1[3]);
        gl.uniform_3_f32(entry.u_color.as_ref(), draw.color[0], draw.color[1], draw.color[2]);
        gl.uniform_1_f32(entry.u_time.as_ref(), if time_secs.is_finite() { time_secs } else { 0.0 });
        apply_blend_mode(gl, blend_mode);
        gl.draw_arrays(glow::TRIANGLES, vert_start, vert_count);
        restore_blend_state(gl);
        true
    }
}
