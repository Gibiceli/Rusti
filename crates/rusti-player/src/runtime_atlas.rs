use crate::animation::{compute_atlas_frame_quad_params, AtlasFrame};
use crate::atlas_xml::{parse_sparrow_xml, split_anim_prefix_and_index, DEFAULT_SPARROW_FPS};
use crate::costume::load_costume_image;
use crate::draw_2d::DrawKind;
use crate::rml::parse_rml;
use crate::vm::RustiEngine;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct ExternalImageData {
    pub rev: u64,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ExternalAnimFrame {
    pub tex_key: String,
    pub frame: AtlasFrame,
    pub pivot_norm: (f32, f32),
    pub fps: f32,
}

#[derive(Debug, Clone)]
pub struct ExternalAtlasEntry {
    pub tex_keys: Vec<String>,
    pub anims: HashMap<String, Vec<ExternalAnimFrame>>,
    pub anim_order: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ExternalAtlasStore {
    pub entries: HashMap<String, ExternalAtlasEntry>,
    pub images: HashMap<String, Arc<ExternalImageData>>,
    pub pending_gl_free: Vec<String>,
    next_rev: u64,
}

fn resolve_ext_path(base: &Path, raw: &str) -> Option<PathBuf> {
    let t = raw.trim();
    if t.is_empty() { return None; }
    let p = Path::new(t);
    if p.is_absolute() { return p.is_file().then(|| p.to_path_buf()); }
    let joined = base.join(t);
    joined.is_file().then_some(joined)
}

fn load_rgba_image(path: &Path) -> Result<(usize, usize, Vec<u8>), String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    let img = load_costume_image(path, &ext);
    if img.width == 0 || img.height == 0 || img.rgba.is_empty() {
        return Err(format!("No se pudo decodificar imagen '{}'", path.display()));
    }
    Ok((img.width, img.height, img.rgba))
}

impl ExternalAtlasStore {
    fn alloc_rev(&mut self) -> u64 {
        self.next_rev = self.next_rev.wrapping_add(1).max(1);
        self.next_rev
    }

    pub fn is_loaded(&self, key: &str) -> bool {
        self.entries.contains_key(key.trim())
    }

    pub fn unload(&mut self, key: &str) {
        let k = key.trim();
        let Some(entry) = self.entries.remove(k) else { return };
        for tk in entry.tex_keys {
            let still_used = self.entries.values().any(|e| e.tex_keys.iter().any(|x| x == &tk));
            if !still_used {
                self.images.remove(&tk);
                self.pending_gl_free.push(tk);
            }
        }
    }

    pub fn reset(&mut self) {
        for tk in self.images.keys().cloned().collect::<Vec<_>>() {
            self.pending_gl_free.push(tk);
        }
        self.entries.clear();
        self.images.clear();
    }

    pub fn take_pending_gl_free(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending_gl_free)
    }

    pub fn load_image(&mut self, project_root: &Path, key: &str, png_path: &str) -> Result<(), String> {
        let k = key.trim();
        if k.is_empty() { return Err("Clave de atlas vacía".into()); }
        let full = resolve_ext_path(project_root, png_path)
            .ok_or_else(|| format!("Imagen no encontrada: '{}'", png_path))?;
        let (w, h, rgba) = load_rgba_image(&full)?;
        self.unload(k);
        let rev = self.alloc_rev();
        let tk = k.to_string();
        self.images.insert(tk.clone(), Arc::new(ExternalImageData { rev, width: w, height: h, rgba }));
        let frame = AtlasFrame { x: 0, y: 0, w: w as u32, h: h as u32, frame_x: 0, frame_y: 0, frame_w: Some(w as u32), frame_h: Some(h as u32), rotated: false };
        let mut anims = HashMap::new();
        anims.insert("default".into(), vec![ExternalAnimFrame { tex_key: tk.clone(), frame, pivot_norm: (0.5, 0.5), fps: 12.0 }]);
        self.entries.insert(k.into(), ExternalAtlasEntry { tex_keys: vec![tk], anims, anim_order: vec!["default".into()] });
        Ok(())
    }

    pub fn load_sparrow_xml(&mut self, project_root: &Path, key: &str, png_path: &str, xml_path: &str) -> Result<(), String> {
        let k = key.trim();
        if k.is_empty() { return Err("Clave de atlas vacía".into()); }
        let xml_full = resolve_ext_path(project_root, xml_path)
            .ok_or_else(|| format!("XML no encontrado: '{}'", xml_path))?;
        let raw_xml = fs::read_to_string(&xml_full).map_err(|e| e.to_string())?;
        let parsed = parse_sparrow_xml(&raw_xml)?;
        let img_full = resolve_ext_path(project_root, png_path)
            .or_else(|| parsed.image_path.as_deref().and_then(|ip| resolve_ext_path(xml_full.parent().unwrap_or(project_root), ip)))
            .ok_or_else(|| format!("PNG de atlas no encontrado: '{}'", png_path))?;
        let (w, h, rgba) = load_rgba_image(&img_full)?;
        self.unload(k);
        let rev = self.alloc_rev();
        let tk = k.to_string();
        self.images.insert(tk.clone(), Arc::new(ExternalImageData { rev, width: w, height: h, rgba }));
        let fps = parsed.fps.unwrap_or(DEFAULT_SPARROW_FPS);
        let mut groups: BTreeMap<String, Vec<(Option<u32>, usize, AtlasFrame)>> = BTreeMap::new();
        for (ord, st) in parsed.subtextures.iter().enumerate() {
            let (prefix, num) = split_anim_prefix_and_index(&st.name);
            groups.entry(prefix).or_default().push((num, ord, st.frame));
        }
        let (mut anims, mut anim_order) = (HashMap::new(), Vec::new());
        for (name, mut list) in groups {
            list.sort_by_key(|(num, ord, _)| (num.unwrap_or(u32::MAX), *ord));
            anim_order.push(name.clone());
            anims.insert(name.to_ascii_lowercase(), list.into_iter().map(|(_, _, frame)| ExternalAnimFrame {
                tex_key: tk.clone(), frame, pivot_norm: (0.5, 0.5), fps,
            }).collect());
        }
        self.entries.insert(k.into(), ExternalAtlasEntry { tex_keys: vec![tk], anims, anim_order });
        Ok(())
    }

    pub fn load_rml(&mut self, project_root: &Path, key: &str, rml_path: &str) -> Result<(), String> {
        let k = key.trim();
        if k.is_empty() { return Err("Clave de atlas vacía".into()); }
        let full = resolve_ext_path(project_root, rml_path)
            .ok_or_else(|| format!("RML externo no encontrado: '{}'", rml_path))?;
        let base_dir = full.parent().unwrap_or(project_root);
        let raw = fs::read_to_string(&full).map_err(|e| e.to_string())?;
        let doc = parse_rml(&raw)?;
        self.unload(k);
        let mut tex_keys = Vec::new();
        let mut rel_to_tk: HashMap<String, String> = HashMap::new();
        for rel in doc.all_frame_paths() {
            let img_full = base_dir.join(&rel);
            if !img_full.is_file() { continue; }
            let Ok((w, h, rgba)) = load_rgba_image(&img_full) else { continue };
            let tk = format!("{}::{}", k, rel);
            let rev = self.alloc_rev();
            self.images.insert(tk.clone(), Arc::new(ExternalImageData { rev, width: w, height: h, rgba }));
            rel_to_tk.insert(rel, tk.clone());
            tex_keys.push(tk);
        }
        let (mut anims, mut anim_order) = (HashMap::new(), Vec::new());
        for cat in &doc.categories {
            let mut frames = Vec::new();
            for (fi, rel) in cat.frames.iter().enumerate() {
                let norm = rel.replace('\\', "/");
                let Some(tk) = rel_to_tk.get(&norm) else { continue };
                let Some(img) = self.images.get(tk) else { continue };
                let frame = cat.frame_rect(fi).unwrap_or(AtlasFrame {
                    x: 0, y: 0, w: img.width as u32, h: img.height as u32,
                    frame_x: 0, frame_y: 0, frame_w: Some(img.width as u32), frame_h: Some(img.height as u32), rotated: false,
                });
                let (lw, lh) = crate::animation::atlas_frame_logical_size(&frame);
                let pivot_norm = match cat.pivot {
                    crate::rml::RmlPivot::Auto => (0.5, 0.5),
                    crate::rml::RmlPivot::Fixed(px, py) => (px / lw.max(1.0), py / lh.max(1.0)),
                };
                frames.push(ExternalAnimFrame { tex_key: tk.clone(), frame, pivot_norm, fps: cat.fps });
            }
            anim_order.push(cat.name.clone());
            anims.insert(cat.name.to_ascii_lowercase(), frames);
        }
        self.entries.insert(k.into(), ExternalAtlasEntry { tex_keys, anims, anim_order });
        Ok(())
    }

    pub fn resolve_frame(&self, key: &str, anim: &str, frame_idx: usize) -> Option<&ExternalAnimFrame> {
        let entry = self.entries.get(key.trim())?;
        let target = anim.trim().to_ascii_lowercase();
        let list = if target.is_empty() {
            entry.anim_order.first().and_then(|n| entry.anims.get(&n.to_ascii_lowercase()))?
        } else {
            entry.anims.get(&target)?
        };
        if list.is_empty() { return None; }
        list.get(frame_idx % list.len())
    }

    pub fn frame_count(&self, key: &str, anim: &str) -> usize {
        let Some(entry) = self.entries.get(key.trim()) else { return 0 };
        let target = anim.trim().to_ascii_lowercase();
        if target.is_empty() {
            return entry.anim_order.first().and_then(|n| entry.anims.get(&n.to_ascii_lowercase())).map_or(0, Vec::len);
        }
        entry.anims.get(&target).map_or(0, Vec::len)
    }

    pub fn anim_names(&self, key: &str, sep: &str) -> String {
        self.entries.get(key.trim()).map(|e| e.anim_order.join(sep)).unwrap_or_default()
    }

    pub fn frame_fx_meta(&self, key: &str, anim: &str, frame_idx: usize) -> ([f32; 4], bool) {
        let Some(fr) = self.resolve_frame(key, anim, frame_idx) else { return ([0.0, 0.0, 1.0, 1.0], false) };
        let Some(img) = self.images.get(&fr.tex_key) else { return ([0.0, 0.0, 1.0, 1.0], false) };
        let q = compute_atlas_frame_quad_params(img.width as f32, img.height as f32, fr.frame).uv_corners.map(|c| (0.0, 0.0, c[0], c[1]));
        (crate::sprite_fx::quad_uv_bounds(&q), fr.frame.rotated)
    }

    /// Calcula el quad en espacio mundo (`+Y` arriba) respetando `frameX/Y/W/H`, `rotated`, pivote y flip (`sx < 0`).
    #[allow(clippy::too_many_arguments)]
    pub fn build_draw_quad(
        &self, key: &str, anim: &str, frame_idx: usize,
        x: f32, y: f32, sx: f32, sy: f32, rot_deg: f32, px: f32, py: f32,
    ) -> Option<(String, [(f32, f32, f32, f32); 4])> {
        let fr = self.resolve_frame(key, anim, frame_idx)?;
        let img = self.images.get(&fr.tex_key)?;
        let p = compute_atlas_frame_quad_params(img.width as f32, img.height as f32, fr.frame);
        let (lw, lh) = p.logical_size;
        let (piv_x, piv_y) = (px * lw, py * lh);
        let quad = crate::vm_visuals::compute_sprite_quad_with_uv(
            p.draw_size, p.logical_size, p.trim_offset_local, p.uv_corners,
            piv_x, piv_y, 100.0, sx, sy, false, x, y, rot_deg.to_radians(), 1.0, 1.0,
        );
        // `compute_sprite_quad_with_uv` outputs screen-space Y-down offsets; flip Y back to world-space `+Y` up.
        let world = quad.map(|(qx, qy, u, v)| (qx, y - (qy - y), u, v));
        Some((fr.tex_key.clone(), world))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_draw_part_quad(
        &self, key: &str, anim: &str, frame_idx: usize,
        x: f32, y: f32, w: f32, h: f32, top_pct: f32, bot_pct: f32,
    ) -> Option<(String, [(f32, f32, f32, f32); 4])> {
        let fr = self.resolve_frame(key, anim, frame_idx)?;
        let img = self.images.get(&fr.tex_key)?;
        let t0 = (top_pct.clamp(0.0, 100.0)) / 100.0;
        let t1 = (bot_pct.clamp(0.0, 100.0)) / 100.0;
        if t1 <= t0 + 1e-4 { return None; }
        let p = compute_atlas_frame_quad_params(img.width as f32, img.height as f32, fr.frame);
        let lerp_uv = |a: [f32; 2], b: [f32; 2], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let tl = lerp_uv(p.uv_corners[0], p.uv_corners[3], t0);
        let tr = lerp_uv(p.uv_corners[1], p.uv_corners[2], t0);
        let br = lerp_uv(p.uv_corners[1], p.uv_corners[2], t1);
        let bl = lerp_uv(p.uv_corners[0], p.uv_corners[3], t1);
        let (hw, y_top, y_bot) = (w.abs() * 0.5, y + h.abs() * (0.5 - t0), y + h.abs() * (0.5 - t1));
        Some((fr.tex_key.clone(), [
            (x - hw, y_top, tl[0], tl[1]), (x + hw, y_top, tr[0], tr[1]),
            (x + hw, y_bot, br[0], br[1]), (x - hw, y_bot, bl[0], bl[1]),
        ]))
    }
}

impl RustiEngine {
    pub(crate) fn try_exec_atlas_command(&mut self, inst_id: u64, opcode: &str, inputs: &HashMap<String, Value>) -> bool {
        let root = self.project.root_path.clone();
        match opcode {
            "atlas_load" => {
                let (k, png, xml) = (self.eval_str_input(inst_id, inputs, "KEY"), self.eval_str_input(inst_id, inputs, "PNG_PATH"), self.eval_str_input(inst_id, inputs, "XML_PATH"));
                let _ = self.atlases.load_sparrow_xml(&root, &k, &png, &xml);
                true
            }
            "atlas_load_rml" => {
                let (k, path) = (self.eval_str_input(inst_id, inputs, "KEY"), self.eval_str_input(inst_id, inputs, "RML_PATH"));
                let _ = self.atlases.load_rml(&root, &k, &path);
                true
            }
            "atlas_load_image" => {
                let (k, png) = (self.eval_str_input(inst_id, inputs, "KEY"), self.eval_str_input(inst_id, inputs, "PNG_PATH"));
                let _ = self.atlases.load_image(&root, &k, &png);
                true
            }
            "atlas_unload" => { let k = self.eval_str_input(inst_id, inputs, "KEY"); self.atlases.unload(&k); true }
            "atlas_draw" => {
                let (k, anim) = (self.eval_str_input(inst_id, inputs, "KEY"), self.eval_str_input(inst_id, inputs, "PREFIX"));
                let frame = self.eval_num_input(inst_id, inputs, "FRAME", 0.0).max(0.0).floor() as usize;
                let (x, y) = (self.eval_num_input(inst_id, inputs, "X", 0.0), self.eval_num_input(inst_id, inputs, "Y", 0.0));
                let (sx, sy) = (self.eval_num_input(inst_id, inputs, "SX", 1.0), self.eval_num_input(inst_id, inputs, "SY", 1.0));
                let (rot, px, py) = (self.eval_num_input(inst_id, inputs, "ROT", 0.0), self.eval_num_input(inst_id, inputs, "PX", 0.5), self.eval_num_input(inst_id, inputs, "PY", 0.5));
                let alpha = (self.eval_num_input(inst_id, inputs, "ALPHA", 100.0) / 100.0).clamp(0.0, 1.0);
                let Some((tex_key, quad)) = self.atlases.build_draw_quad(&k, &anim, frame, x, y, sx, sy, rot, px, py) else { return true };
                let (fb, rotated) = self.atlases.frame_fx_meta(&k, &anim, frame);
                self.push_external_atlas_quad(inst_id, tex_key, quad, alpha, fb, rotated);
                true
            }
            "atlas_draw_part" => {
                let (k, anim) = (self.eval_str_input(inst_id, inputs, "KEY"), self.eval_str_input(inst_id, inputs, "PREFIX"));
                let frame = self.eval_num_input(inst_id, inputs, "FRAME", 0.0).max(0.0).floor() as usize;
                let (x, y) = (self.eval_num_input(inst_id, inputs, "X", 0.0), self.eval_num_input(inst_id, inputs, "Y", 0.0));
                let (w, h) = (self.eval_num_input(inst_id, inputs, "W", 64.0), self.eval_num_input(inst_id, inputs, "H", 64.0));
                let (top, bot) = (self.eval_num_input(inst_id, inputs, "TOP_PCT", 0.0), self.eval_num_input(inst_id, inputs, "BOT_PCT", 100.0));
                let alpha = (self.eval_num_input(inst_id, inputs, "ALPHA", 100.0) / 100.0).clamp(0.0, 1.0);
                let Some((tex_key, quad)) = self.atlases.build_draw_part_quad(&k, &anim, frame, x, y, w, h, top, bot) else { return true };
                let (fb, rotated) = self.atlases.frame_fx_meta(&k, &anim, frame);
                self.push_external_atlas_quad(inst_id, tex_key, quad, alpha, fb, rotated);
                true
            }
            _ => false,
        }
    }

    fn push_external_atlas_quad(&mut self, inst_id: u64, tex_key: String, quad: [(f32, f32, f32, f32); 4], alpha: f32, frame_bounds: [f32; 4], rotated: bool) {
        let Some((depth, blend, tint, flash_c, flash_a, fx)) = self.pool.items.get(&inst_id).map(|sp| {
            let fx = sp.fx.as_deref()
                .filter(|f| !matches!(f.mode, crate::sprite_fx::SpriteFxMode::None))
                .map(|f| Box::new(crate::sprite_fx::pack_sprite_fx_draw_ex(f, frame_bounds, rotated)));
            (sp.depth, sp.blend_mode, sp.tint, sp.flash_color, sp.flash_amount, fx)
        }) else { return };
        let kind = DrawKind::ExternalAtlasQuad { tex_key, quad, tint, flash_color: flash_c, flash_amount: flash_a, fx };
        if self.surfaces.has_active_target() { self.surfaces.push_draw(depth, blend, tint, alpha, kind); }
        else if self.in_draw_gui { self.gui_draw_queue.push(depth, blend, tint, alpha, kind); }
        else { self.draw_queue.push(depth, blend, tint, alpha, kind); }
    }

    pub(crate) fn try_eval_atlas_reporter(&mut self, inst_id: u64, opcode: &str, inputs: &HashMap<String, Value>) -> Option<Value> {
        match opcode {
            "atlas_frame_count" => {
                let (k, anim) = (self.eval_str_input(inst_id, inputs, "KEY"), self.eval_str_input(inst_id, inputs, "PREFIX"));
                Some(json!(self.atlases.frame_count(&k, &anim)))
            }
            "atlas_anim_names" => {
                let (k, sep) = (self.eval_str_input(inst_id, inputs, "KEY"), self.eval_str_input(inst_id, inputs, "SEP"));
                Some(json!(self.atlases.anim_names(&k, &sep)))
            }
            "atlas_is_loaded" => {
                let k = self.eval_str_input(inst_id, inputs, "KEY");
                Some(json!(self.atlases.is_loaded(&k)))
            }
            _ => None,
        }
    }
}
