//! Asynchronous background project loader with smooth animated loading overlay.

use crate::folder_io;
use crate::project_compat;
use crate::work_session::WorkSession;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Rounding, Stroke, Vec2};
use rusti_player::RustiProject;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

pub struct LoadedProjectBundle {
    pub work_session: WorkSession,
    pub project: RustiProject,
    pub folders_order: Vec<String>,
    pub notice: String,
}

#[derive(Default)]
pub struct ProjectLoaderState {
    pub active: bool,
    pub project_name: String,
    progress_msg: Arc<Mutex<String>>,
    rx: Option<Receiver<Result<LoadedProjectBundle, String>>>,
    started_at: Option<Instant>,
}

impl ProjectLoaderState {
    pub fn start_open(&mut self, saved_dir: PathBuf, display_name: String, repair_first: bool, backup_root: Option<PathBuf>, current_ver: String) {
        if self.active { return; }
        self.active = true;
        self.project_name = display_name;
        self.started_at = Some(Instant::now());
        self.progress_msg = Arc::new(Mutex::new("Preparando apertura...".into()));
        let msg = Arc::clone(&self.progress_msg);
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            let set_msg = |s: &str| { if let Ok(mut g) = msg.lock() { *g = s.to_string(); } };
            let mut notice = "Proyecto cargado".to_string();
            if repair_first {
                set_msg("Creando respaldo y reparando proyecto...");
                let broot = backup_root.unwrap_or_else(|| saved_dir.join(".rusti_autosave"));
                match project_compat::repair_project_folder(&saved_dir, &broot, &current_ver) {
                    Ok(rep_msg) => notice = rep_msg,
                    Err(e) => { let _ = tx.send(Err(e)); return; }
                }
            }
            set_msg("Copiando archivos a sesión temporal...");
            let work_session = match WorkSession::open_saved(&saved_dir) {
                Ok(ws) => ws,
                Err(e) => { let _ = tx.send(Err(e)); return; }
            };
            set_msg("Leyendo objetos, escenas y recursos...");
            let project = match RustiProject::load_from_folder(&work_session.work_dir) {
                Ok(p) => p,
                Err(e) => {
                    let mut ws = work_session;
                    ws.cleanup();
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            set_msg("Organizando carpetas del proyecto...");
            let folders_order = folder_io::load_folders_order(&work_session.work_dir);
            let _ = tx.send(Ok(LoadedProjectBundle { work_session, project, folders_order, notice }));
        });
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> Option<Result<LoadedProjectBundle, String>> {
        if !self.active { return None; }
        ctx.request_repaint();
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(res) => {
                self.active = false;
                self.rx = None;
                self.started_at = None;
                Some(res)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.active = false;
                self.rx = None;
                self.started_at = None;
                Some(Err("La carga en segundo plano se interrumpió inesperadamente".into()))
            }
        }
    }

    pub fn show_overlay(&self, ctx: &egui::Context) {
        if !self.active { return; }
        let t = ctx.input(|i| i.time) as f32;
        let screen = ctx.screen_rect();
        let stage_msg = self.progress_msg.lock().map(|g| g.clone()).unwrap_or_else(|_| "Cargando...".into());
        let elapsed = self.started_at.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);

        egui::Area::new(egui::Id::new("rusti_loading_backdrop"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(185));
            });

        egui::Area::new(egui::Id::new("rusti_loading_card"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(crate::sprite_studio_theme::BG_PANEL)
                    .stroke(Stroke::new(1.5_f32, crate::sprite_studio_theme::CARD_BORDER))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(28.0, 22.0))
                    .show(ui, |ui| {
                        ui.set_width(340.0);
                        ui.vertical_centered(|ui| {
                            let (spin_r, _) = ui.allocate_exact_size(Vec2::splat(52.0), egui::Sense::hover());
                            draw_spinner_ring(ui.painter(), spin_r.center(), 20.0, t);
                            ui.add_space(10.0);
                            ui.label(RichText::new("Cargando...").strong().size(17.0).color(crate::sprite_studio_theme::TEXT));
                            ui.add_space(2.0);
                            ui.label(RichText::new(&self.project_name).size(13.0).color(crate::sprite_studio_theme::ACCENT_TEXT));
                            ui.add_space(8.0);
                            let (bar_r, _) = ui.allocate_exact_size(Vec2::new(280.0, 6.0), egui::Sense::hover());
                            ui.painter().rect_filled(bar_r, Rounding::same(3.0), crate::sprite_studio_theme::CARD_BG);
                            let phase = (t * 0.95).sin() * 0.5 + 0.5;
                            let seg_w = 96.0;
                            let sx = bar_r.min.x + phase * (bar_r.width() - seg_w);
                            let seg = Rect::from_min_size(Pos2::new(sx, bar_r.min.y), Vec2::new(seg_w, bar_r.height()));
                            ui.painter().rect_filled(seg, Rounding::same(3.0), crate::theme::ACCENT_SAGE);
                            ui.add_space(8.0);
                            ui.label(RichText::new(stage_msg).small().color(crate::sprite_studio_theme::TEXT_MUTED));
                            ui.label(RichText::new(format!("{:.1} s", elapsed)).small().weak());
                        });
                    });
            });
    }
}

fn draw_spinner_ring(painter: &egui::Painter, center: Pos2, radius: f32, time: f32) {
    painter.circle_stroke(center, radius, Stroke::new(4.0_f32, Color32::from_rgb(44, 52, 66)));
    let segs = 18;
    let start = time * 4.4;
    let sweep = std::f32::consts::PI * 1.15;
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let a = start + (i as f32 / segs as f32) * sweep;
        pts.push(Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius));
    }
    painter.add(egui::Shape::line(pts, Stroke::new(4.0_f32, crate::theme::ACCENT_SAGE)));
    let tip = start + sweep;
    let dot = Pos2::new(center.x + tip.cos() * radius, center.y + tip.sin() * radius);
    painter.circle_filled(dot, 3.2, Color32::from_rgb(167, 243, 208));
}
