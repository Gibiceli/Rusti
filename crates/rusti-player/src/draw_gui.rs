use crate::vm::RustiEngine;

/// Proyecta una coordenada GUI `(x, y)` (centro `(0, 0)`, `+Y` arriba) usando cámara fija neutra.
/// Inmune al desplazamiento, rotación y zoom de la cámara; respeta únicamente el letterbox del escenario.
pub fn gui_to_screen(x: f32, y: f32, stage_center: (f32, f32), base_scale: f32) -> (f32, f32) {
    (
        stage_center.0 + x * base_scale,
        stage_center.1 - y * base_scale,
    )
}

impl RustiEngine {
    /// Ejecuta todos los hats `event_on_draw_gui` en orden de render (`depth`, luego `id`).
    /// Mientras se ejecuta, los bloques `draw_*` encolan automáticamente en `gui_draw_queue`.
    pub(crate) fn run_draw_gui_pass(&mut self) {
        if !self.compiled.has_any_draw_gui { return; }
        let saved = self.in_draw_gui;
        self.in_draw_gui = true;
        let order = self.pool.render_order_ids();
        for id in order {
            self.run_lifecycle_hat_now(id, "event_on_draw_gui", false);
        }
        self.in_draw_gui = saved;
    }
}

#[cfg(feature = "gui")]
pub mod gl_draw {
    use crate::costume_metrics::costume_world_metrics;
    use crate::nineslice::build_nineslice_quads;
    use crate::project_types::RustiProject;
    use crate::renderer_primitives::StageCameraView;
    use crate::renderer_shaders::{RawSpriteImage, SpriteGlCache};
    use crate::renderer_surfaces::SurfaceGlCache;
    use crate::renderer_text::TextGlCache;
    use eframe::egui::TextureHandle;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// Recursos de dibujo compartidos entre `rusti-player` y `rusti-editor/src/viewport.rs`.
    pub struct SceneRenderAssets<'a> {
        pub project: &'a RustiProject,
        pub costume_metrics: &'a [Vec<crate::costume_metrics::CostumeMetrics>],
        pub textures: &'a HashMap<(usize, usize), TextureHandle>,
        pub raw_images: &'a HashMap<(usize, usize), Arc<RawSpriteImage>>,
        pub gl_cache: &'a Arc<Mutex<SpriteGlCache>>,
        pub surf_cache: &'a Arc<Mutex<SurfaceGlCache>>,
        pub text_cache: &'a Arc<Mutex<TextGlCache>>,
        pub external_atlases: &'a HashMap<String, Arc<crate::runtime_atlas::ExternalImageData>>,
        pub smooth_textures: bool,
    }

    pub(crate) fn build_nineslice_view_verts(
        x: f32, y: f32, w: f32, h: f32,
        template_idx: usize, costume_idx: usize,
        slice: crate::nineslice::NineSlice,
        view: StageCameraView,
        assets: &SceneRenderAssets<'_>,
    ) -> Option<((usize, usize), Arc<RawSpriteImage>, Vec<f32>)> {
        let key = (template_idx, costume_idx);
        let (raw, def) = (assets.raw_images.get(&key)?, assets.project.objects.get(template_idx)?);
        let (lw, lh) = match def.costumes.get(costume_idx) {
            Some(cref) => {
                let (lw, lh, _, _) = costume_world_metrics(cref, Some((raw.width as f32, raw.height as f32)));
                (lw, lh)
            }
            None => (raw.width as f32, raw.height as f32),
        };
        let quads = build_nineslice_quads((x, y), w, h, lw, lh, slice);
        if quads.is_empty() { return None; }
        let mut verts = Vec::with_capacity(quads.len() * 24);
        for q in quads {
            let [x0, y0, x1, y1] = q.pos_rect;
            let [u0, v0, u1, v1] = q.uv_rect;
            let (a, b) = (view.world_to_screen(x0, y1), view.world_to_screen(x1, y1));
            let (c, d) = (view.world_to_screen(x1, y0), view.world_to_screen(x0, y0));
            verts.extend_from_slice(&[
                a.x, a.y, u0, v0, b.x, b.y, u1, v0, c.x, c.y, u1, v1,
                a.x, a.y, u0, v0, c.x, c.y, u1, v1, d.x, d.y, u0, v1,
            ]);
        }
        Some((key, Arc::clone(raw), verts))
    }

    /// Shared texture loading & metrics sync for `rusti-player` and `rusti-editor/src/viewport.rs`.
    pub fn sync_project_costume_textures(
        ctx: &eframe::egui::Context,
        engine: &mut crate::vm::RustiEngine,
        textures: &mut HashMap<(usize, usize), TextureHandle>,
        raw_images: &mut HashMap<(usize, usize), Arc<RawSpriteImage>>,
        textures_loaded: &mut bool,
        tex_prefix: &str,
    ) {
        if *textures_loaded {
            let missing: Vec<((usize, usize), usize, usize)> = raw_images
                .iter()
                .filter(|((si, ci), _)| !engine.costume_metrics.get(*si).and_then(|v| v.get(*ci)).is_some_and(|m| m.has_texture))
                .map(|(k, img)| (*k, img.width, img.height))
                .collect();
            for ((si, ci), w, h) in missing { engine.set_costume_texture_metrics(si, ci, w, h); }
            return;
        }
        *textures_loaded = true;
        let opts = if engine.smooth_textures { eframe::egui::TextureOptions::LINEAR } else { eframe::egui::TextureOptions::NEAREST };
        let mut updates = Vec::new();
        for (si, def) in engine.project.objects.iter().enumerate() {
            for (ci, c) in def.costumes.iter().enumerate() {
                if def.is_stage && !c.full_path.is_file() { continue; }
                let img = crate::costume::load_costume_image_scaled(&c.full_path, &c.data_format, c.svg_scale);
                updates.push((si, ci, img.width, img.height));
                let color_img = eframe::egui::ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
                let tex = ctx.load_texture(format!("{}_{}_{}_{}", tex_prefix, def.name, ci, c.name), color_img, opts);
                textures.insert((si, ci), tex);
                raw_images.insert((si, ci), Arc::new(RawSpriteImage { width: img.width, height: img.height, rgba: img.rgba }));
            }
        }
        for (si, ci, w, h) in updates { engine.set_costume_texture_metrics(si, ci, w, h); }
    }

    pub(crate) fn build_sprite_at_view_quad(
        x: f32, y: f32, w: f32, h: f32, view: StageCameraView,
    ) -> Option<[(f32, f32, f32, f32); 4]> {
        let (hw, hh) = (w.abs() * 0.5, h.abs() * 0.5);
        if hw <= 1e-4 || hh <= 1e-4 { return None; }
        let (a, b) = (view.world_to_screen(x - hw, y + hh), view.world_to_screen(x + hw, y + hh));
        let (c, d) = (view.world_to_screen(x + hw, y - hh), view.world_to_screen(x - hw, y - hh));
        Some([(a.x, a.y, 0.0, 0.0), (b.x, b.y, 1.0, 0.0), (c.x, c.y, 1.0, 1.0), (d.x, d.y, 0.0, 1.0)])
    }
}
