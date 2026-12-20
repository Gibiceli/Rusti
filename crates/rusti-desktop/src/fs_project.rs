use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const B64_CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_CHARS[((n >> 18) & 63) as usize] as char);
        out.push(B64_CHARS[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64_CHARS[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_CHARS[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut vals = Vec::with_capacity(input.len());
    for &b in input.as_bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return Err(format!("Carácter base64 inválido: {}", b as char)),
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        if chunk.len() >= 2 {
            out.push((chunk[0] << 2) | (chunk[1] >> 4));
        }
        if chunk.len() >= 3 {
            out.push((chunk[1] << 4) | (chunk[2] >> 2));
        }
        if chunk.len() >= 4 {
            out.push((chunk[2] << 6) | chunk[3]);
        }
    }
    Ok(out)
}

/// Pure-Rust RFC 1321 MD5 digest (hex lowercase) so Scratch/PenguinMod assetId matches 100%.
pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            let off = i * 4;
            *word = u32::from_le_bytes([chunk[off], chunk[off + 1], chunk[off + 2], chunk[off + 3]]);
        }

        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut digest = [0u8; 16];
    digest[0..4].copy_from_slice(&a0.to_le_bytes());
    digest[4..8].copy_from_slice(&b0.to_le_bytes());
    digest[8..12].copy_from_slice(&c0.to_le_bytes());
    digest[12..16].copy_from_slice(&d0.to_le_bytes());
    let mut hex = String::with_capacity(32);
    for b in digest {
        hex.push_str(&format!("{:02x}", b));
    }
    hex
}

fn is_windows_reserved(name: &str) -> bool {
    let lower = name.to_lowercase();
    matches!(lower.as_str(), "con" | "prn" | "aux" | "nul")
        || (lower.len() == 4
            && (lower.starts_with("com") || lower.starts_with("lpt"))
            && lower.as_bytes()[3].is_ascii_digit()
            && lower.as_bytes()[3] != b'0')
}

pub fn sanitize_name(raw: &str, fallback: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            || (ch as u32) < 0x20
        {
            cleaned.push('_');
        } else {
            cleaned.push(ch);
        }
    }
    let trimmed = cleaned.trim().trim_end_matches(|c| c == '.' || c == ' ');
    if trimmed.is_empty() {
        return fallback.to_string();
    }
    let res = if is_windows_reserved(trimmed) {
        format!("{}_", trimmed)
    } else {
        trimmed.to_string()
    };
    res.chars().take(80).collect()
}

fn dedupe_name(base: &str, used: &mut HashSet<String>) -> String {
    let mut candidate = base.to_string();
    let mut i = 2usize;
    while used.contains(&candidate.to_lowercase()) {
        candidate = format!("{}_{}", base, i);
        i += 1;
    }
    used.insert(candidate.to_lowercase());
    candidate
}

fn iso_timestamp_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("unix:{}", secs)
}

pub fn write_rusti_project_folder(folder_path: &Path, payload: &Value) -> Result<Value, String> {
    let objects = payload
        .get("objects")
        .and_then(|v| v.as_array())
        .ok_or("Datos inválidos: falta array 'objects'.")?;

    let objects_root = folder_path.join("objects");
    let tilemaps_root = folder_path.join("tilemaps");
    fs::create_dir_all(&objects_root)
        .map_err(|e| format!("No se pudo crear objects/: {}", e))?;
    fs::create_dir_all(&tilemaps_root)
        .map_err(|e| format!("No se pudo crear tilemaps/: {}", e))?;

    let mut used_folders = HashSet::new();
    let mut objects_order = Vec::new();

    for obj in objects {
        let name = obj.get("name").and_then(|v| v.as_str()).unwrap_or("Sprite");
        let is_stage = obj.get("isStage").and_then(|v| v.as_bool()).unwrap_or(false);
        let fallback = if is_stage { "Stage" } else { "Sprite" };
        let base_folder = sanitize_name(name, fallback);
        let folder_name = dedupe_name(&base_folder, &mut used_folders);
        objects_order.push(folder_name.clone());

        let obj_dir = objects_root.join(&folder_name);
        let costumes_dir = obj_dir.join("costumes");
        let sounds_dir = obj_dir.join("sounds");
        fs::create_dir_all(&costumes_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&sounds_dir).map_err(|e| e.to_string())?;

        let mut used_costume_files = HashSet::new();
        let mut saved_costumes = Vec::new();
        if let Some(costumes) = obj.get("costumes").and_then(|v| v.as_array()) {
            for c in costumes {
                let ext = sanitize_name(
                    c.get("dataFormat").and_then(|v| v.as_str()).unwrap_or("svg"),
                    "svg",
                )
                .to_lowercase();
                let c_name = c.get("name").and_then(|v| v.as_str()).unwrap_or("costume");
                let c_base = sanitize_name(c_name, "costume");
                let c_file_base = dedupe_name(&c_base, &mut used_costume_files);
                let filename = format!("{}.{}", c_file_base, ext);
                let rel_file = format!("costumes/{}", filename);

                if let Some(b64) = c.get("dataBase64").and_then(|v| v.as_str()) {
                    if !b64.is_empty() {
                        let bytes = base64_decode(b64)?;
                        fs::write(costumes_dir.join(&filename), bytes)
                            .map_err(|e| e.to_string())?;
                    }
                }

                let mut entry = json!({
                    "name": c_name,
                    "dataFormat": ext,
                    "file": rel_file,
                    "rotationCenterX": c.get("rotationCenterX").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    "rotationCenterY": c.get("rotationCenterY").and_then(|v| v.as_f64()).unwrap_or(0.0)
                });
                if let Some(res) = c.get("bitmapResolution").and_then(|v| v.as_f64()) {
                    entry["bitmapResolution"] = json!(res);
                }
                saved_costumes.push(entry);
            }
        }

        let mut used_sound_files = HashSet::new();
        let mut saved_sounds = Vec::new();
        if let Some(sounds) = obj.get("sounds").and_then(|v| v.as_array()) {
            for s in sounds {
                let ext = sanitize_name(
                    s.get("dataFormat").and_then(|v| v.as_str()).unwrap_or("wav"),
                    "wav",
                )
                .to_lowercase();
                let s_name = s.get("name").and_then(|v| v.as_str()).unwrap_or("sound");
                let s_base = sanitize_name(s_name, "sound");
                let s_file_base = dedupe_name(&s_base, &mut used_sound_files);
                let filename = format!("{}.{}", s_file_base, ext);
                let rel_file = format!("sounds/{}", filename);

                if let Some(b64) = s.get("dataBase64").and_then(|v| v.as_str()) {
                    if !b64.is_empty() {
                        let bytes = base64_decode(b64)?;
                        fs::write(sounds_dir.join(&filename), bytes)
                            .map_err(|e| e.to_string())?;
                    }
                }

                let mut entry = json!({
                    "name": s_name,
                    "dataFormat": ext,
                    "file": rel_file
                });
                if let Some(rate) = s.get("rate").and_then(|v| v.as_f64()) {
                    entry["rate"] = json!(rate);
                }
                if let Some(sc) = s.get("sampleCount").and_then(|v| v.as_f64()) {
                    entry["sampleCount"] = json!(sc);
                }
                saved_sounds.push(entry);
            }
        }

        let mut obj_map = obj
            .get("props")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        obj_map.insert("name".to_string(), json!(name));
        obj_map.insert("isStage".to_string(), json!(is_stage));
        obj_map.insert(
            "folder".to_string(),
            json!(obj.get("folder").and_then(|v| v.as_str()).unwrap_or("")),
        );
        obj_map.insert(
            "tags".to_string(),
            obj.get("tags").cloned().unwrap_or_else(|| json!([])),
        );
        obj_map.insert(
            "hitbox".to_string(),
            obj.get("hitbox").cloned().unwrap_or_else(|| {
                json!({
                    "shape": "none",
                    "width": 64,
                    "height": 64,
                    "radius": 32,
                    "offsetX": 0,
                    "offsetY": 0,
                    "isTrigger": false,
                    "debugVisible": false
                })
            }),
        );
        obj_map.insert("costumes".to_string(), Value::Array(saved_costumes));
        obj_map.insert("sounds".to_string(), Value::Array(saved_sounds));

        let obj_text = serde_json::to_string_pretty(&Value::Object(obj_map))
            .map_err(|e| e.to_string())?;
        fs::write(obj_dir.join("object.json"), obj_text).map_err(|e| e.to_string())?;

        let blocks = obj.get("blocks").cloned().unwrap_or_else(|| json!({}));
        let blocks_text = serde_json::to_string_pretty(&blocks).map_err(|e| e.to_string())?;
        fs::write(obj_dir.join("blocks.json"), blocks_text).map_err(|e| e.to_string())?;
    }

    // Remove orphaned object folders no longer in project
    let valid_lower: HashSet<String> = objects_order.iter().map(|n| n.to_lowercase()).collect();
    if let Ok(entries) = fs::read_dir(&objects_root) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                let fname = entry.file_name().to_string_lossy().to_string();
                if !valid_lower.contains(&fname.to_lowercase()) {
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
        }
    }

    // Save optional tilemaps if supplied
    if let Some(tilemaps) = payload.get("tilemaps").and_then(|v| v.as_array()) {
        for tm in tilemaps {
            if !tm.is_object() {
                continue;
            }
            let tm_name = tm.get("name").and_then(|v| v.as_str()).unwrap_or("mapa_1");
            let safe_tm = sanitize_name(tm_name, "mapa_1");
            let text = serde_json::to_string_pretty(tm).map_err(|e| e.to_string())?;
            fs::write(tilemaps_root.join(format!("{}.tilemap.json", safe_tm)), text)
                .map_err(|e| e.to_string())?;
        }
    }

    let mut manifest = payload
        .get("manifest")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    manifest.insert("format".to_string(), json!("rusti-project"));
    manifest.insert("formatVersion".to_string(), json!(1));
    manifest.insert("objectsOrder".to_string(), json!(objects_order));
    manifest.insert("savedAt".to_string(), json!(iso_timestamp_now()));

    let manifest_text =
        serde_json::to_string_pretty(&Value::Object(manifest)).map_err(|e| e.to_string())?;
    fs::write(folder_path.join("project.rusti.json"), manifest_text)
        .map_err(|e| e.to_string())?;

    Ok(json!({
        "ok": true,
        "folderPath": folder_path.to_string_lossy(),
        "objectCount": objects_order.len()
    }))
}

pub fn load_rusti_project_folder(folder_path: &Path) -> Result<Value, String> {
    let manifest_path = folder_path.join("project.rusti.json");
    if !manifest_path.is_file() {
        return Err("La carpeta seleccionada no contiene project.rusti.json.".to_string());
    }
    let manifest_raw = fs::read_to_string(&manifest_path).map_err(|e| e.to_string())?;
    let manifest: Value = serde_json::from_str(&manifest_raw).map_err(|e| e.to_string())?;
    let objects_root = folder_path.join("objects");

    let mut folder_names: Vec<String> = manifest
        .get("objectsOrder")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    if folder_names.is_empty() && objects_root.is_dir() {
        if let Ok(entries) = fs::read_dir(&objects_root) {
            for e in entries.flatten() {
                if e.path().is_dir() {
                    folder_names.push(e.file_name().to_string_lossy().to_string());
                }
            }
        }
    }

    let mut targets = Vec::new();
    let mut assets_map: Map<String, Value> = Map::new();
    let mut hitboxes_by_name: Map<String, Value> = Map::new();
    let mut folders_by_name: Map<String, Value> = Map::new();

    for folder_name in folder_names {
        let obj_dir = objects_root.join(&folder_name);
        let obj_path = obj_dir.join("object.json");
        if !obj_path.is_file() {
            continue;
        }
        let obj_raw = fs::read_to_string(&obj_path).map_err(|e| e.to_string())?;
        let obj_data: Value = serde_json::from_str(&obj_raw).map_err(|e| e.to_string())?;

        let blocks_path = obj_dir.join("blocks.json");
        let blocks_data: Value = if blocks_path.is_file() {
            let b_raw = fs::read_to_string(&blocks_path).map_err(|e| e.to_string())?;
            serde_json::from_str(&b_raw).unwrap_or_else(|_| json!({}))
        } else {
            json!({})
        };

        let obj_name = obj_data
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(&folder_name)
            .to_string();
        if let Some(hb) = obj_data.get("hitbox") {
            hitboxes_by_name.insert(obj_name.clone(), hb.clone());
        }
        if let Some(folder) = obj_data.get("folder").and_then(|v| v.as_str()) {
            if !folder.is_empty() {
                folders_by_name.insert(obj_name.clone(), json!(folder));
            }
        }

        let mut costumes = Vec::new();
        if let Some(arr) = obj_data.get("costumes").and_then(|v| v.as_array()) {
            for c in arr {
                let rel = c.get("file").and_then(|v| v.as_str()).unwrap_or("");
                let full_file = obj_dir.join(rel);
                if !full_file.is_file() {
                    continue;
                }
                let buf = fs::read(&full_file).map_err(|e| e.to_string())?;
                let md5 = md5_hex(&buf);
                let ext = c
                    .get("dataFormat")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_else(|| {
                        PathBuf::from(rel)
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("svg")
                            .to_lowercase()
                    });
                let md5ext = format!("{}.{}", md5, ext);
                if !assets_map.contains_key(&md5ext) {
                    assets_map.insert(md5ext.clone(), json!(base64_encode(&buf)));
                }
                let mut entry = json!({
                    "assetId": md5,
                    "name": c.get("name").and_then(|v| v.as_str()).unwrap_or("costume"),
                    "md5ext": md5ext,
                    "dataFormat": ext,
                    "rotationCenterX": c.get("rotationCenterX").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    "rotationCenterY": c.get("rotationCenterY").and_then(|v| v.as_f64()).unwrap_or(0.0)
                });
                if let Some(res) = c.get("bitmapResolution").and_then(|v| v.as_f64()) {
                    entry["bitmapResolution"] = json!(res);
                }
                costumes.push(entry);
            }
        }

        let mut sounds = Vec::new();
        if let Some(arr) = obj_data.get("sounds").and_then(|v| v.as_array()) {
            for s in arr {
                let rel = s.get("file").and_then(|v| v.as_str()).unwrap_or("");
                let full_file = obj_dir.join(rel);
                if !full_file.is_file() {
                    continue;
                }
                let buf = fs::read(&full_file).map_err(|e| e.to_string())?;
                let md5 = md5_hex(&buf);
                let ext = s
                    .get("dataFormat")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_else(|| "wav".to_string());
                let md5ext = format!("{}.{}", md5, ext);
                if !assets_map.contains_key(&md5ext) {
                    assets_map.insert(md5ext.clone(), json!(base64_encode(&buf)));
                }
                let mut entry = json!({
                    "assetId": md5,
                    "name": s.get("name").and_then(|v| v.as_str()).unwrap_or("sound"),
                    "format": "",
                    "dataFormat": ext,
                    "md5ext": md5ext
                });
                if let Some(rate) = s.get("rate").and_then(|v| v.as_f64()) {
                    entry["rate"] = json!(rate);
                }
                if let Some(sc) = s.get("sampleCount").and_then(|v| v.as_f64()) {
                    entry["sampleCount"] = json!(sc);
                }
                sounds.push(entry);
            }
        }

        let mut target = obj_data.as_object().cloned().unwrap_or_default();
        target.remove("hitbox");
        target.remove("folder");
        target.remove("tags");
        target.insert("blocks".to_string(), blocks_data);
        target.insert("costumes".to_string(), Value::Array(costumes));
        target.insert("sounds".to_string(), Value::Array(sounds));
        target.entry("variables").or_insert_with(|| json!({}));
        target.entry("lists").or_insert_with(|| json!({}));
        target.entry("broadcasts").or_insert_with(|| json!({}));
        target.entry("currentCostume").or_insert_with(|| json!(0));
        target.entry("volume").or_insert_with(|| json!(100));

        targets.push(Value::Object(target));
    }

    let project_json = json!({
        "targets": targets,
        "monitors": manifest.get("monitors").cloned().unwrap_or_else(|| json!([])),
        "extensions": manifest.get("extensions").cloned().unwrap_or_else(|| json!([])),
        "meta": manifest.get("meta").cloned().unwrap_or_else(|| json!({
            "semver": "3.0.0",
            "vm": "0.2.0",
            "agent": "Rusti"
        }))
    });

    let assets: Vec<Value> = assets_map
        .into_iter()
        .map(|(filename, data_b64)| json!({ "filename": filename, "dataBase64": data_b64 }))
        .collect();

    let mut tilemaps = Vec::new();
    let tilemaps_root = folder_path.join("tilemaps");
    if tilemaps_root.is_dir() {
        if let Ok(entries) = fs::read_dir(&tilemaps_root) {
            for e in entries.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_lowercase();
                if p.is_file() && name.ends_with(".tilemap.json") {
                    if let Ok(raw) = fs::read_to_string(&p) {
                        if let Ok(tm) = serde_json::from_str::<Value>(&raw) {
                            tilemaps.push(tm);
                        }
                    }
                }
            }
        }
    }

    let settings = manifest
        .get("settings")
        .cloned()
        .unwrap_or_else(|| json!({ "fpsMode": "delta_time", "targetFps": 60 }));

    Ok(json!({
        "ok": true,
        "folderPath": folder_path.to_string_lossy(),
        "manifest": manifest,
        "projectJson": project_json,
        "assets": assets,
        "tilemaps": tilemaps,
        "rustiMeta": {
            "hitboxesByName": hitboxes_by_name,
            "foldersByName": folders_by_name,
            "settings": settings
        }
    }))
}

pub fn search_project_folder(folder_path: &Path, query: &str) -> Result<Value, String> {
    let q = query.trim().to_lowercase();
    let objects_root = folder_path.join("objects");
    let mut hits = Vec::new();
    if objects_root.is_dir() {
        if let Ok(entries) = fs::read_dir(&objects_root) {
            for e in entries.flatten() {
                let dir = e.path();
                let obj_path = dir.join("object.json");
                if !obj_path.is_file() {
                    continue;
                }
                let raw = fs::read_to_string(&obj_path).unwrap_or_default();
                let obj: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
                let name = obj
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Sprite")
                    .to_string();
                if q.is_empty() || name.to_lowercase().contains(&q) {
                    hits.push(json!({
                        "kind": "object",
                        "object": name,
                        "detail": obj.get("folder").and_then(|v| v.as_str()).unwrap_or("")
                    }));
                }
                let blocks_path = dir.join("blocks.json");
                if !q.is_empty() && blocks_path.is_file() {
                    let b_raw = fs::read_to_string(&blocks_path).unwrap_or_default();
                    if let Ok(b_val) = serde_json::from_str::<Value>(&b_raw) {
                        if let Some(map) = b_val.as_object() {
                            for (bid, blk) in map {
                                let text = blk.to_string().to_lowercase();
                                if text.contains(&q) {
                                    hits.push(json!({
                                        "kind": "block",
                                        "object": name,
                                        "blockId": bid,
                                        "opcode": blk.get("opcode").and_then(|v| v.as_str()).unwrap_or("")
                                    }));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(json!({ "ok": true, "count": hits.len(), "hits": hits }))
}

pub fn validate_project_folder(folder_path: &Path) -> Result<Value, String> {
    let mut issues = Vec::new();
    let manifest_path = folder_path.join("project.rusti.json");
    if !manifest_path.is_file() {
        return Err("Falta project.rusti.json.".to_string());
    }
    let objects_root = folder_path.join("objects");
    if objects_root.is_dir() {
        if let Ok(entries) = fs::read_dir(&objects_root) {
            for e in entries.flatten() {
                let dir = e.path();
                if !dir.is_dir() {
                    continue;
                }
                let fname = e.file_name().to_string_lossy().to_string();
                let obj_path = dir.join("object.json");
                if !obj_path.is_file() {
                    issues.push(json!({ "severity": "error", "code": "MISSING_OBJECT_JSON", "object": fname }));
                    continue;
                }
                let Ok(raw) = fs::read_to_string(&obj_path) else {
                    issues.push(json!({ "severity": "error", "code": "READ_ERROR", "object": fname }));
                    continue;
                };
                let Ok(obj) = serde_json::from_str::<Value>(&raw) else {
                    issues.push(json!({ "severity": "error", "code": "INVALID_JSON", "object": fname }));
                    continue;
                };
                if let Some(shape) = obj
                    .get("hitbox")
                    .and_then(|h| h.get("shape"))
                    .and_then(|s| s.as_str())
                {
                    if shape == "pixel_perfect" {
                        issues.push(json!({
                            "severity": "warning",
                            "code": "PIXEL_PERFECT_PERF",
                            "object": fname,
                            "message": "pixel_perfect puede afectar rendimiento."
                        }));
                    }
                }
            }
        }
    }
    let valid = issues
        .iter()
        .all(|i| i.get("severity").and_then(|s| s.as_str()) != Some("error"));
    Ok(json!({ "ok": true, "valid": valid, "issue_count": issues.len(), "issues": issues }))
}

pub fn project_folder_signature(folder_path: &Path) -> Result<String, String> {
    if !folder_path.is_dir() {
        return Err("La carpeta del proyecto no existe.".to_string());
    }
    let mut entries: Vec<String> = Vec::new();
    let mut add_file = |p: &Path, label: &str| {
        if let Ok(meta) = fs::metadata(p) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            entries.push(format!("{}:{}:{}", label, meta.len(), mtime));
        }
    };

    add_file(&folder_path.join("project.rusti.json"), "project.rusti.json");

    let objects_root = folder_path.join("objects");
    if objects_root.is_dir() {
        if let Ok(dir_entries) = fs::read_dir(&objects_root) {
            let mut names: Vec<PathBuf> = dir_entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            names.sort();
            for dir in names {
                let dname = dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("obj");
                add_file(&dir.join("object.json"), &format!("{}/object.json", dname));
                add_file(&dir.join("blocks.json"), &format!("{}/blocks.json", dname));
            }
        }
    }

    Ok(md5_hex(entries.join("|").as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_rfc1321_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(md5_hex(b"message digest"), "f96b697d7cb7938d525a2f31aaf161d0");
    }

    #[test]
    fn base64_round_trip() {
        for sample in [&b""[..], b"a", b"ab", b"abc", b"Rusti Engine 2D GPU!"] {
            let enc = base64_encode(sample);
            let dec = base64_decode(&enc).unwrap();
            assert_eq!(dec, sample);
        }
    }

    #[test]
    fn write_load_search_validate_folder_round_trip() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("rusti_desktop_fs_test_{}", stamp));
        let svg_bytes = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
        let payload = json!({
            "manifest": { "name": "TestNative" },
            "objects": [
                {
                    "name": "Dango",
                    "isStage": false,
                    "folder": "Jugador",
                    "hitbox": { "shape": "circle", "radius": 24, "debugVisible": true },
                    "props": { "x": 12, "y": -5, "size": 100, "direction": 90, "visible": true },
                    "costumes": [
                        {
                            "name": "dango",
                            "dataFormat": "svg",
                            "rotationCenterX": 44,
                            "rotationCenterY": 44,
                            "dataBase64": base64_encode(svg_bytes)
                        }
                    ],
                    "sounds": [],
                    "blocks": {
                        "h1": { "opcode": "event_whenflagclicked", "next": "m1", "topLevel": true },
                        "m1": { "opcode": "rustiTime_moveWithDt", "parent": "h1" }
                    }
                }
            ],
            "tilemaps": []
        });

        let saved = write_rusti_project_folder(&tmp, &payload).unwrap();
        assert_eq!(saved["ok"], true);
        assert_eq!(saved["objectCount"], 1);

        let loaded = load_rusti_project_folder(&tmp).unwrap();
        assert_eq!(loaded["ok"], true);
        assert_eq!(loaded["assets"].as_array().unwrap().len(), 1);
        let expected_md5 = md5_hex(svg_bytes);
        assert_eq!(
            loaded["projectJson"]["targets"][0]["costumes"][0]["assetId"],
            expected_md5
        );

        let hits = search_project_folder(&tmp, "moveWithDt").unwrap();
        assert_eq!(hits["count"], 1);

        let val = validate_project_folder(&tmp).unwrap();
        assert_eq!(val["valid"], true);

        let _ = fs::remove_dir_all(&tmp);
    }
}

