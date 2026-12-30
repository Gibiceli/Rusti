use crate::bytecode::{ExprId, ExprOp, Op};
use crate::bytecode_compiler::ScriptCompiler;
use crate::input::normalize_key_name;
use crate::project::BlockDef;
use crate::vm_helpers::field_str;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

impl<'a> ScriptCompiler<'a> {
    pub(super) fn c_var_name(&mut self, ins: &HashMap<String, Value>, fields: &HashMap<String, Value>, d: usize) -> ExprId {
        if ins.contains_key("NAME") {
            self.c_val(ins, "NAME", d)
        } else if let Some(v) = field_str(fields, "VARIABLE") {
            self.push_e(ExprOp::ConstStr(v))
        } else {
            self.c_val(ins, "VARIABLE", d)
        }
    }

    pub(super) fn c_ext_rep(&mut self, b: &BlockDef, d: usize) -> Option<ExprOp> {
        let ins = &b.inputs;
        let node = match b.opcode.as_str() {
            "operator_neq" => ExprOp::Neq(self.c_val(ins, "OPERAND1", d), self.c_val(ins, "OPERAND2", d)),
            "operator_lte" => ExprOp::Lte(self.c_num(ins, "OPERAND1", 0.0, d), self.c_num(ins, "OPERAND2", 0.0, d)),
            "operator_gte" => ExprOp::Gte(self.c_num(ins, "OPERAND1", 0.0, d), self.c_num(ins, "OPERAND2", 0.0, d)),
            "operator_join" if ins.len() == 2 && ins.contains_key("STRING1") && ins.contains_key("STRING2") => {
                ExprOp::Join(self.c_val(ins, "STRING1", d), self.c_val(ins, "STRING2", d))
            }
            "operator_letter_of" => ExprOp::LetterOf(self.c_val(ins, "STRING", d), self.c_num(ins, "LETTER", 1.0, d)),
            "operator_length" => ExprOp::StrLen(self.c_val(ins, "STRING", d)),
            "instance_my_id" => ExprOp::MyId,
            "map_get" => ExprOp::MapGet(self.c_val(ins, "MAP", d), self.c_val(ins, "KEY", d)),
            "sensing_object_var" => {
                let name = self.c_var_name(ins, &b.fields, d);
                let target = self.c_val(ins, "TARGET", d);
                ExprOp::ObjectVar { target, name }
            }
            "sensing_key_just_pressed" => match self.lit_str(ins, "KEY_OPTION") {
                Some(k) => ExprOp::KeyJustPressedConst(normalize_key_name(&k)),
                None => ExprOp::KeyJustPressed(self.c_val(ins, "KEY_OPTION", d)),
            },
            "sensing_key_just_released" => ExprOp::KeyJustReleased(self.c_val(ins, "KEY_OPTION", d)),
            "sensing_mouse_just_pressed" => ExprOp::MouseJustPressed,
            "sensing_mouse_just_released" => ExprOp::MouseJustReleased,
            "sensing_gui_mouse_x" => ExprOp::GuiMouseX,
            "sensing_gui_mouse_y" => ExprOp::GuiMouseY,
            "sensing_gui_width" => ExprOp::GuiWidth,
            "sensing_gui_height" => ExprOp::GuiHeight,
            _ => return None,
        };
        Some(node)
    }

    pub(super) fn c_ext_stmt(&mut self, b: &BlockDef) -> bool {
        let ins = &b.inputs;
        match b.opcode.as_str() {
            "map_set" => {
                let m = self.c_val(ins, "MAP", 0);
                let k = self.c_val(ins, "KEY", 0);
                let v = self.c_val(ins, "VALUE", 0);
                self.ops.push(Op::MapSet(m, k, v));
                true
            }
            "instance_set_var" => {
                let name = self.c_var_name(ins, &b.fields, 0);
                let target = self.c_val(ins, "TARGET", 0);
                let val = self.c_val(ins, "VALUE", 0);
                self.ops.push(Op::InstanceSetVar { name, target, val });
                true
            }
            _ => false,
        }
    }

    #[inline]
    pub(super) fn fb_expr(b: &BlockDef) -> ExprOp { ExprOp::FallbackBlock(Arc::new(b.clone())) }
    #[inline]
    pub(super) fn fb_op(b: &BlockDef) -> Op { Op::FallbackBlock { block: Arc::new(b.clone()) } }
}

