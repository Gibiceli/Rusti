use crate::object_tree::ObjectAction;
use crate::theme::ACCENT_SAGE;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Rounding, Stroke, TextureHandle, Ui, Vec2};
use rusti_player::project::SpriteDef;
use rusti_player::NodeKind;

pub fn show_costume_node_view<'a, F>(
    ui: &mut Ui,
    obj: &mut SpriteDef,
    node_name: &str,
    tex_lookup: F,
) where
    F: Fn(usize) -> Option<&'a TextureHandle>,
{
    ui.horizontal(|ui| {
        ui.strong(format!("Disfraz · {} / {}", obj.name, node_name));
        ui.separator();
        ui.label(format!("{} disfraz(ces)", obj.costumes.len()));
    });
    ui.separator();

    if obj.costumes.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("Este objeto no tiene disfraces todavía.").weak());
        });
        return;
    }

    let cur = obj.current_costume.min(obj.costumes.len() - 1);
    ui.add_space(8.0);
    if obj.costumes.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            for (ci, c) in obj.costumes.iter().enumerate() {
                if ui.selectable_label(ci == cur, &c.name).clicked() {
                    obj.current_costume = ci;
                }
            }
        });
        ui.add_space(6.0);
    }

    let c = &obj.costumes[cur];
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_top(|ui| {
            let (frame_rect, _) = ui.allocate_exact_size(Vec2::splat(220.0), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(frame_rect, Rounding::same(8.0), Color32::from_rgb(28, 36, 33));
            painter.rect_stroke(frame_rect, Rounding::same(8.0), Stroke::new(1.2_f32, ACCENT_SAGE));
            if let Some(tex) = tex_lookup(cur) {
                let tsz = tex.size_vec2();
                let scale = (196.0 / tsz.x.max(1.0)).min(196.0 / tsz.y.max(1.0));
                let dst = Rect::from_center_size(frame_rect.center(), tsz * scale);
                painter.image(
                    tex.id(),
                    dst,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                painter.text(
                    frame_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Sin vista previa",
                    egui::FontId::proportional(13.0),
                    Color32::from_gray(150),
                );
            }

            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.strong(&c.name);
                ui.add_space(4.0);
                egui::Grid::new("costume_node_info_grid")
                    .num_columns(2)
                    .spacing([10.0, 5.0])
                    .show(ui, |ui| {
                        ui.label("Formato:");
                        ui.monospace(c.data_format.to_uppercase());
                        ui.end_row();
                        ui.label("Archivo:");
                        ui.monospace(&c.file);
                        ui.end_row();
                        ui.label("Centro rotación:");
                        ui.monospace(format!("({:.1}, {:.1})", c.rotation_center_x, c.rotation_center_y));
                        ui.end_row();
                        ui.label("Resolución bitmap:");
                        ui.monospace(format!("{}x", c.bitmap_resolution));
                        ui.end_row();
                    });
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Vista lista para conectarse al editor vectorial/bitmap (Fase 4).")
                        .small()
                        .weak(),
                );
            });
        });
    });
}

pub fn show_hitbox_node_view(ui: &mut Ui, obj: &SpriteDef, node_name: &str) {
    ui.horizontal(|ui| {
        ui.strong(format!("Hitbox · {} / {}", obj.name, node_name));
        ui.separator();
        ui.label(RichText::new("Enfocada en el Inspector derecho").small().color(ACCENT_SAGE));
    });
    ui.separator();
    ui.add_space(12.0);

    egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(235, 95, 95, 22))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(220, 95, 95)))
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin::same(12.0))
        .show(ui, |ui| {
            ui.strong("Configuración actual de Hitbox");
            ui.add_space(6.0);
            ui.monospace(format!("Forma: {}", obj.hitbox.shape));
            if obj.hitbox.shape == "circle" {
                ui.monospace(format!("Radio: {:.1} px", obj.hitbox.radius));
            } else {
                ui.monospace(format!("Tamaño: {:.1} × {:.1} px", obj.hitbox.width, obj.hitbox.height));
            }
            ui.monospace(format!("Offset: ({:.1}, {:.1})", obj.hitbox.offset_x, obj.hitbox.offset_y));
            ui.monospace(format!(
                "Trigger: {} · Debug visible: {}",
                if obj.hitbox.is_trigger { "Sí" } else { "No" },
                if obj.hitbox.debug_visible { "Sí" } else { "No" }
            ));
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    "Edita la forma, tamaño y offset en la sección resaltada del panel derecho.\nListo para abrir el editor visual de Hitbox (Tarea 1.9).",
                )
                .small()
                .weak(),
            );
        });
}

pub fn show_empty_object_view(ui: &mut Ui, obj: &SpriteDef) -> Option<ObjectAction> {
    let mut action = None;
    let has_costume = obj.nodes.iter().any(|n| n.kind == NodeKind::Costume);
    let has_hitbox = obj.nodes.iter().any(|n| n.kind == NodeKind::Hitbox);
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(28.0);
            ui.strong(format!("Objeto: {}", obj.name));
            ui.add_space(6.0);
            ui.label(
                RichText::new("Este objeto aún no tiene nodos de Script seleccionados.")
                    .weak(),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("+ Script").clicked() {
                    action = Some(ObjectAction::AddNode {
                        object_name: obj.name.clone(),
                        kind: NodeKind::Script,
                    });
                }
                if ui.add_enabled(!has_costume, egui::Button::new("+ Disfraz")).clicked() {
                    action = Some(ObjectAction::AddNode {
                        object_name: obj.name.clone(),
                        kind: NodeKind::Costume,
                    });
                }
                if ui
                    .add_enabled(!obj.is_stage && !has_hitbox, egui::Button::new("+ Hitbox"))
                    .clicked()
                {
                    action = Some(ObjectAction::AddNode {
                        object_name: obj.name.clone(),
                        kind: NodeKind::Hitbox,
                    });
                }
            });
        });
    });
    action
}


pub fn evaluate_inspect_bubble(
    ctx: &egui::Context,
    blocks_canvas: &mut rusti_blocks::BlocksCanvas,
    catalog: &rusti_blocks::BlockCatalog,
    engine: &rusti_player::RustiEngine,
    obj_name: Option<String>,
    active_script_file: Option<&str>,
) {
    let (Some(req), Some(name)) = (blocks_canvas.take_inspect_request(), obj_name) else {
        return;
    };
    let (val, anchor) = match req {
        rusti_blocks::BubbleRequest::Block { block_id, rect } => {
            let prefixed = active_script_file
                .and_then(rusti_player::nodes::script_prefix_for_file)
                .map(|p| format!("{}__{}", p, block_id));
            let v = prefixed
                .as_deref()
                .and_then(|id| engine.eval_block_preview(&name, id))
                .or_else(|| engine.eval_block_preview(&name, &block_id));
            (v, rect)
        }
        rusti_blocks::BubbleRequest::Palette { opcode, rect } => {
            let mut tmp = std::collections::HashMap::new();
            let v = catalog.get_block(&opcode).and_then(|spec| {
                let id = rusti_blocks::palette::instantiate_block(spec, &mut tmp);
                let blk = tmp.get(&id)?;
                engine.eval_opcode_preview(&name, &blk.opcode, &blk.inputs, &blk.fields)
            });
            (v, rect)
        }
    };
    if let Some(text) = val {
        blocks_canvas.show_inspect_bubble(ctx, text, anchor);
    }
}
