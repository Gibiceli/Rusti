pub use crate::export_targets::ExportTarget;
use crate::export_targets::validate_template_binary;
use crate::export_template::find_or_build_player_for_target;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn archive_filename_for_target(base_name: &str, target: ExportTarget, use_tar_gz: bool) -> String {
    if use_tar_gz {
        format!("{}_{}.tar.gz", base_name, target.archive_suffix())
    } else {
        format!("{}_{}.zip", base_name, target.archive_suffix())
    }
}

pub fn format_export_done_msg(
    dir: &Path,
    archive: Option<&Path>,
    reused_precompiled: bool,
    warning: Option<&str>,
) -> String {
    let tag = if reused_precompiled {
        " (plantilla precompilada)"
    } else {
        ""
    };
    let mut msg = match archive {
        Some(arch) => format!("Exportación completada{}: {} + {}", tag, dir.display(), arch.display()),
        None => format!("Exportación completada{}: {}", tag, dir.display()),
    };
    if let Some(w) = warning.filter(|s| !s.is_empty()) {
        msg.push_str(&format!(" [Aviso: {}]", w));
    }
    msg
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

/// Copia recursivamente un proyecto `.rusti` excluyendo carpetas internas.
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
            if matches!(
                name_str.to_ascii_lowercase().as_str(),
                "exports" | ".git" | "target" | "node_modules" | "projects" | "export_templates"
            ) {
                continue;
            }
            if let (Some(cd), Ok(cp)) = (&canon_dst, fs::canonicalize(&path)) {
                if cp == *cd || cd.starts_with(&cp) { continue; }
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
) -> Result<(PathBuf, Option<PathBuf>, bool, Option<String>), String> {
    let (player_bin, reused_precompiled, warning) =
        find_or_build_player_for_target(target, release, force_rebuild, &on_progress)?;
    let (out_dir, archive) = run_export_job_with_template(
        project_path,
        dest_root,
        exe_name,
        target,
        &player_bin,
        create_zip,
        cfg!(target_os = "windows"),
        &on_progress,
    )?;
    Ok((out_dir, archive, reused_precompiled, warning))
}

/// Exporta el proyecto usando una plantilla explícita validada por cabecera (sin ejecutarla nunca).
#[allow(clippy::too_many_arguments)]
pub fn run_export_job_with_template(
    project_path: &Path,
    dest_root: &Path,
    exe_name: &str,
    target: ExportTarget,
    player_bin: &Path,
    create_zip: bool,
    host_is_windows: bool,
    on_progress: impl Fn(String),
) -> Result<(PathBuf, Option<PathBuf>), String> {
    validate_template_binary(player_bin, target)?;
    on_progress("Copiando assets...".into());
    let out_dir = dest_root.join(exe_name);
    let game_dir = out_dir.join("game");
    if game_dir.exists() {
        let _ = fs::remove_dir_all(&game_dir);
    }
    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("No se pudo crear '{}': {}", out_dir.display(), e))?;
    let exe_file = target.output_binary_name(exe_name);
    let exe_dst = out_dir.join(&exe_file);
    fs::copy(player_bin, &exe_dst)
        .map_err(|e| format!("No se pudo copiar el ejecutable: {}", e))?;
    #[cfg(unix)]
    if target == ExportTarget::LinuxX64 {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&exe_dst)
            .map_err(|e| format!("No se pudo leer permisos de '{}': {}", exe_dst.display(), e))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&exe_dst, perms)
            .map_err(|e| format!("No se pudo aplicar chmod 0755 a '{}': {}", exe_dst.display(), e))?;
    }
    if target == ExportTarget::LinuxX64 && host_is_windows {
        let instructions = format!(
            "Este paquete Linux fue exportado desde Windows.\n\
             Si al descomprimir el .zip el archivo no tiene permiso de ejecución, ejecuta:\n\n\
             chmod +x ./{}\n./{}\n",
            exe_file, exe_file
        );
        let _ = fs::write(out_dir.join("INSTRUCCIONES_LINUX.txt"), instructions);
    }
    copy_project_dir_filtered(project_path, &game_dir)?;

    let archive_path = if create_zip {
        on_progress("Empaquetando paquete...".into());
        Some(create_package_archive(&out_dir, dest_root, exe_name, target)?)
    } else {
        None
    };
    Ok((out_dir, archive_path))
}

fn create_package_archive(
    source_dir: &Path,
    dest_root: &Path,
    base_name: &str,
    target: ExportTarget,
) -> Result<PathBuf, String> {
    let zip_path = dest_root.join(archive_filename_for_target(base_name, target, false));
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
                let tar_path = dest_root.join(archive_filename_for_target(base_name, target, true));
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
    #[cfg(target_os = "windows")] { let _ = Command::new("explorer").arg(dir).spawn(); }
    #[cfg(target_os = "macos")] { let _ = Command::new("open").arg(dir).spawn(); }
    #[cfg(target_os = "linux")] { let _ = Command::new("xdg-open").arg(dir).spawn(); }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))] { let _ = dir; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("rusti_exp_{}_{}", tag, nanos));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_fake(path: &Path, magic: &[u8]) {
        let mut buf = vec![0u8; 2048];
        buf[..magic.len()].copy_from_slice(magic);
        fs::write(path, buf).unwrap();
    }

    #[test]
    fn sanitize_exe_name_cleans_spaces_symbols_and_extension() {
        assert_eq!(sanitize_exe_name("Demo Test"), "Demo_Test");
        assert_eq!(sanitize_exe_name("Mi Juego: v1.0!.exe"), "Mi_Juego_v1_0");
        assert_eq!(sanitize_exe_name("  /\\:*?\"<>|  "), "RustiGame");
        assert_eq!(sanitize_exe_name("Boss-Arena_2.EXE"), "Boss-Arena_2");
    }

    #[test]
    fn copy_project_dir_filtered_excludes_internal_dirs() {
        let src = tmp("src");
        let dst = tmp("dst");
        for d in ["objects/Player", "sounds/sfx", "exports/old", ".git/objects", "target/debug", "projects/x", "export_templates/win"] {
            fs::create_dir_all(src.join(d)).unwrap();
        }
        fs::write(src.join("project.rusti.json"), "{}").unwrap();
        fs::write(src.join("objects/Player/object.json"), "{}").unwrap();
        fs::write(src.join("sounds/sfx/salto.wav"), "wav").unwrap();
        for skip in ["exports/old/g.exe", ".git/objects/aa", "target/debug/b", "projects/x/p.json", "export_templates/win/r.exe"] {
            fs::write(src.join(skip), "skip").unwrap();
        }
        assert_eq!(copy_project_dir_filtered(&src, &dst).unwrap(), 3);
        assert!(!dst.join("exports").exists() && !dst.join("projects").exists() && !dst.join("export_templates").exists());
        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&dst);
    }

    #[test]
    fn cross_exports_fake_pe_and_elf_templates_without_executing() {
        let root = tmp("cross");
        let proj = root.join("proj");
        let out_win = root.join("out_win");
        let out_lin = root.join("out_lin");
        fs::create_dir_all(&proj).unwrap();
        fs::write(proj.join("project.rusti.json"), r#"{"name":"Juego"}"#).unwrap();

        let fake_pe = root.join("rusti-player.exe");
        let fake_elf = root.join("rusti-player");
        write_fake(&fake_pe, b"MZ\x90\x00");
        write_fake(&fake_elf, b"\x7FELF");

        // Exportación simulada a Windows (.exe) sin ejecutar el binario.
        let (win_dir, _) = run_export_job_with_template(&proj, &out_win, "MiJuego", ExportTarget::WindowsX64, &fake_pe, false, false, |_| {}).unwrap();
        assert!(win_dir.join("MiJuego.exe").is_file());
        assert!(win_dir.join("game/project.rusti.json").is_file());
        assert!(!win_dir.join("INSTRUCCIONES_LINUX.txt").exists());

        // Exportación simulada a Linux (sin .exe, +x en Unix, instrucciones cuando el host es Windows).
        let (lin_dir, _) = run_export_job_with_template(&proj, &out_lin, "MiJuego", ExportTarget::LinuxX64, &fake_elf, false, true, |_| {}).unwrap();
        let lin_bin = lin_dir.join("MiJuego");
        assert!(lin_bin.is_file() && !lin_dir.join("MiJuego.exe").exists());
        assert!(lin_dir.join("game/project.rusti.json").is_file());
        assert!(lin_dir.join("INSTRUCCIONES_LINUX.txt").is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_ne!(fs::metadata(&lin_bin).unwrap().permissions().mode() & 0o111, 0);
        }

        assert_eq!(archive_filename_for_target("MiJuego", ExportTarget::WindowsX64, false), "MiJuego_windows.zip");
        assert_eq!(archive_filename_for_target("MiJuego", ExportTarget::LinuxX64, true), "MiJuego_linux.tar.gz");
        let _ = fs::remove_dir_all(&root);
    }
}
