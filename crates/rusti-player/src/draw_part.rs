//! Sub-rectangle drawing helpers (`draw_sprite_part` and `draw_surface_part`).

use crate::draw_2d::{BlendMode, DrawKind};
use crate::vm::RustiEngine;
use serde_json::Value;
use std::collections::HashMap;

#[inline]
fn clamp_region(start: f32, size: f32, max_dim: f32) -> Option<(f32, f32)> {
    if !start.is_finite() || !size.is_finite() || !max_dim.is_finite() || max_dim <= 0.0 || size <= 0.0 {
        return None;
    }
    let s0 = start.clamp(0.0, max_dim);
    let s1 = (start + size).clamp(0.0, max_dim);
    if s1 - s0 <= 1e-4 {
        return None;
    }
    Some((s0 / max_dim, s1 / max_dim))
}

/// Computes top-left-origin texture UVs `[u0, v0, u1, v1]` for `draw_sprite_part`.
/// Source coordinates `(sx, sy, sw, sh)` are measured from top-left `(0, 0)` of logical size `(src_w, src_h)`.
pub fn compute_sprite_part_uv(sx: f32, sy: f32, sw: f32, sh: f32, src_w: f32, src_h: f32) -> Option<[f32; 4]> {
    let (u0, u1) = clamp_region(sx, sw, src_w)?;
    let (v0, v1) = clamp_region(sy, sh, src_h)?;
    Some([u0, v0, u1, v1])
}

/// Computes OpenGL FBO UVs `[u0, v_top, u1, v_bot]` for `draw_surface_part`.
/// Source coordinates `(sx, sy, sw, sh)` are measured from top-left `(0, 0)`; FBO stores `v = 1.0` at top.
pub fn compute_surface_part_uv(sx: f32, sy: f32, sw: f32, sh: f32, surf_w: f32, surf_h: f32) -> Option<[f32; 4]> {
    let (u0, u1) = clamp_region(sx, sw, surf_w)?;
    let (v0_top_down, v1_top_down) = clamp_region(sy, sh, surf_h)?;
    Some([u0, 1.0 - v0_top_down, u1, 1.0 - v1_top_down])
}

impl RustiEngine {
    pub(crate) fn try_exec_sprite_part(
        &mut self,
        inst_id: u64,
        inputs: &HashMap<String, Value>,
        depth: i32,
        blend_mode: BlendMode,
        alpha: f32,
        tpl_idx: usize,
        costume_idx: usize,
        tint: [f32; 3],
        flash_color: [f32; 3],
        flash_amount: f32,
    ) -> bool {
        let sx = self.eval_num_input(inst_id, inputs, "SX", 0.0);
        let sy = self.eval_num_input(inst_id, inputs, "SY", 0.0);
        let sw = self.eval_num_input(inst_id, inputs, "SW", 32.0);
        let sh = self.eval_num_input(inst_id, inputs, "SH", 32.0);
        let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
        let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
        let w = self.eval_num_input(inst_id, inputs, "W", sw);
        let h = self.eval_num_input(inst_id, inputs, "H", sh);
        let kind = DrawKind::SpritePart {
            x, y, w, h, sx, sy, sw, sh,
            template_idx: tpl_idx,
            costume_idx,
            tint,
            flash_color,
            flash_amount,
        };
        if self.surfaces.has_active_target() {
            self.surfaces.push_draw(depth, blend_mode, tint, alpha, kind);
        } else if self.in_draw_gui {
            self.gui_draw_queue.push(depth, blend_mode, tint, alpha, kind);
        } else {
            self.draw_queue.push(depth, blend_mode, tint, alpha, kind);
        }
        true
    }

    pub(crate) fn try_exec_surface_part(
        &mut self,
        inst_id: u64,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        let name = self.eval_str_input(inst_id, inputs, "NAME");
        let key = name.trim();
        let Some(spec) = self.surfaces.spec(key) else {
            return true;
        };
        let Some((depth, blend_mode, alpha, tint, flash_color, flash_amount)) =
            self.pool.items.get(&inst_id).map(|sp| {
                (sp.depth, sp.blend_mode, sp.alpha, sp.tint, sp.flash_color, sp.flash_amount)
            })
        else {
            return true;
        };
        let sx = self.eval_num_input(inst_id, inputs, "SX", 0.0);
        let sy = self.eval_num_input(inst_id, inputs, "SY", 0.0);
        let sw = self.eval_num_input(inst_id, inputs, "SW", spec.width as f32);
        let sh = self.eval_num_input(inst_id, inputs, "SH", spec.height as f32);
        let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
        let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
        let w = self.eval_num_input(inst_id, inputs, "W", sw);
        let h = self.eval_num_input(inst_id, inputs, "H", sh);
        let kind = DrawKind::SurfacePart {
            name: key.to_string(),
            x, y, w, h, sx, sy, sw, sh,
            surf_w: spec.width as f32,
            surf_h: spec.height as f32,
            tint,
            flash_color,
            flash_amount,
        };
        if self.in_draw_gui {
            self.gui_draw_queue.push(depth, blend_mode, tint, alpha, kind);
        } else {
            self.draw_queue.push(depth, blend_mode, tint, alpha, kind);
        }
        true
    }
}

#[cfg(feature = "gui")]
pub(crate) mod gl_part {
    use super::{compute_sprite_part_uv, compute_surface_part_uv};
    use crate::draw_2d::{DrawCommand, DrawKind};
    use crate::draw_gui::gl_draw::SceneRenderAssets;
    use crate::renderer_batch::{BatchList, BatchTextureKey};
    use crate::renderer_primitives::StageCameraView;

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_sprite_part_view_quad(
        x: f32, y: f32, w: f32, h: f32,
        sx: f32, sy: f32, sw: f32, sh: f32,
        src_w: f32, src_h: f32,
        view: StageCameraView,
    ) -> Option<[(f32, f32, f32, f32); 4]> {
        let (hw, hh) = (w.abs() * 0.5, h.abs() * 0.5);
        if hw <= 1e-4 || hh <= 1e-4 { return None; }
        let [u0, v0, u1, v1] = compute_sprite_part_uv(sx, sy, sw, sh, src_w, src_h)?;
        let (a, b) = (view.world_to_screen(x - hw, y + hh), view.world_to_screen(x + hw, y + hh));
        let (c, d) = (view.world_to_screen(x + hw, y - hh), view.world_to_screen(x - hw, y - hh));
        Some([(a.x, a.y, u0, v0), (b.x, b.y, u1, v0), (c.x, c.y, u1, v1), (d.x, d.y, u0, v1)])
    }

    pub(crate) fn sprite_logical_size(
        template_idx: usize,
        costume_idx: usize,
        assets: &SceneRenderAssets<'_>,
    ) -> Option<(f32, f32)> {
        if let Some(m) = assets.costume_metrics.get(template_idx).and_then(|v| v.get(costume_idx)) {
            if m.world_w > 0.0 && m.world_h > 0.0 {
                return Some((m.world_w, m.world_h));
            }
        }
        let raw = assets.raw_images.get(&(template_idx, costume_idx))?;
        Some((raw.width as f32, raw.height as f32))
    }

    pub(crate) fn try_push_part_command(
        batch: &mut BatchList,
        cmd: &DrawCommand,
        view: StageCameraView,
        assets: &SceneRenderAssets<'_>,
    ) -> bool {
        match &cmd.kind {
            DrawKind::SpritePart {
                x, y, w, h, sx, sy, sw, sh, template_idx, costume_idx, tint, flash_color, flash_amount,
            } => {
                let key = (*template_idx, *costume_idx);
                if !assets.raw_images.contains_key(&key) { return true; }
                let Some((src_w, src_h)) = sprite_logical_size(*template_idx, *costume_idx, assets) else { return true };
                let Some(quad) = build_sprite_part_view_quad(*x, *y, *w, *h, *sx, *sy, *sw, *sh, src_w, src_h, view) else { return true };
                batch.push_quad(
                    BatchTextureKey::Sprite(key.0, key.1), cmd.blend_mode, quad,
                    *tint, cmd.alpha, *flash_color, *flash_amount,
                );
                true
            }
            DrawKind::SurfacePart {
                name, x, y, w, h, sx, sy, sw, sh, surf_w, surf_h, tint, flash_color, flash_amount,
            } => {
                let (hw, hh) = (w.abs() * 0.5, h.abs() * 0.5);
                if hw <= 1e-4 || hh <= 1e-4 { return true; }
                let Some(uv) = compute_surface_part_uv(*sx, *sy, *sw, *sh, *surf_w, *surf_h) else { return true };
                let (a, b) = (view.world_to_screen(x - hw, y + hh), view.world_to_screen(x + hw, y + hh));
                let (c, d) = (view.world_to_screen(x + hw, y - hh), view.world_to_screen(x - hw, y - hh));
                batch.push_surface_part_quad(
                    name.clone(), cmd.blend_mode, [(a.x, a.y), (b.x, b.y), (c.x, c.y), (d.x, d.y)],
                    uv, *tint, cmd.alpha, *flash_color, *flash_amount,
                );
                true
            }
            _ => false,
        }
    }
}

