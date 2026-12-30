use crate::vm::RustiEngine;
use crate::vm_helpers::SpriteState;

impl RustiEngine {
    pub(crate) fn apply_external_sprite_edits(&mut self) {
        for (sp, base) in self.sprites.iter().zip(self.sprites_baseline.iter()) {
            if sp.instance_id == 0 || sp.instance_id != base.instance_id {
                continue;
            }
            let Some(inst) = self.pool.items.get_mut(&sp.instance_id) else {
                continue;
            };
            if sp.x != base.x { inst.x = sp.x; }
            if sp.y != base.y { inst.y = sp.y; }
            if sp.direction != base.direction { inst.direction = sp.direction; }
            if sp.size != base.size { inst.size_pct = sp.size; }
            if sp.visible != base.visible { inst.visible = sp.visible; }
            if sp.layer_order != base.layer_order { inst.depth = sp.layer_order; }
            if sp.alpha != base.alpha { inst.alpha = sp.alpha.clamp(0.0, 1.0); }
            if sp.scale_x != base.scale_x { inst.scale_x = sp.scale_x; }
            if sp.scale_y != base.scale_y { inst.scale_y = sp.scale_y; }
            if sp.blend_mode != base.blend_mode { inst.blend_mode = sp.blend_mode; }
            if sp.tint != base.tint { inst.tint = sp.tint; }
            if sp.flash_color != base.flash_color { inst.flash_color = sp.flash_color; }
            if sp.flash_amount != base.flash_amount { inst.flash_amount = sp.flash_amount.clamp(0.0, 1.0); }
            if sp.current_costume != base.current_costume { inst.current_costume = sp.current_costume; }
            if sp.rotation_style != base.rotation_style { inst.rotation_style.clone_from(&sp.rotation_style); }
            if sp.hitbox != base.hitbox { inst.hitbox = sp.hitbox.clone(); }
            if sp.variables != base.variables { inst.variables.copy_from(&sp.variables); }
        }
    }

    pub(crate) fn sync_sprites_mirror(&mut self) {
        let mut ids = std::mem::take(&mut self.ids_scratch);
        ids.clear();
        ids.extend(self.pool.items.keys().copied());
        ids.sort_unstable();
        self.sprites.truncate(ids.len());
        self.sprites_baseline.truncate(ids.len());
        for (i, &id) in ids.iter().enumerate() {
            let inst = &self.pool.items[&id];
            if let Some(sp) = self.sprites.get_mut(i) {
                sp.update_from_instance(inst);
            } else {
                self.sprites.push(SpriteState::from_instance(inst));
            }
            if let Some(b) = self.sprites_baseline.get_mut(i) {
                b.update_from_instance(inst);
            } else {
                self.sprites_baseline.push(SpriteState::from_instance(inst));
            }
        }
        self.ids_scratch = ids;
    }
}
