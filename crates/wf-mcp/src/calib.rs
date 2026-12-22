//! Calibration tools: sensitivity, Simulacrum test plans, recording what
//! was seen, stale results and the patch watcher.

use crate::catalog::StoreCatalog;
use crate::tools::{build_arg, envelope, err, realism_arg, scenario_arg, target_arg, tidy, Out};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Mutex;
use wf_calib::{plan, sensitivity, Observation};
use wf_engine::rules::{self, RulesUsed};
use wf_sim::SimOptions;
use wf_store::Store;

fn uncertain(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().filter(|id| rules::status(id).uncertain()).map(|s| s.to_string()).collect()
}

/// Sensitivity of a simulated result (with a scenario) or of one hit.
pub fn sensitivity(
    store: &Store,
    build: &Value,
    scenario: &Option<Value>,
    target: &Option<Value>,
    realism: &Option<Value>,
    runs: u32,
    seed: u64,
) -> Out {
    let b = build_arg(store, build)?;
    let cat = StoreCatalog::new(store);
    let s = match scenario {
        Some(sc) => {
            let sc = scenario_arg(sc)?;
            let opts =
                SimOptions { runs: runs.clamp(10, 1000), seed, trace_seconds: 0.0, realism: realism_arg(realism)? };
            sensitivity::simulated(&cat, &cat, &b, &sc, &opts, None, false)?
        }
        None => {
            let mut ru = RulesUsed::default();
            let (t, _) = target_arg(store, target, &mut ru)?;
            sensitivity::hit(&cat, &b, &t)?
        }
    };
    let mut v = serde_json::to_value(&s).map_err(err)?;
    v["how"] = json!(
        "Each row reruns the build with one rule switched to another reading (same seed). change is relative to \
         the current result. plan_test makes a Simulacrum test for a rule; record_test settles it."
    );
    let rows: Vec<&str> = s.rows.iter().map(|r| r.rule).collect();
    Ok(envelope(store, tidy(v), &uncertain(&rows), &[]))
}

/// Plans a Simulacrum test for a rule (template setup if none is given) or
/// for a build, and saves it.
/// What plan_test is asked for.
#[derive(Debug, Default)]
pub struct PlanRequest {
    pub rule: Option<String>,
    pub build: Option<Value>,
    pub target: Option<Value>,
    pub scenario: Option<Value>,
    /// Observable keys or prefixes to read.
    pub observe: Vec<String>,
    /// Realism for the simulated fight; perfect play when left out.
    pub realism: Option<Value>,
}

pub fn plan_test(writer: &Mutex<Store>, store: &Store, req: PlanRequest) -> Out {
    let PlanRequest { rule, build, target, scenario, observe, realism } = req;
    if rule.is_none() && build.is_none() {
        return Err("give a rule id, a build, or both".into());
    }
    if let Some(id) = &rule {
        if rules::rule(id).is_none() {
            return Err(format!("no rule {id:?} (list_mechanics lists them)"));
        }
    }
    let tmpl = rule.as_deref().and_then(plan::template);
    let (build_v, target_v, extra) = match (&build, &tmpl) {
        (Some(b), _) => (b.clone(), target.clone().unwrap_or(json!({})), vec![]),
        (None, Some(t)) => (
            t.build.clone(),
            target.clone().unwrap_or_else(|| t.target.clone()),
            t.steps.iter().map(|s| s.to_string()).collect(),
        ),
        (None, None) => {
            return Err(format!(
                "no built-in setup for {}: give a build (and a target) that uses the rule",
                rule.unwrap_or_default()
            ))
        }
    };
    let b = build_arg(store, &build_v)?;
    let mut ru = RulesUsed::default();
    let tv = (!target_v.as_object().is_some_and(|m| m.is_empty())).then(|| target_v.clone());
    let (t, mut notes) = target_arg(store, &tv, &mut ru)?;
    let sc = scenario.as_ref().map(scenario_arg).transpose()?;
    let cat = StoreCatalog::new(store);
    let mut p = plan::plan(
        &cat,
        &cat,
        plan::PlanInput {
            rule: rule.as_deref(),
            build: b,
            target: t,
            target_json: target_v,
            scenario: sc,
            extra_steps: extra,
            observe,
            realism: match realism {
                Some(r) => {
                    let mut r = Some(r);
                    wf_calib::measured::overlay_stored(store, &mut r);
                    Some(realism_arg(&r)?)
                }
                None => None,
            },
        },
    )?;
    p.notes.append(&mut notes);
    let id = wf_calib::save_plan(&*writer.lock().map_err(err)?, &p).map_err(err)?;
    let mut v = serde_json::to_value(&p).map_err(err)?;
    v["test"] = json!(id);
    v["next"] = json!(
        "Run the steps in the Simulacrum, then call record_test with this test id and what was seen, as \
         [{\"key\": <observe key>, \"value\": <number>}] (shares: the count of that proc type and \"samples\": total procs)."
    );
    if let Value::Object(m) = &mut v {
        m.remove("build");
    }
    Ok(envelope(store, v, &BTreeSet::new(), &[]))
}

/// Plans a Simulacrum test of incoming damage and saves it.
pub fn plan_incoming_test(
    writer: &Mutex<Store>,
    store: &Store,
    build: &Value,
    enemy: &str,
    level: f64,
    count: u32,
) -> Out {
    let b = build_arg(store, build)?;
    let p = wf_calib::incoming::plan(
        &StoreCatalog::new(store),
        wf_calib::incoming::IncomingInput { build: b, enemy, level, count },
    )?;
    let id = wf_calib::save_plan(&*writer.lock().map_err(err)?, &p).map_err(err)?;
    let mut v = serde_json::to_value(&p).map_err(err)?;
    v["test"] = json!(id);
    v["next"] = json!(
        "Run the steps in the Simulacrum, then call record_test with this test id and what was seen, as \
         [{\"key\": <observe key>, \"value\": <number>}]; for time to down give the median of the tries."
    );
    if let Value::Object(m) = &mut v {
        m.remove("build");
        m.remove("scenario");
    }
    Ok(envelope(store, v, &BTreeSet::new(), &[]))
}

pub fn record_test(writer: &Mutex<Store>, store: &Store, test: i64, observations: Value) -> Out {
    let obs: Vec<Observation> = serde_json::from_value(observations)
        .map_err(|e| format!("observations: {e} (expected [{{\"key\", \"value\"}}])"))?;
    let r = wf_calib::record(&*writer.lock().map_err(err)?, test, obs).map_err(err)?;
    let stale = wf_calib::stale(store, 200).map_err(err)?;
    let affected: Vec<i64> = stale
        .iter()
        .filter(|s| s.reasons.iter().any(|w| w.starts_with(&format!("{} ", r.subject))))
        .map(|s| s.run)
        .collect();
    let mut v = serde_json::to_value(&r).map_err(err)?;
    v["stale_runs"] = json!(affected);
    if !affected.is_empty() {
        v["next"] = json!("replay these runs to see the effect on stored results");
    }
    Ok(envelope(store, v, &BTreeSet::new(), &[]))
}

pub fn list_tests(store: &Store, subject: Option<&str>, limit: usize) -> Out {
    let tests: Vec<Value> = store
        .tests(subject, limit)
        .map_err(err)?
        .into_iter()
        .map(|t| {
            json!({
                "test": t.id, "kind": t.kind, "subject": t.subject, "status": t.status,
                "outcome": t.verdict.as_ref().map(|v| v["outcome"].clone()),
                "reading": t.verdict.as_ref().and_then(|v| v.get("hypothesis").cloned()),
                "observe": t.plan["observe"].as_array().map(|a| a.iter().map(|o| o["key"].clone()).collect::<Vec<_>>()),
                "created_at": t.created_at, "recorded_at": t.recorded_at,
            })
        })
        .collect();
    Ok(envelope(store, json!({"tests": tests}), &BTreeSet::new(), &[]))
}

pub fn get_test(store: &Store, id: i64) -> Out {
    let t = store.test(id).map_err(err)?.ok_or_else(|| format!("no test {id}"))?;
    Ok(envelope(store, serde_json::to_value(t).map_err(err)?, &BTreeSet::new(), &[]))
}

pub fn stale_results(store: &Store, limit: usize) -> Out {
    let s = wf_calib::stale(store, limit).map_err(err)?;
    Ok(envelope(
        store,
        json!({"stale": s, "how": "replay a run to compare it under today's rules and data"}),
        &BTreeSet::new(),
        &[],
    ))
}

pub fn watch_patches(writer: &Mutex<Store>, store: &Store, pages: usize) -> Out {
    let fetcher = wf_import::HttpFetcher::new();
    let r = wf_calib::patches::watch(&*writer.lock().map_err(err)?, &fetcher, pages.clamp(1, 5)).map_err(err)?;
    let mut v = serde_json::to_value(&r).map_err(err)?;
    if r.baseline {
        v["note"] = json!(
            "first run: these patch notes are recorded as already known (the rules were read from the wiki after \
             them). Later runs flag rules that new notes mention."
        );
    }
    Ok(envelope(store, v, &BTreeSet::new(), &[]))
}

pub fn reset_rule(writer: &Mutex<Store>, store: &Store, id: &str) -> Out {
    wf_calib::reset_rule(&*writer.lock().map_err(err)?, id).map_err(err)?;
    Ok(envelope(store, json!({"rule": id, "status": rules::status(id)}), &BTreeSet::new(), &[]))
}

/// Lists, stores or forgets realism values measured in the Simulacrum.
pub fn measured_values(
    writer: &Mutex<Store>,
    store: &Store,
    field: Option<String>,
    value: Option<Value>,
    note: Option<String>,
    test: Option<i64>,
    remove: bool,
) -> Out {
    let mut v = json!({});
    match (field, value) {
        (Some(f), _) if remove => {
            let had = wf_calib::measured::remove(&*writer.lock().map_err(err)?, &f).map_err(err)?;
            v["removed"] = json!(if had { f } else { format!("{f} had no measured value") });
        }
        (Some(f), Some(x)) => {
            let m =
                wf_calib::measured::record(&*writer.lock().map_err(err)?, &f, x, note.as_deref().unwrap_or(""), test)
                    .map_err(err)?;
            v["stored"] = json!({ f: m });
        }
        (Some(f), None) => return Err(format!("give a value for {f} (or remove: true)")),
        (None, _) => {}
    }
    v["measured"] =
        serde_json::to_value(wf_calib::measured::all(&*writer.lock().map_err(err)?).map_err(err)?).map_err(err)?;
    Ok(envelope(store, v, &BTreeSet::new(), &[]))
}
