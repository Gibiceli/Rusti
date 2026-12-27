mod assets_ops;
mod block_layout;
mod catalog_validate;
mod font_bake;
mod fs_util;
mod legacy;
mod object_ops;
mod rusti_folder;
mod tools_schema;

#[cfg(test)]
mod tests;

use catalog_validate::CatalogIndex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Debug, Serialize)]
struct JsonRpcError {
    code: i32,
    message: String,
}

fn main() {
    let default_project = parse_default_project();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: JsonRpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                let resp = JsonRpcResponse {
                    jsonrpc: "2.0",
                    id: Value::Null,
                    result: None,
                    error: Some(JsonRpcError { code: -32700, message: format!("Parse error: {}", e) }),
                };
                let _ = writeln!(out, "{}", serde_json::to_string(&resp).unwrap_or_default());
                let _ = out.flush();
                continue;
            }
        };
        let Some(id) = req.id else { continue };
        let response = match req.method.as_str() {
            "initialize" => JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "rusti-mcp",
                        "version": rusti_player::RUSTI_VERSION
                    }
                })),
                error: None,
            },
            "ping" => JsonRpcResponse { jsonrpc: "2.0", id, result: Some(json!({})), error: None },
            "tools/list" => JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({ "tools": tools_schema::tool_definitions() })),
                error: None,
            },
            "tools/call" => {
                let name = req.params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = req.params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match handle_tool(name, &args, &default_project) {
                    Ok(payload) => JsonRpcResponse {
                        jsonrpc: "2.0",
                        id,
                        result: Some(json!({
                            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&payload).unwrap_or_default() }],
                            "isError": false
                        })),
                        error: None,
                    },
                    Err(msg) => JsonRpcResponse {
                        jsonrpc: "2.0",
                        id,
                        result: Some(json!({
                            "content": [{ "type": "text", "text": msg }],
                            "isError": true
                        })),
                        error: None,
                    },
                }
            }
            other => JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: None,
                error: Some(JsonRpcError { code: -32601, message: format!("Method not found: {}", other) }),
            },
        };
        let _ = writeln!(out, "{}", serde_json::to_string(&response).unwrap_or_default());
        let _ = out.flush();
    }
}

fn parse_default_project() -> PathBuf {
    let args: Vec<String> = env::args().collect();
    for i in 1..args.len() {
        if args[i] == "--project" {
            if let Some(p) = args.get(i + 1) {
                return PathBuf::from(p);
            }
        }
    }
    if let Ok(env_p) = env::var("RUSTI_PROJECT") {
        return PathBuf::from(env_p);
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn resolve_project_path(args: &Value, default_path: &PathBuf) -> PathBuf {
    args.get("project_path").and_then(Value::as_str).map(PathBuf::from).unwrap_or_else(|| default_path.clone())
}

fn handle_tool(name: &str, args: &Value, default_path: &PathBuf) -> Result<Value, String> {
    if name == "get_blocks_catalog" {
        return Ok(CatalogIndex::global().to_json(
            args.get("category").and_then(Value::as_str),
            args.get("include_hidden").and_then(Value::as_bool).unwrap_or(false),
        ));
    }
    let project_path = resolve_project_path(args, default_path);
    if rusti_folder::is_rusti_folder_project(&project_path) {
        return rusti_folder::handle_folder_tool(name, args, &project_path);
    }
    legacy::handle_legacy_tool(name, args, &project_path)
}
