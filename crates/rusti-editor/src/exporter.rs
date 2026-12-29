use crate::export_targets::{
    install_export_template, preferred_install_dir, ExportTarget, TemplateStatus,
};
use crate::export_template::{inspect_template_status, probe_exe_version_with_timeout};
use crate::exporter_fs::{
    format_export_done_msg, open_folder_in_os, run_export_job, sanitize_exe_name,
};
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(2);

enum ExportEvent {
    Progress(String),
    Done {
        dir: PathBuf,
        zip: Option<PathBuf>,
        reused_precompiled: bool,
        warning: Option<String>,
    },
    Failed(String),
}

pub struct ExportState {
    pub open: bool,
    pub target: ExportTarget,
    pub exe_name: String,
    pub dest_dir: String,
    pub release_profile: bool,
    pub create_zip: bool,
    pub force_rebuild: bool,
    pub status: String,
    pub busy: bool,
    pub last_output_dir: Option<PathBuf>,
    pub last_error: Option<String>,
    template_status: Option<TemplateStatus>,
    last_checked_key: Option<(ExportTarget, bool)>,
    rx: Option<Receiver<ExportEvent>>,
}

impl Default for ExportState {
    fn default() -> Self {
        Self {
            open: false,
            target: ExportTarget::current_os(),
            exe_name: "RustiGame".to_string(),
            dest_dir: String::new(),
            release_profile: true,
            create_zip: false,
            force_rebuild: false,
            status: String::new(),
            busy: false,
            last_output_dir: None,
            last_error: None,
            template_status: None,
            last_checked_key: None,
            rx: None,
        }
    }
}

impl ExportState {
    pub fn open_for_project(&mut self, project_name: &str, project_path: &Path) {
        if !self.busy {
            self.exe_name = sanitize_exe_name(project_name);
            if self.dest_dir.trim().is_empty() {
                self.dest_dir = project_path.join("exports").display().to_string();
            }
            self.status.clear();
            self.last_error = None;
        }
        self.refresh_template_status();
        self.open = true;
    }

    pub fn refresh_template_status(&mut self) {
        self.template_status = Some(inspect_template_status(self.target, self.release_profile));
        self.last_checked_key = Some((self.target, self.release_profile));
    }

    fn ensure_status_current(&mut self) {
        if self.last_checked_key != Some((self.target, self.release_profile)) {
            self.refresh_template_status();
        }
    }

    fn import_template_interactive(&mut self) {
        let mut dialog = rfd::FileDialog::new().set_title(format!(
            "Importar plantilla {} para {}",
            self.target.template_bin_name(),
            self.target.short_label()
        ));
        if self.target == ExportTarget::WindowsX64 {
            dialog = dialog.add_filter("Ejecutable Windows (.exe)", &["exe"]);
        }
        let Some(src) = dialog.pick_file() else { return };
        let ws_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cur_exe = std::env::current_exe().ok();
        let install_dir = preferred_install_dir(self.target, cur_exe.as_deref(), &ws_root);
        match install_export_template(&src, self.target, &install_dir, |p| {
            probe_exe_version_with_timeout(p, VERSION_PROBE_TIMEOUT)
        }) {
            Ok(dst) => {
                self.last_error = None;
                self.status = format!("Plantilla instalada: {}", dst.display());
                self.refresh_template_status();
            }
            Err(e) => {
                self.last_error = Some(e.clone());
                self.status = e;
            }
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> Option<String> {
        let rx = self.rx.as_ref()?;
        let mut toast = None;
        loop {
            match rx.try_recv() {
                Ok(ExportEvent::Progress(msg)) => self.status = msg,
                Ok(ExportEvent::Done { dir, zip, reused_precompiled, warning }) => {
                    let msg = format_export_done_msg(&dir, zip.as_deref(), reused_precompiled, warning.as_deref());
                    self.status = msg.clone();
                    self.last_output_dir = Some(dir);
                    self.last_error = None;
                    self.busy = false;
                    self.rx = None;
                    self.refresh_template_status();
                    toast = Some(msg);
                    break;
                }
                Ok(ExportEvent::Failed(err)) => {
                    self.status = err.clone();
                    self.last_error = Some(err.clone());
                    self.busy = false;
                    self.rx = None;
                    toast = Some(err);
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                    break;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.busy = false;
                    self.rx = None;
                    self.status = "Exportación interrumpida".into();
                    break;
                }
            }
        }
        toast
    }

    pub fn start_export(&mut self, project_path: &Path) {
        if self.busy { return; }
        let clean_name = sanitize_exe_name(&self.exe_name);
        self.exe_name = clean_name.clone();
        if self.dest_dir.trim().is_empty() {
            let err = "Indica una carpeta de destino válida.".to_string();
            self.last_error = Some(err.clone());
            self.status = err;
            return;
        }
        let dest_root = PathBuf::from(self.dest_dir.trim());
        let src = project_path.to_path_buf();
        let target = self.target;
        let release = self.release_profile;
        let zip_flag = self.create_zip;
        let force = self.force_rebuild;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy = true;
        self.last_error = None;
        self.last_output_dir = None;
        self.status = "Iniciando exportación...".into();

        std::thread::spawn(move || {
            let res = run_export_job(&src, &dest_root, &clean_name, target, release, zip_flag, force, |msg| {
                let _ = tx.send(ExportEvent::Progress(msg));
            });
            match res {
                Ok((dir, zip, reused_precompiled, warning)) => {
                    let _ = tx.send(ExportEvent::Done { dir, zip, reused_precompiled, warning });
                }
                Err(e) => { let _ = tx.send(ExportEvent::Failed(e)); }
            }
        });
    }

    pub fn show_modal(&mut self, ctx: &egui::Context, project_path: &Path) {
        if !self.open { return; }
        self.ensure_status_current();
        let mut is_open = self.open;
        let mut start_clicked = false;
        let mut import_clicked = false;
        let mut close_clicked = false;
        let busy = self.busy;
        let target = self.target;
        let is_local_os = target.is_current_os();
        let tpl_status = self.template_status.clone();
        let missing_external = matches!(tpl_status, Some(TemplateStatus::MissingExternal { .. }));

        egui::Window::new("Exportar juego standalone")
            .open(&mut is_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(500.0)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    ui.label("Plataforma destino:");
                    ui.horizontal_wrapped(|ui| {
                        for cand in [ExportTarget::WindowsX64, ExportTarget::LinuxX64] {
                            let sel = self.target == cand;
                            if ui.selectable_label(sel, cand.short_label()).clicked() && !sel {
                                self.target = cand;
                                self.last_error = None;
                            }
                        }
                        ui.add_enabled(false, egui::Button::new("HTML5 / WASM (próximamente)").small());
                    });
                    ui.label(RichText::new(format!("Objetivo: {}", self.target.label())).small().weak());
                    ui.add_space(6.0);

                    show_template_status_box(ui, tpl_status.as_ref(), &mut import_clicked);
                    ui.add_space(6.0);

                    ui.label("Nombre del ejecutable / carpeta:");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.exe_name).desired_width(300.0));
                        let preview = format!("{}{}", sanitize_exe_name(&self.exe_name), self.target.binary_ext());
                        ui.label(RichText::new(preview).small().weak());
                    });
                    ui.add_space(6.0);
                    ui.label("Carpeta de destino:");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.dest_dir).desired_width(325.0));
                        if ui.button("Elegir carpeta...").clicked() {
                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                self.dest_dir = folder.display().to_string();
                            }
                        }
                    });
                    ui.add_space(6.0);

                    if is_local_os {
                        ui.label("Perfil de compilación local:");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut self.release_profile, true, "Release (optimizado)");
                            ui.radio_value(&mut self.release_profile, false, "Debug (rápido)");
                        });
                        ui.checkbox(&mut self.force_rebuild, "Forzar recompilación del motor");
                    } else {
                        ui.label(RichText::new("Exportación cruzada: usa la plantilla importada sin compilar ni ejecutar binarios de otro SO.").small().weak());
                    }
                    let zip_lbl = if cfg!(target_os = "windows") {
                        format!("Crear también archivo {}_{}.zip", sanitize_exe_name(&self.exe_name), self.target.archive_suffix())
                    } else {
                        format!("Crear también archivo {}_{}.zip (o .tar.gz si falta zip)", sanitize_exe_name(&self.exe_name), self.target.archive_suffix())
                    };
                    ui.checkbox(&mut self.create_zip, zip_lbl);
                });

                ui.add_space(8.0);
                ui.separator();
                if !self.status.is_empty() {
                    let col = if self.last_error.is_some() { Color32::from_rgb(240, 110, 110) }
                        else if self.busy { Color32::from_rgb(255, 217, 131) }
                        else { Color32::from_rgb(130, 220, 165) };
                    ui.label(RichText::new(&self.status).small().color(col));
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| {
                    let can_export = !busy && !missing_external;
                    let btn = egui::Button::new(RichText::new("Exportar juego").strong());
                    let resp = ui.add_enabled(can_export, btn);
                    if missing_external {
                        resp.on_disabled_hover_text(target.missing_external_message());
                    } else if resp.clicked() {
                        start_clicked = true;
                    }
                    if let Some(out_dir) = self.last_output_dir.clone() {
                        if ui.button("Abrir carpeta").clicked() { open_folder_in_os(&out_dir); }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cerrar").clicked() { close_clicked = true; }
                    });
                });
            });

        self.open = is_open && !close_clicked;
        if import_clicked { self.import_template_interactive(); }
        if start_clicked { self.start_export(project_path); }
    }
}

fn show_template_status_box(ui: &mut egui::Ui, status: Option<&TemplateStatus>, import_clicked: &mut bool) {
    let frame = egui::Frame::none()
        .fill(Color32::from_rgb(26, 32, 30))
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(62, 82, 72)))
        .rounding(egui::Rounding::same(5.0))
        .inner_margin(egui::Margin::symmetric(8.0, 6.0));
    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            match status {
                Some(TemplateStatus::Ready { path, version, version_warning, from_installed }) => {
                    let origin = if *from_installed { "Plantilla instalada" } else { "Motor local" };
                    let ver_txt = version.as_deref().unwrap_or("sin version.txt");
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("Plantilla lista · {} ({})", origin, ver_txt)).small().color(Color32::from_rgb(130, 220, 165)));
                        ui.label(RichText::new(path.display().to_string()).small().weak());
                        if let Some(warn) = version_warning {
                            ui.label(RichText::new(format!("[Aviso] {}", warn)).small().color(Color32::from_rgb(245, 200, 96)));
                        }
                    });
                }
                Some(TemplateStatus::CanBuildLocal { profile }) => {
                    ui.label(RichText::new(format!("Sin plantilla local ({}) — se compilará al exportar.", profile)).small().color(Color32::from_rgb(245, 200, 96)));
                }
                Some(TemplateStatus::MissingExternal { message }) => {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Falta plantilla externa").small().strong().color(Color32::from_rgb(245, 130, 110)));
                        ui.label(RichText::new(message).small().weak());
                    });
                }
                None => { ui.label(RichText::new("Comprobando plantilla...").small().weak()); }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Importar plantilla...").clicked() { *import_clicked = true; }
            });
        });
    });
}
