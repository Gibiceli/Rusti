/// Instantánea segura de telemetría expuesta a los bloques `engine_*` en tiempo real.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PerfSnapshot {
    pub fps: f32,
    pub frame_ms: f32,
    pub vm_ms: f32,
    pub render_ms: f32,
    pub draw_calls: usize,
    pub instances: usize,
}

/// Métricas de rendimiento en vivo (100% headless; overlay `egui` bajo `feature = "gui"`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PerfStats {
    pub fps: f32,
    pub dt_ms: f32,
    pub vm_ms: f32,
    pub render_ms: f32,
    pub instances: usize,
    pub draw_calls: usize,
    pub triangles: usize,
}

#[inline]
fn sanitize_ms(v: f32) -> f32 {
    if v.is_finite() && v >= 0.0 { v } else { 0.0 }
}

impl PerfStats {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Actualiza la media móvil suavizada de FPS ignorando deltas `<= 0`, `NaN` o infinitos.
    pub fn update_fps(&mut self, raw_dt: f32) {
        if !self.fps.is_finite() || self.fps < 0.0 {
            self.fps = 0.0;
        }
        if !raw_dt.is_finite() || raw_dt <= 0.0 {
            return;
        }
        let inst = (1.0 / raw_dt.max(0.0001)).min(9999.0);
        if self.fps <= 0.001 {
            self.fps = inst;
        } else {
            self.fps = self.fps * 0.85 + inst * 0.15;
        }
        if !self.fps.is_finite() {
            self.fps = 0.0;
        }
    }

    /// Actualiza las 6 métricas del frame saneando cualquier valor no finito o negativo.
    pub fn set_frame(
        &mut self,
        raw_dt: f32,
        vm_ms: f32,
        render_ms: f32,
        instances: usize,
        draw_calls: usize,
        triangles: usize,
    ) {
        self.update_fps(raw_dt);
        self.dt_ms = sanitize_ms(raw_dt * 1000.0);
        self.vm_ms = sanitize_ms(vm_ms);
        self.render_ms = sanitize_ms(render_ms);
        self.instances = instances;
        self.draw_calls = draw_calls;
        self.triangles = triangles;
    }

    /// Devuelve una copia saneada (siempre finita y >= 0) lista para `engine.perf_snapshot`.
    pub fn snapshot(&self, raw_dt: f32) -> PerfSnapshot {
        let fps = if self.fps.is_finite() && self.fps >= 0.0 { self.fps } else { 0.0 };
        PerfSnapshot {
            fps,
            frame_ms: sanitize_ms(raw_dt * 1000.0),
            vm_ms: sanitize_ms(self.vm_ms),
            render_ms: sanitize_ms(self.render_ms),
            draw_calls: self.draw_calls,
            instances: self.instances,
        }
    }

    /// Resumen compacto para la barra inferior del viewport de `rusti-editor`.
    pub fn format_viewport_summary(&self, playing: bool) -> String {
        if playing {
            let fps = if self.fps.is_finite() && self.fps >= 0.0 { self.fps.round() as u32 } else { 0 };
            format!(
                "{} FPS · {} inst · {} dc · VM {:.1}ms · GPU {:.1}ms",
                fps, self.instances, self.draw_calls, self.vm_ms, self.render_ms
            )
        } else {
            format!("0 FPS · {} inst · {} dc · VM 0.0ms · GPU 0.0ms", self.instances, self.draw_calls)
        }
    }

    /// Overlay flotante `F3` no interactivo en la esquina superior izquierda (no desplaza `stage_rect`).
    #[cfg(feature = "gui")]
    pub fn show_overlay(&self, ctx: &eframe::egui::Context) {
        use eframe::egui::{self, Color32, Frame, Id, Order, RichText, Rounding, Stroke, Vec2};
        let fps = if self.fps.is_finite() && self.fps >= 0.0 { self.fps } else { 0.0 };
        egui::Area::new(Id::new("rusti_perf_overlay"))
            .order(Order::Tooltip)
            .fixed_pos(egui::pos2(8.0, 8.0))
            .interactable(false)
            .show(ctx, |ui| {
                Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(12, 16, 14, 212))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(92, 180, 138, 120)))
                    .rounding(Rounding::same(4.0))
                    .inner_margin(Vec2::new(8.0, 5.0))
                    .show(ui, |ui| {
                        let txt = format!(
                            "FPS:  {:5.1}\nVM:   {:5.2} ms\nRend: {:5.2} ms\nInst: {}\nDC:   {}\nTris: {}",
                            fps, self.vm_ms, self.render_ms, self.instances, self.draw_calls, self.triangles
                        );
                        ui.label(
                            RichText::new(txt)
                                .monospace()
                                .size(11.0)
                                .color(Color32::from_rgb(220, 240, 228)),
                        );
                    });
            });
    }
}

/// Pacing preciso por deadline (`Instant`): duerme dejando 2 ms de margen y ajusta el remanente con `yield_now`.
/// Evita en Windows la caída `60 → 32 FPS` causada por `request_repaint_after` sin saturar CPU en `30 FPS`.
pub fn pace_frame_deadline(next_deadline: &mut std::time::Instant, target_fps: u32) {
    use std::time::{Duration, Instant};
    let target = Duration::from_secs_f64(1.0 / (target_fps.max(1) as f64));
    let now = Instant::now();
    if *next_deadline < now {
        if now.duration_since(*next_deadline) > target {
            *next_deadline = now + target;
        } else {
            *next_deadline += target;
        }
    }
    while let Some(rem) = next_deadline.checked_duration_since(Instant::now()) {
        if rem.is_zero() {
            break;
        }
        if rem > Duration::from_millis(2) {
            std::thread::sleep(rem.saturating_sub(Duration::from_millis(2)));
        } else {
            std::thread::yield_now();
        }
    }
    let after = Instant::now();
    *next_deadline = (*next_deadline + target).max(after);
}

