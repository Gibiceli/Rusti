use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::{self, Receiver};

pub enum LaunchOutcome {
    Started(u32),
    Building(Receiver<Result<(Child, u32), String>>),
    Failed(String),
}

fn resolve_player_exe() -> (PathBuf, bool) {
    let bin_name = if cfg!(windows) { "rusti-player.exe" } else { "rusti-player" };
    let sibling = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(bin_name)));
    let is_release = sibling
        .as_ref()
        .and_then(|p| p.parent())
        .and_then(|d| d.file_name())
        .is_some_and(|n| n.eq_ignore_ascii_case("release"))
        || !cfg!(debug_assertions);
    let primary = sibling.unwrap_or_else(|| {
        PathBuf::from(if is_release {
            r"F:\Rusti-target\release\rusti-player.exe"
        } else {
            r"F:\Rusti-target\debug\rusti-player.exe"
        })
    });
    (primary, is_release)
}

fn is_player_stale(exe_candidate: &Path) -> Option<(PathBuf, bool)> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_manifest = manifest_dir.join("../../Cargo.toml");
    let player_dir = manifest_dir.join("../rusti-player");
    if !ws_manifest.is_file() || !player_dir.is_dir() {
        return None;
    }
    let player_mt = fs::metadata(exe_candidate).ok().and_then(|m| m.modified().ok());
    let editor_mt = std::env::current_exe()
        .ok()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok());
    let src_mt = newest_mtime_in_dir(&player_dir);
    let stale = match player_mt {
        None => true,
        Some(pmt) => editor_mt.is_some_and(|emt| pmt < emt) || src_mt.is_some_and(|smt| pmt < smt),
    };
    stale.then_some((ws_manifest, true))
}

fn spawn_resolved_player(primary: PathBuf, is_release: bool, project_root: &Path) -> Result<(Child, u32), String> {
    let fallbacks = if is_release {
        [
            PathBuf::from(r"F:\Rusti-target\release\rusti-player.exe"),
            PathBuf::from(r"F:\Rusti-target\debug\rusti-player.exe"),
        ]
    } else {
        [
            PathBuf::from(r"F:\Rusti-target\debug\rusti-player.exe"),
            PathBuf::from(r"F:\Rusti-target\release\rusti-player.exe"),
        ]
    };
    let exe = std::iter::once(primary)
        .chain(fallbacks)
        .find(|p| p.is_file())
        .ok_or_else(|| "No se encontró rusti-player.exe. Compílalo con: cargo build -p rusti-player".to_string())?;
    let child = Command::new(&exe)
        .arg(project_root)
        .spawn()
        .map_err(|e| format!("Error iniciando rusti-player: {}", e))?;
    let pid = child.id();
    Ok((child, pid))
}

fn run_cargo_build_player(ws_manifest: &Path, is_release: bool) -> Result<(), String> {
    let mut cmd = Command::new("cargo");
    cmd.args(["build", "--quiet", "-p", "rusti-player", "--manifest-path"]).arg(ws_manifest);
    if is_release {
        cmd.arg("--release");
    }
    let out = cmd.output().map_err(|e| format!("No se pudo compilar rusti-player: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "Fallo al actualizar rusti-player: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// Lanza `rusti-player` de forma inmediata si está al día, o lo recompila y lanza en un hilo
/// en segundo plano para no congelar la interfaz de `rusti-editor`.
pub fn start_external_player_async(project_root: &Path, prev_child: &mut Option<Child>) -> LaunchOutcome {
    stop_external_player(prev_child);
    let (primary, is_release) = resolve_player_exe();
    if let Some((ws_manifest, _)) = is_player_stale(&primary) {
        let project = project_root.to_path_buf();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let res = run_cargo_build_player(&ws_manifest, is_release)
                .and_then(|()| spawn_resolved_player(primary, is_release, &project));
            let _ = tx.send(res);
        });
        return LaunchOutcome::Building(rx);
    }
    match spawn_resolved_player(primary, is_release, project_root) {
        Ok((child, pid)) => {
            *prev_child = Some(child);
            LaunchOutcome::Started(pid)
        }
        Err(e) => LaunchOutcome::Failed(e),
    }
}

pub fn trigger_async_launch(
    project_root: &Path,
    child_slot: &mut Option<Child>,
    rx_slot: &mut Option<Receiver<Result<(Child, u32), String>>>,
    version: &str,
) -> String {
    if rx_slot.is_some() {
        return "Compilando rusti-player en segundo plano...".into();
    }
    match start_external_player_async(project_root, child_slot) {
        LaunchOutcome::Started(pid) => format!("Player externo {} (PID {})", version, pid),
        LaunchOutcome::Building(rx) => {
            *rx_slot = Some(rx);
            format!("Compilando rusti-player {} en segundo plano...", version)
        }
        LaunchOutcome::Failed(e) => e,
    }
}

pub fn poll_async_launch(
    ctx: &eframe::egui::Context,
    child_slot: &mut Option<Child>,
    rx_slot: &mut Option<Receiver<Result<(Child, u32), String>>>,
    version: &str,
) -> Option<String> {
    let rx = rx_slot.as_ref()?;
    match rx.try_recv() {
        Ok(Ok((child, pid))) => {
            *child_slot = Some(child);
            *rx_slot = None;
            Some(format!("Player externo {} (PID {})", version, pid))
        }
        Ok(Err(e)) => {
            *rx_slot = None;
            Some(e)
        }
        Err(mpsc::TryRecvError::Empty) => {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
            None
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            *rx_slot = None;
            Some("Compilación de rusti-player cancelada".into())
        }
    }
}

pub(crate) fn newest_mtime_in_dir(dir: &Path) -> Option<std::time::SystemTime> {
    let mut newest: Option<std::time::SystemTime> = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        let mt = if p.is_dir() {
            newest_mtime_in_dir(&p)
        } else {
            fs::metadata(&p).ok().and_then(|m| m.modified().ok())
        };
        if let Some(t) = mt {
            newest = Some(newest.map_or(t, |cur| cur.max(t)));
        }
    }
    newest
}

#[allow(dead_code)]
pub fn launch_external_player(project_root: &Path, prev_child: &mut Option<Child>) -> Result<u32, String> {
    stop_external_player(prev_child);
    let (primary, is_release) = resolve_player_exe();
    if let Some((ws_manifest, _)) = is_player_stale(&primary) {
        run_cargo_build_player(&ws_manifest, is_release)?;
    }
    let (child, pid) = spawn_resolved_player(primary, is_release, project_root)?;
    *prev_child = Some(child);
    Ok(pid)
}

pub fn stop_external_player(child_slot: &mut Option<Child>) {
    if let Some(mut c) = child_slot.take() {
        let pid = c.id();
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .output();
        }
        let _ = c.kill();
        let _ = c.wait();
    }
}

