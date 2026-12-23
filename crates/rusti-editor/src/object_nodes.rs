use crate::object_tree::ObjectAction;
use crate::theme::ACCENT_SAGE;
use eframe::egui::{self, Color32, Painter, Pos2, Rect, RichText, Rounding, Stroke, Ui, Vec2};
use rusti_player::project::SpriteDef;
use rusti_player::{NodeDef, NodeKind};

#[derive(Debug, Clone)]
pub enum SearchMatch {
    Object(usize),
    Node(usize, String),
}

pub enum NodeModal {
    RenameNode { object_name: String, node_id: String, old_name: String, input: String },
    ConfirmDeleteNode { object_name: String, node_id: String, node_name: String, kind: NodeKind },
}

pub fn node_matches_query(node: &NodeDef, query: &str) -> bool {
    !query.is_empty() && node.name.to_lowercase().contains(query)
}

pub fn object_has_matching_node(obj: &SpriteDef, query: &str) -> bool {
    !query.is_empty() && obj.nodes.iter().any(|n| node_matches_query(n, query))
}

pub fn object_matches_query(obj: &SpriteDef, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    obj.name.to_lowercase().contains(query) || object_has_matching_node(obj, query)
}

pub fn paint_node_icon(painter: &Painter, rect: Rect, kind: NodeKind) {
    let r = rect.shrink(2.0);
    match kind {
        NodeKind::Script => {
            let col = Color32::from_rgb(104, 178, 240);
            painter.rect_filled(r, Rounding::same(2.0), col.linear_multiply(0.32));
            painter.rect_stroke(r, Rounding::same(2.0), Stroke::new(1.1_f32, col));
            let y1 = r.top() + r.height() * 0.34;
            let y2 = r.top() + r.height() * 0.66;
            painter.line_segment([Pos2::new(r.left() + 2.5, y1), Pos2::new(r.right() - 2.5, y1)], Stroke::new(1.2_f32, col));
            painter.line_segment([Pos2::new(r.left() + 2.5, y2), Pos2::new(r.right() - 4.0, y2)], Stroke::new(1.2_f32, col));
        }
        NodeKind::Costume => {
            let col = Color32::from_rgb(188, 134, 236);
            painter.rect_filled(r, Rounding::same(2.0), col.linear_multiply(0.28));
            painter.rect_stroke(r, Rounding::same(2.0), Stroke::new(1.1_f32, col));
            painter.circle_filled(Pos2::new(r.left() + r.width() * 0.34, r.top() + r.height() * 0.36), 1.6, col);
            let pts = vec![
                Pos2::new(r.left() + 1.5, r.bottom() - 1.5),
                Pos2::new(r.center().x + 0.5, r.center().y - 0.5),
                Pos2::new(r.right() - 1.5, r.bottom() - 1.5),
            ];
            painter.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
        }
        NodeKind::Hitbox => {
            let col = Color32::from_rgb(235, 108, 108);
            painter.rect_filled(r, Rounding::same(1.5), col.linear_multiply(0.25));
            painter.rect_stroke(r, Rounding::same(1.5), Stroke::new(1.3_f32, col));
            painter.circle_filled(r.center(), 1.6, col);
        }
        NodeKind::Sound => {
            let col = Color32::from_rgb(207, 99, 207);
            painter.rect_filled(r, Rounding::same(2.0), col.linear_multiply(0.25));
            painter.circle_filled(Pos2::new(r.left() + r.width() * 0.42, r.bottom() - 2.6), 2.2, col);
            painter.line_segment([Pos2::new(r.left() + r.width() * 0.56, r.bottom() - 2.8), Pos2::new(r.left() + r.width() * 0.56, r.top() + 1.5)], Stroke::new(1.4_f32, col));
            painter.line_segment([Pos2::new(r.left() + r.width() * 0.56, r.top() + 1.5), Pos2::new(r.right() - 1.5, r.top() + 3.0)], Stroke::new(1.4_f32, col));
        }
    }
}

pub fn show_add_node_menu(ui: &mut Ui, obj: &SpriteDef, action: &mut Option<ObjectAction>) {
    let has_costume = obj.nodes.iter().any(|n| n.kind == NodeKind::Costume);
    let has_hitbox = obj.nodes.iter().any(|n| n.kind == NodeKind::Hitbox);
    if ui.button("+ Script").clicked() {
        *action = Some(ObjectAction::AddNode {
            object_name: obj.name.clone(),
            kind: NodeKind::Script,
        });
        ui.close_menu();
    }
    let sprite_btn = ui
        .add_enabled(!has_costume, egui::Button::new("+ Sprite"))
        .on_disabled_hover_text("Este objeto ya tiene su nodo Sprite único");
    if sprite_btn.clicked() {
        *action = Some(ObjectAction::AddNode {
            object_name: obj.name.clone(),
            kind: NodeKind::Costume,
        });
        ui.close_menu();
    }
    let hb_enabled = !obj.is_stage && !has_hitbox && !has_costume;
    let hb_tip = if has_costume {
        "Las hitboxes de este objeto se editan en Sprite → Hitbox"
    } else if obj.is_stage {
        "Stage no admite Hitbox"
    } else {
        "Este objeto ya tiene una Hitbox"
    };
    if ui
        .add_enabled(hb_enabled, egui::Button::new("+ Hitbox"))
        .on_disabled_hover_text(hb_tip)
        .clicked()
    {
        *action = Some(ObjectAction::AddNode {
            object_name: obj.name.clone(),
            kind: NodeKind::Hitbox,
        });
        ui.close_menu();
    }
    if ui.button("+ Sonido").clicked() {
        *action = Some(ObjectAction::AddNode {
            object_name: obj.name.clone(),
            kind: NodeKind::Sound,
        });
        ui.close_menu();
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_object_nodes_list(
    ui: &mut Ui,
    obj: &SpriteDef,
    obj_idx: usize,
    selected_idx: usize,
    selected_node_id: Option<&str>,
    query: &str,
    first_match: &mut Option<SearchMatch>,
    node_modal: &mut Option<NodeModal>,
    action: &mut Option<ObjectAction>,
) {
    let obj_name_matches = !query.is_empty() && obj.name.to_lowercase().contains(query);
    ui.indent(format!("obj_nodes_{}", obj.name), |ui| {
        if obj.nodes.is_empty() {
            ui.label(RichText::new("(Sin nodos)").small().weak());
            return;
        }
        for node in &obj.nodes {
            let is_match = node_matches_query(node, query);
            if !query.is_empty() && !obj_name_matches && !is_match {
                continue;
            }
            if is_match && first_match.is_none() {
                *first_match = Some(SearchMatch::Node(obj_idx, node.id.clone()));
            }
            let is_selected = selected_idx == obj_idx && selected_node_id == Some(node.id.as_str());
            let row_w = ui.available_width().max(36.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 20.0), egui::Sense::click());
            let painter = ui.painter();
            if is_selected {
                painter.rect_filled(rect, Rounding::same(3.0), ui.visuals().selection.bg_fill);
            } else if is_match {
                painter.rect_filled(rect, Rounding::same(3.0), Color32::from_rgba_unmultiplied(112, 178, 146, 52));
            } else if resp.hovered() {
                painter.rect_filled(rect, Rounding::same(3.0), Color32::from_white_alpha(14));
            }
            if is_match {
                painter.rect_stroke(rect, Rounding::same(3.0), Stroke::new(1.0_f32, ACCENT_SAGE));
            }
            let ico_rect = Rect::from_min_size(rect.min + Vec2::new(3.0, 2.0), Vec2::splat(16.0));
            paint_node_icon(painter, ico_rect, node.kind);
            let text_col = if is_selected {
                ui.visuals().selection.stroke.color
            } else if is_match {
                ACCENT_SAGE
            } else {
                ui.visuals().text_color()
            };
            let mut job = egui::text::LayoutJob::simple_singleline(
                node.name.clone(),
                egui::FontId::proportional(12.5),
                text_col,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 24.0).max(16.0));
            let galley = ui.fonts(|f| f.layout_job(job));
            painter
                .with_clip_rect(rect.intersect(ui.clip_rect()))
                .galley(rect.min + Vec2::new(22.0, 2.5), galley, Color32::TRANSPARENT);

            if resp.clicked() {
                *action = Some(ObjectAction::SelectNode {
                    object_idx: obj_idx,
                    node_id: node.id.clone(),
                });
            }
            resp.context_menu(|ui| {
                ui.label(RichText::new(&node.name).strong());
                ui.separator();
                if ui.button("Renombrar").clicked() {
                    *node_modal = Some(NodeModal::RenameNode {
                        object_name: obj.name.clone(),
                        node_id: node.id.clone(),
                        old_name: node.name.clone(),
                        input: node.name.clone(),
                    });
                    ui.close_menu();
                }
                if node.kind == NodeKind::Script && ui.button("Duplicar").clicked() {
                    *action = Some(ObjectAction::DuplicateNode {
                        object_name: obj.name.clone(),
                        node_id: node.id.clone(),
                    });
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95)))
                    .clicked()
                {
                    *node_modal = Some(NodeModal::ConfirmDeleteNode {
                        object_name: obj.name.clone(),
                        node_id: node.id.clone(),
                        node_name: node.name.clone(),
                        kind: node.kind,
                    });
                    ui.close_menu();
                }
            });
        }
    });
}

pub fn show_node_modal(
    ctx: &egui::Context,
    modal_slot: &mut Option<NodeModal>,
    action: &mut Option<ObjectAction>,
) {
    let Some(modal) = modal_slot.as_mut() else {
        return;
    };
    let mut close = false;
    let title = match modal {
        NodeModal::RenameNode { .. } => "Renombrar nodo",
        NodeModal::ConfirmDeleteNode { .. } => "Eliminar nodo",
    };
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| match modal {
            NodeModal::RenameNode { object_name, node_id, old_name, input } => {
                ui.label(format!("Nuevo nombre para '{}':", old_name));
                let ed = ui.text_edit_singleline(input);
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if (ui.button("Guardar").clicked() || enter) && !input.trim().is_empty() {
                        *action = Some(ObjectAction::RenameNode {
                            object_name: object_name.clone(),
                            node_id: node_id.clone(),
                            new_name: input.clone(),
                        });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
            NodeModal::ConfirmDeleteNode { object_name, node_id, node_name, kind } => {
                let extra = match kind {
                    NodeKind::Hitbox => " (la hitbox pasará a 'none')",
                    NodeKind::Costume => " (se eliminará sprite.rml)",
                    NodeKind::Script => " (se eliminarán sus bloques)",
                    NodeKind::Sound => " (solo quita la referencia en el objeto)",
                };
                ui.label(format!("¿Eliminar el nodo '{}' de '{}'{}?", node_name, object_name, extra));
                ui.horizontal(|ui| {
                    if ui
                        .button(RichText::new("Eliminar").color(Color32::from_rgb(235, 95, 95)))
                        .clicked()
                    {
                        *action = Some(ObjectAction::DeleteNode {
                            object_name: object_name.clone(),
                            node_id: node_id.clone(),
                        });
                        close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            }
        });
    if close {
        *modal_slot = None;
    }
}

