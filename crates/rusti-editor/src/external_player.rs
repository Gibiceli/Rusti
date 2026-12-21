use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::{self, Receiver};

pub enum LaunchOutcome {
    Started(u32),
    Building(Receiver<Result<(Child, u32), String>>),
    Failed(String),
}

pub fn player_binary_name() -> &'static str {
    if cfg!(windows) { "rusti-player.exe" } else { "rusti-player" }
}

/// Resuelve `rusti-player` en la misma carpeta que `current_exe` (respetando debug/release y `CARGO_TARGET_DIR`).
pub fn resolve_player_exe_near(current_exe: Option<&Path>) -> (PathBuf, bool) {
    let bin_name = player_binary_name();
    let sibling = current_exe.and_then(|p| p.parent().map(|d| d.join(bin_name)));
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

pub fn resolve_player_exe() -> (PathBuf, bool) {
    let exe = std::env::current_exe().ok();
    resolve_player_exe_near(exe.as_deref())
}

/// Indica si hace falta compilar `rusti-player` (solo cuando el binario hermano no existe).
pub fn should_build_player(exe_candidate: &Path) -> bool {
    !exe_candidate.is_file()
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
        .ok_or_else(|| "No se encontró rusti-player. Compílalo con: cargo build -p rusti-player --bin rusti-player".to_string())?;
    let child = Command::new(&exe)
        .arg(project_root)
        .spawn()
        .map_err(|e| format!("Error iniciando rusti-player: {}", e))?;
    let pid = child.id();
    Ok((child, pid))
}

fn workspace_manifest() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml")
}

fn run_cargo_build_player(ws_manifest: &Path, is_release: bool) -> Result<(), String> {
    let mut cmd = Command::new("cargo");
    cmd.args(["build", "--quiet", "-p", "rusti-player", "--bin", "rusti-player", "--manifest-path"])
        .arg(ws_manifest);
    if is_release {
        cmd.arg("--release");
    }
    let out = cmd.output().map_err(|e| format!("No se pudo compilar rusti-player: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "Fallo al compilar rusti-player: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// Lanza `rusti-player` al instante si existe junto al editor; solo compila si falta.
pub fn start_external_player_async(
    project_root: &Path,
    prev_child: &mut Option<Child>,
    force_rebuild: bool,
) -> LaunchOutcome {
    stop_external_player(prev_child);
    let (primary, is_release) = resolve_player_exe();
    if force_rebuild || should_build_player(&primary) {
        let ws_manifest = workspace_manifest();
        if ws_manifest.is_file() {
            let project = project_root.to_path_buf();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let res = run_cargo_build_player(&ws_manifest, is_release)
                    .and_then(|()| spawn_resolved_player(primary, is_release, &project));
                let _ = tx.send(res);
            });
            return LaunchOutcome::Building(rx);
        }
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
    force_rebuild: bool,
) -> String {
    if rx_slot.is_some() {
        return "Compilando rusti-player en segundo plano...".into();
    }
    match start_external_player_async(project_root, child_slot, force_rebuild) {
        LaunchOutcome::Started(pid) => format!("Player externo {} (PID {})", version, pid),
        LaunchOutcome::Building(rx) => {
            *rx_slot = Some(rx);
            if force_rebuild {
                format!("Recompilando rusti-player {} en segundo plano...", version)
            } else {
                format!("Compilando rusti-player {} en segundo plano...", version)
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn resolves_sibling_player_and_never_rebuilds_when_present() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let rel_dir = std::env::temp_dir().join(format!("rusti_sib_{}", nanos)).join("release");
        fs::create_dir_all(&rel_dir).unwrap();
        let fake_editor = rel_dir.join(if cfg!(windows) { "rusti-editor.exe" } else { "rusti-editor" });
        let fake_player = rel_dir.join(player_binary_name());
        fs::write(&fake_editor, "editor").unwrap();

        let (resolved, is_rel) = resolve_player_exe_near(Some(&fake_editor));
        assert_eq!(resolved, fake_player);
        assert!(is_rel);
        assert!(should_build_player(&resolved), "missing player should trigger build");

        fs::write(&fake_player, "player").unwrap();
        assert!(!should_build_player(&resolved), "existing sibling player must launch directly without build");

        let _ = fs::remove_dir_all(rel_dir.parent().unwrap());
    }
}
