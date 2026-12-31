use crate::animation::{AnimState, AnimationDef};
use crate::bytecode::VarStore;
use crate::project::{BlockDef, CategoryCollisionDef, CostumeRef, HitboxConfig, NamedHitbox, SpriteDef};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone)]
pub struct ObjectTemplate {
    pub template_idx: usize, pub name: String, pub is_stage: bool, pub spawn_on_start: bool,
    pub hitbox: HitboxConfig, pub hitboxes: Vec<NamedHitbox>,
    pub x: f32, pub y: f32, pub size_pct: f32, pub direction: f32,
    pub visible: bool, pub depth: i32, pub current_costume: usize, pub rotation_style: String,
    pub tags: Vec<String>, pub variables: HashMap<String, Value>,
    pub costumes: Vec<CostumeRef>, pub animations: Vec<AnimationDef>, pub blocks: HashMap<String, BlockDef>,
    pub uses_rml: bool, pub category_defs: Vec<CategoryCollisionDef>,
}

impl ObjectTemplate {
    pub fn from_sprite_def(template_idx: usize, def: &SpriteDef) -> Self {
        Self {
            template_idx, name: def.name.clone(), is_stage: def.is_stage,
            spawn_on_start: def.is_stage || def.spawn_on_start,
            hitbox: def.hitbox.clone(), hitboxes: def.hitboxes.clone(),
            x: def.x, y: def.y, size_pct: def.size, direction: def.direction,
            visible: def.visible, depth: def.layer_order,
            current_costume: def.current_costume, rotation_style: def.rotation_style.clone(),
            tags: def.tags.clone(), variables: def.variables.clone(),
            costumes: def.costumes.clone(), animations: def.animations.clone(), blocks: def.blocks.clone(),
            uses_rml: def.rml_sprite.is_some(), category_defs: def.category_defs.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Instance {
    pub id: u64, pub template_idx: usize, pub template_name: String, pub is_stage: bool,
    pub hitbox: HitboxConfig, pub hitbox_enabled: bool, pub hitboxes: Vec<NamedHitbox>,
    pub active_pivot: Option<(f32, f32)>,
    pub x: f32, pub y: f32, pub direction: f32, pub size_pct: f32, pub visible: bool, pub depth: i32,
    pub alpha: f32, pub scale_x: f32, pub scale_y: f32, pub blend_mode: crate::draw_2d::BlendMode,
    pub tint: [f32; 3], pub flash_color: [f32; 3], pub flash_amount: f32, pub flash_timer: f32, pub flash_duration: f32,
    pub nine_slice: Option<crate::nineslice::NineSlice>, pub current_costume: usize, pub anim: AnimState,
    pub rotation_style: String, pub tags: Vec<String>, pub variables: VarStore,
    pub parent_id: Option<u64>, pub local_offset: (f32, f32), pub inherit_rotation: bool, pub destroy_with_parent: bool,
    pub create_event_fired: bool, pub last_event_data: Value, pub last_event_return: Value,
    pub last_move_collided: bool, pub last_raycast: Option<crate::physics_ext::RaycastHit>,
    pub text_style: crate::text_style::TextStyle, pub pen: crate::pen_canvas::PenState, pub fx: Option<Box<crate::sprite_fx::SpriteFxState>>,
}

impl Instance {
    pub fn from_template(id: u64, tpl: &ObjectTemplate, x: f32, y: f32) -> Self {
        let mut inst = Self {
            id, template_idx: tpl.template_idx, template_name: tpl.name.clone(),
            is_stage: tpl.is_stage, hitbox: tpl.hitbox.clone(), hitbox_enabled: true,
            hitboxes: tpl.hitboxes.clone(), active_pivot: None, x, y, direction: tpl.direction,
            size_pct: tpl.size_pct, visible: tpl.visible, depth: tpl.depth,
            alpha: 1.0, scale_x: 1.0, scale_y: 1.0, blend_mode: crate::draw_2d::BlendMode::Normal, tint: [1.0, 1.0, 1.0],
            flash_color: [1.0, 1.0, 1.0], flash_amount: 0.0, flash_timer: 0.0, flash_duration: 0.0,
            nine_slice: None, current_costume: tpl.current_costume, anim: AnimState::default(),
            rotation_style: tpl.rotation_style.clone(), tags: tpl.tags.clone(),
            variables: VarStore::from(tpl.variables.clone()), parent_id: None, local_offset: (0.0, 0.0),
            inherit_rotation: false, destroy_with_parent: false, create_event_fired: false,
            last_event_data: Value::Null, last_event_return: Value::Null,
            last_move_collided: false, last_raycast: None,
            text_style: crate::text_style::TextStyle::default(),
            pen: crate::pen_canvas::PenState::default(), fx: None,
        };
        if tpl.uses_rml {
            if let Some(cd) = tpl.category_defs.iter().find(|c| c.name.eq_ignore_ascii_case("default")).or_else(|| tpl.category_defs.first()) {
                inst.active_pivot = Some(cd.pivot);
                inst.hitbox = cd.hitbox.clone();
                inst.hitboxes = cd.sensors.clone();
                inst.anim.current_anim = Some(cd.name.clone());
                if let Some(anim) = tpl.animations.iter().find(|a| a.name.eq_ignore_ascii_case(&cd.name)) {
                    if let Some(crate::animation::AnimFrameRef::Costume(ci)) = anim.frames.first() {
                        inst.current_costume = *ci;
                    }
                }
            } else {
                inst.hitbox = HitboxConfig::default();
                inst.hitboxes.clear();
                inst.current_costume = 0;
            }
        }
        inst
    }

    pub fn add_tag(&mut self, tag: &str) { let t = tag.trim(); if !t.is_empty() && !self.has_tag(t) { self.tags.push(t.to_string()); } }
    pub fn remove_tag(&mut self, tag: &str) { let t = tag.trim(); self.tags.retain(|s| !s.eq_ignore_ascii_case(t)); }
    pub fn has_tag(&self, tag: &str) -> bool { let t = tag.trim(); !t.is_empty() && self.tags.iter().any(|s| s.eq_ignore_ascii_case(t)) }
    #[inline]
    pub fn flip_x_lr(&self) -> bool { self.rotation_style == "left-right" && self.direction < 0.0 }
}
#[derive(Debug, Clone)]
pub enum DeferredOp {
    Create { id: u64, template_name: String, x: f32, y: f32 },
    Destroy { id: u64 },
}

#[derive(Debug, Clone)]
pub struct InstancePool {
    pub items: HashMap<u64, Instance>,
    by_template: HashMap<usize, Vec<u64>>,
    next_id: u64,
    pub deferred: Vec<DeferredOp>,
    pub pending_init: HashMap<u64, Vec<(bool, String, Value)>>,
    pub last_created_id: u64,
}

impl Default for InstancePool {
    fn default() -> Self {
        Self::new()
    }
}

impl InstancePool {
    pub fn new() -> Self {
        Self { items: HashMap::new(), by_template: HashMap::new(), next_id: 1, deferred: Vec::new(), pending_init: HashMap::new(), last_created_id: 0 }
    }

    pub fn clear(&mut self) {
        self.items.clear(); self.by_template.clear(); self.next_id = 1; self.deferred.clear(); self.pending_init.clear(); self.last_created_id = 0;
    }

    /// Clears active instances and deferred ops while keeping `next_id` monotonic across room changes.
    pub fn clear_keep_ids(&mut self) {
        self.items.clear(); self.by_template.clear(); self.deferred.clear(); self.pending_init.clear(); self.last_created_id = 0;
    }

    #[inline]
    fn track_template(&mut self, tpl_idx: usize, id: u64) {
        let bucket = self.by_template.entry(tpl_idx).or_default();
        if let Err(pos) = bucket.binary_search(&id) { bucket.insert(pos, id); }
    }

    #[inline]
    pub fn remove(&mut self, id: u64) -> Option<Instance> {
        let inst = self.items.remove(&id)?;
        if let Some(bucket) = self.by_template.get_mut(&inst.template_idx) {
            if let Ok(pos) = bucket.binary_search(&id) { bucket.remove(pos); }
        }
        Some(inst)
    }

    #[inline]
    pub fn live_ids_by_template(&self, tpl_idx: usize) -> &[u64] {
        self.by_template.get(&tpl_idx).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn spawn_immediate(&mut self, tpl: &ObjectTemplate, x: f32, y: f32) -> u64 {
        let id = self.alloc_id();
        self.items.insert(id, Instance::from_template(id, tpl, x, y));
        self.track_template(tpl.template_idx, id);
        self.last_created_id = id;
        id
    }

    pub fn insert_reserved(&mut self, id: u64, tpl: &ObjectTemplate, x: f32, y: f32) {
        if let Some(prev) = self.items.insert(id, Instance::from_template(id, tpl, x, y)) {
            if prev.template_idx != tpl.template_idx {
                if let Some(b) = self.by_template.get_mut(&prev.template_idx) {
                    if let Ok(p) = b.binary_search(&id) { b.remove(p); }
                }
            }
        }
        self.track_template(tpl.template_idx, id);
    }

    pub fn queue_create(&mut self, template_name: String, x: f32, y: f32) -> u64 {
        let id = self.alloc_id();
        self.last_created_id = id;
        self.deferred.push(DeferredOp::Create { id, template_name, x, y });
        id
    }

    pub fn queue_destroy(&mut self, id: u64) {
        self.deferred.push(DeferredOp::Destroy { id });
    }

    pub fn exists(&self, id: u64) -> bool {
        self.items.contains_key(&id)
    }

    pub fn count_by_template(&self, template_name: &str) -> usize {
        let target = template_name.trim();
        if target.is_empty() {
            return self.items.values().filter(|i| !i.is_stage).count();
        }
        self.items
            .values()
            .filter(|i| !i.is_stage && i.template_name.eq_ignore_ascii_case(target))
            .count()
    }

    pub fn sorted_ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self.items.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    pub fn render_order_ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self.items.keys().copied().collect();
        ids.sort_by_key(|id| {
            let inst = &self.items[id];
            (inst.depth, inst.id)
        });
        ids
    }

    /// Assigns `parent_id` to `child_id`, rejecting self-parenting, missing IDs, and cycles.
    pub fn set_parent(
        &mut self,
        child_id: u64,
        parent_id: u64,
        local_offset: (f32, f32),
        inherit_rotation: bool,
        destroy_with_parent: bool,
    ) -> bool {
        if child_id == parent_id
            || !self.items.contains_key(&child_id)
            || !self.items.contains_key(&parent_id)
        {
            return false;
        }
        // Walk ancestors of parent_id to prevent cycles.
        let mut cur = Some(parent_id);
        let mut seen = HashSet::new();
        while let Some(id) = cur {
            if id == child_id || !seen.insert(id) {
                return false;
            }
            cur = self.items.get(&id).and_then(|i| i.parent_id);
        }
        if let Some(child) = self.items.get_mut(&child_id) {
            child.parent_id = Some(parent_id);
            child.local_offset = local_offset;
            child.inherit_rotation = inherit_rotation;
            child.destroy_with_parent = destroy_with_parent;
        }
        true
    }

    pub fn detach_parent(&mut self, child_id: u64) {
        if let Some(child) = self.items.get_mut(&child_id) {
            child.parent_id = None;
            child.inherit_rotation = false;
            child.destroy_with_parent = false;
        }
    }

    /// Updates world transforms parent -> child by BFS levels from root instances.
    pub fn update_hierarchy(&mut self) {
        if !self.items.values().any(|i| i.parent_id.is_some()) { return; }
        let mut children_map: HashMap<u64, Vec<u64>> = HashMap::new();
        let mut roots = Vec::new();
        for inst in self.items.values() {
            match inst.parent_id {
                Some(pid) if self.items.contains_key(&pid) => {
                    children_map.entry(pid).or_default().push(inst.id);
                }
                _ => roots.push(inst.id),
            }
        }
        roots.sort_unstable();
        for kids in children_map.values_mut() {
            kids.sort_unstable();
        }
        let mut queue: VecDeque<u64> = roots.into_iter().collect();
        let mut visited = HashSet::new();
        while let Some(pid) = queue.pop_front() {
            if !visited.insert(pid) {
                continue;
            }
            let Some((px, py, pdir)) = self.items.get(&pid).map(|p| (p.x, p.y, p.direction)) else {
                continue;
            };
            let Some(kids) = children_map.get(&pid) else {
                continue;
            };
            let rad = (90.0 - pdir).to_radians();
            let (cos, sin) = (rad.cos(), rad.sin());
            for &cid in kids {
                if let Some(child) = self.items.get_mut(&cid) {
                    let (ox, oy) = child.local_offset;
                    if child.inherit_rotation {
                        child.x = px + ox * cos - oy * sin;
                        child.y = py + ox * sin + oy * cos;
                        child.direction = pdir;
                    } else {
                        child.x = px + ox;
                        child.y = py + oy;
                    }
                }
                queue.push_back(cid);
            }
        }
    }

    /// Returns all instance IDs to destroy starting from `root_id` (following `destroy_with_parent`).
    /// Unlinks surviving children whose `destroy_with_parent` is `false`.
    pub fn collect_destroy_cascade(&mut self, root_id: u64) -> Vec<u64> {
        if !self.items.contains_key(&root_id) {
            return Vec::new();
        }
        let mut children_map: HashMap<u64, Vec<u64>> = HashMap::new();
        for inst in self.items.values() {
            if let Some(pid) = inst.parent_id {
                children_map.entry(pid).or_default().push(inst.id);
            }
        }
        for kids in children_map.values_mut() {
            kids.sort_unstable();
        }
        let mut victims = Vec::new();
        let mut seen = HashSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(root_id);
        seen.insert(root_id);
        while let Some(id) = queue.pop_front() {
            victims.push(id);
            if let Some(kids) = children_map.get(&id) {
                for &cid in kids {
                    let cascade = self.items.get(&cid).is_some_and(|c| c.destroy_with_parent);
                    if cascade {
                        if seen.insert(cid) {
                            queue.push_back(cid);
                        }
                    } else if let Some(child) = self.items.get_mut(&cid) {
                        child.parent_id = None;
                    }
                }
            }
        }
        victims
    }
}

