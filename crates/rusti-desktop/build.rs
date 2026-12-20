use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn find_webview2_loader(dir: &Path, depth: usize) -> Option<PathBuf> {
    if depth > 6 {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.eq_ignore_ascii_case("WebView2Loader.dll") {
                let s = path.to_string_lossy().to_lowercase();
                if s.contains("x64") {
                    return Some(path);
                }
            }
        } else if path.is_dir() {
            if let Some(found) = find_webview2_loader(&path, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows-gnu") {
        return;
    }

    let cargo_home = env::var("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|_| env::var("USERPROFILE").map(|u| PathBuf::from(u).join(".cargo")));
    let Ok(cargo_home) = cargo_home else {
        return;
    };

    let registry_src = cargo_home.join("registry").join("src");
    if !registry_src.is_dir() {
        return;
    }

    let mut found_dll = None;
    if let Ok(indexes) = fs::read_dir(&registry_src) {
        for idx in indexes.flatten() {
            if let Ok(pkgs) = fs::read_dir(idx.path()) {
                for pkg in pkgs.flatten() {
                    let pname = pkg.file_name().to_string_lossy().to_lowercase();
                    if pname.starts_with("webview2-com-sys-") {
                        if let Some(dll) = find_webview2_loader(&pkg.path(), 0) {
                            found_dll = Some(dll);
                            break;
                        }
                    }
                }
            }
            if found_dll.is_some() {
                break;
            }
        }
    }

    let Some(dll_src) = found_dll else {
        println!("cargo:warning=No se encontró WebView2Loader.dll (x64) en cargo registry.");
        return;
    };

    if let Ok(out_dir) = env::var("OUT_DIR") {
        let out_path = PathBuf::from(out_dir);
        // OUT_DIR is typically <target>/<profile>/build/<pkg>-<hash>/out
        if let Some(profile_dir) = out_path
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
        {
            let dst = profile_dir.join("WebView2Loader.dll");
            if let Err(e) = fs::copy(&dll_src, &dst) {
                println!(
                    "cargo:warning=No se pudo copiar WebView2Loader.dll a {}: {}",
                    dst.display(),
                    e
                );
            }
        }
    }
}

