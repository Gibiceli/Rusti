use crate::draw_2d::{BlendMode, DrawCommand, DrawItem};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Número de floats por vértice compacto: `a_pos(2) + a_uv(2) + a_tint_alpha(4) + a_flash(4)`.
pub const BATCH_VERTEX_FLOATS: usize = 12;

/// Clave de textura lógica usada para agrupar triángulos contiguos en lotes GPU.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BatchTextureKey {
    Sprite(usize, usize),
    Background(String),
    Tilemap(String),
    Font(String),
    Surface(String),
    ExternalAtlas(String),
    Solid,
}

/// Rango contiguo de vértices en `BatchList::vertices` que comparte textura y `BlendMode`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderBatch {
    pub key: BatchTextureKey, pub blend_mode: BlendMode,
    pub vert_start: usize, pub vert_count: usize, pub fx_idx: Option<usize>,
}

/// Buffer unificado headless de vértices y lotes GPU respetando el orden exacto de `depth`.
#[derive(Debug, Clone, Default)]
pub struct BatchList {
    pub vertices: Vec<f32>, pub batches: Vec<RenderBatch>,
    pub fx_items: Vec<crate::sprite_fx::SpriteFxDraw>, pub fx_time: f32,
}

#[inline]
fn clamp_unit(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { fallback }
}

impl BatchList {
    pub fn new() -> Self { Self::default() }
    pub fn clear(&mut self) { self.vertices.clear(); self.batches.clear(); self.fx_items.clear(); }
    pub fn is_empty(&self) -> bool { self.batches.is_empty() || self.vertices.len() < BATCH_VERTEX_FLOATS * 3 }
    pub fn vertex_count(&self) -> usize { self.vertices.len() / BATCH_VERTEX_FLOATS }
    pub fn triangle_count(&self) -> usize { self.vertex_count() / 3 }
    pub fn draw_calls(&self) -> usize { self.batches.len() }

    fn record_batch(&mut self, key: BatchTextureKey, blend_mode: BlendMode, vert_start: usize, vert_count: usize) {
        self.record_batch_fx(key, blend_mode, vert_start, vert_count, None);
    }

    fn record_batch_fx(&mut self, key: BatchTextureKey, blend_mode: BlendMode, vert_start: usize, vert_count: usize, fx_idx: Option<usize>) {
        if vert_count < 3 { return; }
        if fx_idx.is_none() {
            if let Some(last) = self.batches.last_mut() {
                if last.fx_idx.is_none() && last.key == key && last.blend_mode == blend_mode && last.vert_start + last.vert_count == vert_start {
                    last.vert_count += vert_count; return;
                }
            }
        }
        self.batches.push(RenderBatch { key, blend_mode, vert_start, vert_count, fx_idx });
    }

    #[inline]
    fn push_vertex_raw(&mut self, x: f32, y: f32, u: f32, v: f32, tint_alpha: [f32; 4], flash: [f32; 4]) {
        self.vertices.extend_from_slice(&[
            x, y, u, v,
            tint_alpha[0], tint_alpha[1], tint_alpha[2], tint_alpha[3],
            flash[0], flash[1], flash[2], flash[3],
        ]);
    }

    /// Añade un slice de vértices `(x, y, u, v)` agrupados de 3 en 3 (triángulos completos).
    #[allow(clippy::too_many_arguments)]
    pub fn push_triangles(
        &mut self,
        key: BatchTextureKey,
        blend_mode: BlendMode,
        pos_uv: &[(f32, f32, f32, f32)],
        tint: [f32; 3],
        alpha: f32,
        flash_color: [f32; 3],
        flash_amount: f32,
    ) {
        let a = clamp_unit(alpha, 0.0);
        if a <= 0.001 || pos_uv.len() < 3 {
            return;
        }
        let tint_alpha = [clamp_unit(tint[0], 1.0), clamp_unit(tint[1], 1.0), clamp_unit(tint[2], 1.0), a];
        let flash = [
            clamp_unit(flash_color[0], 0.0),
            clamp_unit(flash_color[1], 0.0),
            clamp_unit(flash_color[2], 0.0),
            clamp_unit(flash_amount, 0.0),
        ];
        let vert_start = self.vertex_count();
        let mut added = 0usize;
        for tri in pos_uv.chunks_exact(3) {
            if !tri.iter().all(|p| p.0.is_finite() && p.1.is_finite() && p.2.is_finite() && p.3.is_finite()) {
                continue;
            }
            for p in tri {
                self.push_vertex_raw(p.0, p.1, p.2, p.3, tint_alpha, flash);
            }
            added += 3;
        }
        self.record_batch(key, blend_mode, vert_start, added);
    }

    /// Añade un quad `(a, b, c, d)` en orden horario/antihorario convirtiéndolo en 2 triángulos sin array intermedio.
    #[allow(clippy::too_many_arguments)]
    pub fn push_quad(
        &mut self, key: BatchTextureKey, blend_mode: BlendMode, quad: [(f32, f32, f32, f32); 4],
        tint: [f32; 3], alpha: f32, flash_color: [f32; 3], flash_amount: f32,
    ) {
        self.push_quad_fx(key, blend_mode, quad, tint, alpha, flash_color, flash_amount, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_quad_fx(
        &mut self, key: BatchTextureKey, blend_mode: BlendMode, quad: [(f32, f32, f32, f32); 4],
        tint: [f32; 3], alpha: f32, flash_color: [f32; 3], flash_amount: f32,
        fx_draw: Option<crate::sprite_fx::SpriteFxDraw>,
    ) {
        let a = clamp_unit(alpha, 0.0);
        if a <= 0.001 || !quad.iter().all(|p| p.0.is_finite() && p.1.is_finite() && p.2.is_finite() && p.3.is_finite()) { return; }
        let ta = [clamp_unit(tint[0], 1.0), clamp_unit(tint[1], 1.0), clamp_unit(tint[2], 1.0), a];
        let fl = [clamp_unit(flash_color[0], 0.0), clamp_unit(flash_color[1], 0.0), clamp_unit(flash_color[2], 0.0), clamp_unit(flash_amount, 0.0)];
        let (vs, [p0, p1, p2, p3]) = (self.vertex_count(), quad);
        for p in [p0, p1, p2, p0, p2, p3] { self.push_vertex_raw(p.0, p.1, p.2, p.3, ta, fl); }
        let fx_idx = fx_draw.map(|d| { let i = self.fx_items.len(); self.fx_items.push(d); i });
        self.record_batch_fx(key, blend_mode, vs, 6, fx_idx);
    }

    /// Emite un quad de sprite usando métricas cacheadas `CostumeMetrics` y UVs opcionales de atlas/strip (100% headless).
    #[allow(clippy::too_many_arguments)]
    pub fn push_costumed_instance_quad(
        &mut self,
        inst: &crate::instances::Instance,
        metrics: &crate::costume_metrics::CostumeMetrics,
        screen_x: f32,
        screen_y: f32,
        angle_rad: f32,
        flip_x_lr: bool,
        cam_scale: f32,
        base_scale: f32,
    ) -> bool {
        if inst.is_stage || !inst.visible || inst.alpha <= 0.001 || !metrics.has_texture {
            return false;
        }
        let (piv_x, piv_y) = inst.active_pivot.unwrap_or((metrics.pivot_x, metrics.pivot_y));
        let quad = if let Some(frame) = inst.anim.active_atlas_frame {
            let p = crate::animation::compute_atlas_frame_quad_params(metrics.tex_w, metrics.tex_h, frame);
            let (lw, lh) = p.logical_size;
            let (apx, apy) = inst.active_pivot.unwrap_or((lw * (metrics.pivot_x / metrics.world_w.max(1.0)), lh * (metrics.pivot_y / metrics.world_h.max(1.0))));
            crate::vm_visuals::compute_sprite_quad_with_uv(
                p.draw_size, p.logical_size, p.trim_offset_local, p.uv_corners, apx, apy,
                inst.size_pct, inst.scale_x, inst.scale_y, flip_x_lr,
                screen_x, screen_y, angle_rad, cam_scale, base_scale,
            )
        } else {
            crate::vm_visuals::compute_sprite_quad_fast(
                metrics.world_w, metrics.world_h, piv_x, piv_y,
                inst.size_pct, inst.scale_x, inst.scale_y, flip_x_lr,
                screen_x, screen_y, angle_rad, cam_scale, base_scale,
            )
        };
        let fx_draw = inst.fx.as_deref()
            .filter(|f| !matches!(f.mode, crate::sprite_fx::SpriteFxMode::None))
            .map(|f| crate::sprite_fx::pack_sprite_fx_draw_ex(f, crate::sprite_fx::quad_uv_bounds(&quad), inst.anim.active_atlas_frame.is_some_and(|af| af.rotated)));
        if let Some(draw) = fx_draw {
            let a = clamp_unit(inst.alpha, 0.0);
            if a <= 0.001 || !quad.iter().all(|p| p.0.is_finite() && p.1.is_finite() && p.2.is_finite() && p.3.is_finite()) { return false; }
            let ta = [clamp_unit(inst.tint[0], 1.0), clamp_unit(inst.tint[1], 1.0), clamp_unit(inst.tint[2], 1.0), a];
            let fl = [clamp_unit(inst.flash_color[0], 0.0), clamp_unit(inst.flash_color[1], 0.0), clamp_unit(inst.flash_color[2], 0.0), clamp_unit(inst.flash_amount, 0.0)];
            let (vs, [p0, p1, p2, p3]) = (self.vertex_count(), quad);
            for p in [p0, p1, p2, p0, p2, p3] { self.push_vertex_raw(p.0, p.1, p.2, p.3, ta, fl); }
            let idx = self.fx_items.len(); self.fx_items.push(draw);
            self.record_batch_fx(BatchTextureKey::Sprite(inst.template_idx, inst.current_costume), inst.blend_mode, vs, 6, Some(idx));
        } else {
            self.push_quad(
                BatchTextureKey::Sprite(inst.template_idx, inst.current_costume), inst.blend_mode, quad,
                inst.tint, inst.alpha, inst.flash_color, inst.flash_amount,
            );
        }
        true
    }

    /// Añade vértices planos `[x, y, u, v, ...]` (p. ej. Nine-Slice o texto bitmap).
    #[allow(clippy::too_many_arguments)]
    pub fn push_verts_4f(
        &mut self,
        key: BatchTextureKey,
        blend_mode: BlendMode,
        verts_4f: &[f32],
        tint: [f32; 3],
        alpha: f32,
        flash_color: [f32; 3],
        flash_amount: f32,
    ) {
        let a = clamp_unit(alpha, 0.0);
        if a <= 0.001 || verts_4f.len() < 12 {
            return;
        }
        let tint_alpha = [clamp_unit(tint[0], 1.0), clamp_unit(tint[1], 1.0), clamp_unit(tint[2], 1.0), a];
        let flash = [
            clamp_unit(flash_color[0], 0.0),
            clamp_unit(flash_color[1], 0.0),
            clamp_unit(flash_color[2], 0.0),
            clamp_unit(flash_amount, 0.0),
        ];
        let vert_start = self.vertex_count();
        let mut added = 0usize;
        for tri in verts_4f.chunks_exact(12) {
            if !tri.iter().all(|v| v.is_finite()) {
                continue;
            }
            for p in tri.chunks_exact(4) {
                self.push_vertex_raw(p[0], p[1], p[2], p[3], tint_alpha, flash);
            }
            added += 3;
        }
        self.record_batch(key, blend_mode, vert_start, added);
    }

    /// Añade triángulos sólidos de color plano usando la clave `BatchTextureKey::Solid`.
    pub fn push_solid_triangles(&mut self, blend_mode: BlendMode, pts: &[[f32; 2]], color: [f32; 3], alpha: f32) {
        let a = clamp_unit(alpha, 0.0);
        if a <= 0.001 || pts.len() < 3 {
            return;
        }
        let tint_alpha = [clamp_unit(color[0], 1.0), clamp_unit(color[1], 1.0), clamp_unit(color[2], 1.0), a];
        let flash = [0.0, 0.0, 0.0, 0.0];
        let vert_start = self.vertex_count();
        let mut added = 0usize;
        for tri in pts.chunks_exact(3) {
            if !tri.iter().all(|p| p[0].is_finite() && p[1].is_finite()) {
                continue;
            }
            for p in tri {
                self.push_vertex_raw(p[0], p[1], 0.5, 0.5, tint_alpha, flash);
            }
            added += 3;
        }
        self.record_batch(BatchTextureKey::Solid, blend_mode, vert_start, added);
    }

    /// Añade una `surface_draw` preservando la inversión vertical de UV de FBO OpenGL (`v=1.0` arriba, `v=0.0` abajo).
    #[allow(clippy::too_many_arguments)]
    pub fn push_surface_quad(
        &mut self,
        name: String,
        blend_mode: BlendMode,
        quad_screen: [(f32, f32); 4],
        tint: [f32; 3],
        alpha: f32,
        flash_color: [f32; 3],
        flash_amount: f32,
    ) {
        let [a, b, c, d] = quad_screen;
        let quad = [
            (a.0, a.1, 0.0, 1.0),
            (b.0, b.1, 1.0, 1.0),
            (c.0, c.1, 1.0, 0.0),
            (d.0, d.1, 0.0, 0.0),
        ];
        self.push_quad(BatchTextureKey::Surface(name), blend_mode, quad, tint, alpha, flash_color, flash_amount);
    }

    /// Añade un sub-rectángulo de surface usando UVs ya invertidas `[u0, v_top, u1, v_bot]`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_surface_part_quad(
        &mut self,
        name: String,
        blend_mode: BlendMode,
        quad_screen: [(f32, f32); 4],
        uv: [f32; 4],
        tint: [f32; 3],
        alpha: f32,
        flash_color: [f32; 3],
        flash_amount: f32,
    ) {
        let [a, b, c, d] = quad_screen;
        let [u0, v_top, u1, v_bot] = uv;
        let quad = [
            (a.0, a.1, u0, v_top),
            (b.0, b.1, u1, v_top),
            (c.0, c.1, u1, v_bot),
            (d.0, d.1, u0, v_bot),
        ];
        self.push_quad(BatchTextureKey::Surface(name), blend_mode, quad, tint, alpha, flash_color, flash_amount);
    }
}

/// Buffers persistentes reutilizados por frame (`.clear()` conserva `Vec::capacity` sin realocar).
#[derive(Debug, Default)]
pub struct SceneBatchScratch {
    pub batch_list: Arc<Mutex<BatchList>>,
    pub order_ids: Vec<u64>,
    pub draw_keys: Vec<(i32, u8, u64, DrawItem)>,
    pub draw_items: Vec<DrawItem>,
    pub font_keys: HashMap<String, Arc<crate::bitmap_font_data::BitmapFont>>,
    pub fx_time: f32,
    pub post_fx: Option<crate::screen_fx::PostFxSnapshot>,
}

impl SceneBatchScratch {
    pub fn new() -> Self { Self::default() }
    pub fn build_draw_order_into(&mut self, sprites: impl Iterator<Item = (usize, i32, u64)>, prims: &[DrawCommand]) {
        self.draw_keys.clear();
        self.draw_items.clear();
        for (index, depth, id) in sprites { self.draw_keys.push((depth, 0, id, DrawItem::Sprite { index })); }
        for (index, cmd) in prims.iter().enumerate() { self.draw_keys.push((cmd.depth, 1, cmd.seq, DrawItem::Primitive { index })); }
        self.draw_keys.sort_by_key(|k| (k.0, k.1, k.2));
        self.draw_items.extend(self.draw_keys.iter().map(|k| k.3));
    }
}

/// Empaqueta triángulos sólidos `[x, y]` al formato compacto de 12 floats por vértice (para FBOs).
pub fn pack_solid_verts_12f(pts: &[[f32; 2]], color: [f32; 3], alpha: f32) -> Vec<f32> {
    let mut list = BatchList::new();
    list.push_solid_triangles(BlendMode::Normal, pts, color, alpha);
    list.vertices
}

/// Empaqueta vértices planos `[x, y, u, v]` al formato compacto de 12 floats por vértice (para FBOs).
pub fn pack_tex_verts_12f(
    verts_4f: &[f32],
    tint: [f32; 3],
    alpha: f32,
    flash_color: [f32; 3],
    flash_amount: f32,
) -> Vec<f32> {
    let mut list = BatchList::new();
    list.push_verts_4f(BatchTextureKey::Solid, BlendMode::Normal, verts_4f, tint, alpha, flash_color, flash_amount);
    list.vertices
}

