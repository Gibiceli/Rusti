//! Objetivos de exportación multiplataforma, validación de cabeceras binarias (PE/ELF)
//! y gestión de plantillas instaladas en `export_templates/<target>/`.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const MIN_TEMPLATE_BYTES: u64 = 1024;
pub const VERSION_FILE_NAME: &str = "version.txt";

/// Plataforma destino para exportación cruzada por plantillas estilo Godot (`Windows ↔ Linux`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportTarget {
    WindowsX64,
    LinuxX64,
}

impl Default for ExportTarget {
    fn default() -> Self {
        Self::current_os()
    }
}

impl ExportTarget {
    pub fn current_os() -> Self {
        if cfg!(target_os = "windows") {
            Self::WindowsX64
        } else {
            Self::LinuxX64
        }
    }

    pub fn is_current_os(self) -> bool {
        self == Self::current_os()
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::WindowsX64 => "windows-x64",
            Self::LinuxX64 => "linux-x64",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::WindowsX64 => "Windows (x64 · .exe)",
            Self::LinuxX64 => "Linux (x64 · binario nativo)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::WindowsX64 => "Windows (.exe)",
            Self::LinuxX64 => "Linux (x64)",
        }
    }

    pub fn archive_suffix(self) -> &'static str {
        match self {
            Self::WindowsX64 => "windows",
            Self::LinuxX64 => "linux",
        }
    }

    pub fn binary_ext(self) -> &'static str {
        match self {
            Self::WindowsX64 => ".exe",
            Self::LinuxX64 => "",
        }
    }

    pub fn template_bin_name(self) -> &'static str {
        match self {
            Self::WindowsX64 => "rusti-player.exe",
            Self::LinuxX64 => "rusti-player",
        }
    }

    pub fn output_binary_name(self, sanitized_name: &str) -> String {
        format!("{}{}", sanitized_name, self.binary_ext())
    }

    pub fn missing_external_message(self) -> String {
        let host = if cfg!(target_os = "windows") { "Windows" } else { "Linux" };
        let dst = match self {
            Self::WindowsX64 => "Windows",
            Self::LinuxX64 => "Linux",
        };
        format!(
            "Importa una plantilla {} para exportar a {} desde {}",
            self.template_bin_name(),
            dst,
            host
        )
    }
}

/// Estado de la plantilla para mostrar en vivo dentro del modal `Exportar`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateStatus {
    Ready {
        path: PathBuf,
        version: Option<String>,
        version_warning: Option<String>,
        from_installed: bool,
    },
    CanBuildLocal {
        profile: &'static str,
    },
    MissingExternal {
        message: String,
    },
}

/// Valida cabecera binaria (*magic bytes*) y tamaño mínimo **sin ejecutar nunca el binario**.
pub fn validate_template_binary(path: &Path, target: ExportTarget) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("No existe el archivo de plantilla '{}'", path.display()));
    }
    let meta = fs::metadata(path)
        .map_err(|e| format!("No se pudo inspeccionar '{}': {}", path.display(), e))?;
    if meta.len() <= MIN_TEMPLATE_BYTES {
        return Err(format!(
            "La plantilla '{}' es demasiado pequeña ({} bytes; se esperan > {} bytes)",
            path.display(),
            meta.len(),
            MIN_TEMPLATE_BYTES
        ));
    }
    let mut f = File::open(path)
        .map_err(|e| format!("No se pudo abrir '{}': {}", path.display(), e))?;
    let mut hdr = [0u8; 4];
    let n = f
        .read(&mut hdr)
        .map_err(|e| format!("No se pudo leer la cabecera de '{}': {}", path.display(), e))?;
    match target {
        ExportTarget::WindowsX64 => {
            if n < 2 || &hdr[0..2] != b"MZ" {
                return Err(format!(
                    "Cabecera inválida para Windows (x64): '{}' no es un ejecutable PE ('MZ')",
                    path.display()
                ));
            }
        }
        ExportTarget::LinuxX64 => {
            if n < 4 || &hdr[0..4] != b"\x7FELF" {
                return Err(format!(
                    "Cabecera inválida para Linux (x64): '{}' no es un binario ELF ('\\x7FELF')",
                    path.display()
                ));
            }
        }
    }
    Ok(())
}

/// Lee `version.txt` junto al binario de plantilla si existe y no está vacío.
pub fn read_template_version_txt(bin_path: &Path) -> Option<String> {
    let ver_path = bin_path.parent()?.join(VERSION_FILE_NAME);
    let raw = fs::read_to_string(ver_path).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Carpetas raíz donde buscar `export_templates/<target_id>/<bin_name>`.
pub fn export_templates_roots(
    current_exe: Option<&Path>,
    workspace_root: &Path,
    cwd: Option<&Path>,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if !p.as_os_str().is_empty() && !out.iter().any(|e| e == &p) {
            out.push(p);
        }
    };
    if let Some(exe_dir) = current_exe.and_then(Path::parent) {
        push_unique(exe_dir.join("export_templates"));
    }
    push_unique(workspace_root.join("export_templates"));
    if let Some(c) = cwd {
        push_unique(c.join("export_templates"));
    }
    out
}

/// Carpeta permanente donde instalar plantillas importadas con `Importar plantilla...`.
pub fn preferred_install_dir(
    target: ExportTarget,
    current_exe: Option<&Path>,
    workspace_root: &Path,
) -> PathBuf {
    let base = current_exe
        .and_then(Path::parent)
        .map(|d| d.join("export_templates"))
        .unwrap_or_else(|| workspace_root.join("export_templates"));
    base.join(target.id())
}

/// Busca una plantilla instalada y válida para `target` sin ejecutarla.
pub fn resolve_installed_template(target: ExportTarget, template_roots: &[PathBuf]) -> Option<PathBuf> {
    let rel = Path::new(target.id()).join(target.template_bin_name());
    for root in template_roots {
        let cand = root.join(&rel);
        if cand.is_file() && validate_template_binary(&cand, target).is_ok() {
            return Some(cand);
        }
    }
    None
}

/// Construye advertencia no bloqueante si `version.txt` difiere de `expected_version`.
pub fn version_mismatch_warning(found: Option<&str>, expected_version: &str) -> Option<String> {
    let ver = found?.trim();
    if ver.is_empty() || ver == expected_version.trim() {
        return None;
    }
    Some(format!(
        "Versión de plantilla ({}) distinta a la del editor ({})",
        ver, expected_version
    ))
}

/// Valida e instala permanentemente una plantilla en `install_dir/<template_bin_name>`.
pub fn install_export_template(
    src: &Path,
    target: ExportTarget,
    install_dir: &Path,
    local_version_probe: impl Fn(&Path) -> Option<String>,
) -> Result<PathBuf, String> {
    validate_template_binary(src, target)?;
    fs::create_dir_all(install_dir)
        .map_err(|e| format!("No se pudo crear '{}': {}", install_dir.display(), e))?;
    let dst = install_dir.join(target.template_bin_name());
    fs::copy(src, &dst)
        .map_err(|e| format!("No se pudo copiar la plantilla a '{}': {}", dst.display(), e))?;
    #[cfg(unix)]
    if target == ExportTarget::LinuxX64 {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&dst) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&dst, perms);
        }
    }
    let ver_file = install_dir.join(VERSION_FILE_NAME);
    let detected_ver = if target.is_current_os() {
        local_version_probe(&dst)
    } else {
        read_template_version_txt(src)
    };
    match detected_ver {
        Some(v) => { let _ = fs::write(&ver_file, format!("{}\n", v.trim())); }
        None => { let _ = fs::remove_file(&ver_file); }
    }
    Ok(dst)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("rusti_tgt_{}_{}", tag, nanos));
        fs::create_dir_all(&d).unwrap();
        d
    }

    pub(crate) fn write_fake_bin(path: &Path, magic: &[u8]) {
        let mut buf = vec![0u8; 2048];
        buf[..magic.len()].copy_from_slice(magic);
        fs::write(path, buf).unwrap();
    }

    #[test]
    fn validates_pe_and_elf_magic_bytes_without_executing() {
        let dir = tmp("magic");
        let pe = dir.join("rusti-player.exe");
        let elf = dir.join("rusti-player");
        let tiny = dir.join("tiny.exe");
        write_fake_bin(&pe, b"MZ\x90\x00");
        write_fake_bin(&elf, b"\x7FELF");
        fs::write(&tiny, b"MZ").unwrap();

        assert!(validate_template_binary(&pe, ExportTarget::WindowsX64).is_ok());
        assert!(validate_template_binary(&elf, ExportTarget::WindowsX64).is_err());
        assert!(validate_template_binary(&elf, ExportTarget::LinuxX64).is_ok());
        assert!(validate_template_binary(&pe, ExportTarget::LinuxX64).is_err());
        assert!(validate_template_binary(&tiny, ExportTarget::WindowsX64).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn install_export_template_validates_copies_and_handles_version_txt() {
        let dir = tmp("install");
        let src_dir = dir.join("src");
        let dst_win = dir.join("export_templates/windows-x64");
        let dst_lin = dir.join("export_templates/linux-x64");
        fs::create_dir_all(&src_dir).unwrap();

        let bad_pe = src_dir.join("bad.exe");
        let ok_pe = src_dir.join("ok.exe");
        let ok_elf = src_dir.join("ok_elf");
        write_fake_bin(&bad_pe, b"\x7FELF");
        write_fake_bin(&ok_pe, b"MZ\x90\x00");
        write_fake_bin(&ok_elf, b"\x7FELF");
        fs::write(src_dir.join("version.txt"), "v0.4.7l\n").unwrap();

        // Rechaza binario inválido sin crear archivo destino.
        assert!(install_export_template(&bad_pe, ExportTarget::WindowsX64, &dst_win, |_| panic!("no ejecutar")).is_err());
        assert!(!dst_win.join("rusti-player.exe").exists());

        // Instala plantilla Windows válida copiando version.txt sin ejecutar nada.
        let installed_win = install_export_template(&ok_pe, ExportTarget::WindowsX64, &dst_win, |_| {
            panic!("nunca debe ejecutarse un binario de otro SO")
        }).unwrap();
        assert_eq!(installed_win, dst_win.join("rusti-player.exe"));
        assert_eq!(read_template_version_txt(&installed_win).as_deref(), Some("v0.4.7l"));
        assert!(version_mismatch_warning(Some("v0.4.7l"), "v0.4.7m").is_some());
        assert!(version_mismatch_warning(Some("v0.4.7m"), "v0.4.7m").is_none());

        // Instala plantilla Linux válida y verifica permisos +x en Unix.
        let installed_lin = install_export_template(&ok_elf, ExportTarget::LinuxX64, &dst_lin, |_| Some("v0.4.7m".into())).unwrap();
        assert!(installed_lin.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&installed_lin).unwrap().permissions().mode();
            assert_ne!(mode & 0o111, 0, "plantilla Linux debe ser ejecutable");
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
