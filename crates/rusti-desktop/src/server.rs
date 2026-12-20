use crate::fs_project;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::thread;

const MAX_BODY_BYTES: usize = 128 * 1024 * 1024;

pub struct ServerHandle {
    pub port: u16,
    pub player_child: Arc<Mutex<Option<Child>>>,
}

pub fn kill_player_child(player_child: &Arc<Mutex<Option<Child>>>) {
    if let Ok(mut guard) = player_child.lock() {
        if let Some(mut child) = guard.take() {
            let pid = child.id();
            #[cfg(windows)]
            {
                let _ = Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .output();
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub fn start_server(
    build_dir: PathBuf,
    token: String,
    initial_project: Option<PathBuf>,
) -> Result<ServerHandle, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("No se pudo abrir servidor HTTP local: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Error leyendo puerto local: {}", e))?
        .port();
    let player_child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    let child_clone = Arc::clone(&player_child);
    let init_proj = Arc::new(initial_project);

    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let bdir = build_dir.clone();
            let tok = token.clone();
            let pchild = Arc::clone(&child_clone);
            let iproj = Arc::clone(&init_proj);
            thread::spawn(move || {
                let _ = handle_connection(stream, &bdir, &tok, &pchild, &iproj);
            });
        }
    });

    Ok(ServerHandle { port, player_child })
}

fn mime_for_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status,
        content_type,
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn write_json(stream: &mut TcpStream, status: &str, value: &Value) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    write_response(stream, status, "application/json; charset=utf-8", &bytes)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn handle_connection(
    mut stream: TcpStream,
    build_dir: &Path,
    token: &str,
    player_child: &Arc<Mutex<Option<Child>>>,
    initial_project: &Arc<Option<PathBuf>>,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = req_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        return write_response(&mut stream, "400 Bad Request", "text/plain", b"Bad Request");
    }
    let method = parts[0];
    let raw_target = parts[1];
    let path_only = raw_target.split('?').next().unwrap_or("/");
    let decoded_path = percent_decode(path_only);

    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }

    if decoded_path.starts_with("/__rusti_api/") {
        let got_token = headers
            .get("x-rusti-token")
            .map(|s| s.as_str())
            .unwrap_or("");
        if got_token != token {
            return write_json(
                &mut stream,
                "403 Forbidden",
                &json!({ "ok": false, "error": "Token inválido" }),
            );
        }

        let content_len = headers
            .get("content-length")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        if content_len > MAX_BODY_BYTES {
            return write_json(
                &mut stream,
                "413 Payload Too Large",
                &json!({ "ok": false, "error": "Payload demasiado grande" }),
            );
        }

        let mut body = vec![0u8; content_len];
        if content_len > 0 {
            reader.read_exact(&mut body)?;
        }

        return handle_api(&mut stream, method, &decoded_path, &body, player_child, initial_project);
    }

    // Serve static build files safely
    let rel = decoded_path.trim_start_matches('/');
    let rel = if rel.is_empty() { "editor.html" } else { rel };
    let candidate = build_dir.join(rel);

    let Ok(canon_root) = fs::canonicalize(build_dir) else {
        return write_response(&mut stream, "500 Internal Server Error", "text/plain", b"Build dir missing");
    };
    let resolved = if candidate.is_file() {
        candidate
    } else if build_dir.join("editor.html").is_file() {
        build_dir.join("editor.html")
    } else {
        build_dir.join("index.html")
    };

    let Ok(canon_file) = fs::canonicalize(&resolved) else {
        return write_response(&mut stream, "404 Not Found", "text/plain", b"Not Found");
    };
    if !canon_file.starts_with(&canon_root) {
        return write_response(&mut stream, "403 Forbidden", "text/plain", b"Forbidden");
    }

    match fs::read(&canon_file) {
        Ok(data) => write_response(&mut stream, "200 OK", mime_for_path(&canon_file), &data),
        Err(_) => write_response(&mut stream, "404 Not Found", "text/plain", b"Not Found"),
    }
}

fn find_rusti_player_exe() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from(r"F:\Rusti-target\release\rusti-player.exe"),
        PathBuf::from(r"F:\Rusti-target\debug\rusti-player.exe"),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    None
}

fn handle_api(
    stream: &mut TcpStream,
    _method: &str,
    path: &str,
    body: &[u8],
    player_child: &Arc<Mutex<Option<Child>>>,
    initial_project: &Arc<Option<PathBuf>>,
) -> std::io::Result<()> {
    let req: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(e) => {
                return write_json(
                    stream,
                    "400 Bad Request",
                    &json!({ "ok": false, "error": format!("JSON inválido: {}", e) }),
                );
            }
        }
    };

    let result: Result<Value, String> = match path {
        "/__rusti_api/info" => Ok(json!({
            "ok": true,
            "runtime": "rust-native",
            "webview": "WebView2",
            "electron": false
        })),
        "/__rusti_api/initial-project" => Ok(json!({
            "ok": true,
            "folderPath": initial_project.as_ref().as_ref().map(|p| p.to_string_lossy().to_string())
        })),
        "/__rusti_api/project-signature" => {
            let folder = req
                .get("folderPath")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Falta folderPath".to_string());
            folder
                .and_then(|f| fs_project::project_folder_signature(Path::new(f)))
                .map(|sig| json!({ "ok": true, "signature": sig }))
        }
        "/__rusti_api/pick-folder" => {
            let title = req
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Seleccionar carpeta de proyecto Rusti");
            let picked = rfd::FileDialog::new().set_title(title).pick_folder();
            Ok(json!({
                "ok": true,
                "folderPath": picked.map(|p| p.to_string_lossy().to_string())
            }))
        }
        "/__rusti_api/save-project-folder" => {
            let folder = req
                .get("folderPath")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Falta folderPath".to_string());
            let payload = req
                .get("payload")
                .ok_or_else(|| "Falta payload".to_string());
            match (folder, payload) {
                (Ok(f), Ok(p)) => fs_project::write_rusti_project_folder(Path::new(f), p),
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "/__rusti_api/load-project-folder" => {
            let folder = req
                .get("folderPath")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Falta folderPath".to_string());
            folder.and_then(|f| fs_project::load_rusti_project_folder(Path::new(f)))
        }
        "/__rusti_api/search-project" => {
            let folder = req
                .get("folderPath")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Falta folderPath".to_string());
            let query = req.get("query").and_then(|v| v.as_str()).unwrap_or("");
            folder.and_then(|f| fs_project::search_project_folder(Path::new(f), query))
        }
        "/__rusti_api/validate-project" => {
            let folder = req
                .get("folderPath")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Falta folderPath".to_string());
            folder.and_then(|f| fs_project::validate_project_folder(Path::new(f)))
        }
        "/__rusti_api/launch-rust-player" => (|| {
            let target_folder = req
                .get("folderPath")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"F:\Tools\tmp\rusti-live-play"));

            if let Some(payload) = req.get("payload") {
                if payload.is_object() {
                    fs_project::write_rusti_project_folder(&target_folder, payload)?;
                }
            } else if !target_folder.join("project.rusti.json").is_file() {
                return Err("No hay proyecto guardado ni payload para ejecutar en Rust.".to_string());
            }

            let exe_path = find_rusti_player_exe().ok_or_else(|| {
                "No se encontró rusti-player.exe. Compílalo con: cargo build -p rusti-player"
                    .to_string()
            })?;

            kill_player_child(player_child);
            let child = Command::new(&exe_path)
                .arg(&target_folder)
                .spawn()
                .map_err(|e| format!("No se pudo abrir rusti-player.exe: {}", e))?;
            let pid = child.id();
            if let Ok(mut guard) = player_child.lock() {
                *guard = Some(child);
            }

            Ok(json!({
                "ok": true,
                "pid": pid,
                "folderPath": target_folder.to_string_lossy(),
                "exePath": exe_path.to_string_lossy()
            }))
        })(),
        _ => Err(format!("Endpoint desconocido: {}", path)),
    };

    match result {
        Ok(val) => write_json(stream, "200 OK", &val),
        Err(msg) => write_json(
            stream,
            "500 Internal Server Error",
            &json!({ "ok": false, "error": msg }),
        ),
    }
}

