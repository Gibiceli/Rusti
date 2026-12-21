use crate::instances::Instance;
use crate::vm::RustiEngine;
use serde_json::{json, Value};

impl RustiEngine {
    pub fn instance_create(&mut self, template_name: &str, x: f32, y: f32) -> Option<u64> {
        let tpl_idx = self.find_template_idx(template_name)?;
        let canonical = self.templates[tpl_idx].name.clone();
        Some(self.pool.queue_create(canonical, x, y))
    }

    pub fn instance_destroy(&mut self, id: u64) {
        self.pool.queue_destroy(id);
    }

    pub fn instance_exists(&self, id: u64) -> bool {
        self.pool.exists(id)
    }

    pub fn instance_count(&self, template_name: &str) -> usize {
        self.pool.count_by_template(template_name)
    }

    pub fn last_created_instance_id(&self) -> u64 {
        self.pool.last_created_id
    }

    pub fn get_instance(&self, id: u64) -> Option<&Instance> {
        self.pool.items.get(&id)
    }

    pub fn get_instance_mut(&mut self, id: u64) -> Option<&mut Instance> {
        self.pool.items.get_mut(&id)
    }

    pub fn instance_set_parent(
        &mut self,
        child_id: u64,
        parent_id: u64,
        local_offset: (f32, f32),
        inherit_rotation: bool,
        destroy_with_parent: bool,
    ) -> bool {
        self.pool.set_parent(child_id, parent_id, local_offset, inherit_rotation, destroy_with_parent)
    }

    pub fn instance_detach_parent(&mut self, child_id: u64) {
        self.pool.detach_parent(child_id);
    }

    pub fn instance_add_tag(&mut self, id: u64, tag: &str) {
        if let Some(inst) = self.pool.items.get_mut(&id) {
            inst.add_tag(tag);
        }
    }

    pub fn instance_remove_tag(&mut self, id: u64, tag: &str) {
        if let Some(inst) = self.pool.items.get_mut(&id) {
            inst.remove_tag(tag);
        }
    }

    pub fn instance_has_tag(&self, id: u64, tag: &str) -> bool {
        self.pool.items.get(&id).is_some_and(|i| i.has_tag(tag))
    }

    pub fn instance_set_depth(&mut self, id: u64, depth: i32) {
        if let Some(inst) = self.pool.items.get_mut(&id) {
            inst.depth = depth;
        }
    }

    pub fn snapshot_json(&self) -> Value {
        let ids = self.pool.render_order_ids();
        let sprites_json: Vec<Value> = ids
            .iter()
            .map(|id| &self.pool.items[id])
            .filter(|s| !s.is_stage)
            .map(|s| {
                json!({
                    "id": s.id,
                    "name": s.template_name,
                    "templateName": s.template_name,
                    "x": (s.x * 100.0).round() / 100.0,
                    "y": (s.y * 100.0).round() / 100.0,
                    "size": s.size_pct,
                    "direction": (s.direction * 100.0).round() / 100.0,
                    "visible": s.visible,
                    "depth": s.depth,
                    "tags": s.tags,
                    "parentId": s.parent_id,
                    "hitboxShape": s.hitbox.shape,
                    "variables": s.variables
                })
            })
            .collect();
        json!({
            "project": self.project.name,
            "ticks": self.tick_count,
            "elapsed": (self.elapsed * 1000.0).round() / 1000.0,
            "fps": self.smooth_fps.round(),
            "camera": {
                "x": (self.camera.x * 100.0).round() / 100.0,
                "y": (self.camera.y * 100.0).round() / 100.0,
                "dir": self.camera.dir,
                "zoomPercent": (self.camera.scale * 10000.0).round() / 100.0
            },
            "activeThreads": self.threads.len(),
            "sprites": sprites_json
        })
    }
}

