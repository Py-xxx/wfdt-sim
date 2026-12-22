//! Realism values measured in the Simulacrum.
//!
//! Some realism fields are really game behaviour (how wide a melee swing is,
//! how often enemy shots land) rather than how a player plays. Once a test
//! measures one, the value is stored here with the test that measured it
//! and used in place of the preset's estimate. A request that sets the field
//! itself still wins.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use wf_sim::Realism;
use wf_store::Store;

/// The settings key the measured values live under.
pub const KEY: &str = "measured_realism";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    pub value: Value,
    /// What was measured and how (game patch, setup, number of tries).
    pub note: String,
    /// The test that measured it, when it was planned with plan_test.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<i64>,
}

/// Every measured realism value, by field.
pub fn all(store: &Store) -> Result<BTreeMap<String, Measured>> {
    Ok(match store.setting(KEY)? {
        Some(v) => serde_json::from_value(v)?,
        None => BTreeMap::new(),
    })
}

/// Stores a measured value for a realism field. The value must fit the
/// field (a number for a number, true/false for a switch).
pub fn record(store: &Store, field: &str, value: Value, note: &str, test: Option<i64>) -> Result<Measured> {
    let mut probe = serde_json::to_value(Realism::default())?;
    let Some(slot) = probe.get_mut(field) else {
        let names: Vec<String> = probe.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
        bail!("no realism field {field:?}; fields: {}", names.join(", "));
    };
    *slot = value.clone();
    if let Err(e) = serde_json::from_value::<Realism>(probe) {
        bail!("{field} = {value}: {e}");
    }
    if note.trim().is_empty() {
        bail!("give a note: what was measured, the game patch, and how many tries");
    }
    let m = Measured { value, note: note.trim().to_string(), test };
    let mut map = all(store)?;
    map.insert(field.to_string(), m.clone());
    store.set_setting(KEY, Some(&serde_json::to_value(&map)?))?;
    Ok(m)
}

/// Forgets a measured value (the preset's estimate applies again).
pub fn remove(store: &Store, field: &str) -> Result<bool> {
    let mut map = all(store)?;
    let had = map.remove(field).is_some();
    if had {
        store.set_setting(KEY, if map.is_empty() { None } else { Some(serde_json::to_value(&map)?) }.as_ref())?;
    }
    Ok(had)
}

/// Puts measured values into a realism request (a preset name, an object,
/// or nothing) for every field the request does not set itself. Returns the
/// fields it filled in.
pub fn overlay(measured: &BTreeMap<String, Measured>, r: &mut Option<Value>) -> Vec<String> {
    if measured.is_empty() {
        return vec![];
    }
    let mut obj = match r.take() {
        None | Some(Value::Null) => Map::new(),
        Some(Value::String(p)) => Map::from_iter([("preset".to_string(), Value::String(p.to_ascii_lowercase()))]),
        Some(Value::Object(m)) => m,
        Some(other) => {
            *r = Some(other);
            return vec![];
        }
    };
    let mut filled = Vec::new();
    for (k, m) in measured {
        if !obj.contains_key(k) {
            obj.insert(k.clone(), m.value.clone());
            filled.push(k.clone());
        }
    }
    *r = Some(Value::Object(obj));
    filled
}

/// `overlay` with the values stored in the database; errors read as none.
pub fn overlay_stored(store: &Store, r: &mut Option<Value>) -> Vec<String> {
    all(store).map(|m| overlay(&m, r)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn m(v: Value) -> Measured {
        Measured { value: v, note: "test".into(), test: None }
    }

    #[test]
    fn overlay_fills_only_unset_fields() {
        let map = BTreeMap::from([("melee_arc".to_string(), m(json!(120.0))), ("accuracy".to_string(), m(json!(0.5)))]);
        let mut r = Some(json!({"preset": "good", "accuracy": 0.9}));
        let filled = overlay(&map, &mut r);
        assert_eq!(filled, vec!["melee_arc".to_string()]);
        assert_eq!(r.as_ref().unwrap()["accuracy"], json!(0.9));
        assert_eq!(r.as_ref().unwrap()["melee_arc"], json!(120.0));

        let mut r = Some(json!("Casual"));
        overlay(&map, &mut r);
        assert_eq!(r.as_ref().unwrap()["preset"], json!("casual"));
        let realism: wf_sim::RealismInput = serde_json::from_value(r.unwrap()).unwrap();
        assert_eq!(realism.resolve().unwrap().melee_arc, 120.0);

        let mut none = None;
        overlay(&BTreeMap::new(), &mut none);
        assert!(none.is_none());
    }

    #[test]
    fn record_checks_the_field_and_value() {
        let store = Store::open_in_memory().unwrap();
        assert!(record(&store, "melee_arc", json!(140.0), "Nikana Prime, 5 swings, patch 39", None).is_ok());
        assert!(record(&store, "no_such_field", json!(1.0), "x", None).is_err());
        assert!(record(&store, "melee_arc", json!("wide"), "x", None).is_err());
        assert!(record(&store, "melee_arc", json!(90.0), " ", None).is_err());
        assert_eq!(all(&store).unwrap()["melee_arc"].value, json!(140.0));
        assert!(remove(&store, "melee_arc").unwrap());
        assert!(all(&store).unwrap().is_empty());
    }
}
