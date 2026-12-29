use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// Resultado puro de la política de reutilización vs recompilación de `rusti-player`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateDecision {
    ReusePrecompiled(PathBuf),
    BuildNeeded { target_exe: PathBuf, reason: String },
}

pub fn player_bin_name_for_os(is_windows: bool) -> &'static str {
    if is_windows { "rusti-player.exe" } else { "rusti-player" }
}

pub fn player_bin_name() -> &'static str {
    player_bin_name_for_os(cfg!(target_os = "windows"))
}

pub fn is_windows_drive_path(path_str: &str) -> bool {
    let b = path_str.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\')
}

/// Extrae `target-dir` de `.cargo/config.toml` sin depender de un parser TOML externo.
pub fn parse_target_dir_from_cargo_config(content: &str) -> Option<PathBuf> {
    for line in content.lines() {
        let no_comment = line.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = no_comment.split_once('=') else { continue };
        if k.trim() != "target-dir" { continue; }
        let val = v.trim().trim_matches('"').trim_matches('\'').trim();
        if !val.is_empty() {
            return Some(PathBuf::from(val));
        }
    }
    None
}

fn push_unique(out: &mut Vec<PathBuf>, p: PathBuf) {
    if !p.as_os_str().is_empty() && !out.iter().any(|existing| existing == &p) {
        out.push(p);
    }
}

/// Resuelve los directorios raíz `target` candidatos en orden estricto de prioridad:
/// 1. `CARGO_TARGET_DIR`
/// 2. Padre del directorio del ejecutable actual (`<target>/<profile>/rusti-editor.exe` -> `<target>`)
/// 3. `target-dir` en `.cargo/config.toml`
/// 4. `<workspace_root>/target`
pub fn resolve_target_root_candidates(
    env_target_dir: Option<&Path>,
    current_exe: Option<&Path>,
    cargo_config_path: Option<&Path>,
    workspace_root: &Path,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(env_dir) = env_target_dir {
        push_unique(&mut out, env_dir.to_path_buf());
    }
    if let Some(exe) = current_exe {
        if let Some(root) = exe.parent().and_then(Path::parent) {
            push_unique(&mut out, root.to_path_buf());
        }
    }
    if let Some(cfg_path) = cargo_config_path {
        if let Ok(raw) = fs::read_to_string(cfg_path) {
            if let Some(td) = parse_target_dir_from_cargo_config(&raw) {
                let td_str = td.to_string_lossy();
                if cfg!(target_os = "windows") || !is_windows_drive_path(&td_str) {
                    let resolved = if td.is_absolute() { td } else { workspace_root.join(td) };
                    push_unique(&mut out, resolved);
                }
            }
        }
    }
    push_unique(&mut out, workspace_root.join("target"));
    out
}

/// Decide de forma pura si se reutiliza una plantilla `rusti-player` o si hace falta compilar.
pub fn decide_player_template(
    candidates: &[PathBuf],
    release: bool,
    force_rebuild: bool,
    expected_version: &str,
    probe_version: impl Fn(&Path) -> Option<String>,
) -> TemplateDecision {
    let profile = if release { "release" } else { "debug" };
    let bin = player_bin_name();
    let default_exe = candidates
        .first()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("target"))
        .join(profile)
        .join(bin);
    if force_rebuild {
        return TemplateDecision::BuildNeeded {
            target_exe: default_exe,
            reason: "Recompilación forzada del motor solicitada".to_string(),
        };
    }
    let mut mismatch_reason: Option<(PathBuf, String)> = None;
    for root in candidates {
        let exe = root.join(profile).join(bin);
        if !exe.is_file() { continue; }
        match probe_version(&exe) {
            Some(found) if found.trim() == expected_version.trim() => {
                return TemplateDecision::ReusePrecompiled(exe);
            }
            Some(found) => {
                if mismatch_reason.is_none() {
                    mismatch_reason = Some((
                        exe,
                        format!("plantilla obsoleta (encontrada {}, se requiere {})", found.trim(), expected_version),
                    ));
                }
            }
            None => {
                if mismatch_reason.is_none() {
                    mismatch_reason = Some((
                        exe,
                        format!("plantilla sin soporte --version o timeout (se requiere {})", expected_version),
                    ));
                }
            }
        }
    }
    match mismatch_reason {
        Some((exe, reason)) => TemplateDecision::BuildNeeded { target_exe: exe, reason },
        None => TemplateDecision::BuildNeeded {
            target_exe: default_exe,
            reason: format!("no existe plantilla precompilada ({})", profile),
        },
    }
}

/// Ejecuta `<exe> --version` con timeout seguro para evitar bloqueos en binarios antiguos.
pub fn probe_exe_version_with_timeout(exe: &Path, timeout: Duration) -> Option<String> {
    let mut child = Command::new(exe)
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() { return None; }
                let mut buf = String::new();
                child.stdout.take()?.read_to_string(&mut buf).ok()?;
                let ver = buf.trim().to_string();
                return if ver.is_empty() { None } else { Some(ver) };
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn configure_windows_build_env(cmd: &mut Command) {
    #[cfg(windows)]
    {
        let dlltool_dir = Path::new(r"F:\Tools\rust-dlltool");
        if dlltool_dir.is_dir() {
            let cur_path = std::env::var_os("PATH").unwrap_or_default();
            let cur_str = cur_path.to_string_lossy();
            let first = cur_str.split(';').next().unwrap_or("");
            if !first.eq_ignore_ascii_case(r"F:\Tools\rust-dlltool") {
                cmd.env("PATH", format!(r"F:\Tools\rust-dlltool;{}", cur_str));
            }
        }
        let tmp_dir = Path::new(r"F:\Tools\tmp");
        if tmp_dir.is_dir() {
            for key in ["TEMP", "TMP"] {
                let ok = std::env::var_os(key).map(|v| Path::new(&v).is_dir()).unwrap_or(false);
                if !ok {
                    cmd.env(key, tmp_dir);
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Resuelve o compila `rusti-player` verificando versión exacta. Devuelve `(ruta_binario, reutilizado)`.
pub fn find_or_build_player(
    release: bool,
    force_rebuild: bool,
    on_progress: impl Fn(String),
) -> Result<(PathBuf, bool), String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.join("../..");
    let ws_manifest = ws_root.join("Cargo.toml");
    let cargo_cfg = ws_root.join(".cargo/config.toml");
    let env_target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from);
    let cur_exe = std::env::current_exe().ok();
    let candidates = resolve_target_root_candidates(
        env_target.as_deref(),
        cur_exe.as_deref(),
        Some(&cargo_cfg),
        &ws_root,
    );
    let expected = rusti_player::RUSTI_VERSION;
    let decision = decide_player_template(&candidates, release, force_rebuild, expected, |p| {
        probe_exe_version_with_timeout(p, VERSION_PROBE_TIMEOUT)
    });
    match decision {
        TemplateDecision::ReusePrecompiled(exe) => {
            on_progress(format!("Reutilizando plantilla precompilada {}...", expected));
            Ok((exe, true))
        }
        TemplateDecision::BuildNeeded { target_exe, reason } => {
            let profile = if release { "release" } else { "debug" };
            on_progress(format!("Compilando rusti-player ({}) — {}...", profile, reason));
            let mut cmd = Command::new("cargo");
            cmd.args(["build", "--quiet", "-p", "rusti-player", "--manifest-path"]).arg(&ws_manifest);
            if release { cmd.arg("--release"); }
            configure_windows_build_env(&mut cmd);
            let out = cmd.output().map_err(|e| format!("No se pudo ejecutar cargo build: {}", e))?;
            if !out.status.success() {
                return Err(format!("Fallo compilando rusti-player: {}", String::from_utf8_lossy(&out.stderr).trim()));
            }
            if target_exe.is_file() {
                return Ok((target_exe, false));
            }
            let bin = player_bin_name();
            for root in &candidates {
                let p = root.join(profile).join(bin);
                if p.is_file() { return Ok((p, false)); }
            }
            Err(format!("No se encontró el binario compilado en '{}'", target_exe.display()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn make_tmp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("rusti_tpl_{}_{}", tag, nanos));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn template_decision_reuses_matching_and_rebuilds_on_mismatch_or_force() {
        let root = make_tmp_dir("decide");
        let exe = root.join("release").join(player_bin_name());
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, "bin").unwrap();

        // 1. Reuse when exists + matching version + !force_rebuild.
        let d1 = decide_player_template(&[root.clone()], true, false, "v0.3.6", |_| Some("v0.3.6".into()));
        assert_eq!(d1, TemplateDecision::ReusePrecompiled(exe.clone()));

        // 2. Rebuild when version mismatches (obsolete binary).
        let d2 = decide_player_template(&[root.clone()], true, false, "v0.3.6", |_| Some("v0.3.5".into()));
        assert!(matches!(d2, TemplateDecision::BuildNeeded { reason, .. } if reason.contains("v0.3.5")));

        // 3. Rebuild when force_rebuild is true even if version matches.
        let d3 = decide_player_template(&[root.clone()], true, true, "v0.3.6", |_| Some("v0.3.6".into()));
        assert!(matches!(d3, TemplateDecision::BuildNeeded { .. }));

        // 4. Rebuild when binary is missing.
        let missing = make_tmp_dir("missing");
        let d4 = decide_player_template(&[missing.clone()], false, false, "v0.3.6", |_| Some("v0.3.6".into()));
        assert!(matches!(d4, TemplateDecision::BuildNeeded { .. }));

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&missing);
    }

    #[test]
    fn resolves_target_candidates_in_priority_order_and_parses_config() {
        let ws = make_tmp_dir("cfg");
        let cfg = ws.join("config.toml");
        fs::write(&cfg, "# comment\n[build]\ntarget-dir = \"custom-target\"\n").unwrap();
        let env_td = Path::new("E:/env-target");
        let cur_exe = Path::new("F:/Rusti-target/debug/rusti-editor.exe");
        let list = resolve_target_root_candidates(Some(env_td), Some(cur_exe), Some(&cfg), &ws);
        assert_eq!(list[0], PathBuf::from("E:/env-target"));
        assert_eq!(list[1], PathBuf::from("F:/Rusti-target"));
        assert_eq!(list[2], ws.join("custom-target"));
        assert_eq!(list[3], ws.join("target"));
        assert_eq!(parse_target_dir_from_cargo_config("target-dir = 'F:/X'"), Some(PathBuf::from("F:/X")));
        let _ = fs::remove_dir_all(&ws);
    }

    #[test]
    fn non_windows_player_name_and_windows_drive_detection() {
        assert_eq!(player_bin_name_for_os(true), "rusti-player.exe");
        assert_eq!(player_bin_name_for_os(false), "rusti-player");
        assert!(is_windows_drive_path("F:/Rusti-target"));
        assert!(is_windows_drive_path(r"C:\build\target"));
        assert!(!is_windows_drive_path("/home/user/rusti/target"));
        assert!(!is_windows_drive_path("./target"));
    }
}

