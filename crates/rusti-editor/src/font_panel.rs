//! Panel inferior `Sonidos | Fuentes` del lateral izquierdo y wiring con `RustiEditorApp`.

use crate::editor_icons::StudioIcon;
use crate::font_io::{self, FontListEntry};
use crate::sprite_studio_theme::{
    studio_icon_btn, truncate_label, ACCENT, ACCENT_TEXT, CARD_BG, CARD_BORDER, CARD_HOVER_BG,
    PILL_BG, TEXT, TEXT_DIM, TEXT_MUTED,
};
use crate::RustiEditorApp;
use eframe::egui::{
    self, Align2, Color32, Context, FontId, Pos2, Rect, Rounding, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};
use rusti_player::bitmap_font_data::DEFAULT_FONT_NAME;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BottomLeftTab {
    #[default]
    Sounds,
    Fonts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontPanelAction {
    OpenImport,
    DeleteFont(String),
}

/// Dibuja las 2 pestañas compactas `Sonidos (N) | Fuentes (M)` con el mismo estilo de `Objetos | Escenas`.
pub fn show_bottom_left_tabs(ui: &mut Ui, tab: &mut BottomLeftTab, sound_count: usize, font_count: usize) {
    let w = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::hover());
    ui.painter().rect(rect, Rounding::same(5.0), PILL_BG, Stroke::new(1.0_f32, CARD_BORDER));
    let half = (w - 4.0) * 0.5;
    for (i, (kind, label)) in [
        (BottomLeftTab::Sounds, format!("Sonidos ({})", sound_count)),
        (BottomLeftTab::Fonts, format!("Fuentes ({})", font_count + 1)),
    ]
    .into_iter()
    .enumerate()
    {
        let br = Rect::from_min_size(Pos2::new(rect.left() + 2.0 + i as f32 * half, rect.top() + 2.0), Vec2::new(half, 20.0));
        let resp = ui.interact(br, ui.make_persistent_id(("bottom_left_tab", i)), Sense::click());
        let active = *tab == kind;
        let bg = if active { ACCENT.gamma_multiply(0.26) } else if resp.hovered() { CARD_HOVER_BG } else { Color32::TRANSPARENT };
        let bd = if active { Stroke::new(1.0_f32, ACCENT) } else { Stroke::NONE };
        let fg = if active { ACCENT_TEXT } else { TEXT_MUTED };
        ui.painter().rect(br, Rounding::same(4.0), bg, bd);
        ui.painter().text(br.center(), Align2::CENTER_CENTER, label, FontId::proportional(10.8), fg);
        if resp.clicked() { *tab = kind; }
    }
    ui.add_space(4.0);
}

/// Dibuja la lista de fuentes (`default` bloqueada + fuentes del proyecto) y botón `+ Importar (.ttf/.otf)`.
pub fn show_fonts_list(ui: &mut Ui, fonts: &[FontListEntry]) -> Option<FontPanelAction> {
    let mut act = None;
    ui.horizontal(|ui| {
        if ui.small_button("+ Importar (.ttf/.otf)").on_hover_text("Hornear tipografía a work_dir/fonts/").clicked() {
            act = Some(FontPanelAction::OpenImport);
        }
    });
    ui.add_space(4.0);

    ScrollArea::vertical().id_salt("fonts_list_scroll").max_height(132.0).auto_shrink([false, true]).show(ui, |ui| {
        // Fuente integrada "default" (bloqueada, 8x8).
        let (dr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
        let p = ui.painter();
        p.rect(dr, Rounding::same(4.0), CARD_BG, Stroke::new(1.0_f32, CARD_BORDER));
        crate::editor_icons::draw_studio_icon(p, Rect::from_min_size(Pos2::new(dr.left() + 6.0, dr.center().y - 6.5), Vec2::splat(13.0)), StudioIcon::Lock, TEXT_DIM);
        p.text(Pos2::new(dr.left() + 24.0, dr.center().y), Align2::LEFT_CENTER, DEFAULT_FONT_NAME, FontId::proportional(11.5), TEXT);
        let br = Rect::from_min_size(Pos2::new(dr.right() - 42.0, dr.center().y - 8.0), Vec2::new(36.0, 16.0));
        p.rect(br, Rounding::same(8.0), PILL_BG, Stroke::new(1.0_f32, CARD_BORDER));
        p.text(br.center(), Align2::CENTER_CENTER, "8×8", FontId::monospace(9.5), TEXT_MUTED);
        ui.add_space(3.0);

        for f in fonts {
            let (fr, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
            let bg = if resp.hovered() { CARD_HOVER_BG } else { CARD_BG };
            let p = ui.painter();
            p.rect(fr, Rounding::same(4.0), bg, Stroke::new(1.0_f32, CARD_BORDER));
            p.text(Pos2::new(fr.left() + 8.0, fr.center().y), Align2::LEFT_CENTER, truncate_label(&f.name, 14), FontId::proportional(11.5), TEXT);
            let mode_lbl = format!("{:.0}px · {}", f.base_size, if f.smooth { "Suave" } else { "Pixel" });
            p.text(Pos2::new(fr.right() - 28.0, fr.center().y), Align2::RIGHT_CENTER, mode_lbl, FontId::monospace(9.0), TEXT_DIM);
            let mut del_ui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(fr.right() - 23.0, fr.center().y - 10.0), Vec2::splat(20.0))));
            if studio_icon_btn(&mut del_ui, StudioIcon::Trash, 20.0, false, true, true, &format!("Eliminar '{}'", f.name)).clicked() {
                act = Some(FontPanelAction::DeleteFont(f.name.clone()));
            }
            ui.add_space(3.0);
        }
    });
    act
}

impl RustiEditorApp {
    pub(crate) fn refresh_fonts_cache(&mut self) {
        self.project_fonts = font_io::list_project_fonts(&self.project_path);
        self.blocks_canvas.available_fonts = font_io::collect_font_names(&self.project_path);
    }

    pub(crate) fn show_bottom_left_panel(&mut self, ui: &mut Ui) {
        ui.separator();
        show_bottom_left_tabs(ui, &mut self.bottom_tab, self.viewport.engine.project.sounds.len(), self.project_fonts.len());
        match self.bottom_tab {
            BottomLeftTab::Sounds => {
                let imp_info = self.sound_editor.workers.active_import_info().map(|(l, e, _)| (l, e));
                if let Some(sact) = self.sound_tree.show(ui, &self.viewport.engine.project.sounds, self.selected_sound_key.as_deref(), &self.object_tree.search_query, imp_info) {
                    self.room_editor.close();
                    self.handle_sound_tree_action(sact);
                }
            }
            BottomLeftTab::Fonts => {
                if let Some(fact) = show_fonts_list(ui, &self.project_fonts) {
                    self.handle_font_panel_action(fact);
                }
            }
        }
    }

    fn handle_font_panel_action(&mut self, act: FontPanelAction) {
        match act {
            FontPanelAction::OpenImport => {
                self.font_modal.open();
            }
            FontPanelAction::DeleteFont(name) => {
                match font_io::delete_project_font(&self.project_path, &name) {
                    Ok(()) => {
                        self.dirty_state.dirty = true;
                        self.viewport.invalidate_font(&name);
                        self.refresh_fonts_cache();
                        self.status = format!("Fuente eliminada: {} (sin guardar)", name);
                    }
                    Err(e) => self.status = e,
                }
            }
        }
    }

    pub(crate) fn show_font_import_modal_if_open(&mut self, ctx: &Context) {
        if self.pending_leave.is_some() { return; }
        if let Some(conf) = self.font_modal.show(ctx, &self.project_fonts) {
            match font_io::save_baked_font(&self.project_path, &conf.name, &conf.atlas) {
                Ok(saved_name) => {
                    self.dirty_state.dirty = true;
                    self.viewport.invalidate_font(&saved_name);
                    self.refresh_fonts_cache();
                    self.status = format!(
                        "Fuente importada: {} ({}×{} px, {} glifos) (sin guardar)",
                        saved_name, conf.atlas.width, conf.atlas.height, conf.atlas.glyph_count
                    );
                }
                Err(e) => self.status = e,
            }
        }
    }
}

