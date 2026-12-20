use crate::blocks::{BlockKind, BlockNode};
use crate::project::Project;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchHitKind {
    Scene,
    Object,
    Variable,
    CustomBlock,
    HatBlock,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub kind: SearchHitKind,
    pub title: String,
    pub subtitle: String,
    pub scene_id: Option<String>,
    pub object_id: Option<String>,
    pub stack_id: Option<String>,
    pub block_id: Option<String>,
}

/// Instant global search across scenes, objects, variables, custom blocks, and nested scripts.
pub fn search_project(project: &Project, query: &str) -> Vec<SearchHit> {
    let q = query.trim().to_lowercase();
    let mut hits = Vec::new();

    for scene in project.scenes.values() {
        if q.is_empty()
            || scene.name.to_lowercase().contains(&q)
            || scene.id.to_lowercase().contains(&q)
        {
            hits.push(SearchHit {
                kind: SearchHitKind::Scene,
                title: scene.name.clone(),
                subtitle: format!("Escena ({}) — {} objetos", scene.id, scene.objects.len()),
                scene_id: Some(scene.id.clone()),
                object_id: None,
                stack_id: None,
                block_id: None,
            });
        }
    }

    for (var_name, val) in &project.manifest.globals {
        if !q.is_empty() && var_name.to_lowercase().contains(&q) {
            hits.push(SearchHit {
                kind: SearchHitKind::Variable,
                title: format!("global.{}", var_name),
                subtitle: format!("Variable global = {}", val.as_text()),
                scene_id: None,
                object_id: None,
                stack_id: None,
                block_id: None,
            });
        }
    }

    for obj in project.objects.values() {
        let folder_label = obj.folder.as_deref().unwrap_or("Raíz");
        if q.is_empty()
            || obj.name.to_lowercase().contains(&q)
            || obj.id.to_lowercase().contains(&q)
            || folder_label.to_lowercase().contains(&q)
            || obj.tags.iter().any(|t| t.to_lowercase().contains(&q))
        {
            hits.push(SearchHit {
                kind: SearchHitKind::Object,
                title: obj.name.clone(),
                subtitle: format!("Objeto ({}) — Carpeta: {}", obj.id, folder_label),
                scene_id: find_scene_for_object(project, &obj.id),
                object_id: Some(obj.id.clone()),
                stack_id: None,
                block_id: None,
            });
        }

        if !q.is_empty() {
            for (var_name, val) in &obj.variables {
                if var_name.to_lowercase().contains(&q) {
                    hits.push(SearchHit {
                        kind: SearchHitKind::Variable,
                        title: format!("{}.{}", obj.name, var_name),
                        subtitle: format!("Variable local = {}", val.as_text()),
                        scene_id: find_scene_for_object(project, &obj.id),
                        object_id: Some(obj.id.clone()),
                        stack_id: None,
                        block_id: None,
                    });
                }
            }
        }
    }

    if !q.is_empty() {
        for script in project.scripts.values() {
            let obj_name = project
                .objects
                .get(&script.object_id)
                .map(|o| o.name.as_str())
                .unwrap_or(&script.object_id);
            let scene_id = find_scene_for_object(project, &script.object_id);

            for custom in &script.custom_blocks {
                if custom.name.to_lowercase().contains(&q)
                    || custom.description.to_lowercase().contains(&q)
                {
                    hits.push(SearchHit {
                        kind: SearchHitKind::CustomBlock,
                        title: custom.name.clone(),
                        subtitle: format!("Bloque custom en {}", obj_name),
                        scene_id: scene_id.clone(),
                        object_id: Some(script.object_id.clone()),
                        stack_id: None,
                        block_id: None,
                    });
                }
            }

            for stack in &script.stacks {
                let hat_text = stack.hat.summary();
                if hat_text.to_lowercase().contains(&q) {
                    hits.push(SearchHit {
                        kind: SearchHitKind::HatBlock,
                        title: hat_text,
                        subtitle: format!("Evento en {}", obj_name),
                        scene_id: scene_id.clone(),
                        object_id: Some(script.object_id.clone()),
                        stack_id: Some(stack.id.clone()),
                        block_id: None,
                    });
                }

                search_blocks(
                    &stack.blocks,
                    &q,
                    obj_name,
                    &scene_id,
                    &script.object_id,
                    &stack.id,
                    &mut hits,
                );
            }
        }
    }

    hits
}

fn search_blocks(
    blocks: &[BlockNode],
    q: &str,
    obj_name: &str,
    scene_id: &Option<String>,
    object_id: &str,
    stack_id: &str,
    hits: &mut Vec<SearchHit>,
) {
    for node in blocks {
        let text = node.kind.summary();
        if text.to_lowercase().contains(q) {
            hits.push(SearchHit {
                kind: SearchHitKind::Block,
                title: text,
                subtitle: format!("Bloque en {} ({})", obj_name, node.kind.category().label()),
                scene_id: scene_id.clone(),
                object_id: Some(object_id.to_string()),
                stack_id: Some(stack_id.to_string()),
                block_id: Some(node.id.clone()),
            });
        }
        match &node.kind {
            BlockKind::If {
                then_blocks,
                else_blocks,
                ..
            } => {
                search_blocks(then_blocks, q, obj_name, scene_id, object_id, stack_id, hits);
                search_blocks(else_blocks, q, obj_name, scene_id, object_id, stack_id, hits);
            }
            BlockKind::Repeat { body, .. } => {
                search_blocks(body, q, obj_name, scene_id, object_id, stack_id, hits);
            }
            _ => {}
        }
    }
}

fn find_scene_for_object(project: &Project, object_id: &str) -> Option<String> {
    project
        .scenes
        .values()
        .find(|s| s.objects.iter().any(|id| id == object_id))
        .map(|s| s.id.clone())
}

