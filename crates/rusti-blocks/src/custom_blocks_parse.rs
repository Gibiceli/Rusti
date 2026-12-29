use serde_json::Value;
use crate::custom_blocks::ParamKind;
use rusti_player::project::BlockDef;

pub(crate) fn val_to_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Array(a) => a.first().map(val_to_str).unwrap_or_default(),
        _ => String::new(),
    }
}

pub(crate) fn parse_str_list(v: &Value) -> Vec<String> {
    let inner = match v {
        Value::Array(a) if a.len() == 1 && (a[0].is_array() || a[0].is_string()) => &a[0],
        other => other,
    };
    match inner {
        Value::Array(a) => a.iter().map(val_to_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() { return Vec::new(); }
            if t.starts_with('[') {
                if let Ok(Value::Array(a)) = serde_json::from_str::<Value>(t) {
                    return a.iter().map(val_to_str).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
                }
            }
            t.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
        }
        _ => Vec::new(),
    }
}

pub(crate) fn infer_types(proccode: &str) -> Vec<ParamKind> {
    let mut out = Vec::new();
    let mut chars = proccode.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '%' { continue; }
        match chars.peek().copied() {
            Some('b' | 'B') => { out.push(ParamKind::Boolean); chars.next(); }
            Some('s' | 'S' | 'n' | 'N') => { out.push(ParamKind::StringNumber); chars.next(); }
            _ => {}
        }
    }
    out
}

pub(crate) fn pick_str(a: &BlockDef, b: Option<&BlockDef>, keys: &[&str]) -> String {
    for blk in [b, Some(a)].into_iter().flatten() {
        for &k in keys {
            if let Some(v) = blk.fields.get(k) {
                let s = val_to_str(v).trim().to_string();
                if !s.is_empty() { return s; }
            }
        }
    }
    String::new()
}

pub(crate) fn pick_list(a: &BlockDef, b: Option<&BlockDef>, keys: &[&str]) -> Vec<String> {
    for blk in [b, Some(a)].into_iter().flatten() {
        for &k in keys {
            if let Some(v) = blk.fields.get(k) {
                let l = parse_str_list(v);
                if !l.is_empty() { return l; }
            }
        }
    }
    Vec::new()
}

pub(crate) fn pick_bool(a: &BlockDef, b: Option<&BlockDef>, keys: &[&str]) -> bool {
    for blk in [b, Some(a)].into_iter().flatten() {
        for &k in keys {
            if let Some(v) = blk.fields.get(k) {
                let raw = match v { Value::Array(arr) => arr.first().unwrap_or(v), _ => v };
                return match raw {
                    Value::Bool(flag) => *flag,
                    Value::String(s) => matches!(s.trim().to_lowercase().as_str(), "true" | "1" | "si" | "sí"),
                    Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
                    _ => false,
                };
            }
        }
    }
    false
}

