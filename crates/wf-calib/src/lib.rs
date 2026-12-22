//! Calibration: turns Simulacrum observations into rule statuses.
//!
//! - `sensitivity`: how much a result moves under each rule's alternatives.
//! - `plan`: a Simulacrum recipe with the numbers each reading predicts.
//! - `verdict`: which reading the observed numbers fit.
//! - `record`: stores a test's observations and updates the rule.
//! - `stale`: stored runs whose rules changed since they ran.
//! - `patches`: flags rules that new patch notes mention.
//! - `measured`: realism values measured in the Simulacrum.

pub mod catalog;
pub mod incoming;
pub mod measured;
pub mod patches;
pub mod plan;
pub mod sensitivity;
pub mod survival;
pub mod verdict;

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::collections::BTreeMap;
use wf_engine::rules::{self, Override, RuleStatus};
use wf_store::Store;

pub use plan::{Plan, PlanInput};
pub use verdict::{Observation, Outcome, Verdict};

/// A target from JSON: a raw Target, or `{"enemy": "Heavy Gunner",
/// "level": 200, "steel_path": true, ...}` with any Target field on top
/// (faction and armor come from the enemy at that level).
pub fn target_from_json(
    enemies: &dyn wf_sim::EnemyCatalog,
    v: &serde_json::Value,
    rules_used: &mut wf_engine::rules::RulesUsed,
) -> std::result::Result<(wf_engine::Target, Vec<String>), String> {
    use serde_json::Value;
    let mut notes = Vec::new();
    let Some(enemy) = v.get("enemy").and_then(Value::as_str) else {
        return serde_json::from_value(v.clone()).map(|t| (t, notes)).map_err(|e| format!("target: {e}"));
    };
    let mut es = enemies.enemies(enemy);
    if es.is_empty() {
        return Err(format!("no enemy named {enemy:?}"));
    }
    if es.len() > 1 {
        notes.push(format!("{} enemies named {enemy:?}; using {}", es.len(), es[0].id));
    }
    let e = es.remove(0);
    let level = v.get("level").and_then(Value::as_f64).unwrap_or(e.base_level.value);
    let sp = v.get("steel_path").and_then(Value::as_bool).unwrap_or(false);
    let ex = v.get("eximus").and_then(Value::as_bool).unwrap_or(false);
    let scaled = wf_sim::scaling::scale(&e, level, ex, sp, rules_used);
    let mut rest = v.clone();
    if let Value::Object(m) = &mut rest {
        for k in ["enemy", "level", "steel_path", "eximus"] {
            m.remove(k);
        }
    }
    let mut t: wf_engine::Target = serde_json::from_value(rest).map_err(|e| format!("target: {e}"))?;
    t.faction = Some(scaled.faction.clone());
    if v.get("armor").is_none() {
        t.armor = scaled.armor;
    }
    notes.push(format!(
        "target {} level {level}{}: health {:.0}, shield {:.0}, armor {:.0}",
        scaled.name,
        if sp { " (Steel Path)" } else { "" },
        scaled.health,
        scaled.shield,
        scaled.armor
    ));
    Ok((t, notes))
}

/// Loads the stored rule overrides into the engine. Call at start-up and
/// after anything changes them.
pub fn load_overrides(store: &Store) -> Result<usize> {
    let mut map = BTreeMap::new();
    for (id, v, _) in store.rule_overrides()? {
        if rules::rule(&id).is_none() {
            continue;
        }
        let o: Override = serde_json::from_value(v).with_context(|| format!("override for {id}"))?;
        map.insert(id, o);
    }
    let n = map.len();
    rules::set_overrides(map);
    Ok(n)
}

/// Saves a plan as a test waiting for observations.
pub fn save_plan(store: &Store, plan: &Plan) -> Result<i64> {
    let dv = store.latest_data_version()?.map(|d| d.id);
    store.create_test(&plan.kind, &plan.subject, &serde_json::to_value(plan)?, dv)
}

#[derive(Debug, Clone, Serialize)]
pub struct Recorded {
    pub test: i64,
    pub subject: String,
    pub verdict: Verdict,
    /// What changed in the registry, in words.
    pub change: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_before: Option<RuleStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_after: Option<RuleStatus>,
}

/// Judges observations against a planned test, stores them, and updates
/// the rule: a reading that alone fits becomes Measured (an alternative is
/// adopted as the engine's default); no reading fitting marks the rule
/// Contradicted; an inconclusive test changes nothing.
/// What an incoming-damage test says. It changes no rule by itself: the
/// fitting preset is a realism choice, and a per-hit or timing mismatch
/// points at the rule to fix.
fn incoming_change(v: &verdict::Verdict) -> String {
    let off = |key: &str| v.checks.iter().all(|c| c.mismatched.iter().any(|m| m.key == key));
    let mut out = Vec::new();
    for (key, rule) in [
        ("incoming.shield_per_hit", "enemy.damage_scaling / player.shields"),
        ("incoming.health_per_hit", "enemy.damage_scaling / player.armor"),
        ("incoming.shots_10s", "enemy.fire_timing"),
    ] {
        if off(key) {
            out.push(format!("{key} differs from the engine: check {rule}"));
        }
    }
    match (&v.outcome, &v.hypothesis) {
        (Outcome::SupportsDefault, _) => out.push("time to down fits the default (good) preset's incoming fire".into()),
        (Outcome::SupportsAlternative, Some(h)) => out.push(format!(
            "time to down fits the {h} preset's incoming fire: use realism \"{h}\" (or its incoming_hit_rate and enemy_fire_share) for survival"
        )),
        _ if out.is_empty() => out.push("inconclusive: the observations fit several presets or none".into()),
        _ => {}
    }
    format!("nothing changed automatically; {}", out.join("; "))
}

pub fn record(store: &Store, test_id: i64, observations: Vec<Observation>) -> Result<Recorded> {
    let t = store.test(test_id)?.ok_or_else(|| anyhow!("no test {test_id}"))?;
    let plan: Plan = serde_json::from_value(t.plan.clone()).context("stored plan")?;
    if observations.is_empty() {
        bail!("no observations given");
    }
    let verdict = verdict::judge(&plan, &observations);
    let dv = store.latest_data_version()?.map(|d| d.id);
    let mut change = String::from("nothing: build tests do not change rules");
    if plan.kind == "incoming" {
        change = incoming_change(&verdict);
    }
    let (mut before, mut after) = (None, None);
    if plan.kind == "rule" {
        let id = plan.subject.as_str();
        let rule = rules::rule(id).ok_or_else(|| anyhow!("unknown rule {id}"))?;
        before = Some(rules::status(id));
        let mut o = rules::override_of(id).unwrap_or_default();
        o.tests.push(test_id);
        match verdict.outcome {
            Outcome::SupportsDefault => {
                o.status = Some(RuleStatus::Measured);
                o.adopted = None;
                o.needs_recheck = None;
                o.data_version = dv;
                change = format!("{id} is now measured: \"{}\"", rule.statement);
            }
            Outcome::SupportsAlternative => {
                let name = verdict.hypothesis.clone().unwrap_or_default();
                let alt = rules::alternatives_of(id).find(|a| a.name == name);
                o.status = Some(RuleStatus::Measured);
                o.adopted = Some(name.clone());
                o.needs_recheck = None;
                o.data_version = dv;
                change = format!(
                    "{id}: the engine now uses the \"{name}\" reading by default (measured): \"{}\"",
                    alt.map(|a| a.statement).unwrap_or("")
                );
            }
            Outcome::Contradicted => {
                o.status = Some(RuleStatus::Contradicted);
                o.data_version = dv;
                change = format!(
                    "{id} is now contradicted: no reading fits the observations. Results that use it are flagged until the rule is fixed."
                );
            }
            _ => {
                change = format!("nothing: the observations fit several readings of {id} (or none was compared)");
            }
        }
        store.set_rule_override(id, Some(&serde_json::to_value(&o)?))?;
        load_overrides(store)?;
        after = Some(rules::status(id));
    }
    store.record_test(test_id, &serde_json::to_value(&observations)?, &serde_json::to_value(&verdict)?, dv)?;
    Ok(Recorded { test: test_id, subject: plan.subject, verdict, change, status_before: before, status_after: after })
}

#[derive(Debug, Clone, Serialize)]
pub struct StaleRun {
    pub run: i64,
    pub kind: String,
    pub created_at: String,
    pub reasons: Vec<String>,
}

/// Stored runs whose result may be out of date: a rule they used has been
/// measured, adopted an alternative, been contradicted or flagged by a
/// patch since; or the game data changed since.
pub fn stale(store: &Store, limit: usize) -> Result<Vec<StaleRun>> {
    let overrides = store.rule_overrides()?;
    let ids: Vec<String> = overrides.iter().map(|o| o.0.clone()).collect();
    let current = store.latest_data_version()?.map(|d| d.id);
    let mut by_run: BTreeMap<i64, StaleRun> = BTreeMap::new();
    for (run, used) in store.runs_using(&ids, limit)? {
        for rule_id in used {
            let Some((_, v, at)) = overrides.iter().find(|o| o.0 == rule_id) else { continue };
            let o: Override = serde_json::from_value(v.clone()).unwrap_or_default();
            let mut why = Vec::new();
            if at.as_str() >= run.created_at.as_str() {
                match (o.status, o.adopted.as_deref()) {
                    (Some(RuleStatus::Contradicted), _) => why.push(format!("{rule_id} was contradicted by a test")),
                    (_, Some(a)) => why.push(format!("{rule_id} now uses the \"{a}\" reading (measured)")),
                    (Some(RuleStatus::Measured), None) => {
                        why.push(format!("{rule_id} was measured (result unchanged, confidence higher)"))
                    }
                    _ => {}
                }
            }
            if let Some(r) = o.needs_recheck {
                why.push(format!("{rule_id} needs re-checking after {r}"));
            }
            if why.is_empty() {
                continue;
            }
            by_run
                .entry(run.id)
                .or_insert_with(|| StaleRun {
                    run: run.id,
                    kind: run.kind.clone(),
                    created_at: run.created_at.clone(),
                    reasons: vec![],
                })
                .reasons
                .extend(why);
        }
    }
    for run in store.runs(None, limit)? {
        if let (Some(then), Some(now)) = (run.data_version, current) {
            if then < now {
                by_run
                    .entry(run.id)
                    .or_insert_with(|| StaleRun {
                        run: run.id,
                        kind: run.kind.clone(),
                        created_at: run.created_at.clone(),
                        reasons: vec![],
                    })
                    .reasons
                    .push(format!("game data changed since (version {then} → {now})"));
            }
        }
    }
    let mut out: Vec<StaleRun> = by_run.into_values().collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.run));
    Ok(out)
}

/// Clears a rule's override (back to the registry's status).
pub fn reset_rule(store: &Store, id: &str) -> Result<()> {
    if rules::rule(id).is_none() {
        bail!("unknown rule {id}");
    }
    store.set_rule_override(id, None)?;
    load_overrides(store)?;
    Ok(())
}
