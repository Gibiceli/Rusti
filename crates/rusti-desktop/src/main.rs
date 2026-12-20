#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fs_project;
mod server;

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::{WebContext, WebViewBuilder};

fn parse_args() -> (PathBuf, Option<PathBuf>, bool) {
    let mut build_dir = PathBuf::from(r"F:\Rusti-mod\penguinmod-gui\build");
    let mut initial_project: Option<PathBuf> = None;
    let mut windowed = false;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--build-dir" => {
                if let Some(v) = args.get(i + 1) {
                    build_dir = PathBuf::from(v);
                    i += 1;
                }
            }
            "--project" => {
                if let Some(v) = args.get(i + 1) {
                    initial_project = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            "--windowed" => {
                windowed = true;
            }
            _ => {}
        }
        i += 1;
    }
    (build_dir, initial_project, windowed)
}

fn generate_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id();
    format!("rusti-{:x}-{:x}", nanos, pid)
}

fn bridge_script(token: &str) -> String {
    format!(
        r#"(function() {{
    const TOKEN = {token_json};
    async function callApi(endpoint, body) {{
        const res = await fetch('/__rusti_api/' + endpoint, {{
            method: 'POST',
            headers: {{
                'Content-Type': 'application/json',
                'X-Rusti-Token': TOKEN
            }},
            body: JSON.stringify(body || {{}})
        }});
        const data = await res.json();
        if (!res.ok || data.ok === false) {{
            throw new Error(data.error || ('Error API Rusti: ' + res.status));
        }}
        return data;
    }}
    window.rustiDesktop = {{
        isDesktop: true,
        runtime: 'rust-native',
        isElectron: false,
        pickFolder: async function(title) {{
            const data = await callApi('pick-folder', {{ title: title || '' }});
            return data.folderPath || null;
        }},
        saveProjectFolder: async function(folderPath, payload) {{
            return await callApi('save-project-folder', {{ folderPath: folderPath, payload: payload }});
        }},
        loadProjectFolder: async function(folderPath) {{
            return await callApi('load-project-folder', {{ folderPath: folderPath }});
        }},
        launchRustPlayer: async function(folderPath, payload) {{
            return await callApi('launch-rust-player', {{ folderPath: folderPath || '', payload: payload || null }});
        }},
        searchProject: async function(folderPath, query) {{
            return await callApi('search-project', {{ folderPath: folderPath, query: query || '' }});
        }},
        validateProject: async function(folderPath) {{
            return await callApi('validate-project', {{ folderPath: folderPath }});
        }},
        getInitialProject: async function() {{
            const data = await callApi('initial-project', {{}});
            return data.folderPath || null;
        }},
        getProjectSignature: async function(folderPath) {{
            const data = await callApi('project-signature', {{ folderPath: folderPath }});
            return data.signature || '';
        }}
    }};
}})();"#,
        token_json = serde_json::to_string(token).unwrap_or_else(|_| "\"\"".to_string())
    )
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let log_path = r"F:\Tools\tmp\rusti-desktop.log";
        let line = format!("[PANIC] {}\n", info);
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
    }));

    let (build_dir, initial_project, windowed) = parse_args();
    if !build_dir.is_dir() {
        eprintln!(
            "[Rusti Desktop] No existe la carpeta de build: {}",
            build_dir.display()
        );
        std::process::exit(1);
    }

    let data_dir = PathBuf::from(r"F:\Tools\rusti-webview2-data");
    let _ = fs::create_dir_all(&data_dir);

    let token = generate_token();
    let server_handle = match server::start_server(build_dir, token.clone(), initial_project) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("[Rusti Desktop] {}", e);
            std::process::exit(1);
        }
    };
    let player_child = server_handle.player_child.clone();
    let start_url = format!("http://127.0.0.1:{}/editor.html", server_handle.port);

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Rusti - Editor")
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .with_min_inner_size(LogicalSize::new(960.0, 600.0))
        .with_maximized(!windowed)
        .build(&event_loop)
        .expect("No se pudo crear la ventana nativa de Rusti");

    let mut web_context = WebContext::new(Some(data_dir));
    let _webview = WebViewBuilder::with_web_context(&mut web_context)
        .with_url(&start_url)
        .with_initialization_script(&bridge_script(&token))
        .with_devtools(cfg!(debug_assertions))
        .build(&window)
        .expect("No se pudo inicializar WebView2 (asegúrate de tener WebView2Loader.dll junto al ejecutable)");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                server::kill_player_child(&player_child);
                *control_flow = ControlFlow::Exit;
            }
            Event::LoopDestroyed => {
                server::kill_player_child(&player_child);
            }
            _ => {}
        }
    });
}

