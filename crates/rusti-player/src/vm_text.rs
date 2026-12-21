use crate::vm::RustiEngine;
use crate::vm_math::indexed_keys;
use serde_json::{json, Value};
use std::collections::HashMap;

pub(crate) fn utf8_letter_of(text: &str, index_1based: f32) -> String {
    let idx = index_1based.floor() as isize;
    if idx < 1 {
        return String::new();
    }
    text.chars()
        .nth((idx - 1) as usize)
        .map(|c| c.to_string())
        .unwrap_or_default()
}

pub(crate) fn utf8_substring(text: &str, start_1based: f32, end_1based: f32) -> String {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len() as isize;
    if len == 0 {
        return String::new();
    }
    let start_i = start_1based.floor() as isize;
    let end_i = end_1based.floor() as isize;
    if end_i < 1 || start_i > len || start_i > end_i {
        return String::new();
    }
    let s = (start_i.max(1) - 1) as usize;
    let e = end_i.min(len) as usize;
    chars[s..e].iter().collect()
}

impl RustiEngine {
    pub(crate) fn try_eval_text_operator(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> Option<Value> {
        let val = match opcode {
            "operator_join" => {
                let keys = indexed_keys(inputs, "STRING");
                let mut out = String::new();
                for key in keys {
                    out.push_str(&self.eval_str_input(inst_id, inputs, &key));
                }
                json!(out)
            }
            "operator_length" => {
                let s = self.eval_str_input(inst_id, inputs, "STRING");
                json!(s.chars().count())
            }
            "operator_letter_of" => {
                let i = self.eval_num_input(inst_id, inputs, "LETTER", 1.0);
                let s = self.eval_str_input(inst_id, inputs, "STRING");
                json!(utf8_letter_of(&s, i))
            }
            "operator_contains" => {
                let s = self.eval_str_input(inst_id, inputs, "STRING1");
                let sub = self.eval_str_input(inst_id, inputs, "STRING2");
                json!(s.to_lowercase().contains(&sub.to_lowercase()))
            }
            "operator_newline" => json!("\n"),
            "operator_substring" => {
                let s = self.eval_str_input(inst_id, inputs, "STRING");
                let ini = self.eval_num_input(inst_id, inputs, "START", 1.0);
                let fin = self.eval_num_input(inst_id, inputs, "END", 1.0);
                json!(utf8_substring(&s, ini, fin))
            }
            "operator_starts_with" => {
                let s = self.eval_str_input(inst_id, inputs, "STRING");
                let prefix = self.eval_str_input(inst_id, inputs, "PREFIX");
                json!(s.to_lowercase().starts_with(&prefix.to_lowercase()))
            }
            "operator_ends_with" => {
                let s = self.eval_str_input(inst_id, inputs, "STRING");
                let suffix = self.eval_str_input(inst_id, inputs, "SUFFIX");
                json!(s.to_lowercase().ends_with(&suffix.to_lowercase()))
            }
            "operator_replace_all" => {
                let search = self.eval_str_input(inst_id, inputs, "SEARCH");
                let replace = self.eval_str_input(inst_id, inputs, "REPLACE");
                let s = self.eval_str_input(inst_id, inputs, "STRING");
                if search.is_empty() {
                    json!(s)
                } else {
                    json!(s.replace(&search, &replace))
                }
            }
            _ => return None,
        };
        Some(val)
    }
}

