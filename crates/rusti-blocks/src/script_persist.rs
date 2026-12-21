use crate::catalog::BlockCatalog;
use egui::{Pos2, Vec2};
use rusti_player::project::BlockDef;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub const DEFAULT_PAN: Vec2 = Vec2::new(32.0, 28.0);
pub const DEFAULT_ZOOM: f32 = 1.0;

/// Mapa de cámara `(pan, zoom)` por clave `"objeto/script"`.
pub type ScriptCameraMap = HashMap<String, (Vec2, f32)>;

/// Guarda el `(pan, zoom)` actual para `key` en `store`.
pub fn save_script_camera(store: &mut ScriptCameraMap, key: &str, pan: Vec2, zoom: f32) {
    if key.is_empty() || !pan.x.is_finite() || !pan.y.is_finite() || !zoom.is_finite() {
        return;
    }
    store.insert(key.to_string(), (pan, zoom));
}

/// Recupera `(pan, zoom)` para `key` (o valores por defecto si nunca se visitó).
pub fn load_script_camera(store: &ScriptCameraMap, key: &str) -> (Vec2, f32) {
    store.get(key).copied().unwrap_or((DEFAULT_PAN, DEFAULT_ZOOM))
}

/// Extrae las coordenadas `(x, y)` válidas y finitas de un JSON de script (`blocks.json`).
pub fn parse_positions_from_json(val: &Value) -> HashMap<String, Pos2> {
    let mut out = HashMap::new();
    let Some(obj) = val.as_object() else { return out };
    for (id, bval) in obj {
        let Some(bobj) = bval.as_object() else { continue };
        let x = bobj.get("x").and_then(Value::as_f64).map(|v| v as f32);
        let y = bobj.get("y").and_then(Value::as_f64).map(|v| v as f32);
        if let (Some(x), Some(y)) = (x, y) {
            if x.is_finite() && y.is_finite() {
                out.insert(id.clone(), Pos2::new(x, y));
            }
        }
    }
    out
}

/// Elimina coordenadas no finitas (`NaN`/`inf`) de un mapa de posiciones.
pub fn sanitize_positions(positions: &mut HashMap<String, Pos2>) {
    positions.retain(|_, p| p.x.is_finite() && p.y.is_finite());
}

/// Escribe `(x, y)` de todos los bloques raíz en el mapa JSON de salida.
/// Elimina `x`/`y` de bloques anidados para evitar coordenadas obsoletas.
pub fn write_positions_to_json(
    out: &mut Map<String, Value>,
    blocks: &HashMap<String, BlockDef>,
    positions: &HashMap<String, Pos2>,
) {
    for (id, val) in out.iter_mut() {
        let Some(obj) = val.as_object_mut() else { continue };
        let is_root = blocks.get(id).is_some_and(|b| b.top_level && !b.shadow);
        if is_root {
            if let Some(p) = positions.get(id).filter(|p| p.x.is_finite() && p.y.is_finite()) {
                obj.insert("x".to_string(), json!((p.x * 10.0).round() / 10.0));
                obj.insert("y".to_string(), json!((p.y * 10.0).round() / 10.0));
            }
        } else {
            obj.remove("x");
            obj.remove("y");
        }
    }
}

/// Asigna posición inicial solo a bloques raíz que carezcan de `(x, y)` válido o tengan `NaN`.
/// Nunca modifica la posición de bloques que ya tienen coordenadas guardadas.
pub fn fill_missing_root_positions(
    blocks: &HashMap<String, BlockDef>,
    positions: &mut HashMap<String, Pos2>,
    _catalog: &BlockCatalog,
) -> bool {
    sanitize_positions(positions);
    let mut root_ids: Vec<String> = blocks
        .iter()
        .filter(|(_, b)| b.top_level && !b.shadow)
        .map(|(id, _)| id.clone())
        .collect();
    root_ids.sort();
    let max_x = positions.values().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
    let start_x = if max_x.is_finite() { max_x + 318.0 } else { 0.0 };
    let mut col = 0usize;
    let mut changed = false;
    for id in root_ids {
        if positions.contains_key(&id) {
            continue;
        }
        positions.insert(id, Pos2::new(start_x + (col as f32) * 318.0, 0.0));
        col += 1;
        changed = true;
    }
    changed
}

