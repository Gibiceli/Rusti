use eframe::egui::Pos2;
use rusti_player::project::{parse_blocks, BlockDef, HitboxConfig, SpriteDef};
use rusti_player::rml::RmlSprite;
use rusti_player::rooms::RoomDef;
use rusti_player::tilemap::TilemapData;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

pub const MAX_HISTORY_STEPS: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum HistoryScope {
    Script(PathBuf),
    Hitbox(String),
    Inspector(String),
    Costume(String),
    Room(String),
    Tilemap(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct InspectorSnapshot {
    pub x: f32,
    pub y: f32,
    pub size_pct: f32,
    pub direction: f32,
    pub visible: bool,
}

impl InspectorSnapshot {
    pub fn from_sprite(def: &SpriteDef) -> Self {
        Self {
            x: def.x,
            y: def.y,
            size_pct: def.size,
            direction: def.direction,
            visible: def.visible,
        }
    }

    pub fn apply_to(&self, def: &mut SpriteDef) {
        def.x = self.x;
        def.y = self.y;
        def.size = self.size_pct;
        def.direction = self.direction;
        def.visible = self.visible;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HistorySnapshot {
    Script(Value),
    Hitbox(HitboxConfig),
    Inspector(InspectorSnapshot),
    SpriteRml(RmlSprite),
    Room(RoomDef),
    Tilemap(TilemapData),
}

pub fn encode_script_snapshot_full(
    blocks: &HashMap<String, BlockDef>,
    positions: &HashMap<String, Pos2>,
    comments: &HashMap<String, rusti_blocks::comments::ScriptComment>,
) -> HistorySnapshot {
    let mut bmap = serde_json::Map::new();
    let mut ids: Vec<&String> = blocks.keys().collect();
    ids.sort();
    for id in ids {
        let b = &blocks[id];
        bmap.insert(
            id.clone(),
            json!({
                "opcode": b.opcode,
                "next": b.next,
                "parent": b.parent,
                "inputs": b.inputs,
                "fields": b.fields,
                "shadow": b.shadow,
                "topLevel": b.top_level,
                "collapsed": b.collapsed,
            }),
        );
    }
    let mut pmap = serde_json::Map::new();
    let mut pids: Vec<&String> = positions.keys().collect();
    pids.sort();
    for id in pids {
        let p = positions[id];
        pmap.insert(id.clone(), json!([(p.x * 10.0).round() / 10.0, (p.y * 10.0).round() / 10.0]));
    }
    let mut root = serde_json::Map::new();
    root.insert("blocks".into(), Value::Object(bmap));
    root.insert("positions".into(), Value::Object(pmap));
    rusti_blocks::comments::write_comments_to_json(&mut root, comments);
    HistorySnapshot::Script(Value::Object(root))
}

pub fn decode_script_snapshot_full(
    val: &Value,
) -> (HashMap<String, BlockDef>, HashMap<String, Pos2>, HashMap<String, rusti_blocks::comments::ScriptComment>) {
    let cmts = rusti_blocks::comments::parse_comments_from_json(val);
    if let (Some(bval), Some(pval)) = (val.get("blocks"), val.get("positions")) {
        let mut pos = HashMap::new();
        if let Some(pobj) = pval.as_object() {
            for (id, arr) in pobj {
                if let Some(a) = arr.as_array() {
                    if a.len() >= 2 {
                        let x = a[0].as_f64().unwrap_or(0.0) as f32;
                        let y = a[1].as_f64().unwrap_or(0.0) as f32;
                        pos.insert(id.clone(), Pos2::new(x, y));
                    }
                }
            }
        }
        return (parse_blocks(bval), pos, cmts);
    }
    (parse_blocks(val), HashMap::new(), cmts)
}

#[allow(dead_code)]
pub fn decode_script_snapshot(val: &Value) -> (HashMap<String, BlockDef>, HashMap<String, Pos2>) {
    let (b, p, _) = decode_script_snapshot_full(val);
    (b, p)
}

#[derive(Debug, Clone, Default)]
pub struct UndoStack {
    undo: VecDeque<HistorySnapshot>,
    redo: VecDeque<HistorySnapshot>,
}

impl UndoStack {
    pub fn record_step(&mut self, before: HistorySnapshot, after: &HistorySnapshot) -> bool {
        if &before == after {
            return false;
        }
        if self.undo.len() >= MAX_HISTORY_STEPS {
            self.undo.pop_front();
        }
        self.undo.push_back(before);
        self.redo.clear();
        true
    }

    pub fn undo(&mut self, current: HistorySnapshot) -> Option<HistorySnapshot> {
        let prev = self.undo.pop_back()?;
        if self.redo.len() >= MAX_HISTORY_STEPS {
            self.redo.pop_front();
        }
        self.redo.push_back(current);
        Some(prev)
    }

    pub fn redo(&mut self, current: HistorySnapshot) -> Option<HistorySnapshot> {
        let next = self.redo.pop_back()?;
        if self.undo.len() >= MAX_HISTORY_STEPS {
            self.undo.pop_front();
        }
        self.undo.push_back(current);
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    #[cfg(test)]
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }
}

#[derive(Debug, Clone, Default)]
pub struct HistoryManager {
    stacks: HashMap<HistoryScope, UndoStack>,
}

impl HistoryManager {
    pub fn record(&mut self, scope: HistoryScope, before: HistorySnapshot, after: &HistorySnapshot) -> bool {
        self.stacks.entry(scope).or_default().record_step(before, after)
    }

    pub fn undo(&mut self, scope: &HistoryScope, current: HistorySnapshot) -> Option<HistorySnapshot> {
        self.stacks.get_mut(scope)?.undo(current)
    }

    pub fn redo(&mut self, scope: &HistoryScope, current: HistorySnapshot) -> Option<HistorySnapshot> {
        self.stacks.get_mut(scope)?.redo(current)
    }

    pub fn can_undo(&self, scope: &HistoryScope) -> bool {
        self.stacks.get(scope).is_some_and(UndoStack::can_undo)
    }

    pub fn can_redo(&self, scope: &HistoryScope) -> bool {
        self.stacks.get(scope).is_some_and(UndoStack::can_redo)
    }

    #[cfg(test)]
    pub fn undo_len(&self, scope: &HistoryScope) -> usize {
        self.stacks.get(scope).map_or(0, UndoStack::undo_len)
    }

    pub fn clear_all(&mut self) {
        self.stacks.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_scopes_script_a_script_b_and_hitbox() {
        let mut hist = HistoryManager::default();
        let scope_a = HistoryScope::Script(PathBuf::from("objects/Player/blocks.json"));
        let scope_b = HistoryScope::Script(PathBuf::from("objects/Player/scripts/col.blocks.json"));
        let scope_hb = HistoryScope::Hitbox("Player".to_string());

        let mut state_a = HistorySnapshot::Script(json!({ "step": 0 }));
        let mut state_b = HistorySnapshot::Script(json!({ "col": "init" }));
        let mut state_hb = HistorySnapshot::Hitbox(HitboxConfig {
            shape: "box".into(),
            width: 28.0,
            height: 28.0,
            ..Default::default()
        });

        let next_a = HistorySnapshot::Script(json!({ "step": 1 }));
        assert!(hist.record(scope_a.clone(), state_a.clone(), &next_a));
        state_a = next_a;

        let next_b = HistorySnapshot::Script(json!({ "col": "edited" }));
        assert!(hist.record(scope_b.clone(), state_b.clone(), &next_b));
        state_b = next_b;

        let next_hb = HistorySnapshot::Hitbox(HitboxConfig {
            shape: "circle".into(),
            radius: 18.0,
            ..Default::default()
        });
        assert!(hist.record(scope_hb.clone(), state_hb.clone(), &next_hb));
        state_hb = next_hb;

        // Undo in Script A MUST NOT touch Script B or Hitbox
        state_a = hist.undo(&scope_a, state_a).expect("undo A");
        assert_eq!(state_a, HistorySnapshot::Script(json!({ "step": 0 })));
        assert_eq!(state_b, HistorySnapshot::Script(json!({ "col": "edited" })));
        assert_eq!(
            state_hb,
            HistorySnapshot::Hitbox(HitboxConfig { shape: "circle".into(), radius: 18.0, ..Default::default() })
        );
        assert!(!hist.can_undo(&scope_a));
        assert!(hist.can_redo(&scope_a));
        assert!(hist.can_undo(&scope_b));
        assert!(hist.can_undo(&scope_hb));
    }

    #[test]
    fn new_action_clears_redo_stack() {
        let mut hist = HistoryManager::default();
        let scope = HistoryScope::Script(PathBuf::from("objects/Player/blocks.json"));
        let s0 = HistorySnapshot::Script(json!({ "v": 0 }));
        let s1 = HistorySnapshot::Script(json!({ "v": 1 }));
        let s2 = HistorySnapshot::Script(json!({ "v": 2 }));
        let s3 = HistorySnapshot::Script(json!({ "v": 3 }));

        hist.record(scope.clone(), s0.clone(), &s1);
        hist.record(scope.clone(), s1.clone(), &s2);
        let cur = hist.undo(&scope, s2).unwrap();
        assert_eq!(cur, s1);
        assert!(hist.can_redo(&scope));

        // Recording a new action from s1 -> s3 must wipe redo
        assert!(hist.record(scope.clone(), cur, &s3));
        assert!(!hist.can_redo(&scope));
        assert_eq!(hist.undo(&scope, s3), Some(s1));
        assert_eq!(hist.undo(&scope, HistorySnapshot::Script(json!({ "v": 1 }))), Some(s0));
    }

    #[test]
    fn enforces_max_80_steps_discarding_oldest() {
        let mut hist = HistoryManager::default();
        let scope = HistoryScope::Inspector("Player".to_string());
        let mk = |i: usize| {
            HistorySnapshot::Inspector(InspectorSnapshot {
                x: i as f32,
                y: 0.0,
                size_pct: 100.0,
                direction: 90.0,
                visible: true,
            })
        };

        let mut cur = mk(0);
        for i in 1..=95 {
            let next = mk(i);
            hist.record(scope.clone(), cur, &next);
            cur = next;
        }
        assert_eq!(hist.undo_len(&scope), MAX_HISTORY_STEPS);

        let mut steps = 0usize;
        while let Some(prev) = hist.undo(&scope, cur.clone()) {
            cur = prev;
            steps += 1;
        }
        assert_eq!(steps, 80);
        // 95 - 80 = 15 (snapshots 0..14 were discarded as oldest)
        assert_eq!(cur, mk(15));
    }
}

