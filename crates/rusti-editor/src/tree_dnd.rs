use crate::folder_io::{is_same_or_descendant, parent_folder};
use crate::object_tree::ObjectAction;
use crate::theme::ACCENT_SAGE;
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DragPayload {
    Object(String),
    Folder(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropTarget {
    ObjectRelative { target: String, before: bool },
    IntoFolder(String),
    FolderRelative { target: String, before: bool },
}

#[derive(Default)]
pub struct TreeDndState {
    pub dragging: Option<DragPayload>,
    pub hovered_target: Option<DropTarget>,
    pub released_object: Option<String>,
}

impl TreeDndState {
    pub fn begin_frame(&mut self) {
        self.hovered_target = None;
        self.released_object = None;
    }

    pub fn dragging_object(&self) -> Option<&str> {
        match &self.dragging {
            Some(DragPayload::Object(name)) => Some(name.as_str()),
            _ => None,
        }
    }

    pub fn track_drag_source(&mut self, resp: &egui::Response, payload: DragPayload) {
        if resp.drag_started() {
            self.dragging = Some(payload);
        }
    }

    pub fn evaluate_object_row(
        &mut self,
        ui: &egui::Ui,
        painter: &Painter,
        rect: Rect,
        obj_name: &str,
    ) {
        let Some(drag) = self.dragging.as_ref() else {
            return;
        };
        if !matches!(drag, DragPayload::Object(n) if n != obj_name) {
            return;
        }
        let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if !rect.contains(pos) {
            return;
        }
        let before = pos.y < rect.center().y;
        let line_y = if before { rect.top() } else { rect.bottom() };
        painter.line_segment(
            [Pos2::new(rect.left() + 6.0, line_y), Pos2::new(rect.right() - 4.0, line_y)],
            Stroke::new(2.0_f32, ACCENT_SAGE),
        );
        self.hovered_target = Some(DropTarget::ObjectRelative {
            target: obj_name.to_string(),
            before,
        });
    }

    pub fn evaluate_folder_row(
        &mut self,
        ui: &egui::Ui,
        painter: &Painter,
        rect: Rect,
        folder_path: &str,
    ) {
        let Some(drag) = self.dragging.as_ref() else {
            return;
        };
        let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if !rect.contains(pos) {
            return;
        }
        match drag {
            DragPayload::Object(_) => {
                painter.rect_stroke(rect, 3.0, Stroke::new(1.8_f32, ACCENT_SAGE));
                painter.rect_filled(rect, 3.0, Color32::from_rgba_unmultiplied(112, 178, 146, 36));
                self.hovered_target = Some(DropTarget::IntoFolder(folder_path.to_string()));
            }
            DragPayload::Folder(src) => {
                if is_same_or_descendant(folder_path, src) {
                    return;
                }
                let h = rect.height().max(1.0);
                let rel = (pos.y - rect.top()) / h;
                if rel < 0.25 {
                    painter.line_segment(
                        [Pos2::new(rect.left() + 6.0, rect.top()), Pos2::new(rect.right() - 4.0, rect.top())],
                        Stroke::new(2.0_f32, ACCENT_SAGE),
                    );
                    self.hovered_target = Some(DropTarget::FolderRelative {
                        target: folder_path.to_string(),
                        before: true,
                    });
                } else if rel > 0.75 {
                    painter.line_segment(
                        [Pos2::new(rect.left() + 6.0, rect.bottom()), Pos2::new(rect.right() - 4.0, rect.bottom())],
                        Stroke::new(2.0_f32, ACCENT_SAGE),
                    );
                    self.hovered_target = Some(DropTarget::FolderRelative {
                        target: folder_path.to_string(),
                        before: false,
                    });
                } else {
                    painter.rect_stroke(rect, 3.0, Stroke::new(1.8_f32, ACCENT_SAGE));
                    painter.rect_filled(rect, 3.0, Color32::from_rgba_unmultiplied(112, 178, 146, 36));
                    self.hovered_target = Some(DropTarget::IntoFolder(folder_path.to_string()));
                }
            }
        }
    }

    pub fn evaluate_root_zone(&mut self, ui: &egui::Ui, painter: &Painter, rect: Rect) {
        if self.dragging.is_none() || self.hovered_target.is_some() {
            return;
        }
        let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if !rect.contains(pos) {
            return;
        }
        painter.rect_stroke(rect, 3.0, Stroke::new(1.5_f32, ACCENT_SAGE));
        self.hovered_target = Some(DropTarget::IntoFolder(String::new()));
    }

    pub fn finish_frame(&mut self, ui: &egui::Ui) -> Option<ObjectAction> {
        let released = ui.input(|i| i.pointer.any_released());
        if !released {
            return None;
        }
        let drag = self.dragging.take()?;
        let Some(target) = self.hovered_target.take() else {
            if let DragPayload::Object(name) = drag {
                self.released_object = Some(name);
            }
            return None;
        };
        resolve_drop(drag, target)
    }
}

fn resolve_drop(drag: DragPayload, target: DropTarget) -> Option<ObjectAction> {
    match (drag, target) {
        (DragPayload::Object(name), DropTarget::IntoFolder(folder)) => {
            Some(ObjectAction::MoveToFolder { name, folder })
        }
        (DragPayload::Object(name), DropTarget::ObjectRelative { target, before }) => {
            Some(ObjectAction::DropObjectRelative { name, target, before })
        }
        (DragPayload::Folder(src), DropTarget::IntoFolder(dst_parent)) => {
            if !dst_parent.is_empty() && is_same_or_descendant(&dst_parent, &src) {
                None
            } else if parent_folder(&src) == dst_parent {
                None
            } else {
                Some(ObjectAction::MoveFolderInto {
                    path: src,
                    target_parent: dst_parent,
                })
            }
        }
        (DragPayload::Folder(src), DropTarget::FolderRelative { target, before }) => {
            if is_same_or_descendant(&target, &src) {
                None
            } else {
                Some(ObjectAction::DropFolderRelative {
                    path: src,
                    target,
                    before,
                })
            }
        }
        _ => None,
    }
}

