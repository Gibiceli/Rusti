use crate::blocks::ScriptFile;
use crate::scene::{ObjectDef, Scene, Value};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("TOML parse error in {path}: {source}")]
    TomlRead {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("TOML serialize error: {0}")]
    TomlWrite(#[from] toml::ser::Error),
    #[error("JSON error in {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectMode {
    Game2d,
    App,
}

impl Default for ProjectMode {
    fn default() -> Self {
        Self::Game2d
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub mode: ProjectMode,
    #[serde(default = "default_width")]
    pub viewport_width: u32,
    #[serde(default = "default_height")]
    pub viewport_height: u32,
    #[serde(default = "default_scene")]
    pub start_scene: String,
    #[serde(default)]
    pub globals: BTreeMap<String, Value>,
}

fn default_version() -> String {
    "0.1.0".to_string()
}
fn default_width() -> u32 {
    960
}
fn default_height() -> u32 {
    540
}
fn default_scene() -> String {
    "main".to_string()
}

/// Complete in-memory representation of a Rusti project folder.
#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub manifest: ProjectManifest,
    pub scenes: BTreeMap<String, Scene>,
    pub objects: BTreeMap<String, ObjectDef>,
    pub scripts: BTreeMap<String, ScriptFile>,
}

impl Project {
    pub fn load(root: impl AsRef<Path>) -> Result<Self, ProjectError> {
        let root = root.as_ref().to_path_buf();
        let manifest_path = root.join("rusti.toml");
        let manifest_raw = fs::read_to_string(&manifest_path).map_err(|source| ProjectError::Io {
            path: manifest_path.clone(),
            source,
        })?;
        let manifest: ProjectManifest =
            toml::from_str(&manifest_raw).map_err(|source| ProjectError::TomlRead {
                path: manifest_path,
                source,
            })?;

        let mut scenes = BTreeMap::new();
        let scenes_dir = root.join("scenes");
        if scenes_dir.is_dir() {
            for entry in fs::read_dir(&scenes_dir).map_err(|source| ProjectError::Io {
                path: scenes_dir.clone(),
                source,
            })? {
                let path = entry
                    .map_err(|source| ProjectError::Io {
                        path: scenes_dir.clone(),
                        source,
                    })?
                    .path();
                if path.extension().and_then(|e| e.to_str()) == Some("json") {
                    let raw = fs::read_to_string(&path).map_err(|source| ProjectError::Io {
                        path: path.clone(),
                        source,
                    })?;
                    let scene: Scene =
                        serde_json::from_str(&raw).map_err(|source| ProjectError::Json {
                            path: path.clone(),
                            source,
                        })?;
                    scenes.insert(scene.id.clone(), scene);
                }
            }
        }

        let mut objects = BTreeMap::new();
        let objects_dir = root.join("objects");
        if objects_dir.is_dir() {
            for entry in fs::read_dir(&objects_dir).map_err(|source| ProjectError::Io {
                path: objects_dir.clone(),
                source,
            })? {
                let path = entry
                    .map_err(|source| ProjectError::Io {
                        path: objects_dir.clone(),
                        source,
                    })?
                    .path();
                if path.extension().and_then(|e| e.to_str()) == Some("json") {
                    let raw = fs::read_to_string(&path).map_err(|source| ProjectError::Io {
                        path: path.clone(),
                        source,
                    })?;
                    let obj: ObjectDef =
                        serde_json::from_str(&raw).map_err(|source| ProjectError::Json {
                            path: path.clone(),
                            source,
                        })?;
                    objects.insert(obj.id.clone(), obj);
                }
            }
        }

        let mut scripts = BTreeMap::new();
        let scripts_dir = root.join("scripts");
        if scripts_dir.is_dir() {
            for entry in fs::read_dir(&scripts_dir).map_err(|source| ProjectError::Io {
                path: scripts_dir.clone(),
                source,
            })? {
                let path = entry
                    .map_err(|source| ProjectError::Io {
                        path: scripts_dir.clone(),
                        source,
                    })?
                    .path();
                if path.extension().and_then(|e| e.to_str()) == Some("json") {
                    let raw = fs::read_to_string(&path).map_err(|source| ProjectError::Io {
                        path: path.clone(),
                        source,
                    })?;
                    let script: ScriptFile =
                        serde_json::from_str(&raw).map_err(|source| ProjectError::Json {
                            path: path.clone(),
                            source,
                        })?;
                    scripts.insert(script.object_id.clone(), script);
                }
            }
        }

        Ok(Self {
            root,
            manifest,
            scenes,
            objects,
            scripts,
        })
    }

    pub fn save(&self) -> Result<(), ProjectError> {
        let scenes_dir = self.root.join("scenes");
        let objects_dir = self.root.join("objects");
        let scripts_dir = self.root.join("scripts");
        let assets_dir = self.root.join("assets");

        for dir in [&self.root, &scenes_dir, &objects_dir, &scripts_dir, &assets_dir] {
            fs::create_dir_all(dir).map_err(|source| ProjectError::Io {
                path: dir.clone(),
                source,
            })?;
        }

        let manifest_path = self.root.join("rusti.toml");
        let manifest_raw = toml::to_string_pretty(&self.manifest)?;
        fs::write(&manifest_path, manifest_raw).map_err(|source| ProjectError::Io {
            path: manifest_path,
            source,
        })?;

        for (id, scene) in &self.scenes {
            let path = scenes_dir.join(format!("{}.scene.json", id));
            let raw = serde_json::to_string_pretty(scene).map_err(|source| ProjectError::Json {
                path: path.clone(),
                source,
            })?;
            fs::write(&path, raw).map_err(|source| ProjectError::Io { path, source })?;
        }

        for (id, obj) in &self.objects {
            let path = objects_dir.join(format!("{}.obj.json", id));
            let raw = serde_json::to_string_pretty(obj).map_err(|source| ProjectError::Json {
                path: path.clone(),
                source,
            })?;
            fs::write(&path, raw).map_err(|source| ProjectError::Io { path, source })?;
        }

        for (id, script) in &self.scripts {
            let path = scripts_dir.join(format!("{}.blocks.json", id));
            let raw =
                serde_json::to_string_pretty(script).map_err(|source| ProjectError::Json {
                    path: path.clone(),
                    source,
                })?;
            fs::write(&path, raw).map_err(|source| ProjectError::Io { path, source })?;
        }

        Ok(())
    }

    pub fn remove_object(&mut self, object_id: &str) -> bool {
        let existed = self.objects.remove(object_id).is_some();
        self.scripts.remove(object_id);
        for scene in self.scenes.values_mut() {
            scene.objects.retain(|id| id != object_id);
        }
        let obj_path = self.root.join("objects").join(format!("{}.obj.json", object_id));
        let script_path = self.root.join("scripts").join(format!("{}.blocks.json", object_id));
        let _ = fs::remove_file(obj_path);
        let _ = fs::remove_file(script_path);
        existed
    }
}

