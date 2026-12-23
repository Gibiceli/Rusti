use crate::object_tree::ObjectAction;
use eframe::egui::{self, RichText, Ui};
use rusti_player::project::SpriteDef;
use rusti_player::NodeKind;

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
                let sprite_btn = ui
                    .add_enabled(!has_costume, egui::Button::new("+ Sprite"))
                    .on_disabled_hover_text("Este objeto ya tiene su nodo Sprite único");
                if sprite_btn.clicked() {
                    action = Some(ObjectAction::AddNode {
                        object_name: obj.name.clone(),
                        kind: NodeKind::Costume,
                    });
                }
                let hb_enabled = !obj.is_stage && !has_hitbox && !has_costume;
                let hb_tip = if has_costume {
                    "Las hitboxes de este objeto se editan en Sprite → Hitbox"
                } else {
                    "Stage no admite Hitbox"
                };
                if ui
                    .add_enabled(hb_enabled, egui::Button::new("+ Hitbox"))
                    .on_disabled_hover_text(hb_tip)
                    .clicked()
                {
                    action = Some(ObjectAction::AddNode {
                        object_name: obj.name.clone(),
                        kind: NodeKind::Hitbox,
                    });
                }
                if ui.button("+ Sonido").clicked() {
                    action = Some(ObjectAction::AddNode {
                        object_name: obj.name.clone(),
                        kind: NodeKind::Sound,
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
