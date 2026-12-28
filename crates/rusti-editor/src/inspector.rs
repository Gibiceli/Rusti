use eframe::egui::{self, Color32, Response, RichText, Ui};
use rusti_player::project::SpriteDef;

const HITBOX_SHAPES: &[(&str, &str)] = &[
    ("none", "Ninguna (Sin colisión)"),
    ("box", "Caja / Rectángulo"),
    ("circle", "Círculo"),
    ("capsule", "Cápsula / Cilindro 2D"),
    ("pixel_perfect", "Pixel-Perfect (Avanzado)"),
];

#[derive(Debug, Clone, Copy, Default)]
pub struct InspectorEditResult {
    pub folder_changed: bool,
    pub transform_changed: bool,
    pub transform_active: bool,
    pub transform_committed: bool,
    pub hitbox_changed: bool,
    pub hitbox_active: bool,
    pub hitbox_committed: bool,
}

impl InspectorEditResult {
    pub fn any_changed(&self) -> bool {
        self.folder_changed || self.transform_changed || self.hitbox_changed
    }
}

fn track_drag(r: &Response, changed: &mut bool, active: &mut bool, committed: &mut bool) {
    if r.changed() {
        *changed = true;
    }
    if r.dragged() || r.has_focus() {
        *active = true;
    }
    if r.drag_stopped() || r.lost_focus() {
        *committed = true;
    }
}

/// Renders the Inspector for the selected object, tracking atomic drag vs commit events.
pub fn show_inspector(
    ui: &mut Ui,
    sprite: &mut SpriteDef,
    highlight_hitbox: Option<&str>,
    scroll_to_hitbox: bool,
) -> InspectorEditResult {
    let mut res = InspectorEditResult::default();

    ui.horizontal(|ui| {
        ui.strong(&sprite.name);
        if sprite.is_stage {
            ui.label(RichText::new("(Escenario)").weak());
        }
    });
    ui.separator();

    egui::Grid::new("rusti_inspector_grid")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.label("Carpeta:");
            if ui.text_edit_singleline(&mut sprite.folder).changed() {
                res.folder_changed = true;
            }
            ui.end_row();

            if !sprite.is_stage {
                ui.label("Posición X / Y:");
                ui.horizontal(|ui| {
                    let rx = ui.add(egui::DragValue::new(&mut sprite.x).speed(1.0).prefix("x: "));
                    track_drag(&rx, &mut res.transform_changed, &mut res.transform_active, &mut res.transform_committed);
                    let ry = ui.add(egui::DragValue::new(&mut sprite.y).speed(1.0).prefix("y: "));
                    track_drag(&ry, &mut res.transform_changed, &mut res.transform_active, &mut res.transform_committed);
                });
                ui.end_row();

                ui.label("Tamaño / Dir:");
                ui.horizontal(|ui| {
                    let rs = ui.add(
                        egui::DragValue::new(&mut sprite.size)
                            .speed(1.0)
                            .range(1.0..=1000.0)
                            .suffix("%"),
                    );
                    track_drag(&rs, &mut res.transform_changed, &mut res.transform_active, &mut res.transform_committed);
                    let rd = ui.add(
                        egui::DragValue::new(&mut sprite.direction)
                            .speed(1.0)
                            .range(-180.0..=180.0)
                            .suffix("°"),
                    );
                    track_drag(&rd, &mut res.transform_changed, &mut res.transform_active, &mut res.transform_committed);
                });
                ui.end_row();

                ui.label("Visible:");
                if ui.checkbox(&mut sprite.visible, "Mostrar en escena").changed() {
                    res.transform_changed = true;
                    res.transform_committed = true;
                }
                ui.end_row();

                ui.label("Escena:");
                if ui
                    .checkbox(&mut sprite.spawn_on_start, "Instanciar al iniciar escena")
                    .changed()
                {
                    res.transform_changed = true;
                    res.transform_committed = true;
                }
                ui.end_row();

                ui.label("Tags:");
                let mut tags_csv = sprite.tags.join(", ");
                let rt = ui.text_edit_singleline(&mut tags_csv);
                if rt.changed() {
                    sprite.tags = tags_csv
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    res.transform_changed = true;
                }
                if rt.lost_focus() {
                    res.transform_committed = true;
                }
                ui.end_row();
            }
        });

    if sprite.is_stage {
        return res;
    }

    ui.add_space(6.0);
    ui.separator();

    let hb_frame = if highlight_hitbox.is_some() {
        egui::Frame::none()
            .fill(Color32::from_rgba_unmultiplied(235, 95, 95, 22))
            .stroke(egui::Stroke::new(1.5_f32, Color32::from_rgb(235, 108, 108)))
            .rounding(egui::Rounding::same(6.0))
            .inner_margin(egui::Margin::same(6.0))
    } else {
        egui::Frame::none()
    };

    let hb_resp = hb_frame.show(ui, |ui| {
        if let Some(node_name) = highlight_hitbox {
            ui.strong(RichText::new(format!("Hitbox · {}", node_name)).color(Color32::from_rgb(245, 145, 145)));
        } else {
            ui.strong("Hitbox opcional");
        }
        ui.add_space(4.0);

        let current_label = HITBOX_SHAPES
            .iter()
            .find(|(id, _)| *id == sprite.hitbox.shape)
            .map(|(_, l)| *l)
            .unwrap_or("Ninguna (Sin colisión)");

        egui::ComboBox::from_id_salt("hitbox_shape_combo")
            .selected_text(current_label)
            .width(ui.available_width().min(220.0))
            .show_ui(ui, |ui| {
                for (id, label) in HITBOX_SHAPES {
                    if ui.selectable_label(sprite.hitbox.shape == *id, *label).clicked()
                        && sprite.hitbox.shape != *id
                    {
                        sprite.hitbox.shape = (*id).to_string();
                        res.hitbox_changed = true;
                        res.hitbox_committed = true;
                    }
                }
            });

        if sprite.hitbox.shape == "pixel_perfect" {
            ui.add_space(4.0);
            ui.label(
                RichText::new("[!] Pixel-Perfect consume más CPU que box/circle/capsule.")
                    .small()
                    .color(Color32::from_rgb(245, 195, 108)),
            );
        }

        if sprite.hitbox.shape != "none" {
            ui.add_space(4.0);
            egui::Grid::new("rusti_hitbox_grid")
                .num_columns(2)
                .spacing([8.0, 5.0])
                .show(ui, |ui| {
                    if sprite.hitbox.shape == "circle" {
                        ui.label("Radio (px):");
                        let rr = ui.add(egui::DragValue::new(&mut sprite.hitbox.radius).range(1.0..=500.0));
                        track_drag(&rr, &mut res.hitbox_changed, &mut res.hitbox_active, &mut res.hitbox_committed);
                        ui.end_row();
                    } else {
                        ui.label("Ancho / Alto:");
                        ui.horizontal(|ui| {
                            let rw = ui.add(egui::DragValue::new(&mut sprite.hitbox.width).range(2.0..=500.0).prefix("W: "));
                            track_drag(&rw, &mut res.hitbox_changed, &mut res.hitbox_active, &mut res.hitbox_committed);
                            let rh = ui.add(egui::DragValue::new(&mut sprite.hitbox.height).range(2.0..=500.0).prefix("H: "));
                            track_drag(&rh, &mut res.hitbox_changed, &mut res.hitbox_active, &mut res.hitbox_committed);
                        });
                        ui.end_row();
                    }

                    ui.label("Offset X / Y:");
                    ui.horizontal(|ui| {
                        let rox = ui.add(egui::DragValue::new(&mut sprite.hitbox.offset_x).prefix("x: "));
                        track_drag(&rox, &mut res.hitbox_changed, &mut res.hitbox_active, &mut res.hitbox_committed);
                        let roy = ui.add(egui::DragValue::new(&mut sprite.hitbox.offset_y).prefix("y: "));
                        track_drag(&roy, &mut res.hitbox_changed, &mut res.hitbox_active, &mut res.hitbox_committed);
                    });
                    ui.end_row();
                });

            if ui.checkbox(&mut sprite.hitbox.is_trigger, "Sensor / Trigger (sin bloqueo)").changed() {
                res.hitbox_changed = true;
                res.hitbox_committed = true;
            }
            if ui.checkbox(&mut sprite.hitbox.debug_visible, "Mostrar hitbox en rojo (0.3) en escena").changed() {
                res.hitbox_changed = true;
                res.hitbox_committed = true;
            }
        }
        if !sprite.hitboxes.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("Hitboxes adicionales:").small().strong());
            for nh in &mut sprite.hitboxes {
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut nh.enabled, &nh.name).changed() {
                        res.hitbox_changed = true;
                        res.hitbox_committed = true;
                    }
                    ui.label(RichText::new(format!("({})", nh.config.shape)).small().weak());
                });
            }
        }
    });
    if scroll_to_hitbox {
        hb_resp.response.scroll_to_me(Some(egui::Align::Center));
    }

    res
}
