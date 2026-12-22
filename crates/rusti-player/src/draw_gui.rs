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
    use crate::draw_2d::{DrawCommand, DrawKind};
    use crate::instances::Instance;
    use crate::nineslice::{
        build_nineslice_instance_verts, build_nineslice_quads, resolve_instance_nineslice,
    };
    use crate::project_types::RustiProject;
    use crate::renderer_primitives::{push_draw_command_glow, PrimitiveGlCache, StageCameraView};
    use crate::renderer_shaders::{self, RawSpriteImage, SpriteGlCache};
    use crate::renderer_surfaces::{self, SurfaceGlCache};
    use crate::renderer_text::{self, TextGlCache};
    use crate::vm_visuals::compute_sprite_quad;
    use eframe::egui::{self, Pos2, Rect, TextureHandle};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// Recursos de dibujo compartidos entre `rusti-player` y `rusti-editor/src/viewport.rs`.
    pub struct SceneRenderAssets<'a> {
        pub project: &'a RustiProject,
        pub textures: &'a HashMap<(usize, usize), TextureHandle>,
        pub raw_images: &'a HashMap<(usize, usize), Arc<RawSpriteImage>>,
        pub gl_cache: &'a Arc<Mutex<SpriteGlCache>>,
        pub prim_cache: &'a Arc<Mutex<PrimitiveGlCache>>,
        pub surf_cache: &'a Arc<Mutex<SurfaceGlCache>>,
        pub text_cache: &'a Arc<Mutex<TextGlCache>>,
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

    pub(crate) fn build_sprite_at_view_quad(
        x: f32, y: f32, w: f32, h: f32, view: StageCameraView,
    ) -> Option<[(f32, f32, f32, f32); 4]> {
        let (hw, hh) = (w.abs() * 0.5, h.abs() * 0.5);
        if hw <= 1e-4 || hh <= 1e-4 { return None; }
        let (a, b) = (view.world_to_screen(x - hw, y + hh), view.world_to_screen(x + hw, y + hh));
        let (c, d) = (view.world_to_screen(x + hw, y - hh), view.world_to_screen(x - hw, y - hh));
        Some([(a.x, a.y, 0.0, 0.0), (b.x, b.y, 1.0, 0.0), (c.x, c.y, 1.0, 1.0), (d.x, d.y, 0.0, 1.0)])
    }

    /// Renderiza un sprite de instancia usando Nine-Slice automático si el disfraz o la instancia lo activan.
    pub fn render_instance_sprite_glow(
        painter: &egui::Painter,
        stage_rect: Rect,
        stage_center: Pos2,
        base_scale: f32,
        cam_x: f32,
        cam_y: f32,
        cam_dir: f32,
        cam_scale: f32,
        sp: &Instance,
        assets: &SceneRenderAssets<'_>,
    ) {
        if sp.is_stage || !sp.visible || sp.alpha <= 0.001 {
            return;
        }
        let def = &assets.project.objects[sp.template_idx];
        let key = (sp.template_idx, sp.current_costume);
        let (Some(raw), Some(cref)) = (assets.raw_images.get(&key), def.costumes.get(sp.current_costume)) else {
            return;
        };
        let (world_w, world_h, px, py) =
            costume_world_metrics(cref, Some((raw.width as f32, raw.height as f32)));
        let view = StageCameraView {
            cam_x, cam_y, cam_dir_deg: cam_dir, cam_scale,
            center_x: stage_center.x, center_y: stage_center.y, base_scale,
        };
        let screen_pos = view.world_to_screen(sp.x, sp.y);
        let sprite_rot = if sp.rotation_style == "don't rotate" || sp.rotation_style == "left-right" {
            0.0
        } else {
            sp.direction - 90.0
        };
        let flip_x_lr = sp.rotation_style == "left-right" && sp.direction < 0.0;
        let angle_rad = (sprite_rot + cam_dir).to_radians();
        let fallback_tex = assets.textures.get(&key).map(TextureHandle::id);

        if let Some(slice) = resolve_instance_nineslice(sp, Some(cref)).filter(|s| s.is_active()) {
            let verts = build_nineslice_instance_verts(
                world_w, world_h, px, py, sp.size_pct, sp.scale_x, sp.scale_y, flip_x_lr,
                slice, screen_pos.x, screen_pos.y, angle_rad, cam_scale, base_scale,
            );
            renderer_shaders::push_textured_tris_glow(
                painter, stage_rect, Arc::clone(assets.gl_cache), key, Arc::clone(raw),
                fallback_tex, verts, sp.tint, sp.flash_color, sp.flash_amount, sp.alpha,
                sp.blend_mode, assets.smooth_textures,
            );
            return;
        }
        let quad = compute_sprite_quad(
            world_w, world_h, px, py, sp.size_pct, sp.scale_x, sp.scale_y, flip_x_lr,
            screen_pos.x, screen_pos.y, angle_rad, cam_scale, base_scale,
        );
        renderer_shaders::push_sprite_draw_glow(
            painter, stage_rect, Arc::clone(assets.gl_cache), key, Arc::clone(raw),
            fallback_tex, quad, sp.tint, sp.flash_color, sp.flash_amount, sp.alpha,
            sp.blend_mode, assets.smooth_textures,
        );
    }

    /// Renderiza cualquier `DrawCommand` (primitiva 2D, `NineSlice` o `SpriteAt`) bajo la vista `view`.
    pub fn render_draw_command_glow(
        painter: &egui::Painter,
        stage_rect: Rect,
        cmd: &DrawCommand,
        view: StageCameraView,
        assets: &SceneRenderAssets<'_>,
    ) {
        match &cmd.kind {
            DrawKind::NineSlice {
                x, y, w, h, template_idx, costume_idx, slice, tint, flash_color, flash_amount,
            } => {
                let Some((key, raw, verts)) =
                    build_nineslice_view_verts(*x, *y, *w, *h, *template_idx, *costume_idx, *slice, view, assets)
                else { return };
                renderer_shaders::push_textured_tris_glow(
                    painter, stage_rect, Arc::clone(assets.gl_cache), key, raw,
                    assets.textures.get(&key).map(TextureHandle::id), verts,
                    *tint, *flash_color, *flash_amount, cmd.alpha, cmd.blend_mode,
                    assets.smooth_textures,
                );
            }
            DrawKind::SpriteAt {
                x, y, w, h, template_idx, costume_idx, tint, flash_color, flash_amount,
            } => {
                let key = (*template_idx, *costume_idx);
                let (Some(raw), Some(quad)) =
                    (assets.raw_images.get(&key), build_sprite_at_view_quad(*x, *y, *w, *h, view))
                else { return };
                renderer_shaders::push_sprite_draw_glow(
                    painter, stage_rect, Arc::clone(assets.gl_cache), key, Arc::clone(raw),
                    assets.textures.get(&key).map(TextureHandle::id), quad,
                    *tint, *flash_color, *flash_amount, cmd.alpha, cmd.blend_mode,
                    assets.smooth_textures,
                );
            }
            DrawKind::Surface {
                name, x, y, width, height, scale_x, scale_y, tint, flash_color, flash_amount,
            } => {
                let (hw, hh) = (width.abs() * 0.5 * scale_x, height.abs() * 0.5 * scale_y);
                if hw.abs() <= 1e-4 || hh.abs() <= 1e-4 { return; }
                let (a, b) = (view.world_to_screen(x - hw, y + hh), view.world_to_screen(x + hw, y + hh));
                let (c, d) = (view.world_to_screen(x + hw, y - hh), view.world_to_screen(x - hw, y - hh));
                renderer_surfaces::push_surface_draw_glow(
                    painter, stage_rect, Arc::clone(assets.surf_cache), Arc::clone(assets.gl_cache),
                    name.clone(), [(a.x, a.y), (b.x, b.y), (c.x, c.y), (d.x, d.y)],
                    *tint, *flash_color, *flash_amount, cmd.alpha, cmd.blend_mode,
                    assets.smooth_textures,
                );
            }
            DrawKind::Text(td) => renderer_text::push_text_draw_glow(
                painter, stage_rect, Arc::clone(assets.text_cache), Arc::clone(assets.gl_cache),
                &assets.project.root_path, td, view, cmd.color, cmd.alpha, cmd.blend_mode,
                assets.smooth_textures,
            ),
            _ => push_draw_command_glow(
                painter, stage_rect, Arc::clone(assets.prim_cache), cmd, view,
            ),
        }
    }

    /// Renderiza toda la cola `gui_draw_queue` encima de la escena con cámara neutra fija.
    pub fn render_gui_queue_glow(
        painter: &egui::Painter,
        stage_rect: Rect,
        stage_center: Pos2,
        base_scale: f32,
        cmds: &[DrawCommand],
        assets: &SceneRenderAssets<'_>,
    ) {
        if cmds.is_empty() {
            return;
        }
        let gui_view = StageCameraView::neutral_gui(stage_center.x, stage_center.y, base_scale);
        for cmd in cmds {
            render_draw_command_glow(painter, stage_rect, cmd, gui_view, assets);
        }
    }
}

