use crate::blocks::{BlockKind, BlockNode, HatBlock};
use crate::project::Project;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    pub object_id: Option<String>,
    pub scene_id: Option<String>,
}

pub fn validate_project(project: &Project) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();

    if !project.scenes.contains_key(&project.manifest.start_scene) {
        issues.push(ValidationIssue {
            severity: Severity::Error,
            code: "MISSING_START_SCENE".to_string(),
            message: format!(
                "La escena inicial '{}' no existe en scenes/.",
                project.manifest.start_scene
            ),
            object_id: None,
            scene_id: Some(project.manifest.start_scene.clone()),
        });
    }

    for scene in project.scenes.values() {
        for obj_id in &scene.objects {
            if !project.objects.contains_key(obj_id) {
                issues.push(ValidationIssue {
                    severity: Severity::Error,
                    code: "MISSING_OBJECT_REF".to_string(),
                    message: format!(
                        "La escena '{}' referencia al objeto inexistente '{}'.",
                        scene.id, obj_id
                    ),
                    object_id: Some(obj_id.clone()),
                    scene_id: Some(scene.id.clone()),
                });
            }
        }
    }

    for obj in project.objects.values() {
        if let Some(parent_id) = &obj.parent {
            if parent_id == &obj.id {
                issues.push(ValidationIssue {
                    severity: Severity::Error,
                    code: "SELF_PARENT".to_string(),
                    message: format!("El objeto '{}' no puede ser su propio padre.", obj.id),
                    object_id: Some(obj.id.clone()),
                    scene_id: None,
                });
            } else if !project.objects.contains_key(parent_id) {
                issues.push(ValidationIssue {
                    severity: Severity::Warning,
                    code: "MISSING_PARENT".to_string(),
                    message: format!(
                        "El objeto '{}' tiene un padre inexistente '{}'.",
                        obj.id, parent_id
                    ),
                    object_id: Some(obj.id.clone()),
                    scene_id: None,
                });
            }
        }
    }

    for script in project.scripts.values() {
        if !project.objects.contains_key(&script.object_id) {
            issues.push(ValidationIssue {
                severity: Severity::Warning,
                code: "ORPHAN_SCRIPT".to_string(),
                message: format!(
                    "Existe un script para '{}', pero ese objeto no existe.",
                    script.object_id
                ),
                object_id: Some(script.object_id.clone()),
                scene_id: None,
            });
        }

        let defined_customs: HashSet<&str> = script
            .stacks
            .iter()
            .filter_map(|s| match &s.hat {
                HatBlock::OnCustom { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();

        for stack in &script.stacks {
            validate_blocks(
                &stack.blocks,
                project,
                &script.object_id,
                &defined_customs,
                &mut issues,
            );
        }
    }

    issues
}

fn validate_blocks(
    blocks: &[BlockNode],
    project: &Project,
    object_id: &str,
    defined_customs: &HashSet<&str>,
    issues: &mut Vec<ValidationIssue>,
) {
    for node in blocks {
        match &node.kind {
            BlockKind::LoadScene { scene } => {
                if !project.scenes.contains_key(scene) {
                    issues.push(ValidationIssue {
                        severity: Severity::Error,
                        code: "UNKNOWN_SCENE".to_string(),
                        message: format!(
                            "El bloque LoadScene en '{}' apunta a la escena inexistente '{}'.",
                            object_id, scene
                        ),
                        object_id: Some(object_id.to_string()),
                        scene_id: Some(scene.clone()),
                    });
                }
            }
            BlockKind::CallCustom { name, .. } => {
                if !defined_customs.contains(name.as_str()) {
                    issues.push(ValidationIssue {
                        severity: Severity::Warning,
                        code: "UNDEFINED_CUSTOM_BLOCK".to_string(),
                        message: format!(
                            "El objeto '{}' llama al bloque custom '{}' que no está definido.",
                            object_id, name
                        ),
                        object_id: Some(object_id.to_string()),
                        scene_id: None,
                    });
                }
            }
            BlockKind::If {
                then_blocks,
                else_blocks,
                ..
            } => {
                validate_blocks(then_blocks, project, object_id, defined_customs, issues);
                validate_blocks(else_blocks, project, object_id, defined_customs, issues);
            }
            BlockKind::Repeat { body, .. } => {
                validate_blocks(body, project, object_id, defined_customs, issues);
            }
            _ => {}
        }
    }
}

