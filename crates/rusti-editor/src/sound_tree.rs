use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Ui};
use rusti_player::sounds::{normalize_sound_folder, SoundAsset};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone)]
pub enum SoundTreeAction {
    SelectSound(String),
    CreateGlobalSound,
    ImportGlobalSound,
}

#[derive(Default)]
pub struct SoundTreeState {
    pub collapsed_folders: HashSet<String>,
    pub section_collapsed: bool,
}

impl SoundTreeState {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        sounds: &[SoundAsset],
        selected_sound_key: Option<&str>,
        search_query: &str,
    ) -> Option<SoundTreeAction> {
        let mut action = None;
        let query = search_query.trim().to_lowercase();
        let matching: Vec<&SoundAsset> = sounds
            .iter()
            .filter(|s| {
                query.is_empty()
                    || s.key.to_lowercase().contains(&query)
                    || s.file.to_lowercase().contains(&query)
                    || s.folder.to_lowercase().contains(&query)
            })
            .collect();

        ui.separator();
        ui.horizontal(|ui| {
            let (ar, aresp) = ui.allocate_exact_size(egui::vec2(14.0, 18.0), egui::Sense::click());
            draw_vec_triangle(ui.painter(), ar.center(), self.section_collapsed, ui.visuals().text_color());
            let txt = ui.selectable_label(false, RichText::new(format!("Sonidos ({})", sounds.len())).strong());
            if aresp.clicked() || txt.clicked() {
                self.section_collapsed = !self.section_collapsed;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Importar...").on_hover_text("Importar .wav/.ogg/.mp3 a sounds/").clicked() {
                    action = Some(SoundTreeAction::ImportGlobalSound);
                }
                if ui.small_button("+ Sonido").on_hover_text("Crear entrada de sonido global").clicked() {
                    action = Some(SoundTreeAction::CreateGlobalSound);
                }
            });
        });

        if self.section_collapsed && query.is_empty() {
            return action;
        }
        if matching.is_empty() {
            let msg = if sounds.is_empty() { "(Sin sonidos)" } else { "(Sin coincidencias)" };
            ui.label(RichText::new(msg).small().weak());
            return action;
        }

        let mut root_items = Vec::new();
        let mut by_folder: BTreeMap<String, Vec<&SoundAsset>> = BTreeMap::new();
        for s in matching {
            let f = normalize_sound_folder(&s.folder);
            if f.is_empty() {
                root_items.push(s);
            } else {
                by_folder.entry(f).or_default().push(s);
            }
        }

        egui::ScrollArea::vertical().id_salt("sounds_tree_scroll").max_height(180.0).show(ui, |ui| {
            for s in root_items {
                draw_sound_row(ui, s, selected_sound_key, !query.is_empty(), &mut action);
            }
            for (folder, items) in by_folder {
                let closed = query.is_empty() && self.collapsed_folders.contains(&folder);
                let clicked = ui.horizontal(|ui| {
                    let (ar, aresp) = ui.allocate_exact_size(egui::vec2(12.0, 16.0), egui::Sense::click());
                    draw_vec_triangle(ui.painter(), ar.center(), closed, Color32::from_rgb(207, 150, 207));
                    let lbl = ui.selectable_label(false, RichText::new(format!("{} ({})", folder, items.len())).color(Color32::from_rgb(207, 150, 207)));
                    aresp.clicked() || lbl.clicked()
                }).inner;
                if clicked {
                    if closed {
                        self.collapsed_folders.remove(&folder);
                    } else {
                        self.collapsed_folders.insert(folder.clone());
                    }
                }
                if !closed {
                    ui.indent(format!("snd_fld_{}", folder), |ui| {
                        for s in items {
                            draw_sound_row(ui, s, selected_sound_key, !query.is_empty(), &mut action);
                        }
                    });
                }
            }
        });
        action
    }
}

fn draw_vec_triangle(painter: &egui::Painter, center: egui::Pos2, collapsed: bool, color: Color32) {
    use egui::Pos2;
    let pts = if collapsed {
        vec![Pos2::new(center.x - 2.5, center.y - 4.0), Pos2::new(center.x + 3.5, center.y), Pos2::new(center.x - 2.5, center.y + 4.0)]
    } else {
        vec![Pos2::new(center.x - 4.0, center.y - 2.5), Pos2::new(center.x + 4.0, center.y - 2.5), Pos2::new(center.x, center.y + 3.5)]
    };
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

fn draw_sound_row(
    ui: &mut Ui,
    sound: &SoundAsset,
    selected_key: Option<&str>,
    highlight: bool,
    action: &mut Option<SoundTreeAction>,
) {
    let selected = selected_key.is_some_and(|k| k.eq_ignore_ascii_case(&sound.key));
    let text_col = if selected {
        ui.visuals().selection.stroke.color
    } else if highlight {
        Color32::from_rgb(225, 145, 225)
    } else {
        ui.visuals().text_color()
    };
    let badge = if sound.looping { "[loop]" } else { "[sfx]" };
    let resp = ui.selectable_label(selected, RichText::new(format!("{} {}", badge, sound.key)).color(text_col).size(11.5));
    if highlight {
        ui.painter().rect_stroke(resp.rect, Rounding::same(3.0), Stroke::new(1.0_f32, Color32::from_rgb(207, 99, 207)));
    }
    if resp.clicked() {
        *action = Some(SoundTreeAction::SelectSound(sound.key.clone()));
    }
    if !sound.file.is_empty() {
        resp.on_hover_text(format!("sounds/{} · {:.0}% · {:.2}x", sound.file, sound.volume * 100.0, sound.pitch));
    }
}

pub(crate) fn paint_waveform_box(
    ui: &Ui,
    rect: egui::Rect,
    asset: &SoundAsset,
    peaks: Option<&[f32]>,
    progress: f32,
    pos: f64,
    dur: f64,
) {
    use egui::{Pos2, Rect, Vec2};
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, Rounding::same(7.0), Color32::from_rgb(18, 24, 21));
    painter.rect_stroke(rect, Rounding::same(7.0), Stroke::new(1.1_f32, Color32::from_rgb(56, 76, 66)));
    let inner = rect.shrink2(Vec2::new(10.0, 12.0));
    if asset.file.is_empty() {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Sin archivo asignado — pulsa 'Importar audio...'", egui::FontId::proportional(12.5), Color32::from_gray(155));
        return;
    }
    if let Some(bars) = peaks {
        let n = bars.len().max(1);
        let step = inner.width() / n as f32;
        let cy = inner.center().y;
        let max_h = inner.height() * 0.48;
        for (i, &p) in bars.iter().enumerate() {
            let x = inner.left() + (i as f32 + 0.5) * step;
            let hh = (p * max_h).max(2.0);
            let col = if i as f32 / n as f32 <= progress { Color32::from_rgb(218, 128, 218) } else { Color32::from_rgb(92, 141, 118) };
            painter.line_segment([Pos2::new(x, cy - hh), Pos2::new(x, cy + hh)], Stroke::new((step * 0.62).clamp(1.5, 4.0), col));
        }
    } else {
        let bar = Rect::from_center_size(inner.center(), Vec2::new(inner.width(), 14.0));
        painter.rect_filled(bar, Rounding::same(5.0), Color32::from_rgb(38, 48, 43));
        let fill_w = bar.width() * progress;
        if fill_w > 1.0 {
            painter.rect_filled(Rect::from_min_size(bar.min, Vec2::new(fill_w, bar.height())), Rounding::same(5.0), Color32::from_rgb(207, 99, 207));
        }
        let lbl = if dur > 0.0 { format!("Audio OGG · {:.2}s / {:.2}s", pos, dur) } else { "Audio OGG listo para reproducir".to_string() };
        painter.text(Pos2::new(bar.center().x, bar.top() - 14.0), egui::Align2::CENTER_CENTER, lbl, egui::FontId::proportional(11.5), Color32::from_gray(205));
    }
    let play_x = inner.left() + inner.width() * progress;
    if progress > 0.001 {
        painter.line_segment([Pos2::new(play_x, rect.top() + 4.0), Pos2::new(play_x, rect.bottom() - 4.0)], Stroke::new(1.6_f32, Color32::WHITE));
    }
}

