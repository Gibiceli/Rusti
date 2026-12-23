use crate::project::{parse_blocks, BlockDef};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Script,
    #[serde(alias = "sprite")]
    Costume,
    Hitbox,
    Sound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeDef {
    pub id: String,
    pub kind: NodeKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

impl NodeDef {
    pub fn script_file(&self) -> &str {
        self.file.as_deref().unwrap_or("blocks.json")
    }

    pub fn sound_key(&self) -> &str {
        self.file.as_deref().unwrap_or(&self.name)
    }
}

pub fn infer_legacy_nodes(has_costumes: bool, has_hitbox: bool) -> Vec<NodeDef> {
    let mut nodes = vec![NodeDef {
        id: "script_main".to_string(),
        kind: NodeKind::Script,
        name: "Script".to_string(),
        file: Some("blocks.json".to_string()),
    }];
    if has_costumes {
        nodes.push(NodeDef {
            id: "costume_main".to_string(),
            kind: NodeKind::Costume,
            name: "Sprite".to_string(),
            file: None,
        });
    }
    if has_hitbox {
        nodes.push(NodeDef {
            id: "hitbox_main".to_string(),
            kind: NodeKind::Hitbox,
            name: "Hitbox".to_string(),
            file: None,
        });
    }
    nodes
}

pub fn parse_nodes_or_infer(obj: &Value, has_costumes: bool, has_hitbox: bool) -> Vec<NodeDef> {
    if let Some(raw_nodes) = obj.get("nodes") {
        if let Ok(parsed) = serde_json::from_value::<Vec<NodeDef>>(raw_nodes.clone()) {
            return parsed;
        }
    }
    infer_legacy_nodes(has_costumes, has_hitbox)
}

/// Returns the deterministic ID prefix used when merging a secondary script file.
/// Returns `None` for the primary `blocks.json`.
pub fn script_prefix_for_file(rel_file: &str) -> Option<String> {
    let norm = rel_file.replace('\\', "/");
    if norm.is_empty() || norm == "blocks.json" {
        return None;
    }
    let fname = norm.rsplit('/').next().unwrap_or(&norm);
    let stem = fname
        .strip_suffix(".blocks.json")
        .or_else(|| fname.strip_suffix(".json"))
        .unwrap_or(fname);
    if stem.is_empty() {
        None
    } else {
        Some(stem.to_string())
    }
}

fn remap_input_value(val: &Value, extra: &HashMap<String, BlockDef>, prefix: &str) -> Value {
    match val {
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for (idx, item) in arr.iter().enumerate() {
                if idx >= 1 {
                    if let Some(s) = item.as_str() {
                        if extra.contains_key(s) {
                            out.push(Value::String(format!("{}__{}", prefix, s)));
                            continue;
                        }
                    }
                }
                out.push(item.clone());
            }
            Value::Array(out)
        }
        other => other.clone(),
    }
}

/// Merges blocks from an extra script into `target`, prefixing IDs to avoid collisions.
pub fn merge_script_blocks(
    target: &mut HashMap<String, BlockDef>,
    extra: HashMap<String, BlockDef>,
    prefix: &str,
) {
    for (id, blk) in &extra {
        let new_id = format!("{}__{}", prefix, id);
        let new_next = blk
            .next
            .as_ref()
            .map(|n| if extra.contains_key(n) { format!("{}__{}", prefix, n) } else { n.clone() });
        let new_parent = blk
            .parent
            .as_ref()
            .map(|p| if extra.contains_key(p) { format!("{}__{}", prefix, p) } else { p.clone() });
        let new_inputs = blk
            .inputs
            .iter()
            .map(|(k, v)| (k.clone(), remap_input_value(v, &extra, prefix)))
            .collect();
        target.insert(
            new_id,
            BlockDef {
                opcode: blk.opcode.clone(),
                next: new_next,
                parent: new_parent,
                inputs: new_inputs,
                fields: blk.fields.clone(),
                top_level: blk.top_level,
                shadow: blk.shadow,
                collapsed: blk.collapsed,
            },
        );
    }
}

/// Loads all extra `scripts/*.blocks.json` files (and any secondary script files declared in `nodes`)
/// and merges them into `blocks`.
pub fn load_and_merge_extra_scripts(
    obj_dir: &Path,
    nodes: &[NodeDef],
    blocks: &mut HashMap<String, BlockDef>,
) -> Result<(), String> {
    let mut rel_files: BTreeSet<String> = BTreeSet::new();

    for n in nodes {
        if n.kind == NodeKind::Script {
            let f = n.script_file().replace('\\', "/");
            if f != "blocks.json" && !f.is_empty() {
                rel_files.insert(f);
            }
        }
    }

    let scripts_dir = obj_dir.join("scripts");
    if scripts_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&scripts_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_file() {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if name.ends_with(".blocks.json") {
                            rel_files.insert(format!("scripts/{}", name));
                        }
                    }
                }
            }
        }
    }

    for rel in rel_files {
        let full = obj_dir.join(&rel);
        if !full.is_file() {
            continue;
        }
        let raw = fs::read_to_string(&full)
            .map_err(|e| format!("No se pudo leer '{}': {}", full.display(), e))?;
        let val: Value = serde_json::from_str(&raw)
            .map_err(|e| format!("JSON inválido en '{}': {}", full.display(), e))?;
        let extra = parse_blocks(&val);
        if extra.is_empty() {
            continue;
        }
        let prefix = script_prefix_for_file(&rel).unwrap_or_else(|| "script".to_string());
        merge_script_blocks(blocks, extra, &prefix);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RustiEngine, RustiProject};
    use serde_json::json;

    #[test]
    fn infer_legacy_and_preserve_empty_nodes() {
        let legacy = json!({ "name": "Heroe" });
        let inferred = parse_nodes_or_infer(&legacy, true, true);
        assert_eq!(inferred.len(), 3);
        assert_eq!(inferred[0].kind, NodeKind::Script);
        assert_eq!(inferred[1].kind, NodeKind::Costume);
        assert_eq!(inferred[2].kind, NodeKind::Hitbox);

        let empty_new = json!({ "name": "Vacio", "nodes": [] });
        let parsed = parse_nodes_or_infer(&empty_new, false, false);
        assert!(parsed.is_empty());
    }

    #[test]
    fn merges_multiple_scripts_without_id_collisions_and_runs_with_empty_costumes() {
        let tmp = std::env::temp_dir().join(format!("rusti_multi_script_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let obj_dir = tmp.join("objects").join("Control");
        fs::create_dir_all(obj_dir.join("scripts")).unwrap();
        fs::write(
            tmp.join("project.rusti.json"),
            serde_json::to_string_pretty(&json!({
                "format": "rusti-project",
                "name": "MultiScript",
                "objectsOrder": ["Control"]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            obj_dir.join("object.json"),
            serde_json::to_string_pretty(&json!({
                "name": "Control",
                "isStage": false,
                "x": 0.0,
                "y": 0.0,
                "costumes": [],
                "hitbox": { "shape": "none" },
                "nodes": [
                    { "id": "script_1", "kind": "script", "name": "Movimiento", "file": "blocks.json" },
                    { "id": "script_2", "kind": "script", "name": "Vertical", "file": "scripts/script_2.blocks.json" }
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        // Both scripts intentionally reuse the exact same block IDs ("hat", "act").
        fs::write(
            obj_dir.join("blocks.json"),
            serde_json::to_string_pretty(&json!({
                "hat": { "opcode": "event_whenflagclicked", "next": "act", "parent": null, "inputs": {}, "fields": {}, "topLevel": true, "shadow": false },
                "act": { "opcode": "motion_changexby", "next": null, "parent": "hat", "inputs": { "DX": [1, [4, "15"]] }, "fields": {}, "topLevel": false, "shadow": false }
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            obj_dir.join("scripts").join("script_2.blocks.json"),
            serde_json::to_string_pretty(&json!({
                "hat": { "opcode": "event_whenflagclicked", "next": "act", "parent": null, "inputs": {}, "fields": {}, "topLevel": true, "shadow": false },
                "act": { "opcode": "motion_changeyby", "next": null, "parent": "hat", "inputs": { "DY": [1, [4, "25"]] }, "fields": {}, "topLevel": false, "shadow": false }
            }))
            .unwrap(),
        )
        .unwrap();

        let proj = RustiProject::load_from_folder(&tmp).unwrap();
        assert_eq!(proj.objects.len(), 1);
        assert!(proj.objects[0].costumes.is_empty());
        assert_eq!(proj.objects[0].blocks.len(), 4);

        let mut engine = RustiEngine::from_project(proj);
        engine.start_green_flag();
        engine.step(1.0 / 60.0);
        assert!((engine.sprites[0].x - 15.0).abs() < 0.01);
        assert!((engine.sprites[0].y - 25.0).abs() < 0.01);

        let _ = fs::remove_dir_all(&tmp);
    }
}
