use crate::sound_async::SoundAsyncWorkers;
use crate::sound_convert::sound_full_path;
use crate::sound_io;
use crate::sound_tree::{paint_waveform_box, show_import_loading_banner};
use crate::theme::{ACCENT_PLAY, ACCENT_SAGE, ACCENT_STOP};
use eframe::egui::{self, Color32, RichText, Rounding, Ui};
use rusti_player::sounds::{suggest_object_prefix, suggest_sound_key, SoundAsset};
use rusti_player::AudioEngine;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum SoundEditorEvent {
    Saved { old_key: String, new_key: String, status: String },
    Deleted { key: String, status: String },
}

pub struct SoundEditorState {
    pub preview_audio: AudioEngine,
    pub last_tick: Instant,
    pub workers: SoundAsyncWorkers,
    loaded_root: Option<PathBuf>,
    loaded_key: String,
    key_buf: String,
    folder_buf: String,
    prefer_ogg: bool,
    status_note: Option<String>,
    warning_note: Option<String>,
    waveform_peaks: Option<Vec<f32>>,
    waveform_duration: Option<f64>,
    confirm_delete: bool,
}

impl Default for SoundEditorState {
    fn default() -> Self {
        Self {
            preview_audio: AudioEngine::default(),
            last_tick: Instant::now(),
            workers: SoundAsyncWorkers::default(),
            loaded_root: None,
            loaded_key: String::new(),
            key_buf: String::new(),
            folder_buf: String::new(),
            prefer_ogg: false,
            status_note: None,
            warning_note: None,
            waveform_peaks: None,
            waveform_duration: None,
            confirm_delete: false,
        }
    }
}

impl SoundEditorState {
    /// Actualiza registro y raíz sin tirar la caché de audio ni waveforms cuando sigue siendo el mismo proyecto.
    pub fn reset_project(&mut self, root: &Path, sounds: &[SoundAsset]) {
        let root_changed = self.loaded_root.as_deref() != Some(root);
        if root_changed {
            self.preview_audio.stop_all();
            self.preview_audio.set_project_root(root.to_path_buf());
            self.preview_audio.warm_device_only();
            self.workers.clear_cache();
            self.waveform_peaks = None;
            self.waveform_duration = None;
            self.loaded_key.clear();
            self.loaded_root = Some(root.to_path_buf());
        }
        self.preview_audio.set_registry(sounds);
    }

    pub fn stop_preview(&mut self) { self.preview_audio.stop_all(); }

    fn sync_loaded(&mut self, ctx: &egui::Context, project_root: &Path, asset: &SoundAsset) {
        if self.loaded_key != asset.key {
            self.loaded_key = asset.key.clone();
            self.key_buf = asset.key.clone();
            self.folder_buf = asset.folder.clone();
            self.confirm_delete = false;
            self.status_note = None;
            self.warning_note = None;
            self.waveform_peaks = None;
            self.waveform_duration = asset.duration_secs;
        }
        let full = sound_full_path(project_root, &asset.file);
        if let Some((peaks, dur)) = self.workers.get_or_spawn_waveform(&full, asset.is_wav()) {
            self.waveform_peaks = peaks;
            self.waveform_duration = dur.or(asset.duration_secs);
        } else {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        project_root: &Path,
        asset: &SoundAsset,
        owner_object: Option<&str>,
        objects: &[rusti_player::project::SpriteDef],
    ) -> Option<SoundEditorEvent> {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64().clamp(0.0, 0.1);
        self.last_tick = now;
        self.preview_audio.step(dt);

        let mut evt = None;
        let mut edited = asset.clone();
        let mut save_now = false;

        if let Some((_p, (peaks, dur))) = self.workers.poll_waveform() {
            self.waveform_peaks = peaks;
            self.waveform_duration = dur.or(asset.duration_secs);
        }
        if let Some(job) = self.workers.poll_import_editor() {
            match job.res {
                Ok(imp) => {
                    let full = sound_full_path(project_root, &imp.rel_file);
                    edited.file = imp.rel_file.clone();
                    edited.folder = self.folder_buf.trim().to_string();
                    edited.duration_secs = imp.duration_secs;
                    let verb = if job.is_replace { "Reemplazado por" } else { "Importado localmente" };
                    let (note, warn) = format_import_notes(verb, &imp);
                    self.status_note = Some(note);
                    self.warning_note = warn;
                    self.workers.invalidate_waveform(&full);
                    self.preview_audio.invalidate_file(&full);
                    save_now = true;
                }
                Err(e) => self.warning_note = Some(e),
            }
        }
        self.sync_loaded(ui.ctx(), project_root, asset);

        let import_info = self.workers.active_import_info().map(|(l, e, _)| (l.to_string(), e));
        let importing = import_info.is_some();
        if importing { ui.ctx().request_repaint_after(Duration::from_millis(80)); }

        let header = match owner_object {
            Some(obj) => format!("Sonido · {} / {}", obj, asset.key),
            None => format!("Sonido global · {}", asset.key),
        };
        ui.horizontal(|ui| {
            ui.strong(header);
            ui.separator();
            ui.label(RichText::new(if asset.file.is_empty() { "Sin archivo" } else { &asset.file }).small().weak());
        });
        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let import_btn = if asset.file.is_empty() {
                    egui::Button::new(RichText::new("Importar audio...").strong().color(Color32::WHITE))
                        .fill(ACCENT_SAGE).rounding(Rounding::same(5.0))
                } else { egui::Button::new("Importar audio...") };
                if ui.add_enabled(!importing, import_btn).clicked() {
                    if let Some(src) = rfd::FileDialog::new()
                        .set_title("Importar audio (.wav, .ogg, .mp3)")
                        .add_filter("Audio", &["wav", "ogg", "mp3"]).pick_file()
                    {
                        let stem = suggest_stem_for_import(&asset.key, &src, owner_object);
                        self.warning_note = None;
                        self.workers.start_import(project_root.to_path_buf(), src, self.folder_buf.clone(), stem, self.prefer_ogg, false, false);
                    }
                }
                if ui.add_enabled(!importing && !asset.file.is_empty(), egui::Button::new("Reemplazar archivo")).clicked() {
                    if let Some(src) = rfd::FileDialog::new()
                        .set_title("Reemplazar archivo de audio")
                        .add_filter("Audio", &["wav", "ogg", "mp3"]).pick_file()
                    {
                        self.warning_note = None;
                        self.workers.start_import(project_root.to_path_buf(), src, self.folder_buf.clone(), asset.key.clone(), self.prefer_ogg, true, false);
                    }
                }
                ui.checkbox(&mut self.prefer_ogg, "Convertir MP3 → .ogg (ffmpeg)")
                    .on_hover_text("Desactivado por defecto: copia .mp3 nativo y lo reproduce en streaming al instante.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.confirm_delete {
                        if ui.button("Cancelar").clicked() { self.confirm_delete = false; }
                        if ui.button(RichText::new("Confirmar borrado").color(Color32::from_rgb(245, 110, 110))).clicked() {
                            self.preview_audio.stop(&asset.key);
                            match sound_io::delete_sound_asset(project_root, &asset.key, true) {
                                Ok(()) => evt = Some(SoundEditorEvent::Deleted { key: asset.key.clone(), status: format!("Sonido eliminado: {}", asset.key) }),
                                Err(e) => self.warning_note = Some(e),
                            }
                            self.confirm_delete = false;
                        }
                    } else if ui.button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95))).clicked() {
                        self.confirm_delete = true;
                    }
                });
            });

            if let Some((lbl, elapsed)) = &import_info {
                ui.add_space(4.0);
                show_import_loading_banner(ui, lbl, *elapsed);
            } else if asset.file.is_empty() && self.status_note.is_none() {
                ui.add_space(4.0);
                ui.label(RichText::new("Sin archivo de audio aún. Pulsa 'Importar audio...' para añadir .wav, .ogg o .mp3.").small().weak());
            }
            if let Some(warn) = &self.warning_note {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("[!] {}", warn)).small().color(Color32::from_rgb(245, 198, 92)));
            }
            if let Some(note) = &self.status_note {
                if !importing { ui.add_space(4.0); ui.label(RichText::new(note).small().color(ACCENT_SAGE)); }
            }
            ui.add_space(8.0);

            let pos = self.preview_audio.track_position(&asset.key);
            let dur = self.waveform_duration.or(asset.duration_secs).unwrap_or(0.0);
            let progress = if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
            let (wf_rect, wf_resp) = ui.allocate_exact_size(egui::Vec2::new(ui.available_width().max(220.0), 110.0), egui::Sense::click_and_drag());
            if dur > 0.0 && (wf_resp.clicked() || wf_resp.dragged()) {
                if let Some(p) = wf_resp.interact_pointer_pos() {
                    let frac = ((p.x - wf_rect.left() - 10.0) / (wf_rect.width() - 20.0).max(1.0)).clamp(0.0, 1.0);
                    self.preview_audio.seek(&asset.key, frac as f64 * dur);
                }
            }
            paint_waveform_box(ui, wf_rect, asset, self.waveform_peaks.as_deref(), progress, pos, dur);
            ui.add_space(6.0);

            let playing = self.preview_audio.is_playing(&asset.key);
            let full_path = sound_full_path(project_root, &asset.file);
            let loading_audio = self.preview_audio.is_loading(&asset.key) || self.workers.is_loading_waveform(&full_path);
            ui.horizontal(|ui| {
                let has_file = !asset.file.is_empty() && full_path.is_file();
                let play_btn = egui::Button::new(RichText::new("Reproducir").color(Color32::WHITE))
                    .fill(ACCENT_PLAY).rounding(Rounding::same(5.0));
                if ui.add_enabled(has_file && !importing, play_btn).clicked() {
                    if let Err(e) = self.preview_audio.play(&asset.key) { self.warning_note = Some(e); }
                }
                if ui.add_enabled(has_file, egui::Button::new("Pausar")).clicked() {
                    if playing { self.preview_audio.pause(&asset.key); } else { self.preview_audio.resume(&asset.key); }
                }
                let stop_btn = egui::Button::new(RichText::new("Detener").color(Color32::WHITE))
                    .fill(ACCENT_STOP).rounding(Rounding::same(5.0));
                if ui.add(stop_btn).clicked() { self.preview_audio.stop(&asset.key); }
                ui.separator();
                if loading_audio {
                    ui.spinner();
                    ui.label(RichText::new("Cargando audio...").small().weak());
                    ui.ctx().request_repaint_after(Duration::from_millis(80));
                } else {
                    ui.monospace(if dur > 0.0 { format!("{:.2}s / {:.2}s", pos, dur) } else { format!("{:.2}s", pos) });
                }
                if playing { ui.ctx().request_repaint(); }
            });
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);

            egui::Grid::new("sound_props_grid").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                ui.label("Clave (bloques):");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.key_buf).desired_width(180.0));
                    if ui.button("Aplicar").clicked() && self.key_buf.trim() != asset.key { edited.key = self.key_buf.clone(); save_now = true; }
                    if let Some(obj) = owner_object {
                        let pref = suggest_object_prefix(obj);
                        if ui.small_button(format!("Usar {}_", pref)).clicked() { self.key_buf = suggest_sound_key(obj, &self.key_buf); }
                    }
                });
                ui.end_row();

                ui.label("Carpeta lógica:");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.folder_buf).desired_width(180.0).hint_text("sfx, musica, ui..."));
                    for quick in ["", "sfx", "musica", "ui"] {
                        let lbl = if quick.is_empty() { "raíz" } else { quick };
                        if ui.small_button(lbl).clicked() { self.folder_buf = quick.to_string(); edited.folder = self.folder_buf.clone(); save_now = true; }
                    }
                    if ui.small_button("Guardar").clicked() { edited.folder = self.folder_buf.clone(); save_now = true; }
                });
                ui.end_row();

                ui.label("Modo de carga:");
                ui.horizontal(|ui| {
                    for (opt, lbl) in [(None, "Auto"), (Some(true), "Streaming (música)"), (Some(false), "Estático (SFX RAM)")] {
                        if ui.selectable_label(edited.stream == opt, lbl).clicked() && edited.stream != opt {
                            edited.stream = opt;
                            save_now = true;
                        }
                    }
                });
                ui.end_row();

                let mut vol_pct = (edited.volume * 100.0).round();
                ui.label("Volumen (%):");
                let r = ui.add(egui::Slider::new(&mut vol_pct, 0.0..=150.0).suffix("%"));
                if r.changed() { edited.volume = vol_pct / 100.0; self.preview_audio.set_volume(&asset.key, edited.volume); }
                if r.drag_stopped() || (r.lost_focus() && edited.volume != asset.volume) { save_now = true; }
                ui.end_row();

                let mut pitch = edited.pitch as f32;
                ui.label("Pitch / Velocidad:");
                let rp = ui.add(egui::Slider::new(&mut pitch, 0.25..=3.0).suffix("x"));
                if rp.changed() { edited.pitch = pitch as f64; self.preview_audio.set_pitch(&asset.key, edited.pitch); }
                if rp.drag_stopped() || (rp.lost_focus() && (edited.pitch - asset.pitch).abs() > 1e-4) { save_now = true; }
                ui.end_row();

                ui.label("Ritmo (BPM / Offset):");
                ui.horizontal(|ui| {
                    let mut bpm = edited.bpm;
                    let rb = ui.add(egui::DragValue::new(&mut bpm).range(0.0..=600.0).speed(1.0).suffix(" BPM"));
                    if rb.changed() { edited.bpm = bpm; self.preview_audio.set_bpm(&asset.key, edited.bpm, edited.offset_ms); }
                    if rb.drag_stopped() || (rb.lost_focus() && (edited.bpm - asset.bpm).abs() > 1e-4) { save_now = true; }
                    let mut off = edited.offset_ms;
                    let ro = ui.add(egui::DragValue::new(&mut off).range(-60_000.0..=60_000.0).speed(5.0).suffix(" ms"));
                    if ro.changed() { edited.offset_ms = off; self.preview_audio.set_bpm(&asset.key, edited.bpm, edited.offset_ms); }
                    if ro.drag_stopped() || (ro.lost_focus() && (edited.offset_ms - asset.offset_ms).abs() > 1e-4) { save_now = true; }
                });
                ui.end_row();

                ui.label("Bucle (loop):");
                if ui.checkbox(&mut edited.looping, "Reproducir en bucle por defecto").changed() { save_now = true; }
                ui.end_row();
            });
        });

        if save_now && evt.is_none() {
            match sound_io::upsert_sound_asset(project_root, &asset.key, edited, objects) {
                Ok(new_key) => {
                    self.loaded_key = new_key.clone();
                    self.key_buf = new_key.clone();
                    evt = Some(SoundEditorEvent::Saved { old_key: asset.key.clone(), new_key: new_key.clone(), status: format!("Sonido guardado: {}", new_key) });
                }
                Err(e) => self.warning_note = Some(e),
            }
        }
        evt
    }
}

fn format_import_notes(verb: &str, imp: &crate::sound_convert::ImportedAudio) -> (String, Option<String>) {
    let status = match imp.duration_secs {
        Some(d) if d > 0.0 => format!("{}: sounds/{} ({:.1}s)", verb, imp.rel_file, d),
        _ => format!("{}: sounds/{}", verb, imp.rel_file),
    };
    (status, imp.warning.clone())
}

fn suggest_stem_for_import(current_key: &str, src: &Path, owner_object: Option<&str>) -> String {
    let file_stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("audio");
    if let Some(obj) = owner_object {
        if current_key.ends_with("_sonido") || current_key.is_empty() { return suggest_sound_key(obj, file_stem); }
    }
    if current_key.is_empty() { file_stem.to_string() } else { current_key.to_string() }
}
