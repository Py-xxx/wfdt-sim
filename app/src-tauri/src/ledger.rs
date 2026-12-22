//! Part 2 screens: Mechanics (rules), Tests (Simulacrum plans and what was
//! seen), Data (versions, sources, patch notes, stale results, conflicts) and
//! Settings (defaults the MCP tools use). Writes go through the same
//! `wf_mcp::calib` code as the MCP server.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use wf_engine::rules;
use wf_mcp::{calib, tools};
use wf_sim::{Preset, Realism};
use wf_store::Store;

type Out = Result<Value, String>;

/// Opens the database read-write for one change, runs `f`, then reloads the
/// rule overrides so this process sees what a test or reset changed.
pub fn write(db: &Path, f: impl FnOnce(&Mutex<Store>, &Store) -> Out) -> Out {
    let writer = Mutex::new(Store::open(db).map_err(tools::err)?);
    let reader = tools::open(db)?;
    let out = f(&writer, &reader);
    let _ = wf_calib::load_overrides(&reader);
    out
}

fn area(id: &str) -> &str {
    id.split('.').next().unwrap_or(id)
}

/// How many stored runs used each rule.
fn runs_by_rule(s: &Store) -> Result<BTreeMap<String, i64>, String> {
    let mut st = s.conn().prepare("SELECT rule_id, count(*) FROM run_rules GROUP BY rule_id").map_err(tools::err)?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(tools::err)?;
    rows.collect::<Result<_, _>>().map_err(tools::err)
}

/// Every rule with its status, source, note, overrides and use.
pub fn mechanics(s: &Store) -> Out {
    let runs = runs_by_rule(s)?;
    let mut tests: BTreeMap<String, i64> = BTreeMap::new();
    for t in s.tests(None, 5000).map_err(tools::err)? {
        *tests.entry(t.subject).or_default() += 1;
    }
    let list: Vec<Value> = rules::RULES
        .iter()
        .filter_map(|r| rules::effective(r.id))
        .map(|r| {
            let o = rules::override_of(r.id);
            json!({
                "id": r.id, "area": area(r.id), "status": r.status,
                "registry_status": rules::rule(r.id).map(|x| x.status),
                "statement": r.statement, "source": r.source, "note": r.note,
                "alternatives": rules::alternatives_of(r.id).map(|a| a.name).collect::<Vec<_>>(),
                "adopted": o.as_ref().and_then(|o| o.adopted.clone()),
                "needs_recheck": o.as_ref().and_then(|o| o.needs_recheck.clone()),
                "overridden": o.is_some(),
                "runs": runs.get(r.id).copied().unwrap_or(0),
                "tests": tests.get(r.id).copied().unwrap_or(0),
                "testable": wf_calib::plan::template(r.id).is_some(),
            })
        })
        .collect();
    Ok(json!({"rules": list}))
}

/// One rule in full: the MCP view plus the runs that used it.
pub fn mechanic(s: &Store, id: &str) -> Out {
    let mut v = tools::get_mechanic(s, id)?;
    let used = s.runs_using(&[id.to_string()], 50).map_err(tools::err)?;
    v["runs"] = json!(used
        .iter()
        .map(|(r, _)| json!({"id": r.id, "kind": r.kind, "created_at": r.created_at,
            "weapon": r.input.pointer("/build/weapon").or_else(|| r.input.get("weapon")).cloned()}))
        .collect::<Vec<_>>());
    Ok(v)
}

/// Data screen: versions, sources, patch notes, stale results, conflict summary.
pub fn data(s: &Store, db: &Path) -> Out {
    let mut v = tools::data_status(s)?;
    let mut st = s
        .conn()
        .prepare("SELECT source, name, hash, updated_at FROM sync_state ORDER BY source, name")
        .map_err(tools::err)?;
    let sources: Vec<Value> = st
        .query_map([], |r| {
            Ok(json!({"source": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?,
                "hash": r.get::<_, String>(2)?, "updated_at": r.get::<_, String>(3)?}))
        })
        .map_err(tools::err)?
        .collect::<Result<_, _>>()
        .map_err(tools::err)?;
    v["sources"] = json!(sources);
    v["patches"] = serde_json::to_value(s.patch_notes(50).map_err(tools::err)?).map_err(tools::err)?;
    v["stale"] = serde_json::to_value(wf_calib::stale(s, 200).map_err(tools::err)?).map_err(tools::err)?;
    let mut st = s
        .conn()
        .prepare("SELECT entity_kind, field, resolution, count(*) FROM conflicts GROUP BY 1, 2, 3 ORDER BY 4 DESC")
        .map_err(tools::err)?;
    let groups: Vec<Value> = st
        .query_map([], |r| {
            Ok(json!({"kind": r.get::<_, String>(0)?, "field": r.get::<_, String>(1)?,
                "resolution": r.get::<_, String>(2)?, "count": r.get::<_, i64>(3)?}))
        })
        .map_err(tools::err)?
        .collect::<Result<_, _>>()
        .map_err(tools::err)?;
    v["conflict_groups"] = json!(groups);
    v["db"] = json!(db.display().to_string());
    Ok(v)
}

/// Conflicts between the Public Export and the wiki, optionally one field.
pub fn conflicts(s: &Store, kind: Option<String>, field: Option<String>, limit: usize) -> Out {
    let mut st = s
        .conn()
        .prepare(
            "SELECT c.entity_kind, c.entity_id, c.field, c.resolution, c.values_json,
                    coalesce((SELECT name FROM weapons WHERE id = c.entity_id),
                             (SELECT name FROM mods WHERE id = c.entity_id),
                             (SELECT name FROM warframes WHERE id = c.entity_id), c.entity_id)
             FROM conflicts c
             WHERE (?1 IS NULL OR c.entity_kind = ?1) AND (?2 IS NULL OR c.field = ?2)
             ORDER BY 6 LIMIT ?3",
        )
        .map_err(tools::err)?;
    let rows: Vec<Value> = st
        .query_map(rusqlite_params(&kind, &field, limit), |r| {
            let vals: Value = serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(Value::Null);
            let values: Vec<Value> = vals
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|p| json!({"source": p[0]["kind"], "locator": p[0]["locator"], "value": p[1]}))
                        .collect()
                })
                .unwrap_or_default();
            Ok(json!({"kind": r.get::<_, String>(0)?, "id": r.get::<_, String>(1)?, "field": r.get::<_, String>(2)?,
                "resolution": r.get::<_, String>(3)?, "values": values, "name": r.get::<_, String>(5)?}))
        })
        .map_err(tools::err)?
        .collect::<Result<_, _>>()
        .map_err(tools::err)?;
    Ok(json!({"conflicts": rows}))
}

fn rusqlite_params<'a>(
    kind: &'a Option<String>,
    field: &'a Option<String>,
    limit: usize,
) -> (&'a Option<String>, &'a Option<String>, i64) {
    (kind, field, limit as i64)
}

// ------------------------------------------------------------------ settings

/// Settings with what each resolves to, the presets to compare against, the
/// realism rules behind them and the art cache.
pub fn settings(s: &Store, db: &Path) -> Out {
    let realism = s.setting("realism").map_err(tools::err)?;
    let resolved = tools::realism_arg(&realism)?;
    let presets: Map<String, Value> =
        [("casual", Preset::Casual), ("good", Preset::Good), ("perfect", Preset::Perfect)]
            .into_iter()
            .map(|(n, p)| (n.to_string(), serde_json::to_value(Realism::preset(p)).unwrap_or_default()))
            .collect();
    let scenarios: Vec<Value> = s
        .settings()
        .map_err(tools::err)?
        .into_iter()
        .filter_map(|(k, v, at)| {
            k.strip_prefix("scenario:")
                .map(|n| json!({"key": n, "name": v["name"].clone(), "scenario": v, "updated_at": at}))
        })
        .collect();
    let realism_rules: Vec<Value> = rules::RULES
        .iter()
        .filter(|r| r.id.starts_with("realism."))
        .map(|r| json!({"id": r.id, "status": rules::status(r.id), "statement": r.statement}))
        .collect();
    let dir = crate::art::dir(db);
    let (files, bytes) = std::fs::read_dir(&dir)
        .map(|d| {
            d.flatten()
                .filter_map(|e| e.metadata().ok())
                .filter(|m| m.is_file())
                .fold((0u64, 0u64), |(n, b), m| (n + 1, b + m.len()))
        })
        .unwrap_or((0, 0));
    Ok(json!({
        "realism": realism,
        "realism_resolved": resolved,
        "presets": presets,
        "realism_rules": realism_rules,
        "survival_target": s.setting("survival_target").map_err(tools::err)?,
        "survival_default": 0.95,
        "scenarios": scenarios,
        "art": {"dir": dir.display().to_string(), "files": files, "bytes": bytes},
    }))
}

/// Checks and stores one setting; `null` puts the built-in default back.
pub fn set_setting(s: &Store, key: &str, value: Value) -> Out {
    let value = (!value.is_null()).then_some(value);
    let key = match key {
        "realism" => {
            if let Some(v) = &value {
                tools::realism_arg(&Some(v.clone()))?;
            }
            "realism".to_string()
        }
        "survival_target" => {
            if let Some(v) = &value {
                let t = v.as_f64().ok_or("the survival target is a share from 0 to 1")?;
                if !(0.0..=1.0).contains(&t) {
                    return Err("the survival target is a share from 0 to 1".into());
                }
            }
            "survival_target".to_string()
        }
        k => {
            let name = k.strip_prefix("scenario:").ok_or_else(|| format!("unknown setting {k:?}"))?.trim();
            if name.is_empty() {
                return Err("give the scenario a name".into());
            }
            if let Some(v) = &value {
                let mut sc = v.clone();
                if let Value::Object(m) = &mut sc {
                    m.remove("name");
                }
                tools::scenario_arg(&sc)?;
            }
            format!("scenario:{}", name.to_ascii_lowercase())
        }
    };
    let value = value.map(|mut v| {
        if let (Some(name), Value::Object(m)) = (key.strip_prefix("scenario:"), &mut v) {
            m.entry("name").or_insert_with(|| json!(name));
        }
        v
    });
    s.set_setting(&key, value.as_ref()).map_err(tools::err)?;
    Ok(json!({"key": key, "value": value}))
}

/// Deletes the downloaded pictures (they come back when next shown).
pub fn clear_art(db: &Path) -> Out {
    let dir = crate::art::dir(db);
    let mut n = 0;
    if let Ok(d) = std::fs::read_dir(&dir) {
        for e in d.flatten() {
            if e.path().is_file() && std::fs::remove_file(e.path()).is_ok() {
                n += 1;
            }
        }
    }
    Ok(json!({"removed": n}))
}

/// Tests: the MCP list, plus each one in full on request.
pub fn tests(s: &Store) -> Out {
    calib::list_tests(s, None, 500)
}

/// One test as stored (the MCP view replaces `data_version` with today's).
pub fn test(s: &Store, id: i64) -> Out {
    let t = s.test(id).map_err(tools::err)?.ok_or_else(|| format!("no test {id}"))?;
    serde_json::to_value(t).map_err(tools::err)
}
