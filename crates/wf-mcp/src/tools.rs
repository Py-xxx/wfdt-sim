//! The work behind each tool, synchronous and on its own connection.
//! Every result goes through `envelope`: data version, confidence, and
//! the assumed rules it depends on.

use crate::catalog::StoreCatalog;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, Instant};
use wf_core::{ItemId, Mod, Weapon};
use wf_engine::rules::{self, RulesUsed};
use wf_engine::target::Target;
use wf_engine::{calculate_build, Build, BuildMod};
use wf_opt::{measure, Objective};
use wf_sim::{simulate, Realism, RealismInput, Scenario, SimOptions, SimReport};
use wf_store::Store;

pub type Out = Result<Value, String>;

pub const ENGINE: &str = concat!("dummythicc ", env!("CARGO_PKG_VERSION"));

pub fn open(db: &Path) -> Result<Store, String> {
    Store::open_read_only(db).map_err(|e| format!("cannot open {}: {e}", db.display()))
}

pub fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Adds the data version, a confidence level and the assumed rules.
pub fn envelope(store: &Store, mut v: Value, assumed: &BTreeSet<String>, notes: &[String]) -> Value {
    let dv = store.latest_data_version().ok().flatten();
    let unmodelled = notes.iter().any(|n| {
        let n = n.to_ascii_lowercase();
        n.contains("no effect the engine models") || n.contains("is not simulated") || n.contains("not modelled")
    });
    let contradicted: Vec<&String> =
        assumed.iter().filter(|id| rules::status(id) == rules::RuleStatus::Contradicted).collect();
    let recheck: Vec<String> = assumed
        .iter()
        .filter_map(|id| rules::override_of(id).and_then(|o| o.needs_recheck).map(|w| format!("{id} ({w})")))
        .collect();
    let (confidence, why) = if unmodelled {
        ("low", "part of the build has effects the engine does not model (see notes)")
    } else if !contradicted.is_empty() {
        ("low", "depends on a rule a Simulacrum test contradicted (see assumed)")
    } else if !recheck.is_empty() {
        ("medium", "depends on rules that patch notes touched since they were checked (see recheck)")
    } else if assumed.is_empty() {
        ("high", "every rule used is stated on the wiki or measured")
    } else {
        ("medium", "depends on assumed rules (listed); everything else is wiki-stated")
    };
    if let Value::Object(m) = &mut v {
        m.insert(
            "data_version".into(),
            dv.map(|d| json!({"id": d.id, "imported": d.created_at})).unwrap_or(Value::Null),
        );
        m.insert("confidence".into(), json!({"level": confidence, "why": why}));
        m.insert("assumed".into(), json!(assumed));
        if !recheck.is_empty() {
            m.insert("recheck".into(), json!(recheck));
        }
    }
    v
}

pub fn assumed_of(r: &rules::RulesReport) -> BTreeSet<String> {
    r.assumed.iter().map(|x| x.id.to_string()).collect()
}

/// `{"value": x, "source": ...}` wrappers become `x`; `extra` maps go.
pub fn unsource(v: Value) -> Value {
    match v {
        Value::Object(m) => {
            if m.contains_key("value") && m.contains_key("source") && m.len() <= 3 {
                return unsource(m.get("value").cloned().unwrap_or(Value::Null));
            }
            Value::Object(m.into_iter().filter(|(k, _)| k != "extra").map(|(k, x)| (k, unsource(x))).collect())
        }
        Value::Array(a) => Value::Array(a.into_iter().map(unsource).collect()),
        x => x,
    }
}

/// Drops nulls and rounds floats to 5 significant digits, for compact output.
pub fn tidy(v: Value) -> Value {
    match v {
        Value::Object(m) => {
            Value::Object(m.into_iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k, tidy(x))).collect())
        }
        Value::Array(a) => Value::Array(a.into_iter().map(tidy).collect()),
        Value::Number(n) if n.is_f64() => {
            let x = n.as_f64().unwrap_or(0.0);
            if x == 0.0 || !x.is_finite() {
                return json!(x);
            }
            let p = 10f64.powi(4 - x.abs().log10().floor() as i32);
            json!((x * p).round() / p)
        }
        x => x,
    }
}

fn drop_keys(v: &mut Value, keys: &[&str]) {
    if let Value::Object(m) = v {
        for k in keys {
            m.remove(*k);
        }
    }
}

/// A build: inline JSON or the name of a saved build.
pub fn build_arg(store: &Store, v: &Value) -> Result<Build, String> {
    match v {
        Value::String(name) => {
            let saved =
                store.saved_build(name).map_err(err)?.ok_or_else(|| format!("no saved build named {name:?}"))?;
            serde_json::from_value(saved.build).map_err(|e| format!("saved build {name:?}: {e}"))
        }
        _ => serde_json::from_value(v.clone()).map_err(|e| format!("build: {e}")),
    }
}

pub fn realism_arg(v: &Option<Value>) -> Result<Realism, String> {
    match v {
        None | Some(Value::Null) => Ok(Realism::default()),
        Some(Value::String(p)) => {
            let r: RealismInput = serde_json::from_value(json!({"preset": p.to_ascii_lowercase()}))
                .map_err(|e| format!("realism: {e}"))?;
            r.resolve()
        }
        Some(x) => serde_json::from_value::<RealismInput>(x.clone()).map_err(|e| format!("realism: {e}"))?.resolve(),
    }
}

/// The user's settings (set in the desktop app), used when a request leaves
/// a value out. Whatever a request gives itself wins. Results name what came
/// from settings under `from_settings`.
#[derive(Debug, Default)]
pub struct Defaults(pub Vec<String>);

impl Defaults {
    /// Realism from settings when the request gives none.
    pub fn realism(&mut self, store: &Store, r: &mut Option<Value>) {
        if r.as_ref().is_none_or(Value::is_null) {
            if let Ok(Some(v)) = store.setting("realism") {
                *r = Some(v);
                self.0.push("realism".into());
            }
        }
        for f in wf_calib::measured::overlay_stored(store, r) {
            self.0.push(format!("measured {f}"));
        }
    }

    /// A scenario given by name: one saved in settings as `scenario:<name>`.
    pub fn scenario(&mut self, store: &Store, sc: &mut Value) -> Result<(), String> {
        if let Value::String(name) = sc {
            let name = name.trim().to_string();
            let v = store
                .setting(&format!("scenario:{}", name.to_ascii_lowercase()))
                .map_err(err)?
                .ok_or_else(|| format!("no saved scenario {name:?} (the app's Settings screen saves them)"))?;
            *sc = v;
            self.0.push(format!("scenario {name}"));
        }
        Ok(())
    }

    /// An optimize request: realism, survival target and scenario names.
    pub fn request(&mut self, store: &Store, req: &mut Value) -> Result<(), String> {
        let Value::Object(m) = req else { return Ok(()) };
        let mut r = m.get("realism").cloned();
        self.realism(store, &mut r);
        if let Some(r) = r {
            m.insert("realism".into(), r);
        }
        if !m.contains_key("min_survival") {
            if let Ok(Some(t)) = store.setting("survival_target") {
                m.insert("min_survival".into(), t);
                self.0.push("min_survival".into());
            }
        }
        if let Some(sc) = m.get_mut("scenario") {
            self.scenario(store, sc)?;
        }
        if let Some(Value::Array(also)) = m.get_mut("also") {
            for sc in also {
                self.scenario(store, sc)?;
            }
        }
        Ok(())
    }

    /// Adds `from_settings` to a result when settings filled anything in.
    pub fn mark(self, out: Out) -> Out {
        out.map(|mut v| {
            if !self.0.is_empty() {
                v["from_settings"] = json!(self.0);
            }
            v
        })
    }
}

pub fn scenario_arg(v: &Value) -> Result<Scenario, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("scenario: {e}"))
}

// ---------------------------------------------------------------- data

pub fn search_items(store: &Store, query: &str, kind: Option<&str>, limit: usize) -> Out {
    let like = format!("%{}%", query.trim());
    let kind = kind.map(str::to_ascii_lowercase);
    let tables: &[(&str, &str, &str)] = &[
        ("weapon", "weapons", "slot || coalesce(' / ' || class, '')"),
        ("mod", "mods", "coalesce(mod_type, '') || coalesce(' / ' || compat_name, '')"),
        ("warframe", "warframes", "kind"),
        ("enemy", "enemies", "faction || coalesce(' / ' || kind, '')"),
        ("companion", "companions", "kind"),
    ];
    let mut out = Vec::new();
    for (k, table, info) in tables {
        let wanted = match kind.as_deref() {
            None => true,
            Some("arcane") => *k == "mod",
            Some(x) => x.trim_end_matches('s') == *k,
        };
        if !wanted {
            continue;
        }
        let sql = format!(
            "SELECT name, id, {info} FROM {table} WHERE name LIKE ?1 COLLATE NOCASE
             ORDER BY (lower(name) = lower(?2)) DESC, length(name), name LIMIT ?3"
        );
        let mut st = store.conn().prepare(&sql).map_err(err)?;
        let rows = st
            .query_map(rusqlite::params![like, query.trim(), limit as i64], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
            })
            .map_err(err)?;
        for row in rows {
            let (name, id, info) = row.map_err(err)?;
            let k = if *k == "mod" && info.starts_with("ARCANE") { "arcane" } else { *k };
            if kind.as_deref() == Some("arcane") && k != "arcane" {
                continue;
            }
            out.push(json!({"kind": k, "name": name, "info": info, "id": id}));
        }
    }
    out.truncate(limit);
    Ok(envelope(store, json!({"results": out}), &BTreeSet::new(), &[]))
}

fn compact_mod(m: &Mod) -> Value {
    let max = m.ranks.last();
    json!({
        "name": m.name,
        "type": m.arcane.as_ref().map(|a| format!("arcane ({a})")).or(m.mod_type.clone()),
        "fits": m.compat_name,
        "polarity": m.polarity.value.as_str(),
        "drain_at_max": m.base_drain.value + m.ranks.len().saturating_sub(1) as i32,
        "max_rank": m.ranks.len().saturating_sub(1),
        "text": max.map(|r| r.raw.join(" ").replace(['\r', '\n'], " ")),
        "stats": max.map(|r| r.stats.iter().map(|s| s.raw.clone()).collect::<Vec<_>>()),
        "conflict_group": m.conflict_group,
        "exilus": m.is_exilus,
        "id": m.id.as_str(),
    })
}

fn compact_weapon(w: &Weapon) -> Value {
    let mut v = unsource(serde_json::to_value(w).unwrap_or_default());
    if let Some(attacks) = v.get_mut("attacks").and_then(Value::as_array_mut) {
        for a in attacks {
            drop_keys(a, &["index"]);
            if let Value::Object(m) = a {
                m.retain(|_, x| !x.is_null());
            }
        }
    }
    if let Value::Object(m) = &mut v {
        m.retain(|_, x| !x.is_null());
    }
    v
}

pub fn get_item(store: &Store, name: &str, kind: Option<&str>, detail: bool) -> Out {
    let id = ItemId::new(name);
    let kind = kind.map(str::to_ascii_lowercase);
    let want = |k: &str| kind.as_deref().is_none_or(|x| x.trim_end_matches('s') == k || (k == "mod" && x == "arcane"));
    let mut found: Vec<(String, String, Value)> = Vec::new();
    if want("weapon") {
        let ws = match store.weapon(&id).map_err(err)? {
            Some(w) => vec![w],
            None => store.weapons_named(name).map_err(err)?,
        };
        for w in ws {
            let v = if detail { serde_json::to_value(&w).map_err(err)? } else { compact_weapon(&w) };
            found.push(("weapon".into(), w.id.as_str().to_string(), v));
        }
    }
    if want("mod") {
        let ms = match store.mod_by_id(&id).map_err(err)? {
            Some(m) => vec![m],
            None => store.mods_named(name).map_err(err)?,
        };
        for m in ms {
            let v = if detail { serde_json::to_value(&m).map_err(err)? } else { compact_mod(&m) };
            let k = if m.arcane.is_some() { "arcane" } else { "mod" };
            found.push((k.into(), m.id.as_str().to_string(), v));
        }
    }
    if want("warframe") {
        let ws = match store.warframe(&id).map_err(err)? {
            Some(w) => vec![w],
            None => store.warframes_named(name).map_err(err)?,
        };
        for w in ws {
            let v = serde_json::to_value(&w).map_err(err)?;
            found.push(("warframe".into(), w.id.as_str().to_string(), if detail { v } else { unsource(v) }));
        }
    }
    if want("enemy") {
        let es = match store.enemy(&id).map_err(err)? {
            Some(e) => vec![e],
            None => store.enemies_named(name).map_err(err)?,
        };
        for e in es {
            let v = serde_json::to_value(&e).map_err(err)?;
            found.push(("enemy".into(), e.id.as_str().to_string(), if detail { v } else { unsource(v) }));
        }
    }
    if want("companion") {
        let cs = match store.companion(&id).map_err(err)? {
            Some(c) => vec![c],
            None => store.companions_named(name).map_err(err)?,
        };
        for c in cs {
            let v = serde_json::to_value(&c).map_err(err)?;
            found.push(("companion".into(), c.id.as_str().to_string(), if detail { v } else { unsource(v) }));
        }
    }
    if found.is_empty() {
        return Err(format!("nothing named {name:?}; try search_items"));
    }
    let total = found.len();
    let items: Vec<Value> = found
        .into_iter()
        .take(if detail { 10 } else { 5 })
        .map(|(k, id, v)| {
            let mut item = json!({"kind": k, "record": v});
            if detail {
                let iid = ItemId::new(&id);
                item["provenance"] =
                    serde_json::to_value(store.provenance(&iid).unwrap_or_default()).unwrap_or_default();
                item["conflicts"] = serde_json::to_value(store.conflicts(&iid).unwrap_or_default()).unwrap_or_default();
            }
            item
        })
        .collect();
    let mut v = json!({"items": items});
    if total > items_len(&v) {
        v["more"] = json!(format!("{total} matches; showing the first"));
    }
    Ok(envelope(store, v, &BTreeSet::new(), &[]))
}

fn items_len(v: &Value) -> usize {
    v["items"].as_array().map(Vec::len).unwrap_or(0)
}

pub fn search_mods(store: &Store, query: Option<&str>, weapon: Option<&str>, limit: usize) -> Out {
    let q = query.map(str::to_ascii_lowercase);
    let matches = |m: &Mod| {
        q.as_ref().is_none_or(|q| {
            m.name.to_ascii_lowercase().contains(q)
                || m.ranks.last().is_some_and(|r| r.raw.iter().any(|l| l.to_ascii_lowercase().contains(q)))
        })
    };
    let mut out = Vec::new();
    if let Some(wn) = weapon {
        let cat = StoreCatalog::new(store);
        let w = wf_engine::Catalog::weapons(&cat, wn)
            .into_iter()
            .next()
            .ok_or_else(|| format!("no weapon named {wn:?}"))?;
        let slot = wf_engine::resolve::mod_slot(&w);
        let t = wf_engine::resolve::slot_mod_type(&slot).ok_or("that weapon takes no mods")?;
        let all = store.mods_of_type(t).map_err(err)?;
        let names: BTreeSet<String> =
            all.iter().filter(|m| wf_opt::pool::fits(m, &w)).map(|m| m.name.clone()).collect();
        let (pool, _) = wf_opt::pool::build(all.clone(), &w, &[]);
        for p in pool {
            if let Some(m) = all.iter().find(|m| m.id.as_str() == p.id) {
                if matches(m) && names.contains(&m.name) {
                    out.push(compact_mod(m));
                }
            }
        }
        // Arcanes that fit too.
        let mut st = store.conn().prepare("SELECT record FROM mods WHERE mod_type = 'ARCANE'").map_err(err)?;
        let arcanes: Vec<Mod> = st
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(err)?
            .filter_map(|s| s.ok().and_then(|s| serde_json::from_str(&s).ok()))
            .collect();
        for a in arcanes {
            let on = a.arcane.clone().unwrap_or_default();
            if wf_engine::resolve::arcane_fits(&w, &on) && matches(&a) {
                out.push(compact_mod(&a));
            }
        }
    } else {
        let like = format!("%{}%", query.unwrap_or(""));
        let mut st = store
            .conn()
            .prepare("SELECT record FROM mods WHERE name LIKE ?1 COLLATE NOCASE ORDER BY name LIMIT 500")
            .map_err(err)?;
        for s in st.query_map([like], |r| r.get::<_, String>(0)).map_err(err)? {
            let m: Mod = serde_json::from_str(&s.map_err(err)?).map_err(err)?;
            out.push(compact_mod(&m));
        }
    }
    let total = out.len();
    out.truncate(limit);
    Ok(envelope(store, json!({"total": total, "mods": out}), &BTreeSet::new(), &[]))
}

pub fn data_status(store: &Store) -> Out {
    let counts = store.counts().map_err(err)?;
    let dv = store.latest_data_version().map_err(err)?;
    let mut by_status = std::collections::BTreeMap::new();
    let mut recheck = Vec::new();
    for r in rules::RULES {
        *by_status.entry(format!("{:?}", rules::status(r.id))).or_insert(0) += 1;
        if let Some(w) = rules::override_of(r.id).and_then(|o| o.needs_recheck) {
            recheck.push(json!({"rule": r.id, "why": w}));
        }
    }
    let tests = store.tests(None, 1000).map_err(err)?;
    let notes = store.patch_notes(1).map_err(err)?;
    let arcanes: i64 =
        store.conn().query_row("SELECT count(*) FROM mods WHERE mod_type = 'ARCANE'", [], |r| r.get(0)).map_err(err)?;
    let v = json!({
        "engine": ENGINE,
        "counts": {
            "weapons": counts.weapons, "attacks": counts.attacks, "mods": counts.mods - arcanes, "arcanes": arcanes,
            "warframes": counts.warframes, "enemies": counts.enemies, "companions": counts.companions,
            "source_conflicts": counts.conflicts,
        },
        "data": dv.map(|d| json!({"id": d.id, "imported": d.created_at, "export_index": d.index_hash,
                                   "wiki_pages": d.wiki_revisions.len()})),
        "rules": by_status,
        "rules_needing_recheck": recheck,
        "tests": {"planned": tests.iter().filter(|t| t.status == "planned").count(),
                  "recorded": tests.iter().filter(|t| t.status == "recorded").count()},
        "patch_notes": notes.first().map(|n| json!({"last_read": n.title, "at": n.read_at})),
    });
    Ok(envelope(store, v, &BTreeSet::new(), &[]))
}

pub fn query_data(db: &Path, sql: &str, limit: usize) -> Out {
    let store = open(db)?;
    let conn = store.conn();
    let started = Instant::now();
    conn.progress_handler(10_000, Some(move || started.elapsed() > Duration::from_secs(5)));
    let mut st = conn.prepare(sql).map_err(|e| format!("SQL: {e}"))?;
    if !st.readonly() {
        return Err("only read-only statements are allowed".into());
    }
    let cols: Vec<String> = st.column_names().into_iter().map(String::from).collect();
    let mut rows = st.query([]).map_err(|e| format!("SQL: {e}"))?;
    let mut out = Vec::new();
    let mut truncated = false;
    while let Some(row) = rows.next().map_err(|e| format!("SQL (stopped after 5 s or failed): {e}"))? {
        if out.len() >= limit {
            truncated = true;
            break;
        }
        let mut m = Map::new();
        for (i, c) in cols.iter().enumerate() {
            let v = match row.get_ref(i).map_err(err)? {
                rusqlite::types::ValueRef::Null => Value::Null,
                rusqlite::types::ValueRef::Integer(x) => json!(x),
                rusqlite::types::ValueRef::Real(x) => json!(x),
                rusqlite::types::ValueRef::Text(t) => {
                    let s = String::from_utf8_lossy(t);
                    if s.len() > 4000 {
                        json!(format!("{}… ({} chars)", &s[..s.floor_char_boundary(4000)], s.len()))
                    } else {
                        json!(s)
                    }
                }
                rusqlite::types::ValueRef::Blob(b) => json!(format!("<blob {} bytes>", b.len())),
            };
            m.insert(c.clone(), v);
        }
        out.push(Value::Object(m));
    }
    drop(rows);
    let v = json!({"columns": cols, "rows": out, "truncated": truncated});
    Ok(envelope(&store, v, &BTreeSet::new(), &[]))
}

// ---------------------------------------------------------------- mechanics

pub fn list_mechanics(store: &Store, status: Option<&str>) -> Out {
    let s = status.map(str::to_ascii_lowercase);
    let list: Vec<Value> = rules::RULES
        .iter()
        .filter_map(|r| rules::effective(r.id))
        .filter(|r| {
            let o = rules::override_of(r.id);
            s.as_ref().is_none_or(|s| {
                let s = s.replace('_', "");
                format!("{:?}", r.status).to_ascii_lowercase().contains(&s)
                    || (s == "needsrecheck" || s == "recheck") && o.as_ref().is_some_and(|o| o.needs_recheck.is_some())
                    || s == "testable" && rules::alternatives_of(r.id).next().is_some()
            })
        })
        .map(|r| {
            let mut v = json!({"id": r.id, "status": r.status, "statement": r.statement});
            let alts: Vec<&str> = rules::alternatives_of(r.id).map(|a| a.name).collect();
            if !alts.is_empty() {
                v["alternatives"] = json!(alts);
            }
            if let Some(o) = rules::override_of(r.id) {
                if let Some(a) = o.adopted {
                    v["adopted"] = json!(a);
                }
                if let Some(w) = o.needs_recheck {
                    v["needs_recheck"] = json!(w);
                }
            }
            v
        })
        .collect();
    Ok(envelope(store, json!({"rules": list}), &BTreeSet::new(), &[]))
}

pub fn get_mechanic(store: &Store, id: &str) -> Out {
    match rules::effective(id) {
        Some(r) => {
            let alts: Vec<&rules::Alternative> = rules::alternatives_of(id).collect();
            let tests: Vec<Value> = store
                .tests(Some(id), 20)
                .map_err(err)?
                .into_iter()
                .map(|t| json!({"test": t.id, "status": t.status, "outcome": t.verdict.as_ref().map(|v| v["outcome"].clone()), "created_at": t.created_at}))
                .collect();
            let v = json!({
                "rule": r,
                "registry_status": rules::rule(id).map(|x| x.status),
                "override": rules::override_of(id),
                "alternatives": alts,
                "tests": tests,
                "template": wf_calib::plan::template(id).is_some(),
            });
            Ok(envelope(store, v, &BTreeSet::new(), &[]))
        }
        None => {
            let close: Vec<&str> = rules::RULES.iter().map(|r| r.id).filter(|x| x.contains(id)).collect();
            Err(format!("no rule {id:?}; similar: {}", close.join(", ")))
        }
    }
}

// ---------------------------------------------------------------- calculator

/// A target: Target JSON, or `{"enemy": "Heavy Gunner", "level": 200,
/// "steel_path": true, ...}` with any Target field on top.
pub fn target_arg(store: &Store, v: &Option<Value>, rules: &mut RulesUsed) -> Result<(Target, Vec<String>), String> {
    match v {
        None => Ok((Target::default(), vec![])),
        Some(v) => wf_calib::target_from_json(&StoreCatalog::new(store), v, rules),
    }
}

pub fn compute_hit(store: &Store, build: &Value, target: &Option<Value>, detail: bool) -> Out {
    let b = build_arg(store, build)?;
    let mut ru = RulesUsed::default();
    let (t, mut notes) = target_arg(store, target, &mut ru)?;
    let r = calculate_build(&StoreCatalog::new(store), &b, &t)?;
    notes.extend(r.notes.iter().cloned());
    let mut assumed = assumed_of(&r.rules);
    assumed.extend(assumed_of(&ru.report(&Default::default())));
    let mut v = serde_json::to_value(&r).map_err(err)?;
    if !detail {
        drop_keys(&mut v, &["applied", "unused", "rules", "location"]);
        if let Some(m) = v.get_mut("modded") {
            drop_keys(m, &["quantized", "condition_overload"]);
        }
    }
    v["notes"] = json!(notes);
    let v = if detail { v } else { tidy(v) };
    Ok(envelope(store, v, &assumed, &notes))
}

// ---------------------------------------------------------------- simulator

pub struct SimArgs {
    pub build: Value,
    pub scenario: Value,
    pub realism: Option<Value>,
    pub runs: u32,
    pub seed: u64,
    pub trace: f64,
}

pub fn run_sim(store: &Store, a: &SimArgs) -> Result<(Build, Scenario, SimReport), String> {
    let b = build_arg(store, &a.build)?;
    let sc = scenario_arg(&a.scenario)?;
    let realism = realism_arg(&a.realism)?;
    let cat = StoreCatalog::new(store);
    let opts = SimOptions { runs: a.runs.clamp(1, 2000), seed: a.seed, trace_seconds: a.trace, realism };
    let r = simulate(&cat, &cat, &b, &sc, &opts)?;
    Ok((b, sc, r))
}

fn objective_view(r: &SimReport, sc: &Scenario) -> Value {
    let obj = Objective::default_for(sc.kind);
    let m = measure(obj, r, sc);
    let mut v = json!({"objective": obj, "median": m.median, "p10": m.p10, "p90": m.p90});
    if let Some(c) = &r.companion {
        v["companion_share"] = json!((c.share.median * 1000.0).round() / 1000.0);
    }
    if let Some(s) = &r.survival {
        v["survival_chance"] = json!(s.survival_chance);
        v["time_to_death"] = json!(s.time_to_death.map(|t| t.median));
        v["ehp"] = json!(s.ehp.round());
    }
    v
}

pub fn compact_report(r: &SimReport, sc: &Scenario) -> Value {
    let mut v = serde_json::to_value(r).unwrap_or_default();
    drop_keys(&mut v, &["trace", "timeline", "histograms", "scenario", "realism", "rules", "check"]);
    if let Some(Value::Object(e)) = v.get_mut("enemies").and_then(|x| x.as_array_mut()).and_then(|a| a.first_mut()) {
        e.retain(|k, _| matches!(k.as_str(), "name" | "level" | "health" | "shield" | "armor" | "overguard"));
    }
    v["headline"] = objective_view(r, sc);
    v
}

pub fn evaluate_build(writer: &std::sync::Mutex<Store>, store: &Store, a: &SimArgs, detail: bool) -> Out {
    let (b, sc, r) = run_sim(store, a)?;
    let summary = compact_report(&r, &sc);
    let input = json!({"build": b, "scenario": sc, "realism": a.realism, "runs": a.runs, "seed": a.seed});
    let dv = store.latest_data_version().ok().flatten().map(|d| d.id);
    let run_id = {
        let w = writer.lock().map_err(err)?;
        let id = w
            .record_run("evaluate", &input, Some(a.seed), dv, ENGINE, &summary["headline"], None, None)
            .map_err(err)?;
        w.record_run_rules(id, &r.rules.used).map_err(err)?;
        id
    };
    let mut v = if detail { serde_json::to_value(&r).map_err(err)? } else { tidy(summary) };
    v["run_id"] = json!(run_id);
    // How much of the headline rests on rules not yet measured: each
    // uncertain rule with an alternative, rerun with it (fewer runs, same seed).
    let cat = StoreCatalog::new(store);
    let opts =
        SimOptions { runs: a.runs.clamp(1, 40), seed: a.seed, trace_seconds: 0.0, realism: realism_arg(&a.realism)? };
    let stake = wf_calib::sensitivity::simulated(&cat, &cat, &b, &sc, &opts, None, true).ok();
    let mut out = envelope(store, v, &assumed_of(&r.rules), &r.notes);
    if let Some(s) = stake {
        out["confidence"]["at_stake"] = json!((s.at_stake * 1000.0).round() / 1000.0);
        out["confidence"]["rules_check"] = json!(s.summary);
    }
    Ok(out)
}

pub fn simulate_trace(store: &Store, a: &SimArgs) -> Out {
    let (_, sc, r) = run_sim(store, a)?;
    let v = json!({
        "headline": objective_view(&r, &sc),
        "trace": r.trace,
        "damage_by_source": r.damage_by_source,
        "notes": r.notes,
    });
    Ok(envelope(store, v, &assumed_of(&r.rules), &r.notes))
}

pub fn compare_builds(
    store: &Store,
    builds: &[Value],
    scenario: &Value,
    realism: &Option<Value>,
    runs: u32,
    seed: u64,
) -> Out {
    if builds.len() < 2 {
        return Err("give at least two builds".into());
    }
    let mut rows = Vec::new();
    let mut assumed = BTreeSet::new();
    let mut notes = Vec::new();
    let mut keys = Vec::new();
    let mut sc = None;
    for (i, b) in builds.iter().enumerate() {
        let a =
            SimArgs { build: b.clone(), scenario: scenario.clone(), realism: realism.clone(), runs, seed, trace: 0.0 };
        let (bb, s, r) = run_sim(store, &a)?;
        let obj = Objective::default_for(s.kind);
        let m = measure(obj, &r, &s);
        keys.push((obj, m));
        assumed.extend(assumed_of(&r.rules));
        notes.extend(r.notes.iter().map(|n| format!("build {}: {n}", i + 1)));
        let label = match b {
            Value::String(n) => n.clone(),
            _ => bb
                .mods
                .iter()
                .chain(&bb.arcanes)
                .map(|m| match m {
                    BuildMod::Named { name, .. } => name.clone(),
                    BuildMod::Custom { custom } => custom.name.clone(),
                })
                .collect::<Vec<_>>()
                .join(", "),
        };
        rows.push(json!({
            "build": i + 1, "label": label, "objective": obj, "median": m.median, "p10": m.p10, "p90": m.p90,
            "burst_dps": r.burst_dps.median, "sustained_dps": r.sustained_dps.median, "cleared_share": r.cleared_share,
            "survival_chance": r.survival.as_ref().map(|s| s.survival_chance),
            "time_to_death": r.survival.as_ref().and_then(|s| s.time_to_death).map(|t| t.median),
            "damage_taken": r.survival.as_ref().map(|s| s.damage_taken.median.round()),
        }));
        sc = Some(s);
    }
    let best = keys.iter().map(|k| k.1.key).fold(f64::INFINITY, f64::min);
    for (row, (obj, m)) in rows.iter_mut().zip(&keys) {
        let rel = if obj.lower_is_better() { best / m.key } else { m.key / best };
        row["relative_to_best"] = json!((rel * 1000.0).round() / 1000.0);
    }
    let v = json!({
        "scenario": sc.map(|s| s.name.unwrap_or_else(|| format!("{:?} level {}", s.kind, s.level))),
        "same_seed": seed, "runs": runs, "builds": rows, "notes": notes,
    });
    Ok(envelope(store, tidy(v), &assumed, &notes))
}

/// Performance kept without each mod and arcane (1 = no loss).
pub fn explain_build(store: &Store, a: &SimArgs) -> Out {
    let (b, sc, base) = run_sim(store, a)?;
    let obj = Objective::default_for(sc.kind);
    let with = measure(obj, &base, &sc);
    let cat = StoreCatalog::new(store);
    let opts = SimOptions { runs: a.runs, seed: a.seed, trace_seconds: 0.0, realism: realism_arg(&a.realism)? };
    let name_of = |m: &BuildMod| match m {
        BuildMod::Named { name, .. } => name.clone(),
        BuildMod::Custom { custom } => custom.name.clone(),
    };
    let mut worth = Vec::new();
    let variants: Vec<(String, bool, Build)> = (0..b.mods.len())
        .map(|i| {
            let mut v = b.clone();
            let m = v.mods.remove(i);
            (name_of(&m), false, v)
        })
        .chain((0..b.arcanes.len()).map(|i| {
            let mut v = b.clone();
            let m = v.arcanes.remove(i);
            (name_of(&m), true, v)
        }))
        .collect();
    for (name, arcane, v) in variants {
        let r = simulate(&cat, &cat, &v, &sc, &opts)?;
        let m = measure(obj, &r, &sc);
        let kept = if obj.lower_is_better() { with.key / m.key } else { m.key / with.key };
        worth.push(json!({"name": name, "arcane": arcane, "kept_without": (kept * 1000.0).round() / 1000.0}));
    }
    let v = json!({
        "headline": objective_view(&base, &sc),
        "worth": worth,
        "how": "kept_without = the build's performance without that mod or arcane, as a share (same seed). For the best replacement per slot, run optimize with the other mods required.",
        "uptime": base.buff_uptime, "avg_stacks": base.buff_stacks,
        "notes": base.notes,
    });
    Ok(envelope(store, tidy(v), &assumed_of(&base.rules), &base.notes))
}

// ---------------------------------------------------------------- jobs

pub fn compact_opt(r: &Value) -> Value {
    let mut v = r.clone();
    // A loadout search: its weapon stage shrinks to its counts.
    if let Some(w) = v.get_mut("weapon_search") {
        let n = w["builds"].as_array().map(Vec::len);
        *w = json!({"builds": n, "search": compact_opt(&json!({"search": w["search"].clone()}))["search"]});
    }
    if let Some(builds) = v.get_mut("builds").and_then(Value::as_array_mut) {
        for b in builds.iter_mut() {
            drop_keys(b, &["assumed"]);
        }
    }
    if let Some(builds) = v.get_mut("builds").and_then(Value::as_array_mut) {
        for b in builds {
            if let Some(Value::Object(s)) = b.get_mut("summary") {
                s.retain(|k, _| {
                    matches!(
                        k.as_str(),
                        "cleared_share" | "burst_dps" | "sustained_dps" | "survival_chance" | "time_to_death"
                    )
                });
                for x in s.values_mut() {
                    if let Some(m) = x.get("median").cloned() {
                        *x = m;
                    }
                }
            }
            if let Some(f) = b.get_mut("fit") {
                drop_keys(f, &["slots", "exilus"]);
            }
            if let Some(bb) = b.get_mut("build") {
                drop_keys(bb, &["stacks"]);
            }
        }
    }
    if let Some(Value::Object(s)) = v.get_mut("search") {
        for k in ["pool", "skipped", "pruned"] {
            if let Some(n) = s.get(k).and_then(Value::as_array).map(Vec::len) {
                s.insert(k.into(), json!(n));
            }
        }
    }
    if let Some(e) = v.get_mut("by_elements").and_then(Value::as_array_mut) {
        e.truncate(10);
    }
    drop_keys(&mut v, &["scenario"]);
    tidy(v)
}

/// A companion's body, its weapon's hit (with its mods, Hunter Synergy and
/// the player's assumptions) and which of its precepts the simulator runs.
/// `build` is a build with a "companion", or just a companion's name.
pub fn companion_stats(store: &Store, build: &Value) -> Out {
    let b = match build {
        Value::String(n) if store.saved_build(n).map_err(err)?.is_none() => Build {
            weapon: String::new(),
            companion: Some(wf_engine::CompanionBuild { name: n.clone(), ..Default::default() }),
            ..Default::default()
        },
        _ => build_arg(store, build)?,
    };
    let cb = b.companion.clone().ok_or("the build has no \"companion\"")?;
    let cat = StoreCatalog::new(store);
    let mut notes = Vec::new();
    // Without a player weapon the companion is resolved on its own.
    let (rc, frame) = if b.weapon.is_empty() {
        (wf_engine::resolve::resolve_companion(&cat, &cb, &b, &mut notes)?, None)
    } else {
        let r = wf_engine::resolve(&cat, &b)?;
        notes.extend(r.notes);
        (r.companion.ok_or("the companion did not resolve")?, r.frame)
    };
    // The body, weapon reach and setup notes, as the fight builds them.
    let (sc, setup_notes, setup_rules) = wf_sim::companion_setup(&rc, &b, frame.as_ref());
    notes.extend(setup_notes);
    let hit = wf_engine::calc::calculate(
        &rc.weapon,
        &rc.weapon.attacks[rc.attack_index],
        &rc.mods,
        &rc.build,
        &Target::default(),
    );
    let mut precepts = Vec::new();
    let mut assumed = BTreeSet::new();
    for (name, lines) in &rc.precepts {
        let support = match wf_engine::precept::support(name, lines) {
            wf_engine::precept::Support::Modelled => "simulated".to_string(),
            wf_engine::precept::Support::NoCombatEffect => "no effect in a fight".to_string(),
            wf_engine::precept::Support::NotModelled(why) => format!("not simulated: {why}"),
        };
        match wf_engine::precept::precept(name, lines) {
            Some(p) => {
                if rules::status(p.rule).uncertain() {
                    assumed.insert(p.rule.to_string());
                }
                let support = match p.partial {
                    Some(not) => format!("partly simulated (not: {not})"),
                    None => support,
                };
                precepts.push(json!({"name": name, "support": support, "effect": format!("{:?}", p.effect),
                                     "rule": p.rule}));
            }
            None => precepts.push(json!({"name": name, "support": support, "text": lines})),
        }
    }
    let ids = ["companion.attack_rate", "companion.targets", "companion.retarget", "companion.aggro"];
    for id in ids.into_iter().chain(setup_rules) {
        if rules::status(id).uncertain() {
            assumed.insert(id.to_string());
        }
    }
    let c = &rc.companion;
    let v = json!({
        "companion": {"name": c.name, "kind": c.kind.as_str(), "robotic": c.kind.robotic(),
                      "health": c.health.as_ref().map(|x| x.value), "shield": c.shield.as_ref().map(|x| x.value),
                      "armor": c.armor.as_ref().map(|x| x.value)},
        "weapon": rc.weapon.name,
        "mods": rc.mods.iter().map(|m| m.name.clone()).collect::<Vec<_>>(),
        "hit": {"per_shot": hit.expected.per_shot.health.round(), "arsenal": hit.modded.arsenal_total,
                "crit_chance": hit.modded.crit_chance, "crit_multiplier": hit.modded.crit_multiplier,
                "status_chance": hit.modded.status_chance, "fire_rate": hit.modded.timing.fire_rate},
        "attack_share": wf_sim::fight::COMPANION_ATTACK_SHARE,
        "attacks": sc.attacks, "melee": sc.melee, "range": sc.range,
        "body": sc.body,
        "precepts": precepts,
    });
    Ok(envelope(store, v, &assumed, &notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_fill_only_what_a_request_leaves_out() {
        let s = Store::open_in_memory().unwrap();
        let mut d = Defaults::default();
        let mut r = None;
        d.realism(&s, &mut r);
        assert_eq!((r, d.0.len()), (None, 0), "no settings: built-in defaults");

        s.set_setting("realism", Some(&json!("perfect"))).unwrap();
        s.set_setting("survival_target", Some(&json!(0.8))).unwrap();
        let room = json!({"kind": "room", "level": 200});
        s.set_setting("scenario:l200 room", Some(&room)).unwrap();

        let mut given = Some(json!("casual"));
        Defaults::default().realism(&s, &mut given);
        assert_eq!(given, Some(json!("casual")), "the request wins");

        let mut req = json!({"build": {}, "scenario": "L200 Room", "min_survival": null});
        let mut d = Defaults::default();
        d.request(&s, &mut req).unwrap();
        assert_eq!(req["realism"], json!("perfect"));
        assert_eq!(req["scenario"], room);
        assert_eq!(req["min_survival"], Value::Null, "an explicit null keeps the filter off");
        let v = d.mark(Ok(json!({}))).unwrap();
        assert_eq!(v["from_settings"], json!(["realism", "scenario L200 Room"]));

        let mut req = json!({"scenario": {"kind": "dummy"}});
        Defaults::default().request(&s, &mut req).unwrap();
        assert_eq!(req["min_survival"], json!(0.8));
        assert!(Defaults::default().scenario(&s, &mut json!("nope")).is_err());
    }
}
