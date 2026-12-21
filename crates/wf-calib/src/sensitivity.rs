//! How much a result depends on rules we have not confirmed: the same
//! build, same seed, with each rule it used switched to its alternatives.

use rayon::prelude::*;
use serde::Serialize;
use wf_engine::rules::{self, RuleStatus};
use wf_engine::{calc, Build, Catalog, Target};
use wf_opt::Objective;
use wf_sim::{EnemyCatalog, Scenario, SimOptions};

#[derive(Debug, Clone, Serialize)]
pub struct Value3 {
    pub median: f64,
    pub p10: f64,
    pub p90: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub rule: &'static str,
    pub status: RuleStatus,
    /// The reading run instead: an alternative's name, or "default" when
    /// the engine currently uses an adopted alternative.
    pub alternative: &'static str,
    pub statement: &'static str,
    pub value: Value3,
    /// (alternative − current) / current, on the objective's median.
    pub change: f64,
    /// Whether the build does better under the alternative.
    pub better: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Sensitivity {
    pub objective: String,
    pub current: Value3,
    /// Largest change first.
    pub rows: Vec<Row>,
    /// Uncertain rules the result used that have no alternative to run.
    pub untested: Vec<&'static str>,
    /// Largest |change| among rules not yet measured: how much of the result
    /// rests on assumptions we can test.
    pub at_stake: f64,
    pub summary: String,
}

/// (rule, reading) pairs to run for the rules in `used`.
fn variants(
    used: &[&'static str],
    build: &Build,
    only_uncertain: bool,
) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut out = Vec::new();
    for id in used {
        if only_uncertain && !rules::status(id).uncertain() {
            continue;
        }
        let current = rules::alt(&build.assume, id);
        let alts: Vec<_> = rules::alternatives_of(id).collect();
        if alts.is_empty() {
            continue;
        }
        if current.is_some() {
            let r = rules::rule(id).expect("rule");
            out.push((*id, "default", r.statement));
        }
        for a in alts {
            if Some(a.name) != current {
                out.push((*id, a.name, a.statement));
            }
        }
    }
    out
}

fn untested(used: &[&'static str]) -> Vec<&'static str> {
    used.iter()
        .copied()
        .filter(|id| rules::status(id).uncertain() && rules::alternatives_of(id).next().is_none())
        .collect()
}

fn finish(objective: String, current: Value3, mut rows: Vec<Row>, untested: Vec<&'static str>) -> Sensitivity {
    rows.sort_by(|a, b| b.change.abs().total_cmp(&a.change.abs()));
    let at_stake = rows.iter().filter(|r| r.status.uncertain()).map(|r| r.change.abs()).fold(0.0, f64::max);
    let summary = match rows.iter().find(|r| r.status.uncertain()) {
        Some(r) if r.change.abs() >= 0.005 => format!(
            "up to {:.0}% of the {objective} rests on unconfirmed rules; most from {} ({} reading: {:+.1}%)",
            at_stake * 100.0,
            r.rule,
            r.alternative,
            r.change * 100.0
        ),
        _ if rows.is_empty() => "no rule this result used has an alternative to test".into(),
        _ => format!("the {objective} barely moves under the alternatives we can test (< 0.5%)"),
    };
    Sensitivity { objective, current, rows, untested, at_stake, summary }
}

/// Sensitivity of a simulated result.
pub fn simulated(
    catalog: &dyn Catalog,
    enemies: &dyn EnemyCatalog,
    build: &Build,
    scenario: &Scenario,
    opts: &SimOptions,
    objective: Option<Objective>,
    only_uncertain: bool,
) -> Result<Sensitivity, String> {
    let resolved = wf_engine::resolve(catalog, build)?;
    let (units, _) = wf_sim::lookup_units(enemies, scenario)?;
    let objective = objective.unwrap_or_else(|| Objective::default_for(scenario.kind));
    let run = |b: &Build| -> Result<(Value3, Vec<&'static str>), String> {
        let r = wf_sim::simulate_resolved(&resolved, b, &units, scenario, opts)?;
        let m = wf_opt::measure(objective, &r, scenario);
        Ok((Value3 { median: m.median, p10: m.p10, p90: m.p90 }, r.rules.used.clone()))
    };
    let (current, used) = run(build)?;
    let rows: Vec<Row> = variants(&used, build, only_uncertain)
        .par_iter()
        .map(|(rule, name, statement)| {
            let mut b = build.clone();
            b.assume.insert(rule.to_string(), name.to_string());
            let (v, _) = run(&b)?;
            let change = if current.median != 0.0 { (v.median - current.median) / current.median } else { 0.0 };
            let better =
                if objective.lower_is_better() { v.median < current.median } else { v.median > current.median };
            Ok(Row { rule, status: rules::status(rule), alternative: name, statement, value: v, change, better })
        })
        .collect::<Result<_, String>>()?;
    let name = serde_json::to_value(objective).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    Ok(finish(name.replace('_', " "), current, rows, untested(&used)))
}

/// Sensitivity of one hit: health damage per shot, direct plus status.
pub fn hit(catalog: &dyn Catalog, build: &Build, target: &Target) -> Result<Sensitivity, String> {
    let resolved = wf_engine::resolve(catalog, build)?;
    let run = |b: &Build| {
        let r = calc::calculate(&resolved.weapon, resolved.attack(), &resolved.mods, b, target);
        (r.expected.total_health_per_shot, r.rules.used.clone())
    };
    let (current, used) = run(build);
    let one = |v: f64| Value3 { median: v, p10: v, p90: v };
    let rows = variants(&used, build, false)
        .into_iter()
        .map(|(rule, name, statement)| {
            let mut b = build.clone();
            b.assume.insert(rule.to_string(), name.to_string());
            let (v, _) = run(&b);
            let change = if current != 0.0 { (v - current) / current } else { 0.0 };
            Row {
                rule,
                status: rules::status(rule),
                alternative: name,
                statement,
                value: one(v),
                change,
                better: v > current,
            }
        })
        .collect();
    Ok(finish("health damage per shot".into(), one(current), rows, untested(&used)))
}
