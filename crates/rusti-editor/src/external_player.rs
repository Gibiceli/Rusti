use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

fn newest_mtime_in_dir(dir: &Path) -> Option<std::time::SystemTime> {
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

fn ensure_fresh_workspace_player(exe_candidate: &Path, is_release: bool) -> Result<(), String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_manifest = manifest_dir.join("../../Cargo.toml");
    let player_dir = manifest_dir.join("../rusti-player");
    if !ws_manifest.is_file() || !player_dir.is_dir() {
        return Ok(());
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
    if !stale {
        return Ok(());
    }
    let mut cmd = Command::new("cargo");
    cmd.args(["build", "--quiet", "-p", "rusti-player", "--manifest-path"]).arg(&ws_manifest);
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

pub fn launch_external_player(project_root: &Path, prev_child: &mut Option<Child>) -> Result<u32, String> {
    stop_external_player(prev_child);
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
    ensure_fresh_workspace_player(&primary, is_release)?;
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

