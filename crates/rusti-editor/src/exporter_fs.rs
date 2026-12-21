use crate::external_player::newest_mtime_in_dir;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

pub fn find_or_build_player(release: bool, on_progress: impl Fn(String)) -> Result<PathBuf, String> {
    let profile = if release { "release" } else { "debug" };
    let bin_name = if cfg!(windows) { "rusti-player.exe" } else { "rusti-player" };
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_manifest = manifest_dir.join("../../Cargo.toml");
    let player_src = manifest_dir.join("../rusti-player");
    let target_root = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"F:\Rusti-target"));
    let exe = target_root.join(profile).join(bin_name);
    let stale = match fs::metadata(&exe).ok().and_then(|m| m.modified().ok()) {
        None => true,
        Some(mt) => newest_mtime_in_dir(&player_src).is_some_and(|smt| mt < smt),
    };
    if stale {
        on_progress(format!("Compilando player ({})...", profile));
        let mut cmd = Command::new("cargo");
        cmd.args(["build", "--quiet", "-p", "rusti-player", "--manifest-path"]).arg(&ws_manifest);
        if release {
            cmd.arg("--release");
        }
        let out = cmd.output().map_err(|e| format!("No se pudo ejecutar cargo build: {}", e))?;
        if !out.status.success() {
            return Err(format!("Fallo compilando rusti-player: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
    }
    if exe.is_file() { Ok(exe) } else { Err(format!("No se encontró el binario compilado en '{}'", exe.display())) }
}

pub fn run_export_job(
    project_path: &Path,
    dest_root: &Path,
    exe_name: &str,
    release: bool,
    create_zip: bool,
    on_progress: impl Fn(String),
) -> Result<(PathBuf, Option<PathBuf>), String> {
    let player_bin = find_or_build_player(release, &on_progress)?;
    on_progress("Copiando assets...".into());
    let out_dir = dest_root.join(exe_name);
    let game_dir = out_dir.join("game");
    if game_dir.exists() {
        let _ = fs::remove_dir_all(&game_dir);
    }
    fs::create_dir_all(&out_dir).map_err(|e| format!("No se pudo crear '{}': {}", out_dir.display(), e))?;
    let exe_file = if cfg!(windows) { format!("{}.exe", exe_name) } else { exe_name.to_string() };
    fs::copy(&player_bin, out_dir.join(&exe_file))
        .map_err(|e| format!("No se pudo copiar el ejecutable: {}", e))?;
    copy_project_dir_filtered(project_path, &game_dir)?;

    let zip_path = if create_zip {
        on_progress("Empaquetando .zip...".into());
        let zp = dest_root.join(format!("{}.zip", exe_name));
        create_zip_archive(&out_dir, &zp)?;
        Some(zp)
    } else {
        None
    };
    Ok((out_dir, zip_path))
}

fn create_zip_archive(source_dir: &Path, zip_path: &Path) -> Result<(), String> {
    #[cfg(windows)]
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
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let out = Command::new("zip")
            .args(["-r", &zip_path.display().to_string(), "."])
            .current_dir(source_dir)
            .output()
            .map_err(|e| format!("Error ejecutando zip: {}", e))?;
        if !out.status.success() {
            return Err(format!("Error creando .zip: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(())
    }
}

pub fn open_folder_in_os(dir: &Path) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer").arg(dir).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(dir).spawn();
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
}

