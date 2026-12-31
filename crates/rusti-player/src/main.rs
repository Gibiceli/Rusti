use rusti_player::renderer::RustiPlayerApp;
use rusti_player::RustiEngine;
use std::path::{Path, PathBuf};

/// Resuelve la carpeta del proyecto y si corre en modo standalone (HUD oculto por defecto).
/// Prioridad: argumento CLI > `<exe_dir>/game/project.rusti.json` > `<exe_dir>/project.rusti.json` > demo fallback.
pub fn resolve_standalone_project_dir(
    cli_folder: Option<PathBuf>,
    exe_dir: Option<&Path>,
) -> (PathBuf, bool) {
    if let Some(dir) = cli_folder {
        return (dir, false);
    }
    if let Some(dir) = exe_dir {
        let game_dir = dir.join("game");
        if game_dir.join("project.rusti.json").is_file() {
            return (game_dir, true);
        }
        if dir.join("project.rusti.json").is_file() {
            return (dir.to_path_buf(), true);
        }
    }
    (PathBuf::from("."), false)
}

/// Resuelve `vsync` dando prioridad a los flags CLI (`--vsync` / `--no-vsync`) sobre `project.settings.vsync`.
pub fn resolve_vsync(cli_override: Option<bool>, project_vsync: bool) -> bool {
    cli_override.unwrap_or(project_vsync)
}

/// Extrae el override CLI de VSync (`--vsync` => `Some(true)`, `--no-vsync` => `Some(false)`).
pub fn parse_vsync_flag(args: &[String]) -> Option<bool> {
    let mut out = None;
    for a in args {
        match a.as_str() {
            "--vsync" => out = Some(true),
            "--no-vsync" => out = Some(false),
            _ => {}
        }
    }
    out
}

/// Returns true only when `--maximized` is passed and `--windowed` is not overriding it.
pub fn should_maximize_on_start(args: &[String]) -> bool {
    let mut maximized = false;
    for a in args {
        match a.as_str() {
            "--maximized" => maximized = true,
            "--windowed" => maximized = false,
            _ => {}
        }
    }
    maximized
}

fn parse_args() -> (PathBuf, Option<u32>, bool, bool, bool, Option<bool>) {
    let mut folder: Option<PathBuf> = None;
    let mut fps: Option<u32> = None;
    let mut show_hitboxes = false;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let vsync_override = parse_vsync_flag(&args);
    let maximize = should_maximize_on_start(&args);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--fps" => {
                if let Some(val) = args.get(i + 1) {
                    if let Ok(n) = val.parse::<u32>() {
                        fps = Some(n);
                    }
                    i += 1;
                }
            }
            "--show-hitboxes" => show_hitboxes = true,
            "--windowed" | "--maximized" | "--vsync" | "--no-vsync" => {}
            other if !other.starts_with("--") => folder = Some(PathBuf::from(other)),
            _ => {}
        }
        i += 1;
    }

    let exe_path = std::env::current_exe().ok();
    let exe_dir = exe_path.as_deref().and_then(Path::parent);
    let (folder_path, standalone) = resolve_standalone_project_dir(folder, exe_dir);
    (folder_path, fps, show_hitboxes, maximize, standalone, vsync_override)
}

fn main() -> eframe::Result<()> {
    if std::env::args().skip(1).any(|a| a == "--version") {
        println!("{}", rusti_player::RUSTI_VERSION);
        return Ok(());
    }
    let (folder, fps, show_hitboxes, maximize, standalone, vsync_override) = parse_args();
    let mut engine = match RustiEngine::load_from_folder(&folder) {
        Ok(e) => e,
        Err(err) => {
            eprintln!("Error cargando proyecto Rusti '{}': {}", folder.display(), err);
            std::process::exit(1);
        }
    };
    engine.audio.prewarm();
    let vsync = resolve_vsync(vsync_override, engine.project.settings.vsync);

    let title = if standalone {
        engine.project.name.clone()
    } else {
        format!(
            "Rusti Player {} (OpenGL GPU) - {}",
            rusti_player::RUSTI_VERSION,
            engine.project.name
        )
    };
    let (sw, sh) = (
        engine.project.settings.stage_width.max(1) as f32,
        engine.project.settings.stage_height.max(1) as f32,
    );
    let fit_scale = if sw <= 640.0 && sh <= 480.0 {
        (960.0 / sw).min(720.0 / sh).max(1.0)
    } else {
        (1280.0 / sw).min(720.0 / sh).min(1.0)
    };
    let init_w = (sw * fit_scale).round().max(320.0);
    let init_h = (sh * fit_scale).round().max(240.0);

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        persist_window: false,
        vsync,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(&title)
            .with_inner_size([init_w, init_h])
            .with_min_inner_size([320.0, 240.0])
            .with_resizable(true)
            .with_maximize_button(true)
            .with_minimize_button(true)
            .with_active(true),
        ..Default::default()
    };

    eframe::run_native(
        &title,
        options,
        Box::new(move |_cc| {
            let mut app = RustiPlayerApp::new(engine, fps, show_hitboxes);
            app.vsync = vsync;
            app.engine.vsync_enabled = vsync;
            app.maximize_on_start = maximize;
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("rusti_player_standalone_{}_{}", tag, nanos));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn resolves_priority_cli_then_game_subdir_then_exe_root() {
        let root = temp_dir("prio");
        let game = root.join("game");
        fs::create_dir_all(&game).unwrap();
        fs::write(root.join("project.rusti.json"), "{}").unwrap();
        fs::write(game.join("project.rusti.json"), "{}").unwrap();

        // 1. CLI siempre tiene prioridad y no es standalone.
        let cli = PathBuf::from("custom/cli_proj");
        let (p1, s1) = resolve_standalone_project_dir(Some(cli.clone()), Some(&root));
        assert_eq!(p1, cli);
        assert!(!s1);

        // 2. Sin CLI, <exe_dir>/game/project.rusti.json tiene prioridad sobre raíz.
        let (p2, s2) = resolve_standalone_project_dir(None, Some(&root));
        assert_eq!(p2, game);
        assert!(s2);

        // 3. Sin game/, cae a <exe_dir>/project.rusti.json.
        fs::remove_dir_all(&game).unwrap();
        let (p3, s3) = resolve_standalone_project_dir(None, Some(&root));
        assert_eq!(p3, root);
        assert!(s3);

        // 4. Sin ninguno, fallback al demo y modo normal.
        fs::remove_file(root.join("project.rusti.json")).unwrap();
        let (p4, s4) = resolve_standalone_project_dir(None, Some(&root));
        assert_eq!(p4, PathBuf::from("."));
        assert!(!s4);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn vsync_cli_flags_override_project_setting() {
        assert_eq!(parse_vsync_flag(&[]), None);
        assert_eq!(parse_vsync_flag(&["--vsync".into()]), Some(true));
        assert_eq!(parse_vsync_flag(&["--no-vsync".into()]), Some(false));
        assert_eq!(parse_vsync_flag(&["--vsync".into(), "--no-vsync".into()]), Some(false));
        assert_eq!(resolve_vsync(None, false), false);
        assert_eq!(resolve_vsync(None, true), true);
        assert_eq!(resolve_vsync(Some(true), false), true);
        assert_eq!(resolve_vsync(Some(false), true), false);
    }

    #[test]
    fn maximize_flag_is_opt_in_and_overridden_by_windowed() {
        assert!(!should_maximize_on_start(&[]));
        assert!(should_maximize_on_start(&["--maximized".into()]));
        assert!(!should_maximize_on_start(&["--maximized".into(), "--windowed".into()]));
        assert!(should_maximize_on_start(&["--windowed".into(), "--maximized".into()]));
    }
}
