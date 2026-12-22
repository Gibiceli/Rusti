use crate::draw_2d::BlendMode;

/// Número de floats por vértice compacto: `a_pos(2) + a_uv(2) + a_tint_alpha(4) + a_flash(4)`.
pub const BATCH_VERTEX_FLOATS: usize = 12;

/// Clave de textura lógica usada para agrupar triángulos contiguos en lotes GPU.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BatchTextureKey {
    Sprite(usize, usize),
    Font(String),
    Surface(String),
    Solid,
}

/// Rango contiguo de vértices en `BatchList::vertices` que comparte textura y `BlendMode`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderBatch {
    pub key: BatchTextureKey,
    pub blend_mode: BlendMode,
    pub vert_start: usize,
    pub vert_count: usize,
}

/// Buffer unificado headless de vértices y lotes GPU respetando el orden exacto de `depth`.
#[derive(Debug, Clone, Default)]
pub struct BatchList {
    pub vertices: Vec<f32>,
    pub batches: Vec<RenderBatch>,
}

#[inline]
fn clamp_unit(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { fallback }
}

impl BatchList {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.vertices.clear();
        self.batches.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.batches.is_empty() || self.vertices.len() < BATCH_VERTEX_FLOATS * 3
    }

    pub fn vertex_count(&self) -> usize {
        self.vertices.len() / BATCH_VERTEX_FLOATS
    }

    pub fn triangle_count(&self) -> usize {
        self.vertex_count() / 3
    }

    pub fn draw_calls(&self) -> usize {
        self.batches.len()
    }

    fn record_batch(&mut self, key: BatchTextureKey, blend_mode: BlendMode, vert_start: usize, vert_count: usize) {
        if vert_count < 3 {
            return;
        }
        if let Some(last) = self.batches.last_mut() {
            if last.key == key && last.blend_mode == blend_mode && last.vert_start + last.vert_count == vert_start {
                last.vert_count += vert_count;
                return;
            }
        }
        self.batches.push(RenderBatch { key, blend_mode, vert_start, vert_count });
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

    /// Añade un quad `(a, b, c, d)` en orden horario/antihorario convirtiéndolo en 2 triángulos.
    #[allow(clippy::too_many_arguments)]
    pub fn push_quad(
        &mut self,
        key: BatchTextureKey,
        blend_mode: BlendMode,
        quad: [(f32, f32, f32, f32); 4],
        tint: [f32; 3],
        alpha: f32,
        flash_color: [f32; 3],
        flash_amount: f32,
    ) {
        let tris = [quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]];
        self.push_triangles(key, blend_mode, &tris, tint, alpha, flash_color, flash_amount);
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

