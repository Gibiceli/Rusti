use crate::object_io::find_object_dir;
use crate::project_io::compute_folder_signature;
use crate::RustiEditorApp;
use eframe::egui::{self, Color32, RichText, Ui};
use rusti_player::animation::{AnimFrameRef, AnimationDef};
use rusti_player::atlas_xml::import_sparrow_xml_to_object;
use rusti_player::costume_metrics::probe_costume_logical_size;
use rusti_player::project::SpriteDef;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct CostumeManagerState {
    pub rename_target: Option<(String, usize)>,
    pub rename_buf: String,
}

#[derive(Debug, Clone)]
pub enum CostumeAction {
    Select(usize), SetSvgScale { index: usize, scale: u8 }, ImportImage { src_path: PathBuf },
    Rename { index: usize, new_name: String }, Duplicate { index: usize }, Delete { index: usize },
    ImportXml { xml_path: PathBuf },
}

fn read_obj_json(project_root: &Path, object_name: &str) -> Result<(PathBuf, Value), String> {
    let dir = find_object_dir(&project_root.join("objects"), object_name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", object_name))?;
    let raw = fs::read_to_string(dir.join("object.json")).map_err(|e| format!("Error leyendo object.json: {}", e))?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
    Ok((dir, val))
}

fn write_obj_json(dir: &Path, val: &Value) -> Result<(), String> {
    let pretty = serde_json::to_string_pretty(val).map_err(|e| e.to_string())?;
    fs::write(dir.join("object.json"), pretty).map_err(|e| format!("Error guardando object.json: {}", e))
}

fn sanitize_stem(raw: &str) -> String {
    let s: String = raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    if s.trim_matches('_').is_empty() { "costume".to_string() } else { s }
}

fn unique_file_and_name(costumes_dir: &Path, costumes: &[Value], stem_raw: &str, ext: &str) -> (String, String) {
    let stem = sanitize_stem(stem_raw);
    let mut name = stem.clone();
    let mut file = format!("{}.{}", stem, ext);
    let mut n = 2usize;
    let name_taken = |cand: &str| costumes.iter().any(|c| c.get("name").and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case(cand)));
    while costumes_dir.join(&file).exists() || name_taken(&name) {
        name = format!("{}_{}", stem, n);
        file = format!("{}.{}", name, ext);
        n += 1;
    }
    (name, file)
}

fn ensure_costume_node(map: &mut serde_json::Map<String, Value>) {
    if let Some(nodes) = map.get_mut("nodes").and_then(Value::as_array_mut) {
        if !nodes.iter().any(|n| n.get("kind").and_then(Value::as_str) == Some("costume")) {
            nodes.push(json!({ "id": "costume_main", "kind": "costume", "name": "Disfraz" }));
        }
    }
}

pub fn import_costume_file(project_root: &Path, object_name: &str, src_path: &Path) -> Result<usize, String> {
    let ext = src_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext != "png" && ext != "svg" {
        return Err(format!("Formato no soportado '.{}' (usa PNG o SVG)", ext));
    }
    if !src_path.is_file() {
        return Err(format!("No se encontró '{}'", src_path.display()));
    }
    let (dir, mut val) = read_obj_json(project_root, object_name)?;
    let costumes_dir = dir.join("costumes");
    fs::create_dir_all(&costumes_dir).map_err(|e| format!("Error creando costumes/: {}", e))?;
    let map = val.as_object_mut().ok_or_else(|| "object.json debe ser un objeto".to_string())?;
    let arr = map.entry("costumes").or_insert_with(|| json!([])).as_array_mut().ok_or_else(|| "costumes inválido".to_string())?;
    let stem = src_path.file_stem().and_then(|s| s.to_str()).unwrap_or("costume");
    let (name, fname) = unique_file_and_name(&costumes_dir, arr, stem, &ext);
    let dst = costumes_dir.join(&fname);
    fs::copy(src_path, &dst).map_err(|e| format!("Error copiando disfraz: {}", e))?;
    let (rcx, rcy) = probe_costume_logical_size(&dst, &ext, 1.0).map(|(w, h)| (w * 0.5, h * 0.5)).unwrap_or((32.0, 32.0));
    let new_idx = arr.len();
    let mut entry = json!({
        "name": name, "dataFormat": ext, "file": format!("costumes/{}", fname),
        "bitmapResolution": 1, "rotationCenterX": rcx, "rotationCenterY": rcy
    });
    if ext == "svg" { entry.as_object_mut().unwrap().insert("svgScale".to_string(), json!(4)); }
    arr.push(entry);
    map.insert("currentCostume".to_string(), json!(new_idx));
    ensure_costume_node(map);
    write_obj_json(&dir, &val)?;
    Ok(new_idx)
}

pub fn rename_costume(project_root: &Path, object_name: &str, index: usize, new_name: &str) -> Result<String, String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() { return Err("El nombre del disfraz no puede estar vacío".to_string()); }
    let (dir, mut val) = read_obj_json(project_root, object_name)?;
    let map = val.as_object_mut().ok_or_else(|| "object.json debe ser un objeto".to_string())?;
    let arr = map.get_mut("costumes").and_then(Value::as_array_mut).ok_or_else(|| "Sin disfraces".to_string())?;
    let total = arr.len();
    let target = arr.get_mut(index).and_then(Value::as_object_mut).ok_or_else(|| "Índice de disfraz inválido".to_string())?;
    let old_name = target.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    target.insert("name".to_string(), json!(trimmed));
    if let Some(nodes) = map.get_mut("nodes").and_then(Value::as_array_mut) {
        for n in nodes.iter_mut() {
            if n.get("kind").and_then(Value::as_str) == Some("costume") {
                let node_nm = n.get("name").and_then(Value::as_str).unwrap_or("");
                if total == 1 || node_nm.eq_ignore_ascii_case(&old_name) {
                    if let Some(nm) = n.as_object_mut() { nm.insert("name".to_string(), json!(trimmed)); }
                }
            }
        }
    }
    write_obj_json(&dir, &val)?;
    Ok(trimmed.to_string())
}

pub fn duplicate_costume(project_root: &Path, object_name: &str, index: usize) -> Result<usize, String> {
    let (dir, mut val) = read_obj_json(project_root, object_name)?;
    let costumes_dir = dir.join("costumes");
    fs::create_dir_all(&costumes_dir).map_err(|e| format!("Error creando costumes/: {}", e))?;
    let map = val.as_object_mut().ok_or_else(|| "object.json debe ser un objeto".to_string())?;
    let arr = map.get_mut("costumes").and_then(Value::as_array_mut).ok_or_else(|| "Sin disfraces".to_string())?;
    let src = arr.get(index).cloned().ok_or_else(|| "Índice de disfraz inválido".to_string())?;
    let src_rel = src.get("file").and_then(Value::as_str).unwrap_or("");
    let src_name = src.get("name").and_then(Value::as_str).unwrap_or("costume");
    let ext = src.get("dataFormat").and_then(Value::as_str).unwrap_or("png").to_ascii_lowercase();
    let (new_name, new_fname) = unique_file_and_name(&costumes_dir, arr, &format!("{}_copia", src_name), &ext);
    let src_full = dir.join(src_rel);
    if src_full.is_file() {
        fs::copy(&src_full, costumes_dir.join(&new_fname)).map_err(|e| format!("Error duplicando archivo: {}", e))?;
    }
    let mut dup = src;
    if let Some(dm) = dup.as_object_mut() {
        dm.insert("name".to_string(), json!(new_name));
        dm.insert("file".to_string(), json!(format!("costumes/{}", new_fname)));
    }
    let new_idx = arr.len();
    arr.push(dup);
    map.insert("currentCostume".to_string(), json!(new_idx));
    write_obj_json(&dir, &val)?;
    Ok(new_idx)
}

pub fn delete_costume(project_root: &Path, object_name: &str, index: usize) -> Result<usize, String> {
    let (dir, mut val) = read_obj_json(project_root, object_name)?;
    let map = val.as_object_mut().ok_or_else(|| "object.json debe ser un objeto".to_string())?;
    let arr = map.get_mut("costumes").and_then(Value::as_array_mut).ok_or_else(|| "Sin disfraces".to_string())?;
    if index >= arr.len() { return Err("Índice de disfraz inválido".to_string()); }
    let removed = arr.remove(index);
    let removed_file = removed.get("file").and_then(Value::as_str).unwrap_or("").to_string();
    let still_used = !removed_file.is_empty() && arr.iter().any(|c| c.get("file").and_then(Value::as_str) == Some(&removed_file));
    let new_len = arr.len();
    let cur = map.get("currentCostume").and_then(Value::as_u64).unwrap_or(0) as usize;
    let next_cur = if new_len == 0 { 0 } else if cur > index { (cur - 1).min(new_len - 1) } else { cur.min(new_len - 1) };
    map.insert("currentCostume".to_string(), json!(next_cur));
    if let Some(anims_val) = map.get("animations") {
        if let Ok(mut anims) = serde_json::from_value::<Vec<AnimationDef>>(anims_val.clone()) {
            let remap = |ci: usize| if new_len == 0 { 0 } else if ci > index { ci - 1 } else { ci.min(new_len - 1) };
            for a in &mut anims {
                a.costume_index = remap(a.costume_index);
                for f in &mut a.frames { if let AnimFrameRef::Costume(ref mut ci) = f { *ci = remap(*ci); } }
            }
            map.insert("animations".to_string(), serde_json::to_value(&anims).map_err(|e| e.to_string())?);
        }
    }
    write_obj_json(&dir, &val)?;
    if !removed_file.is_empty() && !still_used { let p = dir.join(&removed_file); if p.is_file() { let _ = fs::remove_file(p); } }
    Ok(next_cur)
}

pub fn set_costume_svg_scale(project_root: &Path, object_name: &str, index: usize, scale: u8) -> Result<u8, String> {
    let clamped = match scale { 1 | 2 | 4 | 8 => scale, v if v < 2 => 1, v if v < 4 => 2, v if v < 8 => 4, _ => 8 };
    let (dir, mut val) = read_obj_json(project_root, object_name)?;
    let map = val.as_object_mut().ok_or_else(|| "object.json debe ser un objeto".to_string())?;
    let target = map.get_mut("costumes").and_then(Value::as_array_mut).and_then(|a| a.get_mut(index)).and_then(Value::as_object_mut)
        .ok_or_else(|| "Índice de disfraz inválido".to_string())?;
    let fmt = target.get("dataFormat").and_then(Value::as_str).unwrap_or("");
    if !fmt.eq_ignore_ascii_case("svg") { return Err("svgScale solo aplica a disfraces SVG".to_string()); }
    target.insert("svgScale".to_string(), json!(clamped));
    write_obj_json(&dir, &val)?;
    Ok(clamped)
}

pub fn show_costume_toolbar(ui: &mut Ui, obj: &SpriteDef, state: &mut CostumeManagerState) -> Option<CostumeAction> {
    let mut act = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button("Importar PNG / SVG").clicked() {
            if let Some(path) = rfd::FileDialog::new().add_filter("Imágenes", &["png", "svg"]).pick_file() {
                act = Some(CostumeAction::ImportImage { src_path: path });
            }
        }
        if ui.button("Importar XML / Strip...").clicked() {
            if let Some(path) = rfd::FileDialog::new().add_filter("TextureAtlas XML", &["xml"]).pick_file() {
                act = Some(CostumeAction::ImportXml { xml_path: path });
            }
        }
        if !obj.costumes.is_empty() {
            let cur = obj.current_costume.min(obj.costumes.len() - 1);
            if ui.button("Renombrar").clicked() {
                state.rename_target = Some((obj.name.clone(), cur));
                state.rename_buf = obj.costumes[cur].name.clone();
            }
            if ui.button("Duplicar").clicked() { act = Some(CostumeAction::Duplicate { index: cur }); }
            let can_del = obj.costumes.len() > 1;
            let del_btn = ui.add_enabled(can_del, egui::Button::new(RichText::new("Borrar").color(if can_del { Color32::from_rgb(235, 105, 105) } else { Color32::GRAY })));
            if del_btn.on_disabled_hover_text("Se protege el último disfraz del objeto").clicked() {
                act = Some(CostumeAction::Delete { index: cur });
            }
        }
    });
    if let Some((ref t_obj, idx)) = state.rename_target.clone() {
        if t_obj == &obj.name {
            ui.horizontal(|ui| {
                ui.label("Nuevo nombre:");
                let ed = ui.text_edit_singleline(&mut state.rename_buf);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("Guardar").clicked() || enter) && !state.rename_buf.trim().is_empty() {
                    act = Some(CostumeAction::Rename { index: idx, new_name: state.rename_buf.clone() });
                    state.rename_target = None;
                }
                if ui.button("Cancelar").clicked() { state.rename_target = None; }
            });
        }
    }
    act
}

impl RustiEditorApp {
    pub(crate) fn handle_costume_node_frame(&mut self, ui: &mut Ui, si: usize, node_name: &str) {
        let mut obj_clone = self.viewport.engine.project.objects[si].clone();
        let act = crate::node_views::show_costume_node_view(
            ui, &mut obj_clone, node_name, &mut self.costume_mgr, |ci| self.viewport.costume_texture(si, ci),
        );
        if obj_clone.current_costume != self.viewport.engine.project.objects[si].current_costume {
            self.viewport.engine.project.objects[si].current_costume = obj_clone.current_costume;
            if let Some(sp) = self.viewport.engine.sprites.get_mut(si) { sp.current_costume = obj_clone.current_costume; }
        }
        let Some(action) = act else { return };
        let obj_name = self.viewport.engine.project.objects[si].name.clone();
        let ctx = ui.ctx().clone();
        let res: Result<(String, bool), String> = match action {
            CostumeAction::Select(ci) => {
                self.viewport.engine.project.objects[si].current_costume = ci;
                if let Some(sp) = self.viewport.engine.sprites.get_mut(si) { sp.current_costume = ci; }
                return;
            }
            CostumeAction::SetSvgScale { index, scale } => set_costume_svg_scale(&self.project_path, &obj_name, index, scale).map(|s| {
                if let Some(c) = self.viewport.engine.project.objects[si].costumes.get_mut(index) { c.svg_scale = Some(s); }
                if let Some(c) = self.viewport.engine.templates.get_mut(si).and_then(|t| t.costumes.get_mut(index)) { c.svg_scale = Some(s); }
                (format!("Calidad SVG actualizada a {}x", s), true)
            }),
            CostumeAction::ImportImage { src_path } => import_costume_file(&self.project_path, &obj_name, &src_path).map(|_| ("Disfraz importado".into(), false)),
            CostumeAction::Rename { index, new_name } => rename_costume(&self.project_path, &obj_name, index, &new_name).map(|n| (format!("Disfraz renombrado a '{}'", n), false)),
            CostumeAction::Duplicate { index } => duplicate_costume(&self.project_path, &obj_name, index).map(|_| ("Disfraz duplicado".into(), false)),
            CostumeAction::Delete { index } => delete_costume(&self.project_path, &obj_name, index).map(|_| ("Disfraz eliminado".into(), false)),
            CostumeAction::ImportXml { xml_path } => {
                match find_object_dir(&self.project_path.join("objects"), &obj_name) {
                    Some(dir) => import_sparrow_xml_to_object(&dir, &xml_path, None, 24.0).map(|a| (format!("Atlas importado: {} animación(es)", a.len()), false)),
                    None => Err(format!("No se encontró carpeta para '{}'", obj_name)),
                }
            }
        };
        match res {
            Ok((msg, tex_only)) => {
                self.last_sig = compute_folder_signature(&self.project_path);
                if tex_only { self.viewport.reload_textures_now(&ctx); self.status = msg; }
                else { let p = self.project_path.clone(); self.load_folder(p, &msg); self.viewport.reload_textures_now(&ctx); }
            }
            Err(e) => self.status = e,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINY_PNG_16X16: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
        0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x10, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0xF3, 0xFF,
        0x61, 0x00, 0x00, 0x00, 0x01, 0x73, 0x52, 0x47, 0x42, 0x00, 0xAE, 0xCE, 0x1C, 0xE9, 0x00, 0x00,
        0x00, 0x04, 0x67, 0x41, 0x4D, 0x41, 0x00, 0x00, 0xB1, 0x8F, 0x0B, 0xFC, 0x61, 0x05, 0x00, 0x00,
        0x00, 0x09, 0x70, 0x48, 0x59, 0x73, 0x00, 0x00, 0x0E, 0xC3, 0x00, 0x00, 0x0E, 0xC3, 0x01, 0xC7,
        0x6F, 0xA8, 0x64, 0x00, 0x00, 0x00, 0x15, 0x49, 0x44, 0x41, 0x54, 0x38, 0x4F, 0x63, 0xF8, 0xCF,
        0x00, 0x42, 0xA3, 0x60, 0x14, 0x8C, 0x82, 0x11, 0x0F, 0x18, 0x18, 0x00, 0x17, 0x6D, 0x01, 0xFF,
        0xB2, 0x7A, 0xBD, 0x47, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    fn make_temp_project(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rusti_cm_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let obj_dir = dir.join("objects/Hero/costumes");
        fs::create_dir_all(&obj_dir).unwrap();
        fs::write(dir.join("project.rusti.json"), r#"{"format":"rusti-project","name":"CM","objectsOrder":["Hero"]}"#).unwrap();
        fs::write(obj_dir.join("base.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect width="32" height="32" fill="#4f9d7b"/></svg>"##).unwrap();
        fs::write(dir.join("objects/Hero/blocks.json"), "{}").unwrap();
        let obj = json!({
            "name": "Hero", "isStage": false, "currentCostume": 0,
            "costumes": [{ "name": "base", "dataFormat": "svg", "file": "costumes/base.svg", "bitmapResolution": 1, "rotationCenterX": 16, "rotationCenterY": 16 }],
            "animations": [{ "name": "idle", "costumeIndex": 0, "fps": 12.0, "loopMode": "Loop", "frames": [{ "Costume": 0 }] }],
            "nodes": [{ "id": "costume_main", "kind": "costume", "name": "Disfraz" }]
        });
        fs::write(dir.join("objects/Hero/object.json"), serde_json::to_string_pretty(&obj).unwrap()).unwrap();
        dir
    }

    #[test]
    fn import_rename_duplicate_svg_scale_and_delete_persist() {
        let root = make_temp_project("crud");
        let src_png = root.join("src_sprite.png");
        fs::write(&src_png, TINY_PNG_16X16).unwrap();

        assert_eq!(set_costume_svg_scale(&root, "Hero", 0, 8).unwrap(), 8);
        assert_eq!(import_costume_file(&root, "Hero", &src_png).unwrap(), 1);
        assert!(set_costume_svg_scale(&root, "Hero", 1, 2).is_err());
        assert_eq!(duplicate_costume(&root, "Hero", 0).unwrap(), 2);
        assert_eq!(rename_costume(&root, "Hero", 0, "hero_idle").unwrap(), "hero_idle");

        let next = delete_costume(&root, "Hero", 0).unwrap();
        let proj = rusti_player::RustiProject::load_from_folder(&root).unwrap();
        let hero = &proj.objects[0];
        assert_eq!(hero.costumes.len(), 2);
        assert!(next < hero.costumes.len());
        assert_eq!(hero.animations[0].costume_index, 0);
        assert_eq!(hero.costumes[1].svg_scale, Some(8));
        assert_eq!(delete_costume(&root, "Hero", 0).unwrap(), 0);
        assert_eq!(delete_costume(&root, "Hero", 0).unwrap(), 0);
        let proj_empty = rusti_player::RustiProject::load_from_folder(&root).unwrap();
        assert!(proj_empty.objects[0].costumes.is_empty());
        assert_eq!(proj_empty.objects[0].animations[0].costume_index, 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rename_single_costume_updates_disfraz_node() {
        let root = make_temp_project("node_ren");
        assert_eq!(rename_costume(&root, "Hero", 0, "heroe_v2").unwrap(), "heroe_v2");
        let proj = rusti_player::RustiProject::load_from_folder(&root).unwrap();
        assert_eq!(proj.objects[0].costumes[0].name, "heroe_v2");
        assert_eq!(proj.objects[0].nodes[0].name, "heroe_v2");
        let _ = fs::remove_dir_all(&root);
    }
}

