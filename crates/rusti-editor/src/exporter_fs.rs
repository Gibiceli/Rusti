use crate::export_template::find_or_build_player;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Objetivo de exportación seleccionado en el modal.
/// Extensible en el futuro con variantes explícitas (p. ej. `Linux`, `Html5Wasm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportTarget {
    #[default]
    CurrentOs,
}

impl ExportTarget {
    pub fn label(self) -> &'static str {
        match self {
            Self::CurrentOs => {
                if cfg!(target_os = "windows") {
                    "Windows (.exe)"
                } else if cfg!(target_os = "linux") {
                    "Linux (binario nativo)"
                } else if cfg!(target_os = "macos") {
                    "macOS (binario nativo)"
                } else {
                    "SO actual (binario nativo)"
                }
            }
        }
    }

    pub fn binary_ext(self) -> &'static str {
        match self {
            Self::CurrentOs => binary_ext_for_os(cfg!(target_os = "windows")),
        }
    }

    pub fn output_binary_name(self, sanitized_name: &str) -> String {
        match self {
            Self::CurrentOs => output_binary_name_for_os(sanitized_name, cfg!(target_os = "windows")),
        }
    }
}

pub fn binary_ext_for_os(is_windows: bool) -> &'static str {
    if is_windows { ".exe" } else { "" }
}

pub fn output_binary_name_for_os(sanitized_name: &str, is_windows: bool) -> String {
    format!("{}{}", sanitized_name, binary_ext_for_os(is_windows))
}

pub fn archive_filename_for_fallback(base_name: &str, use_tar_gz: bool) -> String {
    if use_tar_gz {
        format!("{}.tar.gz", base_name)
    } else {
        format!("{}.zip", base_name)
    }
}

pub fn format_export_done_msg(dir: &Path, archive: Option<&Path>, reused_precompiled: bool) -> String {
    let tag = if reused_precompiled {
        " (plantilla precompilada instantánea)"
    } else {
        ""
    };
    match archive {
        Some(arch) => format!("Exportación completada{}: {} + {}", tag, dir.display(), arch.display()),
        None => format!("Exportación completada{}: {}", tag, dir.display()),
    }
}

/// Sanitiza un nombre de proyecto/archivo para producir un ejecutable y carpeta seguros.
pub fn sanitize_exe_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_exe = trimmed
        .strip_suffix(".exe")
        .or_else(|| trimmed.strip_suffix(".EXE"))
        .unwrap_or(trimmed);
    let mut out = String::with_capacity(without_exe.len());
    let mut last_underscore = false;
    for ch in without_exe.chars() {
        let valid = ch.is_ascii_alphanumeric() || ch == '-' || ch == '_';
        if valid {
            out.push(ch);
            last_underscore = ch == '_';
        } else if !last_underscore && !out.is_empty() {
            out.push('_');
            last_underscore = true;
        }
    }
    let clean = out.trim_matches(|c| c == '_' || c == '.' || c == '-').to_string();
    if clean.is_empty() { "RustiGame".to_string() } else { clean }
}

/// Copia recursivamente un proyecto `.rusti` excluyendo carpetas internas (`exports`, `.git`, `target`, `node_modules`).
pub fn copy_project_dir_filtered(src: &Path, dst: &Path) -> Result<usize, String> {
    if !src.is_dir() {
        return Err(format!("La carpeta de proyecto '{}' no existe", src.display()));
    }
    fs::create_dir_all(dst).map_err(|e| format!("Error creando '{}': {}", dst.display(), e))?;
    let canon_dst = fs::canonicalize(dst).ok();
    let mut copied = 0usize;
    for entry in fs::read_dir(src).map_err(|e| format!("Error leyendo '{}': {}", src.display(), e))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if path.is_dir() {
            if matches!(name_str.to_ascii_lowercase().as_str(), "exports" | ".git" | "target" | "node_modules") {
                continue;
            }
            if let (Some(cd), Ok(cp)) = (&canon_dst, fs::canonicalize(&path)) {
                if cp == *cd || cd.starts_with(&cp) {
                    continue;
                }
            }
            copied += copy_project_dir_filtered(&path, &dst.join(&name))?;
        } else if path.is_file() {
            fs::copy(&path, dst.join(&name))
                .map_err(|e| format!("Error copiando '{}': {}", path.display(), e))?;
            copied += 1;
        }
    }
    Ok(copied)
}

#[allow(clippy::too_many_arguments)]
pub fn run_export_job(
    project_path: &Path,
    dest_root: &Path,
    exe_name: &str,
    target: ExportTarget,
    release: bool,
    create_zip: bool,
    force_rebuild: bool,
    on_progress: impl Fn(String),
) -> Result<(PathBuf, Option<PathBuf>, bool), String> {
    let (player_bin, reused_precompiled) = find_or_build_player(release, force_rebuild, &on_progress)?;
    on_progress("Copiando assets...".into());
    let out_dir = dest_root.join(exe_name);
    let game_dir = out_dir.join("game");
    if game_dir.exists() {
        let _ = fs::remove_dir_all(&game_dir);
    }
    fs::create_dir_all(&out_dir).map_err(|e| format!("No se pudo crear '{}': {}", out_dir.display(), e))?;
    let exe_file = target.output_binary_name(exe_name);
    let exe_dst = out_dir.join(&exe_file);
    fs::copy(&player_bin, &exe_dst)
        .map_err(|e| format!("No se pudo copiar el ejecutable: {}", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&exe_dst)
            .map_err(|e| format!("No se pudo leer permisos de '{}': {}", exe_dst.display(), e))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&exe_dst, perms)
            .map_err(|e| format!("No se pudo aplicar chmod 0755 a '{}': {}", exe_dst.display(), e))?;
    }
    copy_project_dir_filtered(project_path, &game_dir)?;

    let archive_path = if create_zip {
        on_progress("Empaquetando paquete...".into());
        Some(create_package_archive(&out_dir, dest_root, exe_name)?)
    } else {
        None
    };
    Ok((out_dir, archive_path, reused_precompiled))
}

fn create_package_archive(source_dir: &Path, dest_root: &Path, base_name: &str) -> Result<PathBuf, String> {
    let zip_path = dest_root.join(archive_filename_for_fallback(base_name, false));
    #[cfg(target_os = "windows")]
    {
        let src_esc = source_dir.display().to_string().replace('\'', "''");
        let dst_esc = zip_path.display().to_string().replace('\'', "''");
        let script = format!("Compress-Archive -Path '{}' -DestinationPath '{}' -Force", src_esc, dst_esc);
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .output()
            .map_err(|e| format!("Error ejecutando Compress-Archive: {}", e))?;
        if !out.status.success() {
            return Err(format!("Error creando .zip: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(zip_path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        match Command::new("zip")
            .args(["-r", "-q"])
            .arg(&zip_path)
            .arg(".")
            .current_dir(source_dir)
            .output()
        {
            Ok(out) if out.status.success() => Ok(zip_path),
            Ok(out) => Err(format!("Error creando .zip: {}", String::from_utf8_lossy(&out.stderr).trim())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let tar_path = dest_root.join(archive_filename_for_fallback(base_name, true));
                let out = Command::new("tar")
                    .arg("-czf")
                    .arg(&tar_path)
                    .arg("-C")
                    .arg(source_dir)
                    .arg(".")
                    .output()
                    .map_err(|te| format!("Ni 'zip' ni 'tar' están disponibles: {}", te))?;
                if !out.status.success() {
                    return Err(format!("Error creando .tar.gz: {}", String::from_utf8_lossy(&out.stderr).trim()));
                }
                Ok(tar_path)
            }
            Err(e) => Err(format!("Error ejecutando zip: {}", e)),
        }
    }
}

pub fn open_folder_in_os(dir: &Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("explorer").arg(dir).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(dir).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = dir;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn sanitize_exe_name_cleans_spaces_symbols_and_extension() {
        assert_eq!(sanitize_exe_name("Demo Test"), "Demo_Test");
        assert_eq!(sanitize_exe_name("Mi Juego: v1.0!.exe"), "Mi_Juego_v1_0");
        assert_eq!(sanitize_exe_name("  /\\:*?\"<>|  "), "RustiGame");
        assert_eq!(sanitize_exe_name("Boss-Arena_2.EXE"), "Boss-Arena_2");
    }

    #[test]
    fn copy_project_dir_filtered_excludes_exports_git_and_target() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let src = std::env::temp_dir().join(format!("rusti_exp_src_{}", nanos));
        let dst = std::env::temp_dir().join(format!("rusti_exp_dst_{}", nanos));
        fs::create_dir_all(src.join("objects/Player")).unwrap();
        fs::create_dir_all(src.join("sounds/sfx")).unwrap();
        fs::create_dir_all(src.join("sounds/musica")).unwrap();
        fs::create_dir_all(src.join("exports/old")).unwrap();
        fs::create_dir_all(src.join(".git/objects")).unwrap();
        fs::create_dir_all(src.join("target/debug")).unwrap();
        fs::write(src.join("project.rusti.json"), "{}").unwrap();
        fs::write(src.join("objects/Player/object.json"), "{}").unwrap();
        fs::write(src.join("sounds/sfx/salto.wav"), "wav").unwrap();
        fs::write(src.join("sounds/musica/tema.ogg"), "ogg").unwrap();
        fs::write(src.join("exports/old/game.exe"), "skip").unwrap();
        fs::write(src.join(".git/objects/aa"), "skip").unwrap();
        fs::write(src.join("target/debug/bin"), "skip").unwrap();

        let count = copy_project_dir_filtered(&src, &dst).unwrap();
        assert_eq!(count, 4);
        assert!(dst.join("project.rusti.json").is_file());
        assert!(dst.join("objects/Player/object.json").is_file());
        assert!(dst.join("sounds/sfx/salto.wav").is_file());
        assert!(dst.join("sounds/musica/tema.ogg").is_file());
        assert!(!dst.join("exports").exists());
        assert!(!dst.join(".git").exists());
        assert!(!dst.join("target").exists());

        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&dst);
    }

    #[test]
    fn binary_extension_and_archive_messages_match_target_os() {
        assert_eq!(binary_ext_for_os(true), ".exe");
        assert_eq!(binary_ext_for_os(false), "");
        assert_eq!(output_binary_name_for_os("MiJuego", true), "MiJuego.exe");
        assert_eq!(output_binary_name_for_os("MiJuego", false), "MiJuego");
        assert_eq!(archive_filename_for_fallback("MiJuego", false), "MiJuego.zip");
        assert_eq!(archive_filename_for_fallback("MiJuego", true), "MiJuego.tar.gz");
        let msg = format_export_done_msg(Path::new("out/MiJuego"), Some(Path::new("out/MiJuego.tar.gz")), true);
        assert!(msg.contains("MiJuego.tar.gz") && msg.contains("instantánea"));
        assert!(!ExportTarget::CurrentOs.label().is_empty());
    }
}

