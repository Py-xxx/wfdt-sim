//! Warframe tools: ability numbers, a build's frame stats and casts, and
//! ability scripts (draft, validate, promote).

use crate::catalog::StoreCatalog;
use crate::tools::{build_arg, envelope, err, Out};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Mutex;
use wf_engine::rules::RulesUsed;
use wf_store::Store;

/// One ability by name, or a Warframe's four, with each one's script.
pub fn get_ability(store: &Store, name: &str) -> Out {
    let list = match store.ability(name).map_err(err)? {
        Some(a) => vec![a],
        None => store.abilities_of(name).map_err(err)?,
    };
    if list.is_empty() {
        return Err(format!("no ability or Warframe named {name:?} (abilities come in with `thicc sync`)"));
    }
    let cat = StoreCatalog::new(store);
    let out: Vec<Value> = list
        .iter()
        .map(|a| {
            let script = cat.scripts().source(&a.name).map(|(src, origin)| json!({"origin": origin, "source": src}));
            json!({"ability": a, "script": script})
        })
        .collect();
    Ok(envelope(store, json!({"abilities": out}), &BTreeSet::new(), &[]))
}

/// The frame of a build: stats with sources, and what each cast does.
pub fn frame_stats(store: &Store, build: &Value) -> Out {
    let b = build_arg(store, build)?;
    let fb = b.frame.as_ref().ok_or("the build has no \"frame\"")?;
    let mut rules = RulesUsed::default();
    let rf = wf_engine::frame::resolve_frame(&StoreCatalog::new(store), fb, &mut rules)?;
    let ids: Vec<&str> = rules.ids().collect();
    let assumed: BTreeSet<String> =
        ids.iter().filter(|id| wf_engine::rules::status(id).uncertain()).map(|s| s.to_string()).collect();
    let casts: Vec<Value> = rf
        .outcomes
        .iter()
        .zip(&rf.casts)
        .map(|(o, c)| {
            json!({
                "ability": o.ability, "mode": c.mode, "helminth": o.helminth,
                "cost": o.cost, "drain_per_s": o.drain, "cast_time": o.cast_time,
                "lasts": if o.lasts().is_finite() { json!(o.lasts()) } else { json!("while channelled") },
                "refreshable": o.refreshable, "exalted_weapon": o.exalted_weapon,
                "buffs": o.effects.iter().map(|e| json!({"kind": e.buff.kind, "value": e.buff.value,
                    "seconds": if e.duration.is_finite() { json!(e.duration) } else { json!("while channelled") }})).collect::<Vec<_>>(),
                "energy_multiplier": o.energy_multiplier,
                "placed": o.placed,
                "enemies": o.enemy,
                "defense": o.defense,
            })
        })
        .collect();
    let v = json!({
        "warframe": rf.warframe.name,
        "abilities": rf.abilities.iter().map(|a| json!({"name": a.ability.name, "helminth": a.helminth})).collect::<Vec<_>>(),
        "stats": rf.stats,
        "casts": casts,
        "notes": rf.notes,
        "rules": ids,
    });
    Ok(envelope(store, v, &assumed, &[]))
}

/// A quick survivability check (see `wf_calib::survival`).
pub fn survival(store: &Store, build: &Value, enemy: Option<&str>, level: f64) -> Out {
    let b = build_arg(store, build)?;
    let (v, ids) = wf_calib::survival::check(&StoreCatalog::new(store), &b, enemy, level)?;
    let assumed: BTreeSet<String> =
        ids.iter().filter(|id| wf_engine::rules::status(id).uncertain()).map(|s| s.to_string()).collect();
    Ok(envelope(store, v, &assumed, &[]))
}

/// Saves a script as a draft and validates it at once.
pub fn draft_script(writer: &Mutex<Store>, store: &Store, ability: &str, source: &str, note: Option<&str>) -> Out {
    let a = store.ability(ability).map_err(err)?.ok_or_else(|| format!("no ability named {ability:?}"))?;
    let w = writer.lock().map_err(err)?;
    let rec = w.add_script(&a.name, source, note).map_err(err)?;
    let v = wf_script::validate(source, &a);
    let status = if v.ok { "validated" } else { "draft" };
    w.set_script_validation(rec.id, status, &serde_json::to_value(&v).map_err(err)?).map_err(err)?;
    Ok(json!({
        "script": rec.id, "ability": a.name, "version": rec.version, "status": status, "validation": v,
        "next": if v.ok { "check the samples, then promote_script to use it" } else { "fix the errors and draft again" },
    }))
}

/// Re-runs validation (after ability data changed, say).
pub fn validate_script(writer: &Mutex<Store>, store: &Store, id: i64) -> Out {
    let rec = store.script(id).map_err(err)?.ok_or_else(|| format!("no script {id}"))?;
    let a = store.ability(&rec.ability).map_err(err)?.ok_or_else(|| format!("no ability named {:?}", rec.ability))?;
    let v = wf_script::validate(&rec.source, &a);
    let status = match (v.ok, rec.status.as_str()) {
        (true, "promoted") => "promoted",
        (true, _) => "validated",
        (false, _) => "draft",
    };
    writer
        .lock()
        .map_err(err)?
        .set_script_validation(id, status, &serde_json::to_value(&v).map_err(err)?)
        .map_err(err)?;
    Ok(json!({"script": id, "ability": a.name, "status": status, "validation": v}))
}

/// Makes a validated script the one simulations use for its ability.
pub fn promote_script(writer: &Mutex<Store>, store: &Store, id: i64) -> Out {
    let rec = store.script(id).map_err(err)?.ok_or_else(|| format!("no script {id}"))?;
    if rec.status != "validated" {
        return Err(format!("script {id} is {}; only a validated script can be promoted", rec.status));
    }
    let rec = writer.lock().map_err(err)?.promote_script(id).map_err(err)?;
    Ok(json!({"script": rec.id, "ability": rec.ability, "version": rec.version, "status": rec.status,
              "note": "simulations now use this script for the ability"}))
}

/// Scripts in the database (drafts too), and the built-in ones.
pub fn list_scripts(store: &Store, ability: Option<&str>) -> Out {
    let stored: Vec<Value> = store
        .scripts(ability)
        .map_err(err)?
        .into_iter()
        .map(|s| {
            json!({"script": s.id, "ability": s.ability, "version": s.version, "status": s.status,
                         "note": s.note, "created_at": s.created_at})
        })
        .collect();
    let cat = StoreCatalog::new(store);
    let in_use: Vec<Value> =
        cat.scripts().list().into_iter().map(|(k, o)| json!({"ability": k, "origin": o})).collect();
    Ok(json!({"stored": stored, "in_use": in_use, "api": wf_script::API}))
}
