#![cfg_attr(not(test), allow(dead_code))]
use crate::object_io::find_object_dir;
use rusti_player::animation::AnimationDef;
use rusti_player::nineslice::NineSlice;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

fn read_obj(project_root: &Path, object_name: &str) -> Result<(PathBuf, Value), String> {
    let dir = find_object_dir(&project_root.join("objects"), object_name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", object_name))?;
    let raw = fs::read_to_string(dir.join("object.json"))
        .map_err(|e| format!("Error leyendo object.json: {}", e))?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
    Ok((dir, val))
}

fn write_obj(dir: &Path, val: &Value) -> Result<(), String> {
    let pretty = serde_json::to_string_pretty(val).map_err(|e| e.to_string())?;
    fs::write(dir.join("object.json"), pretty)
        .map_err(|e| format!("Error guardando object.json: {}", e))
}

/// Persists SVG quality mode: `None` removes `svgScale` (`Auto` dynamic), `Some(s)` sets `1|2|4|8`.
pub fn save_costume_svg_scale(
    project_root: &Path,
    object_name: &str,
    index: usize,
    scale: Option<u8>,
) -> Result<Option<u8>, String> {
    let (dir, mut val) = read_obj(project_root, object_name)?;
    let target = val
        .as_object_mut()
        .and_then(|m| m.get_mut("costumes"))
        .and_then(Value::as_array_mut)
        .and_then(|a| a.get_mut(index))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "Índice de disfraz inválido".to_string())?;
    let fmt = target.get("dataFormat").and_then(Value::as_str).unwrap_or("");
    if !fmt.eq_ignore_ascii_case("svg") {
        return Err("svgScale solo aplica a disfraces SVG".to_string());
    }
    let normalized = scale.map(|s| match s {
        1 | 2 | 4 | 8 => s,
        v if v < 2 => 1,
        v if v < 4 => 2,
        v if v < 8 => 4,
        _ => 8,
    });
    match normalized {
        Some(s) => {
            target.remove("svg_scale");
            target.insert("svgScale".to_string(), json!(s));
        }
        None => {
            target.remove("svgScale");
            target.remove("svg_scale");
        }
    }
    write_obj(&dir, &val)?;
    Ok(normalized)
}

/// Persists logical pivot `(ox, oy)` using `rotationCenterX/Y` (multiplied by `bitmapResolution` for bitmaps).
pub fn save_costume_pivot(
    project_root: &Path,
    object_name: &str,
    index: usize,
    ox: f32,
    oy: f32,
) -> Result<(f32, f32), String> {
    let (dir, mut val) = read_obj(project_root, object_name)?;
    let target = val
        .as_object_mut()
        .and_then(|m| m.get_mut("costumes"))
        .and_then(Value::as_array_mut)
        .and_then(|a| a.get_mut(index))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "Índice de disfraz inválido".to_string())?;
    let is_svg = target
        .get("dataFormat")
        .and_then(Value::as_str)
        .is_some_and(|f| f.eq_ignore_ascii_case("svg"));
    let res = if is_svg {
        1.0
    } else {
        target
            .get("bitmapResolution")
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
            .max(0.5) as f32
    };
    let clean_x = if ox.is_finite() { (ox * 2.0).round() * 0.5 } else { 0.0 };
    let clean_y = if oy.is_finite() { (oy * 2.0).round() * 0.5 } else { 0.0 };
    target.insert("rotationCenterX".to_string(), json!(clean_x * res));
    target.insert("rotationCenterY".to_string(), json!(clean_y * res));
    write_obj(&dir, &val)?;
    Ok((clean_x * res, clean_y * res))
}

/// Persists optional `nineSlice: { l, r, t, b }` margins on a costume (`None` removes the key).
pub fn save_costume_nineslice(
    project_root: &Path,
    object_name: &str,
    index: usize,
    slice: Option<NineSlice>,
) -> Result<Option<NineSlice>, String> {
    let (dir, mut val) = read_obj(project_root, object_name)?;
    let target = val
        .as_object_mut()
        .and_then(|m| m.get_mut("costumes"))
        .and_then(Value::as_array_mut)
        .and_then(|a| a.get_mut(index))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "Índice de disfraz inválido".to_string())?;
    let saved = match slice.map(NineSlice::sanitized) {
        Some(ns) => {
            target.insert("nineSlice".to_string(), json!({ "l": ns.l, "r": ns.r, "t": ns.t, "b": ns.b }));
            Some(ns)
        }
        None => {
            target.remove("nineSlice");
            None
        }
    };
    write_obj(&dir, &val)?;
    Ok(saved)
}

/// Persists the complete `animations` array of an object while preserving all other fields.
pub fn save_object_animations(
    project_root: &Path,
    object_name: &str,
    anims: &[AnimationDef],
) -> Result<(), String> {
    let (dir, mut val) = read_obj(project_root, object_name)?;
    let map = val
        .as_object_mut()
        .ok_or_else(|| "object.json debe ser un objeto".to_string())?;
    map.insert(
        "animations".to_string(),
        serde_json::to_value(anims).map_err(|e| e.to_string())?,
    );
    write_obj(&dir, &val)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusti_player::animation::{AnimFrameRef, AnimLoopMode};

    fn make_temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rusti_cp_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cdir = dir.join("objects/Hero/costumes");
        fs::create_dir_all(&cdir).unwrap();
        fs::write(dir.join("project.rusti.json"), r#"{"format":"rusti-project","name":"CP","objectsOrder":["Hero"]}"#).unwrap();
        fs::write(cdir.join("hero.svg"), r##"<svg width="64" height="64" viewBox="0 0 64 64"><rect width="64" height="64" fill="#22c55e"/></svg>"##).unwrap();
        let obj = json!({
            "name": "Hero", "isStage": false, "currentCostume": 0,
            "costumes": [{ "name": "hero", "dataFormat": "svg", "file": "costumes/hero.svg", "bitmapResolution": 1, "rotationCenterX": 32.0, "rotationCenterY": 32.0, "svgScale": 4 }],
            "animations": []
        });
        fs::write(dir.join("objects/Hero/object.json"), serde_json::to_string_pretty(&obj).unwrap()).unwrap();
        dir
    }

    #[test]
    fn persists_auto_svg_pivot_nineslice_and_animations() {
        let root = make_temp("all");
        assert_eq!(save_costume_svg_scale(&root, "Hero", 0, None).unwrap(), None);
        assert_eq!(save_costume_pivot(&root, "Hero", 0, 32.0, 64.0).unwrap(), (32.0, 64.0));
        let ns = NineSlice::new(8.0, 10.0, 6.0, 12.0);
        assert_eq!(save_costume_nineslice(&root, "Hero", 0, Some(ns)).unwrap(), Some(ns));
        let anims = vec![AnimationDef {
            name: "walk".into(), costume_index: 0, fps: 15.0, loop_mode: AnimLoopMode::PingPong,
            frames: vec![AnimFrameRef::Costume(0)],
        }];
        save_object_animations(&root, "Hero", &anims).unwrap();

        let proj = rusti_player::RustiProject::load_from_folder(&root).unwrap();
        let c = &proj.objects[0].costumes[0];
        assert_eq!(c.svg_scale, None);
        assert_eq!((c.rotation_center_x, c.rotation_center_y), (32.0, 64.0));
        assert_eq!(c.nine_slice, Some(ns));
        assert_eq!(proj.objects[0].animations.len(), 1);
        assert_eq!(proj.objects[0].animations[0].loop_mode, AnimLoopMode::PingPong);

        assert_eq!(save_costume_svg_scale(&root, "Hero", 0, Some(2)).unwrap(), Some(2));
        assert_eq!(save_costume_nineslice(&root, "Hero", 0, None).unwrap(), None);
        let proj2 = rusti_player::RustiProject::load_from_folder(&root).unwrap();
        assert_eq!(proj2.objects[0].costumes[0].svg_scale, Some(2));
        assert_eq!(proj2.objects[0].costumes[0].nine_slice, None);
        let _ = fs::remove_dir_all(&root);
    }
}

