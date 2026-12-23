use crate::editor_icons::{
    small_icon_button, StudioIcon, STUDIO_ACCENT, STUDIO_BORDER, STUDIO_ELEVATED, STUDIO_MUTED,
    STUDIO_PANEL, STUDIO_TEXT,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, TextureHandle, Ui, Vec2};
use rusti_player::animation::{AnimFrameRef, AnimLoopMode, AnimationDef, AtlasFrame};
use rusti_player::project::SpriteDef;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimPreviewState { pub playing: bool, pub frame_index: usize, pub timer: f32, pub ping_pong_dir: i8 }

impl Default for AnimPreviewState { fn default() -> Self { Self { playing: false, frame_index: 0, timer: 0.0, ping_pong_dir: 1 } } }

/// Advances preview playback using Delta Time matching `rusti_player::vm_anim`.
pub fn step_preview_playback(state: &mut AnimPreviewState, anim: &AnimationDef, dt: f32) {
    if !state.playing || anim.frames.is_empty() { return; }
    let eff_fps = if anim.fps.is_finite() { anim.fps.max(0.001) } else { 24.0 };
    state.timer += dt.clamp(0.0, 0.1) * eff_fps;
    let last = anim.frames.len() - 1;
    while state.timer >= 1.0 && state.playing {
        state.timer -= 1.0;
        match anim.loop_mode {
            AnimLoopMode::Loop => state.frame_index = if state.frame_index >= last { 0 } else { state.frame_index + 1 },
            AnimLoopMode::Once => {
                if state.frame_index >= last { state.frame_index = last; state.timer = 0.0; state.playing = false; }
                else { state.frame_index += 1; }
            }
            AnimLoopMode::PingPong => {
                if last == 0 { state.frame_index = 0; }
                else if state.ping_pong_dir >= 0 {
                    if state.frame_index >= last { state.ping_pong_dir = -1; state.frame_index = last - 1; }
                    else { state.frame_index += 1; }
                } else if state.frame_index == 0 { state.ping_pong_dir = 1; state.frame_index = 1; }
                else { state.frame_index -= 1; }
            }
        }
    }
}

/// Returns the previous frame index used by Onion Skin, or `None` if unavailable.
pub fn prev_onion_frame_index(current: usize, anim: &AnimationDef) -> Option<usize> {
    if anim.frames.len() < 2 { return None; }
    if current > 0 { Some(current - 1) } else if anim.loop_mode == AnimLoopMode::Loop { Some(anim.frames.len() - 1) } else { None }
}
pub fn parse_frame_range(start_idx: usize, end_idx: usize, max_total: usize) -> Vec<usize> {
    if max_total == 0 { return Vec::new(); }
    let (s, e) = (start_idx.min(max_total - 1), end_idx.min(max_total - 1));
    if s <= e { (s..=e).collect() } else { (e..=s).rev().collect() }
}
pub fn parse_frame_index_list(raw: &str, max_len: usize) -> Vec<usize> {
    if max_len == 0 { return Vec::new(); }
    let mut out = Vec::new();
    for tok in raw.split(|c: char| c == ',' || c == ';' || c.is_ascii_whitespace()) {
        let t = tok.trim(); if t.is_empty() { continue; }
        if let Some((a, b)) = t.split_once('-').or_else(|| t.split_once("..")) {
            if let (Ok(sa), Ok(sb)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) { out.extend(parse_frame_range(sa, sb, max_len)); }
        } else if let Ok(v) = t.parse::<usize>() { if v < max_len { out.push(v); } }
    }
    out
}
pub fn loop_mode_label(m: AnimLoopMode) -> &'static str {
    match m { AnimLoopMode::Loop => "Loop", AnimLoopMode::Once => "Once", AnimLoopMode::PingPong => "PingPong" }
}
pub struct AnimEditorState {
    pub selected_anim: Option<usize>, pub preview: AnimPreviewState, last_tick: Instant,
    renaming: bool, rename_buf: String, range_start: usize, range_end: usize, index_list_buf: String, last_obj: String,
}
impl Default for AnimEditorState {
    fn default() -> Self {
        Self { selected_anim: None, preview: AnimPreviewState::default(), last_tick: Instant::now(), renaming: false, rename_buf: String::new(), range_start: 0, range_end: 0, index_list_buf: String::new(), last_obj: String::new() }
    }
}
pub struct ActiveAnimFrames {
    pub anim_name: String, pub costume_idx: usize, pub atlas: Option<AtlasFrame>,
    pub onion_costume_idx: Option<usize>, pub onion_atlas: Option<AtlasFrame>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct AnimEditOutcome { pub anims: Option<Vec<AnimationDef>>, pub commit_history: bool, pub label: &'static str }
impl Default for AnimEditOutcome { fn default() -> Self { Self { anims: None, commit_history: false, label: "" } } }
pub fn apply_fps_to_all(anims: &mut [AnimationDef], fps: f32) -> bool {
    if anims.is_empty() || !fps.is_finite() { return false; }
    let eff = fps.clamp(1.0, 120.0);
    let mut changed = false;
    for a in anims.iter_mut() { if (a.fps - eff).abs() > 1e-4 { a.fps = eff; changed = true; } }
    changed
}

impl AnimEditorState {
    pub fn exit_anim_preview(&mut self) { self.selected_anim = None; self.preview = AnimPreviewState::default(); self.renaming = false; }
    pub fn sync_object(&mut self, obj: &SpriteDef) {
        if self.last_obj != obj.name {
            self.last_obj = obj.name.clone(); self.preview = AnimPreviewState::default(); self.renaming = false;
            self.selected_anim = None; self.sync_range_from_selected(obj);
        } else if self.selected_anim.is_some_and(|idx| idx >= obj.animations.len()) {
            self.selected_anim = None; self.preview = AnimPreviewState::default();
        }
    }

    fn sync_range_from_selected(&mut self, obj: &SpriteDef) {
        if let Some(a) = self.selected_anim.and_then(|i| obj.animations.get(i)) {
            self.range_start = 0; self.range_end = a.frames.len().saturating_sub(1);
            self.index_list_buf = (0..a.frames.len()).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        }
    }

    pub fn active_frames(&self, obj: &SpriteDef) -> Option<ActiveAnimFrames> {
        let anim = self.selected_anim.and_then(|i| obj.animations.get(i))?;
        let idx = self.preview.frame_index.min(anim.frames.len().saturating_sub(1));
        let (costume_idx, atlas) = match anim.frames.get(idx)? { AnimFrameRef::Atlas(af) => (anim.costume_index, Some(*af)), AnimFrameRef::Costume(ci) => (*ci, None) };
        let (onion_costume_idx, onion_atlas) = prev_onion_frame_index(idx, anim).and_then(|oi| anim.frames.get(oi))
            .map(|r| match r { AnimFrameRef::Atlas(af) => (Some(anim.costume_index), Some(*af)), AnimFrameRef::Costume(ci) => (Some(*ci), None) })
            .unwrap_or((None, None));
        Some(ActiveAnimFrames { anim_name: anim.name.clone(), costume_idx, atlas, onion_costume_idx, onion_atlas })
    }

    pub fn show<'a, F>(&mut self, ui: &mut Ui, obj: &SpriteDef, tex_lookup: F) -> AnimEditOutcome
    where F: Fn(usize) -> Option<&'a TextureHandle> {
        self.sync_object(obj);
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;

        let mut anims = obj.animations.clone();
        if let Some(ai) = self.selected_anim.filter(|&i| i < anims.len()) {
            if self.preview.playing { step_preview_playback(&mut self.preview, &anims[ai], dt); ui.ctx().request_repaint(); }
            self.preview.frame_index = if anims[ai].frames.is_empty() { 0 } else { self.preview.frame_index.min(anims[ai].frames.len() - 1) };
        }
        let mut out = AnimEditOutcome::default();
        let mut dirty = false;
        egui::Frame::none().fill(STUDIO_PANEL).stroke(Stroke::new(1.0_f32, STUDIO_BORDER)).inner_margin(egui::Margin::symmetric(8.0, 6.0)).show(ui, |ui| {
            ui.set_min_height(142.0);
            ui.horizontal_top(|ui| {
                self.show_anim_list_col(ui, obj, &mut anims, &mut dirty, &mut out);
                ui.separator();
                self.show_anim_timeline_col(ui, obj, &mut anims, &mut dirty, &mut out, &tex_lookup);
            });
        });
        if dirty { out.anims = Some(anims); }
        out
    }

    fn show_anim_list_col(&mut self, ui: &mut Ui, obj: &SpriteDef, anims: &mut Vec<AnimationDef>, dirty: &mut bool, out: &mut AnimEditOutcome) {
        ui.vertical(|ui| {
            ui.set_width(172.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Animaciones").strong().color(STUDIO_TEXT).size(12.0));
                if self.selected_anim.is_some() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Disfraz").on_hover_text("Salir de vista de animación y ver el disfraz activo").clicked() { self.exit_anim_preview(); }
                    });
                }
            });
            ui.add_space(3.0);
            egui::ScrollArea::vertical().id_salt("studio_anim_list").max_height(108.0).show(ui, |ui| {
                if anims.is_empty() { ui.label(RichText::new("Sin animaciones").small().color(STUDIO_MUTED)); }
                for (i, a) in anims.iter().enumerate() {
                    let sel = self.selected_anim == Some(i);
                    let resp = ui.selectable_label(sel, RichText::new(format!("{} ({})", a.name, a.frames.len())).size(11.5).color(if sel { STUDIO_TEXT } else { STUDIO_MUTED }));
                    if resp.clicked() && !sel { self.selected_anim = Some(i); self.preview = AnimPreviewState::default(); self.renaming = false; self.sync_range_from_selected(obj); }
                    if resp.double_clicked() { self.selected_anim = Some(i); self.renaming = true; self.rename_buf = a.name.clone(); }
                }
            });
        });
        let _ = (dirty, out);
    }

    fn show_anim_timeline_col<'a, F>(&mut self, ui: &mut Ui, obj: &SpriteDef, anims: &mut Vec<AnimationDef>, dirty: &mut bool, out: &mut AnimEditOutcome, tex_lookup: &F)
    where F: Fn(usize) -> Option<&'a TextureHandle> {
        ui.vertical(|ui| {
            let can_sel = self.selected_anim.is_some_and(|i| i < anims.len());
            // Fila 1: nombre + transporte + botones + / Duplicar / Borrar
            ui.horizontal(|ui| {
                if let Some(ai) = self.selected_anim.filter(|&i| i < anims.len()) {
                    let total = anims[ai].frames.len();
                    if self.renaming {
                        let ed = ui.add(egui::TextEdit::singleline(&mut self.rename_buf).desired_width(130.0));
                        if ((ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || ui.small_button("OK").clicked()) && !self.rename_buf.trim().is_empty() {
                            anims[ai].name = self.rename_buf.trim().to_string(); self.renaming = false; *dirty = true; out.commit_history = true; out.label = "Animación renombrada";
                        }
                        if ui.small_button("X").clicked() { self.renaming = false; }
                    } else if ui.small_button(RichText::new(&anims[ai].name).strong()).on_hover_text("Clic para renombrar").clicked() {
                        self.renaming = true; self.rename_buf = anims[ai].name.clone();
                    }
                    ui.separator();
                    if small_icon_button(ui, StudioIcon::StepBack, false, 22.0, "Frame anterior").clicked() && total > 0 {
                        self.preview.playing = false; self.preview.frame_index = if self.preview.frame_index == 0 { total - 1 } else { self.preview.frame_index - 1 };
                    }
                    let p_icon = if self.preview.playing { StudioIcon::Pause } else { StudioIcon::Play };
                    if small_icon_button(ui, p_icon, self.preview.playing, 22.0, "Play / Pausa").clicked() && total > 0 {
                        self.preview.playing = !self.preview.playing; self.last_tick = Instant::now();
                    }
                    if small_icon_button(ui, StudioIcon::Stop, false, 22.0, "Stop").clicked() {
                        self.preview.playing = false; self.preview.frame_index = 0; self.preview.timer = 0.0; self.preview.ping_pong_dir = 1;
                    }
                    if small_icon_button(ui, StudioIcon::StepForward, false, 22.0, "Frame siguiente").clicked() && total > 0 {
                        self.preview.playing = false; self.preview.frame_index = (self.preview.frame_index + 1) % total;
                    }
                    ui.label(RichText::new(format!("F{}/{}", if total == 0 { 0 } else { self.preview.frame_index + 1 }, total)).monospace().size(11.0).color(STUDIO_MUTED));
                } else {
                    ui.label(RichText::new("Vista de disfraz — selecciona una animación o crea una nueva").small().color(STUDIO_MUTED));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled_ui(can_sel, |ui| small_icon_button(ui, StudioIcon::Trash, false, 22.0, "Borrar animación")).inner.clicked() {
                        if let Some(i) = self.selected_anim.take() {
                            anims.remove(i); self.selected_anim = None; self.preview = AnimPreviewState::default();
                            *dirty = true; out.commit_history = true; out.label = "Animación eliminada";
                        }
                    }
                    if ui.add_enabled_ui(can_sel, |ui| small_icon_button(ui, StudioIcon::Duplicate, false, 22.0, "Duplicar animación")).inner.clicked() {
                        if let Some(i) = self.selected_anim {
                            let mut dup = anims[i].clone(); dup.name = format!("{}_copia", dup.name);
                            anims.push(dup); self.selected_anim = Some(anims.len() - 1);
                            *dirty = true; out.commit_history = true; out.label = "Animación duplicada";
                        }
                    }
                    if small_icon_button(ui, StudioIcon::Plus, false, 22.0, "Nueva animación").clicked() {
                        let ci = obj.current_costume.min(obj.costumes.len().saturating_sub(1));
                        let frames = if obj.costumes.is_empty() { Vec::new() } else { vec![AnimFrameRef::Costume(ci)] };
                        anims.push(AnimationDef { name: format!("anim_{}", anims.len() + 1), costume_index: ci, fps: 24.0, loop_mode: AnimLoopMode::Loop, frames });
                        self.selected_anim = Some(anims.len() - 1); self.preview = AnimPreviewState::default();
                        *dirty = true; out.commit_history = true; out.label = "Animación creada";
                    }
                });
            });
            let Some(ai) = self.selected_anim.filter(|&i| i < anims.len()) else { return; };
            let total = anims[ai].frames.len();
            let is_atlas = anims[ai].frames.iter().any(|f| matches!(f, AnimFrameRef::Atlas(_)));
            ui.add_space(3.0);
            // Fila 2: FPS + Aplicar a todas + Modo + Atlas + Rango + Idx (sin colisiones)
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new("FPS").small().color(STUDIO_MUTED));
                let fps_dv = ui.add(egui::DragValue::new(&mut anims[ai].fps).range(1.0..=120.0).speed(0.5));
                if fps_dv.changed() { *dirty = true; out.label = "FPS actualizado"; }
                if fps_dv.drag_stopped() || fps_dv.lost_focus() { out.commit_history = true; out.label = "FPS actualizado"; }
                let cur_fps = anims[ai].fps;
                if ui.small_button("Aplicar a todas").on_hover_text("Copia este FPS a todas las animaciones del objeto").clicked() && apply_fps_to_all(anims, cur_fps) {
                    *dirty = true; out.commit_history = true; out.label = "FPS aplicado a todas";
                }
                ui.separator();
                ui.label(RichText::new("Modo").small().color(STUDIO_MUTED));
                egui::ComboBox::from_id_salt("studio_anim_mode").width(86.0).selected_text(loop_mode_label(anims[ai].loop_mode)).show_ui(ui, |ui| {
                    for m in [AnimLoopMode::Loop, AnimLoopMode::Once, AnimLoopMode::PingPong] {
                        if ui.selectable_value(&mut anims[ai].loop_mode, m, loop_mode_label(m)).changed() { *dirty = true; out.commit_history = true; out.label = "Modo cambiado"; }
                    }
                });
                if !obj.costumes.is_empty() {
                    ui.separator();
                    ui.label(RichText::new("Atlas").small().color(STUDIO_MUTED));
                    let cname = obj.costumes.get(anims[ai].costume_index).map(|c| c.name.as_str()).unwrap_or("?");
                    egui::ComboBox::from_id_salt("studio_anim_costume").width(104.0).selected_text(cname).show_ui(ui, |ui| {
                        for (ci, c) in obj.costumes.iter().enumerate() {
                            if ui.selectable_value(&mut anims[ai].costume_index, ci, &c.name).changed() { *dirty = true; out.commit_history = true; out.label = "Atlas cambiado"; }
                        }
                    });
                }
                ui.separator();
                ui.label(RichText::new("Rango").small().color(STUDIO_MUTED));
                let max_r = obj.costumes.len().max(total).saturating_sub(1);
                ui.add(egui::DragValue::new(&mut self.range_start).range(0..=max_r));
                ui.label(RichText::new("..").small().color(STUDIO_MUTED));
                ui.add(egui::DragValue::new(&mut self.range_end).range(0..=max_r));
                if ui.small_button("Aplicar").on_hover_text("Reconstruye frames con el rango inicio..fin").clicked() {
                    if is_atlas {
                        let idxs = parse_frame_range(self.range_start, self.range_end, anims[ai].frames.len());
                        if !idxs.is_empty() { anims[ai].frames = idxs.into_iter().map(|i| anims[ai].frames[i].clone()).collect(); *dirty = true; out.commit_history = true; out.label = "Rango aplicado"; }
                    } else if !obj.costumes.is_empty() {
                        anims[ai].frames = parse_frame_range(self.range_start, self.range_end, obj.costumes.len()).into_iter().map(AnimFrameRef::Costume).collect();
                        *dirty = true; out.commit_history = true; out.label = "Rango aplicado";
                    }
                    self.preview.frame_index = 0;
                }
                if is_atlas && total > 0 {
                    ui.add(egui::TextEdit::singleline(&mut self.index_list_buf).desired_width(72.0).hint_text("0,1,2"));
                    if ui.small_button("Idx").on_hover_text("Reordenar por índices (ej: 0,1,2-3)").clicked() {
                        let idxs = parse_frame_index_list(&self.index_list_buf, anims[ai].frames.len());
                        if !idxs.is_empty() { anims[ai].frames = idxs.into_iter().map(|i| anims[ai].frames[i].clone()).collect(); self.preview.frame_index = 0; *dirty = true; out.commit_history = true; out.label = "Índices aplicados"; }
                    }
                }
            });
            ui.add_space(4.0);
            let anim = &anims[ai];
            egui::ScrollArea::horizontal().id_salt("studio_frame_strip").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for fi in 0..anim.frames.len() {
                        let active = fi == self.preview.frame_index;
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(50.0, 56.0), Sense::click());
                        ui.painter().rect(rect, Rounding::same(4.0), if active { STUDIO_ACCENT.gamma_multiply(0.24) } else { STUDIO_ELEVATED }, Stroke::new(1.2_f32, if active { STUDIO_ACCENT } else { STUDIO_BORDER }));
                        let img_rect = Rect::from_min_size(rect.min + Vec2::new(5.0, 4.0), Vec2::new(40.0, 34.0));
                        let (ci, uv) = match &anim.frames[fi] {
                            AnimFrameRef::Costume(ci) => (*ci, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))),
                            AnimFrameRef::Atlas(af) => (anim.costume_index, tex_lookup(anim.costume_index).map(|t| {
                                let sz = t.size_vec2();
                                Rect::from_min_max(Pos2::new(af.x as f32 / sz.x.max(1.0), af.y as f32 / sz.y.max(1.0)), Pos2::new((af.x + af.w) as f32 / sz.x.max(1.0), (af.y + af.h) as f32 / sz.y.max(1.0)))
                            }).unwrap_or(Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)))),
                        };
                        if let Some(tex) = tex_lookup(ci) { ui.painter().image(tex.id(), img_rect, uv, Color32::WHITE); }
                        ui.painter().text(Pos2::new(rect.center().x, rect.bottom() - 9.0), egui::Align2::CENTER_CENTER, format!("F{}", fi), FontId::monospace(9.5), if active { STUDIO_TEXT } else { STUDIO_MUTED });
                        if resp.clicked() { self.preview.playing = false; self.preview.frame_index = fi; }
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_anim(mode: AnimLoopMode, len: usize) -> AnimationDef {
        AnimationDef { name: "t".into(), costume_index: 0, fps: 10.0, loop_mode: mode, frames: (0..len).map(AnimFrameRef::Costume).collect() }
    }

    #[test]
    fn frame_range_and_index_list_parsing() {
        assert_eq!(parse_frame_range(1, 3, 5), vec![1, 2, 3]);
        assert_eq!(parse_frame_range(3, 1, 5), vec![3, 2, 1]);
        assert_eq!(parse_frame_range(2, 99, 4), vec![2, 3]);
        assert_eq!(parse_frame_index_list("0, 2-4, 1, 99", 5), vec![0, 2, 3, 4, 1]);
    }

    #[test]
    fn preview_playback_and_onion_skin_match_modes() {
        let mut st = AnimPreviewState { playing: true, ..Default::default() };
        let a_once = mk_anim(AnimLoopMode::Once, 3);
        step_preview_playback(&mut st, &a_once, 0.1); assert_eq!(st.frame_index, 1);
        assert_eq!(prev_onion_frame_index(1, &a_once), Some(0));
        step_preview_playback(&mut st, &a_once, 0.1); step_preview_playback(&mut st, &a_once, 0.1);
        assert!(!st.playing && st.frame_index == 2);
        let a_loop = mk_anim(AnimLoopMode::Loop, 3);
        assert_eq!(prev_onion_frame_index(0, &a_loop), Some(2));
        let mut sp = AnimPreviewState { playing: true, ..Default::default() };
        let a_pp = mk_anim(AnimLoopMode::PingPong, 3);
        step_preview_playback(&mut sp, &a_pp, 0.1); step_preview_playback(&mut sp, &a_pp, 0.1); step_preview_playback(&mut sp, &a_pp, 0.1);
        assert_eq!((sp.frame_index, sp.ping_pong_dir), (1, -1));
    }
}
