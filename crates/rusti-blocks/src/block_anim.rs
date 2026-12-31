//! Smooth live-reload animations when external tools update or build blocks in the canvas.

use crate::layout::BlockLayout;
use egui::{Color32, Pos2, Rect, Rounding, Stroke, Vec2};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

pub const MOVE_DURATION_SECS: f64 = 0.42;
pub const SPAWN_DURATION_SECS: f64 = 0.48;
pub const SPAWN_STAGGER_SECS: f64 = 0.045;
pub const MAX_STAGGER_SECS: f64 = 0.65;

#[derive(Debug, Default, Clone)]
pub struct BlockAnimState {
    move_offsets: HashMap<String, (Vec2, f64)>,
    spawn_starts: HashMap<String, f64>,
    pub last_world_positions: HashMap<String, Pos2>,
}

impl BlockAnimState {
    pub fn clear(&mut self) {
        self.move_offsets.clear();
        self.spawn_starts.clear();
        self.last_world_positions.clear();
    }

    pub fn record_world_positions(&mut self, layouts_by_stack: &[(String, Vec<BlockLayout>)], offset: Vec2, zoom: f32) {
        self.last_world_positions.clear();
        let inv_z = 1.0 / zoom.max(0.01);
        for (_, list) in layouts_by_stack {
            collect_world_pos(list, offset, inv_z, &mut self.last_world_positions);
        }
    }

    /// Triggers smooth glide offsets for moved blocks and staggered pop/glow animations for new blocks.
    pub fn record_transition(
        &mut self,
        old_pos: &HashMap<String, Pos2>,
        old_blocks: &HashMap<String, BlockDef>,
        new_pos: &HashMap<String, Pos2>,
        new_blocks: &HashMap<String, BlockDef>,
        now: f64,
    ) {
        let mut new_ids: Vec<&String> = new_blocks.keys().filter(|id| !old_blocks.contains_key(*id)).collect();
        new_ids.sort();
        for (idx, id) in new_ids.into_iter().enumerate() {
            let delay = (idx as f64 * SPAWN_STAGGER_SECS).min(MAX_STAGGER_SECS);
            self.spawn_starts.insert(id.clone(), now + delay);
        }
        for (id, &np) in new_pos {
            if let Some(&op) = old_pos.get(id) {
                let delta = op - np;
                if delta.length_sq() > 1.0 {
                    self.move_offsets.insert(id.clone(), (delta, now));
                }
            }
        }
    }

    pub fn is_active(&self, now: f64) -> bool {
        self.move_offsets.values().any(|&(_, st)| now - st < MOVE_DURATION_SECS)
            || self.spawn_starts.values().any(|&st| now - st < SPAWN_DURATION_SECS)
    }

    pub fn prune(&mut self, now: f64) {
        self.move_offsets.retain(|_, &mut (_, st)| now - st < MOVE_DURATION_SECS);
        self.spawn_starts.retain(|_, &mut st| now - st < SPAWN_DURATION_SECS);
    }

    /// Returns temporary screen-space visual offset for a block during live glide/build animations.
    pub fn visual_offset(&self, id: &str, now: f64, zoom: f32) -> Vec2 {
        let mut out = Vec2::ZERO;
        if let Some(&(delta, start)) = self.move_offsets.get(id) {
            let u = ((now - start) / MOVE_DURATION_SECS).clamp(0.0, 1.0) as f32;
            let ease = 1.0 - (1.0 - u).powi(3);
            out += delta * (1.0 - ease) * zoom;
        }
        if let Some(&start) = self.spawn_starts.get(id) {
            let u = ((now - start) / SPAWN_DURATION_SECS).clamp(0.0, 1.0) as f32;
            let ease = 1.0 - (1.0 - u).powi(3);
            out.y += (1.0 - ease) * -14.0 * zoom;
        }
        out
    }

    /// Returns highlight glow strength `(0.0..=1.0)` for newly constructed blocks.
    pub fn glow_alpha(&self, id: &str, now: f64) -> f32 {
        let Some(&start) = self.spawn_starts.get(id) else { return 0.0 };
        if now < start { return 0.65; }
        let u = ((now - start) / SPAWN_DURATION_SECS).clamp(0.0, 1.0) as f32;
        (1.0 - u).powi(2)
    }

    pub fn paint_glow_halo(painter: &egui::Painter, rect: Rect, strength: f32, zoom: f32) {
        if strength <= 0.01 { return; }
        let a = (strength * 200.0).round() as u8;
        let col = Color32::from_rgba_unmultiplied(74, 222, 128, a);
        painter.rect_stroke(rect.expand(2.5 * zoom), Rounding::same(6.0 * zoom), Stroke::new(2.2 * zoom, col));
    }
}

pub fn offset_layouts(layouts: &[BlockLayout], anim: &BlockAnimState, now: f64, zoom: f32) -> Vec<BlockLayout> {
    layouts.iter().map(|item| {
        let mut copy = item.clone();
        copy.pos += anim.visual_offset(&copy.id, now, zoom);
        if !copy.sub1.is_empty() { copy.sub1 = offset_layouts(&copy.sub1, anim, now, zoom); }
        if !copy.sub2.is_empty() { copy.sub2 = offset_layouts(&copy.sub2, anim, now, zoom); }
        for br in &mut copy.extra_branches {
            if !br.blocks.is_empty() { br.blocks = offset_layouts(&br.blocks, anim, now, zoom); }
        }
        copy
    }).collect()
}

pub fn paint_active_glows(painter: &egui::Painter, layouts: &[BlockLayout], anim: &BlockAnimState, now: f64, zoom: f32) {
    for item in layouts {
        let g = anim.glow_alpha(&item.id, now);
        if g > 0.01 {
            let hdr = Rect::from_min_size(item.pos, Vec2::new(item.width, item.header_h));
            BlockAnimState::paint_glow_halo(painter, hdr, g, zoom);
        }
        if !item.sub1.is_empty() { paint_active_glows(painter, &item.sub1, anim, now, zoom); }
        if !item.sub2.is_empty() { paint_active_glows(painter, &item.sub2, anim, now, zoom); }
        for br in &item.extra_branches {
            if !br.blocks.is_empty() { paint_active_glows(painter, &br.blocks, anim, now, zoom); }
        }
    }
}

fn collect_world_pos(layouts: &[BlockLayout], offset: Vec2, inv_z: f32, out: &mut HashMap<String, Pos2>) {
    for item in layouts {
        out.insert(item.id.clone(), Pos2::new((item.pos.x - offset.x) * inv_z, (item.pos.y - offset.y) * inv_z));
        if !item.sub1.is_empty() { collect_world_pos(&item.sub1, offset, inv_z, out); }
        if !item.sub2.is_empty() { collect_world_pos(&item.sub2, offset, inv_z, out); }
        for br in &item.extra_branches {
            if !br.blocks.is_empty() { collect_world_pos(&br.blocks, offset, inv_z, out); }
        }
    }
}
