use rusti_player::renderer::RustiPlayerApp;
use rusti_player::RustiEngine;
use std::path::PathBuf;

fn parse_args() -> (PathBuf, Option<u32>, bool, bool) {
    let mut folder: Option<PathBuf> = None;
    let mut fps: Option<u32> = None;
    let mut show_hitboxes = false;
    let mut windowed = false;

    let args: Vec<String> = std::env::args().skip(1).collect();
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
            "--show-hitboxes" => {
                show_hitboxes = true;
            }
            "--windowed" => {
                windowed = true;
            }
            other if !other.starts_with("--") => {
                folder = Some(PathBuf::from(other));
            }
            _ => {}
        }
        i += 1;
    }

    let folder_path = folder.unwrap_or_else(|| PathBuf::from("examples/demo_rusti_folder"));
    (folder_path, fps, show_hitboxes, windowed)
}

fn main() -> eframe::Result<()> {
    let (folder, fps, show_hitboxes, windowed) = parse_args();
    let engine = match RustiEngine::load_from_folder(&folder) {
        Ok(e) => e,
        Err(err) => {
            eprintln!("Error cargando proyecto Rusti '{}': {}", folder.display(), err);
            std::process::exit(1);
        }
    };

    let title = format!(
        "Rusti Player {} (OpenGL GPU) - {}",
        rusti_player::RUSTI_VERSION,
        engine.project.name
    );
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(&title)
            .with_inner_size([1024.0, 700.0])
            .with_min_inner_size([640.0, 480.0])
            .with_maximized(!windowed),
        ..Default::default()
    };

    eframe::run_native(
        &title,
        options,
        Box::new(move |_cc| Ok(Box::new(RustiPlayerApp::new(engine, fps, show_hitboxes)))),
    )
}

