//! Tolerant accessors over `serde_json::Value`. Source data is messy
//! (numbers as strings, a single string where a list is expected), so
//! typed extraction goes through these instead of strict serde structs.

use serde_json::{Map, Value};

pub fn f64_of(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

pub fn num(obj: &Value, key: &str) -> Option<f64> {
    obj.get(key).and_then(f64_of)
}

pub fn string(obj: &Value, key: &str) -> Option<String> {
    match obj.get(key)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn boolean(obj: &Value, key: &str) -> Option<bool> {
    match obj.get(key)? {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => Some(n.as_f64() != Some(0.0)),
        _ => None,
    }
}

/// A list of strings; also accepts one string, or an empty table that the
/// Lua conversion turned into an object.
pub fn strings(obj: &Value, key: &str) -> Vec<String> {
    match obj.get(key) {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|x| match x {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => vec![],
    }
}

pub fn array<'a>(obj: &'a Value, key: &str) -> &'a [Value] {
    match obj.get(key) {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

/// Copies every key not in `used` into `extra` as `<prefix>.<key>`.
pub fn collect_extra(
    obj: &Value,
    used: &[&str],
    prefix: &str,
    extra: &mut std::collections::BTreeMap<String, Value>,
) {
    if let Value::Object(map) = obj {
        for (k, v) in map {
            if !used.contains(&k.as_str()) {
                extra.insert(format!("{prefix}.{k}"), v.clone());
            }
        }
    }
}

pub fn empty_object() -> Value {
    Value::Object(Map::new())
}
