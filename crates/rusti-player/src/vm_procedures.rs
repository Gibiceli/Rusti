use crate::project::BlockDef;
use crate::vm::{Frame, RustiEngine, ThreadState};
use crate::vm_helpers::{extract_field_val, val_to_bool, val_to_str};
use serde_json::{json, Value};
use std::collections::HashMap;

pub(crate) const MAX_PROC_DEPTH: usize = 128;

#[derive(Debug, Clone)]
pub(crate) struct ProcDef {
    pub(crate) proccode: String,
    pub(crate) body_start: Option<String>,
    pub(crate) arg_names: Vec<String>,
    pub(crate) arg_ids: Vec<String>,
    pub(crate) arg_types: Vec<String>,
    pub(crate) warp: bool,
}

fn proc_key(proccode: &str) -> String {
    proccode.trim().to_lowercase()
}

fn raw_prop(fields: &HashMap<String, Value>, inputs: &HashMap<String, Value>, keys: &[&str]) -> Option<Value> {
    if let Some(v) = keys.iter().find_map(|&k| fields.get(k)) {
        return Some(v.clone());
    }
    let v = keys.iter().find_map(|&k| inputs.get(k))?;
    if let Some(arr) = v.as_array().filter(|a| a.len() >= 2) {
        if let Some(lit) = arr[1].as_array().filter(|l| l.len() >= 2) {
            return Some(lit[1].clone());
        }
        return Some(arr[1].clone());
    }
    Some(v.clone())
}

fn str_prop(fields: &HashMap<String, Value>, inputs: &HashMap<String, Value>, keys: &[&str]) -> String {
    raw_prop(fields, inputs, keys)
        .map(|v| val_to_str(&extract_field_val(&v)).trim().to_string())
        .unwrap_or_default()
}

fn bool_prop(fields: &HashMap<String, Value>, inputs: &HashMap<String, Value>, keys: &[&str]) -> bool {
    raw_prop(fields, inputs, keys).is_some_and(|v| val_to_bool(&extract_field_val(&v)))
}

fn parse_str_list(val: &Value) -> Vec<String> {
    let inner = match val {
        Value::Array(a) if a.len() == 1 && (a[0].is_array() || a[0].is_string()) => &a[0],
        other => other,
    };
    match inner {
        Value::Array(a) => a.iter().map(|v| val_to_str(v).trim().to_string()).filter(|s| !s.is_empty()).collect(),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() { return Vec::new(); }
            if t.starts_with('[') {
                if let Ok(Value::Array(a)) = serde_json::from_str::<Value>(t) {
                    return a.iter().map(|v| val_to_str(v).trim().to_string()).filter(|x| !x.is_empty()).collect();
                }
            }
            t.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
        }
        _ => Vec::new(),
    }
}

fn list_prop(fields: &HashMap<String, Value>, inputs: &HashMap<String, Value>, keys: &[&str]) -> Vec<String> {
    raw_prop(fields, inputs, keys).map(|v| parse_str_list(&v)).unwrap_or_default()
}

fn infer_types(proccode: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = proccode.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '%' { continue; }
        match chars.peek().copied() {
            Some('b' | 'B') => { out.push("boolean".to_string()); chars.next(); }
            Some('s' | 'S' | 'n' | 'N') => { out.push("string_number".to_string()); chars.next(); }
            _ => {}
        }
    }
    out
}

fn parse_proc_def(blocks: &HashMap<String, BlockDef>, def_block: &BlockDef) -> Option<ProcDef> {
    let proto = def_block
        .inputs
        .get("custom_block")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(1))
        .and_then(|v| v.as_str())
        .and_then(|id| blocks.get(id));

    let pick_str = |keys: &[&str]| {
        proto
            .map(|p| str_prop(&p.fields, &p.inputs, keys))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| str_prop(&def_block.fields, &def_block.inputs, keys))
    };
    let pick_list = |keys: &[&str]| {
        proto
            .map(|p| list_prop(&p.fields, &p.inputs, keys))
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| list_prop(&def_block.fields, &def_block.inputs, keys))
    };

    let proccode = pick_str(&["PROCCODE", "proccode", "NAME", "name"]);
    if proccode.is_empty() { return None; }
    let arg_names = pick_list(&["ARGUMENTNAMES", "argumentnames", "ARGS", "args"]);
    let arg_ids = pick_list(&["ARGUMENTIDS", "argumentids"]);
    let mut arg_types = pick_list(&["ARGUMENTTYPES", "argumenttypes", "TYPES", "types"]);
    if arg_types.is_empty() { arg_types = infer_types(&proccode); }
    let warp = proto.is_some_and(|p| bool_prop(&p.fields, &p.inputs, &["WARP", "warp"]))
        || bool_prop(&def_block.fields, &def_block.inputs, &["WARP", "warp"]);

    Some(ProcDef { proccode, body_start: def_block.next.clone(), arg_names, arg_ids, arg_types, warp })
}

fn arg_reporter_name(block: &BlockDef) -> String {
    str_prop(&block.fields, &block.inputs, &["VALUE", "NAME", "ARG", "PARAM"])
}

fn is_bool_type(ty: &str) -> bool {
    matches!(ty.trim().to_lowercase().as_str(), "boolean" | "bool" | "%b" | "b")
}

impl RustiEngine {
    pub(crate) fn rebuild_proc_registry(&mut self) {
        self.procedures = self
            .templates
            .iter()
            .map(|tpl| {
                let mut map = HashMap::new();
                for block in tpl.blocks.values() {
                    if block.opcode == "procedures_definition" {
                        if let Some(def) = parse_proc_def(&tpl.blocks, block) {
                            map.insert(proc_key(&def.proccode), def);
                        }
                    }
                }
                map
            })
            .collect();
    }

    pub(crate) fn register_proc_definition(&mut self, tpl_idx: usize, block: &BlockDef) {
        let Some(def) = self.templates.get(tpl_idx).and_then(|t| parse_proc_def(&t.blocks, block)) else {
            return;
        };
        if tpl_idx >= self.procedures.len() {
            self.procedures.resize_with(tpl_idx + 1, HashMap::new);
        }
        self.procedures[tpl_idx].insert(proc_key(&def.proccode), def);
    }

    fn lookup_proc(&self, tpl_idx: usize, proccode: &str) -> Option<ProcDef> {
        let key = proc_key(proccode);
        if key.is_empty() { return None; }
        self.procedures.get(tpl_idx)?.get(&key).cloned()
    }

    pub(crate) fn total_proc_depth(&self) -> usize {
        let active = self
            .active_thread_idx
            .and_then(|ti| self.threads.get(ti))
            .map(|t| t.stack.iter().filter(|f| matches!(f, Frame::Proc { .. })).count())
            .unwrap_or(0);
        self.proc_base_depth + active
    }

    fn eval_proc_args(&mut self, inst_id: u64, def: &ProcDef, call_block: &BlockDef) -> HashMap<String, Value> {
        let call_ids = list_prop(&call_block.fields, &call_block.inputs, &["ARGUMENTIDS", "argumentids"]);
        let call_names = list_prop(&call_block.fields, &call_block.inputs, &["ARGUMENTNAMES", "argumentnames"]);
        let count = def.arg_names.len().max(def.arg_ids.len()).max(call_ids.len()).max(call_names.len());
        let mut args = HashMap::new();
        for i in 0..count {
            let name = def.arg_names.get(i).or_else(|| call_names.get(i)).cloned().unwrap_or_default();
            let id = def.arg_ids.get(i).or_else(|| call_ids.get(i)).cloned().unwrap_or_default();
            let is_bool = def.arg_types.get(i).is_some_and(|t| is_bool_type(t));
            let (ai, ai1, ali, ali1) = (format!("ARG{}", i), format!("ARG{}", i + 1), format!("arg{}", i), format!("arg{}", i + 1));
            let found = [id.as_str(), name.as_str(), ai.as_str(), ai1.as_str(), ali.as_str(), ali1.as_str()]
                .into_iter()
                .find(|k| !k.is_empty() && call_block.inputs.contains_key(*k));
            let val = match found {
                Some(k) => {
                    let raw = self.eval_value_input(inst_id, &call_block.inputs, k);
                    if is_bool { json!(val_to_bool(&raw)) } else { raw }
                }
                None if is_bool => json!(false),
                None => json!(""),
            };
            if !name.is_empty() { args.insert(name, val.clone()); }
            if !id.is_empty() { args.insert(id, val); }
        }
        args
    }

    pub(crate) fn exec_proc_call(&mut self, ti: usize, inst_id: u64, tpl_idx: usize, block: &BlockDef) {
        let next = block.next.clone();
        let proccode = str_prop(&block.fields, &block.inputs, &["PROCCODE", "proccode", "NAME", "name"]);
        let Some(def) = self.lookup_proc(tpl_idx, &proccode) else {
            self.threads[ti].current = next;
            return;
        };
        if self.total_proc_depth() >= MAX_PROC_DEPTH {
            self.threads[ti].current = next;
            return;
        }
        let args = self.eval_proc_args(inst_id, &def, block);
        let warp = def.warp || bool_prop(&block.fields, &block.inputs, &["WARP", "warp"]);
        if let Some(body_start) = def.body_start {
            self.threads[ti].stack.push(Frame::Proc { args, warp, next_block: next, is_reporter_root: false });
            self.threads[ti].current = Some(body_start);
        } else {
            self.threads[ti].current = next;
        }
    }

    pub(crate) fn exec_proc_return(&mut self, ti: usize, inst_id: u64, inputs: &HashMap<String, Value>) {
        let ret_val = if inputs.contains_key("VALUE") {
            self.eval_value_input(inst_id, inputs, "VALUE")
        } else {
            Value::Null
        };
        self.last_proc_return = ret_val.clone();
        let found = self.threads[ti].stack.iter().rposition(|f| matches!(f, Frame::Proc { .. }));
        if let Some(idx) = found {
            let (next_block, is_root) = match &self.threads[ti].stack[idx] {
                Frame::Proc { next_block, is_reporter_root, .. } => (next_block.clone(), *is_reporter_root),
                _ => (None, false),
            };
            self.threads[ti].stack.truncate(idx);
            if !is_root {
                self.threads[ti].current = next_block;
                return;
            }
        }
        self.threads[ti].event_return = Some(ret_val);
        self.threads[ti].current = None;
        self.threads[ti].done = true;
    }

    fn eval_proc_call_reporter(&mut self, inst_id: u64, tpl_idx: usize, block: &BlockDef) -> Value {
        let proccode = str_prop(&block.fields, &block.inputs, &["PROCCODE", "proccode", "NAME", "name"]);
        let Some(def) = self.lookup_proc(tpl_idx, &proccode) else { return Value::Null; };
        let base_depth = self.total_proc_depth();
        if base_depth >= MAX_PROC_DEPTH { return Value::Null; }
        let args = self.eval_proc_args(inst_id, &def, block);
        let Some(body_start) = def.body_start else { return Value::Null; };
        let sub_ti = self.threads.len();
        self.threads.push(ThreadState {
            instance_id: inst_id,
            stack: vec![Frame::Proc { args, warp: true, next_block: None, is_reporter_root: true }],
            current: Some(body_start),
            done: false,
            event_payload: self.active_event_payload.clone(),
            event_return: None,
        });
        let prev_base = self.proc_base_depth;
        self.proc_base_depth = base_depth;
        self.step_thread(sub_ti);
        self.proc_base_depth = prev_base;
        let ret = self.threads.get(sub_ti).and_then(|t| t.event_return.clone()).unwrap_or(Value::Null);
        if sub_ti + 1 == self.threads.len() {
            self.threads.pop();
        } else if let Some(t) = self.threads.get_mut(sub_ti) {
            t.done = true;
        }
        ret
    }

    fn lookup_proc_arg(&self, key: &str) -> Option<Value> {
        let k = key.trim();
        if k.is_empty() { return None; }
        let thread = self.threads.get(self.active_thread_idx?)?;
        for frame in thread.stack.iter().rev() {
            if let Frame::Proc { args, .. } = frame {
                return args.get(k).cloned();
            }
        }
        None
    }

    pub(crate) fn try_eval_proc_reporter(&mut self, inst_id: u64, tpl_idx: usize, block: &BlockDef) -> Option<Value> {
        match block.opcode.as_str() {
            "argument_reporter_string_number" => {
                Some(self.lookup_proc_arg(&arg_reporter_name(block)).unwrap_or_else(|| json!("")))
            }
            "argument_reporter_boolean" => {
                Some(json!(self.lookup_proc_arg(&arg_reporter_name(block)).as_ref().is_some_and(val_to_bool)))
            }
            "procedures_call" | "procedures_call_reporter" => {
                Some(self.eval_proc_call_reporter(inst_id, tpl_idx, block))
            }
            _ => None,
        }
    }
}
