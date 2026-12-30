use egui::{Pos2, Rect, Vec2};
use rusti_player::project::BlockDef;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

pub const DEFAULT_COMMENT_WIDTH: f32 = 220.0;
pub const MIN_COMMENT_WIDTH: f32 = 140.0;
pub const DEFAULT_COMMENT_HEIGHT: f32 = 110.0;
pub const MIN_COMMENT_HEIGHT: f32 = 68.0;
pub const COMMENT_HEADER_H: f32 = 22.0;
pub const DEFAULT_COMMENT_COLOR: &str = "#EAB308";

pub const COMMENT_COLORS: [(&str, &str); 5] = [
    ("Ámbar", "#EAB308"),
    ("Azul", "#3B82F6"),
    ("Verde", "#10B981"),
    ("Rosa", "#EC4899"),
    ("Gris", "#64748B"),
];

fn default_width() -> f32 { DEFAULT_COMMENT_WIDTH }
fn default_height() -> f32 { DEFAULT_COMMENT_HEIGHT }
fn default_color() -> String { DEFAULT_COMMENT_COLOR.to_string() }

/// Envoltorio retrocompatible para serializar/deserializar `comments` en `blocks.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScriptCommentsDoc {
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub comments: HashMap<String, ScriptComment>,
}

/// Nota/comentario `//` anclado a un bloque o flotante en el lienzo de bloques.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptComment {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_id: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default = "default_width")]
    pub width: f32,
    #[serde(default = "default_height")]
    pub height: f32,
    #[serde(default)]
    pub minimized: bool,
    #[serde(default = "default_color")]
    pub color: String,
}

impl ScriptComment {
    pub fn sanitized(mut self, key: &str) -> Self {
        if self.id.is_empty() { self.id = key.to_string(); }
        if !self.x.is_finite() { self.x = 0.0; }
        if !self.y.is_finite() { self.y = 0.0; }
        self.width = if self.width.is_finite() { self.width.max(MIN_COMMENT_WIDTH) } else { DEFAULT_COMMENT_WIDTH };
        self.height = if self.height.is_finite() { self.height.max(MIN_COMMENT_HEIGHT) } else { DEFAULT_COMMENT_HEIGHT };
        if self.color.trim().is_empty() { self.color = DEFAULT_COMMENT_COLOR.to_string(); }
        self
    }

    pub fn display_height(&self) -> f32 {
        if self.minimized { COMMENT_HEADER_H } else { self.height.max(MIN_COMMENT_HEIGHT) }
    }
}

/// Estado transitorio de interacción UI para los comentarios `//`.
#[derive(Debug, Clone, Default)]
pub struct CommentUiState {
    pub dragging_id: Option<String>,
    pub drag_offset: Vec2,
    pub resizing_id: Option<String>,
    pub resize_start_ptr: Pos2,
    pub resize_start_size: Vec2,
    pub editing_text_id: Option<String>,
    pub focus_request_id: Option<String>,
    pub last_block_anchors: HashMap<String, Pos2>,
    pub last_rects: Vec<Rect>,
}

impl CommentUiState {
    pub fn is_editing(&self) -> bool { self.editing_text_id.is_some() }
    pub fn is_interacting(&self) -> bool {
        self.dragging_id.is_some() || self.resizing_id.is_some() || self.editing_text_id.is_some()
    }
    pub fn pointer_over_comment(&self, pos: Pos2) -> bool { self.last_rects.iter().any(|r| r.contains(pos)) }
    pub fn clear_runtime(&mut self) { *self = Self::default(); }
}

pub use crate::comments_ui::{parse_hex_color, show_comments_layer};

pub fn parse_comments_from_json(val: &Value) -> HashMap<String, ScriptComment> {
    let Some(cobj) = val.get("comments").and_then(Value::as_object) else { return HashMap::new() };
    let mut out = HashMap::new();
    for (k, v) in cobj {
        if let Ok(c) = serde_json::from_value::<ScriptComment>(v.clone()) {
            out.insert(k.clone(), c.sanitized(k));
        }
    }
    out
}

pub fn write_comments_to_json(out: &mut Map<String, Value>, comments: &HashMap<String, ScriptComment>) {
    if comments.is_empty() {
        out.remove("comments");
        return;
    }
    let mut sorted = Map::new();
    let mut keys: Vec<&String> = comments.keys().collect();
    keys.sort();
    for k in keys {
        let mut c = comments[k].clone().sanitized(k);
        c.x = (c.x * 10.0).round() / 10.0;
        c.y = (c.y * 10.0).round() / 10.0;
        c.width = (c.width * 10.0).round() / 10.0;
        c.height = (c.height * 10.0).round() / 10.0;
        if let Ok(v) = serde_json::to_value(&c) {
            sorted.insert(k.clone(), v);
        }
    }
    out.insert("comments".to_string(), Value::Object(sorted));
}

pub fn next_comment_id(comments: &HashMap<String, ScriptComment>) -> String {
    let mut n = comments.len() + 1;
    loop {
        let cand = format!("cmt_{}", n);
        if !comments.contains_key(&cand) { return cand; }
        n += 1;
    }
}

pub fn find_comment_id_for_block(comments: &HashMap<String, ScriptComment>, block_id: &str) -> Option<String> {
    let mut ids: Vec<&String> = comments.iter().filter(|(_, c)| c.block_id.as_deref() == Some(block_id)).map(|(k, _)| k).collect();
    ids.sort();
    ids.first().map(|s| (*s).clone())
}

pub fn add_block_comment(comments: &mut HashMap<String, ScriptComment>, block_id: &str, block_world_rect: Rect) -> String {
    let id = next_comment_id(comments);
    comments.insert(id.clone(), ScriptComment {
        id: id.clone(), block_id: Some(block_id.to_string()), text: String::new(),
        x: block_world_rect.max.x + 36.0, y: block_world_rect.min.y - 4.0,
        width: DEFAULT_COMMENT_WIDTH, height: DEFAULT_COMMENT_HEIGHT,
        minimized: false, color: DEFAULT_COMMENT_COLOR.to_string(),
    });
    id
}

pub fn add_floating_comment(comments: &mut HashMap<String, ScriptComment>, world_pos: Pos2) -> String {
    let id = next_comment_id(comments);
    comments.insert(id.clone(), ScriptComment {
        id: id.clone(), block_id: None, text: String::new(),
        x: world_pos.x, y: world_pos.y,
        width: DEFAULT_COMMENT_WIDTH, height: DEFAULT_COMMENT_HEIGHT,
        minimized: false, color: DEFAULT_COMMENT_COLOR.to_string(),
    });
    id
}

pub fn remove_comment_for_block(comments: &mut HashMap<String, ScriptComment>, block_id: &str) -> bool {
    let before = comments.len();
    comments.retain(|_, c| c.block_id.as_deref() != Some(block_id));
    comments.len() < before
}

/// Desvincula sin panics los comentarios cuyo bloque padre fue eliminado.
pub fn sync_orphaned_comments(comments: &mut HashMap<String, ScriptComment>, blocks: &HashMap<String, BlockDef>) -> bool {
    let mut changed = false;
    for c in comments.values_mut() {
        if let Some(ref bid) = c.block_id {
            if !blocks.contains_key(bid) {
                c.block_id = None;
                changed = true;
            }
        }
    }
    changed
}

pub fn focus_comment_pan(comment: &ScriptComment, canvas_rect: Rect, zoom: f32) -> Vec2 {
    let cx = comment.x + comment.width * 0.5;
    let cy = comment.y + comment.display_height() * 0.5;
    Vec2::new(canvas_rect.width() * 0.5 - cx * zoom, canvas_rect.height() * 0.5 - cy * zoom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn roundtrip_anchored_and_floating_comments_and_safe_orphan_cleanup() {
        let mut cmts = HashMap::new();
        let c1 = add_block_comment(&mut cmts, "blk_a", Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(120.0, 30.0)));
        cmts.get_mut(&c1).unwrap().text = "Lógica de salto".into();
        cmts.get_mut(&c1).unwrap().color = "#3B82F6".into();
        let c2 = add_floating_comment(&mut cmts, Pos2::new(300.0, 150.0));
        cmts.get_mut(&c2).unwrap().text = "TODO audio".into();
        cmts.get_mut(&c2).unwrap().minimized = true;

        let mut map = Map::new();
        map.insert("blk_a".into(), json!({"opcode": "motion_movesteps", "topLevel": true}));
        write_comments_to_json(&mut map, &cmts);
        let serialized = Value::Object(map);

        let parsed = parse_comments_from_json(&serialized);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[&c1].block_id.as_deref(), Some("blk_a"));
        assert_eq!(parsed[&c1].color, "#3B82F6");
        assert!(parsed[&c2].block_id.is_none() && parsed[&c2].minimized);

        // rusti-player ignora `comments` sin coste ni error.
        let blocks = rusti_player::project::parse_blocks(&serialized);
        assert_eq!(blocks.len(), 1);
        assert!(!blocks.contains_key("comments"));

        // Borrar el bloque padre desvincula sin panics.
        let empty_blocks = HashMap::new();
        let mut parsed_mut = parsed;
        assert!(sync_orphaned_comments(&mut parsed_mut, &empty_blocks));
        assert!(parsed_mut[&c1].block_id.is_none());
        assert_eq!(parsed_mut[&c1].text, "Lógica de salto");
    }
}
