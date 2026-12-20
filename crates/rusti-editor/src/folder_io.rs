use crate::object_io::{
    delete_object, duplicate_object, read_manifest, sanitize_name, set_object_folder,
    write_manifest,
};
use rusti_player::project::SpriteDef;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;

pub fn normalize_folder_path(raw: &str) -> String {
    raw.replace('\\', "/")
        .split('/')
        .map(sanitize_name)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

pub fn parent_folder(path: &str) -> String {
    let norm = normalize_folder_path(path);
    match norm.rsplit_once('/') {
        Some((p, _)) => p.to_string(),
        None => String::new(),
    }
}

pub fn folder_leaf_name(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((_, leaf)) => leaf,
        None => path,
    }
}

pub fn is_same_or_descendant(folder: &str, ancestor: &str) -> bool {
    if ancestor.is_empty() {
        return true;
    }
    let f = normalize_folder_path(folder);
    let a = normalize_folder_path(ancestor);
    f == a || f.starts_with(&format!("{}/", a))
}

pub fn collect_all_folders(folders_order: &[String], objects: &[SpriteDef]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push_ancestors = |raw: &str| {
        let norm = normalize_folder_path(raw);
        if norm.is_empty() {
            return;
        }
        let mut acc = String::new();
        for seg in norm.split('/') {
            acc = if acc.is_empty() { seg.to_string() } else { format!("{}/{}", acc, seg) };
            if !out.iter().any(|f| f == &acc) {
                out.push(acc.clone());
            }
        }
    };
    for f in folders_order {
        push_ancestors(f);
    }
    for obj in objects.iter().filter(|o| !o.is_stage) {
        push_ancestors(&obj.folder);
    }
    out
}

pub fn load_folders_order(project_root: &Path) -> Vec<String> {
    let Ok(manifest) = read_manifest(project_root) else {
        return Vec::new();
    };
    read_folders_order(&manifest)
}

fn read_folders_order(manifest: &Value) -> Vec<String> {
    manifest
        .get("foldersOrder")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .map(normalize_folder_path)
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub fn save_folders_order(project_root: &Path, order: &[String]) -> Result<(), String> {
    let mut manifest = read_manifest(project_root)?;
    let mut seen = BTreeSet::new();
    let clean: Vec<String> = order
        .iter()
        .map(|s| normalize_folder_path(s))
        .filter(|s| !s.is_empty() && seen.insert(s.clone()))
        .collect();
    if let Some(map) = manifest.as_object_mut() {
        map.insert("foldersOrder".to_string(), json!(clean));
    }
    write_manifest(project_root, &manifest)
}

pub fn create_folder(project_root: &Path, raw_path: &str) -> Result<String, String> {
    let norm = normalize_folder_path(raw_path);
    if norm.is_empty() {
        return Err("El nombre de carpeta no puede estar vacío".to_string());
    }
    let mut order = load_folders_order(project_root);
    // Ensure ancestor segments exist in foldersOrder too
    let mut acc = String::new();
    for seg in norm.split('/') {
        acc = if acc.is_empty() {
            seg.to_string()
        } else {
            format!("{}/{}", acc, seg)
        };
        if !order.iter().any(|f| f == &acc) {
            order.push(acc.clone());
        }
    }
    save_folders_order(project_root, &order)?;
    Ok(norm)
}

fn replace_prefix(path: &str, old_prefix: &str, new_prefix: &str) -> Option<String> {
    if path == old_prefix {
        Some(new_prefix.to_string())
    } else if let Some(rest) = path.strip_prefix(&format!("{}/", old_prefix)) {
        if new_prefix.is_empty() {
            Some(rest.to_string())
        } else {
            Some(format!("{}/{}", new_prefix, rest))
        }
    } else {
        None
    }
}

pub fn rename_folder(
    project_root: &Path,
    objects: &[SpriteDef],
    old_path: &str,
    new_leaf_or_path: &str,
) -> Result<String, String> {
    let old_norm = normalize_folder_path(old_path);
    let new_norm = if new_leaf_or_path.contains('/') {
        normalize_folder_path(new_leaf_or_path)
    } else {
        let leaf = sanitize_name(new_leaf_or_path);
        if leaf.is_empty() {
            return Err("El nombre de carpeta no puede estar vacío".to_string());
        }
        let parent = parent_folder(&old_norm);
        if parent.is_empty() {
            leaf
        } else {
            format!("{}/{}", parent, leaf)
        }
    };
    if old_norm == new_norm {
        return Ok(new_norm);
    }
    if is_same_or_descendant(&new_norm, &old_norm) {
        return Err("No puedes mover una carpeta dentro de sí misma".to_string());
    }

    for obj in objects.iter().filter(|o| !o.is_stage) {
        let f = normalize_folder_path(&obj.folder);
        if let Some(updated) = replace_prefix(&f, &old_norm, &new_norm) {
            set_object_folder(project_root, &obj.name, &updated)?;
        }
    }
    let mut order = load_folders_order(project_root);
    for item in &mut order {
        if let Some(updated) = replace_prefix(item, &old_norm, &new_norm) {
            *item = updated;
        }
    }
    if !order.iter().any(|f| f == &new_norm) {
        order.push(new_norm.clone());
    }
    save_folders_order(project_root, &order)?;
    Ok(new_norm)
}

pub fn move_folder_into(
    project_root: &Path,
    objects: &[SpriteDef],
    folder_path: &str,
    target_parent: &str,
) -> Result<String, String> {
    let src = normalize_folder_path(folder_path);
    let dst_parent = normalize_folder_path(target_parent);
    if is_same_or_descendant(&dst_parent, &src) && !dst_parent.is_empty() {
        return Err("No puedes anidar una carpeta dentro de sí misma o de una subcarpeta".to_string());
    }
    let leaf = folder_leaf_name(&src);
    let new_path = if dst_parent.is_empty() {
        leaf.to_string()
    } else {
        format!("{}/{}", dst_parent, leaf)
    };
    rename_folder(project_root, objects, &src, &new_path)
}

pub fn duplicate_folder(
    project_root: &Path,
    objects: &[SpriteDef],
    folder_path: &str,
) -> Result<String, String> {
    let src = normalize_folder_path(folder_path);
    let existing_folders: Vec<String> = load_folders_order(project_root);
    let parent = parent_folder(&src);
    let base_leaf = format!("{}_copia", folder_leaf_name(&src));
    let mut candidate = if parent.is_empty() {
        base_leaf.clone()
    } else {
        format!("{}/{}", parent, base_leaf)
    };
    let mut i = 2usize;
    while existing_folders.iter().any(|f| f == &candidate)
        || objects
            .iter()
            .any(|o| is_same_or_descendant(&o.folder, &candidate))
    {
        candidate = if parent.is_empty() {
            format!("{}_{}", base_leaf, i)
        } else {
            format!("{}/{}_{}", parent, base_leaf, i)
        };
        i += 1;
    }

    create_folder(project_root, &candidate)?;
    let mut existing_names: Vec<String> = objects.iter().map(|o| o.name.clone()).collect();
    for obj in objects.iter().filter(|o| !o.is_stage) {
        let f = normalize_folder_path(&obj.folder);
        if let Some(new_folder) = replace_prefix(&f, &src, &candidate) {
            create_folder(project_root, &new_folder)?;
            let dup = duplicate_object(project_root, &obj.name, &existing_names)?;
            set_object_folder(project_root, &dup, &new_folder)?;
            existing_names.push(dup);
        }
    }
    Ok(candidate)
}

pub fn delete_folder(
    project_root: &Path,
    objects: &[SpriteDef],
    folder_path: &str,
) -> Result<(), String> {
    let norm = normalize_folder_path(folder_path);
    for obj in objects.iter().filter(|o| !o.is_stage) {
        if is_same_or_descendant(&obj.folder, &norm) {
            delete_object(project_root, &obj.name)?;
        }
    }
    let mut order = load_folders_order(project_root);
    order.retain(|f| !is_same_or_descendant(f, &norm));
    save_folders_order(project_root, &order)
}

pub fn reorder_folder_in_list(
    all_folders: &[String],
    folder_path: &str,
    delta: isize,
) -> Option<Vec<String>> {
    let norm = normalize_folder_path(folder_path);
    let parent = parent_folder(&norm);
    let siblings: Vec<usize> = all_folders
        .iter()
        .enumerate()
        .filter(|(_, f)| parent_folder(f) == parent)
        .map(|(i, _)| i)
        .collect();
    let s_pos = siblings.iter().position(|&i| all_folders[i] == norm)?;
    let next_s_pos = s_pos as isize + delta;
    if next_s_pos < 0 || next_s_pos >= siblings.len() as isize {
        return None;
    }
    let mut next = all_folders.to_vec();
    next.swap(siblings[s_pos], siblings[next_s_pos as usize]);
    Some(next)
}

pub fn move_item_relative(
    list: &[String],
    moving: &str,
    target: &str,
    before: bool,
) -> Option<Vec<String>> {
    if moving == target {
        return None;
    }
    let mut next: Vec<String> = list.iter().filter(|s| s.as_str() != moving).cloned().collect();
    let pos = next.iter().position(|s| s == target)?;
    let insert_at = if before { pos } else { pos + 1 };
    next.insert(insert_at, moving.to_string());
    if next == list { None } else { Some(next) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_folder_helpers_work() {
        assert_eq!(normalize_folder_path(" /Enemigos\\Jefes/ "), "Enemigos/Jefes");
        assert_eq!(parent_folder("Enemigos/Jefes/Final"), "Enemigos/Jefes");
        assert!(is_same_or_descendant("Enemigos/Jefes", "Enemigos"));
        assert!(is_same_or_descendant("Enemigos", "Enemigos"));
        assert!(!is_same_or_descendant("Enemigos2", "Enemigos"));

        let folders = vec!["A".into(), "A/1".into(), "B".into(), "C".into()];
        assert_eq!(
            reorder_folder_in_list(&folders, "A", 1),
            Some(vec!["B".into(), "A/1".into(), "A".into(), "C".into()])
        );
        assert_eq!(
            move_item_relative(&folders, "C", "A", true),
            Some(vec!["C".into(), "A".into(), "A/1".into(), "B".into()])
        );
    }
}
