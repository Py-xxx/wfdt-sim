//! Simulacrum test plans: a setup, what to read on screen, and the number
//! each reading of a rule predicts, computed by the engine itself.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use wf_core::DamageType;
use wf_engine::rules::{self, RuleStatus};
use wf_engine::{calc, Build, BuildMod, Catalog, HitReport, Target};
use wf_opt::Objective;
use wf_sim::{EnemyCatalog, Preset, Realism, Scenario, SimOptions};

/// How close an observation must be to a prediction to agree with it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Tol {
    /// Counts and other whole values: must be equal.
    Exact,
    /// A damage number on screen: within 1, or 0.1% for large numbers.
    Popup,
    /// An arsenal stat shown with limited decimals.
    Absolute { value: f64 },
    /// A share of procs: binomial, from the number counted.
    Share,
    /// A time from a stopwatch: inside the simulated 10–90% range, ± 0.3 s.
    Range,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observable {
    pub key: String,
    /// What to read on screen.
    pub what: String,
    pub tolerance: Tol,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hypothesis {
    /// "default", an alternative's name, or "predicted" for a build test.
    pub name: String,
    pub statement: String,
    /// Predicted value per observable key. Ranges are [p10, median, p90].
    pub values: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    /// "rule" or "build".
    pub kind: String,
    pub subject: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_status: Option<RuleStatus>,
    pub build: Build,
    pub target: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario: Option<Scenario>,
    pub steps: Vec<String>,
    /// For rule tests: only what tells the readings apart.
    pub observe: Vec<Observable>,
    pub hypotheses: Vec<Hypothesis>,
    /// Whether the observables can tell the readings apart.
    pub distinguishable: bool,
    /// For proc shares: procs to count to tell the readings apart.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub samples_needed: BTreeMap<String, u64>,
    pub notes: Vec<String>,
}

/// A built-in setup for a rule: a build and a Simulacrum target that use it
/// in a way the readings disagree on.
pub struct Template {
    pub build: Value,
    pub target: Value,
    pub steps: Vec<&'static str>,
}

pub fn template(rule: &str) -> Option<Template> {
    let t = match rule {
        "dot.first_tick" => Template {
            build: json!({"weapon": "Braton Prime", "mods": []}),
            target: json!({"enemy": "Lancer", "level": 30}),
            steps: vec!["Shoot single bursts until a Slash proc appears, then stop and count its bleed numbers."],
        },
        "timing.magazine_rounding" => Template {
            build: json!({"weapon": "Lex Prime", "mods": ["Tainted Clip"]}),
            target: json!({}),
            steps: vec!["Read the magazine size in the arsenal (Tainted Clip at max rank)."],
        },
        "defense.armor_strip" => Template {
            build: json!({"weapon": "Braton Prime", "mods": []}),
            target: json!({"enemy": "Heavy Gunner", "level": 100, "statuses": {"corrosive": 3, "heat": true}}),
            steps: vec![
                "With another weapon, put exactly 3 Corrosive procs and one Heat proc on the Heavy Gunner (wait about 2.5 s after the Heat proc for its full strip).",
                "Then switch to the test weapon and shoot the body once while those procs are still active.",
            ],
        },
        "status.distribution_quantized" => Template {
            build: json!({"weapon": "Braton Prime", "mods": ["Infected Clip"]}),
            target: json!({"enemy": "Lancer", "level": 30}),
            steps: vec!["Count the status icons of each type over many procs (a recording helps)."],
        },
        _ => return None,
    };
    Some(t)
}

fn tier_name(t: u32) -> &'static str {
    match t {
        0 => "white (non-crit)",
        1 => "yellow (crit)",
        2 => "orange (crit tier 2)",
        _ => "red (crit tier 3+)",
    }
}

/// Every reading of a hit the player can check in the arsenal or the
/// Simulacrum, as (observable, value).
pub fn observables(r: &HitReport) -> Vec<(Observable, Value)> {
    let m = &r.modded;
    let mut out = Vec::new();
    let mut add = |key: String, what: String, tolerance: Tol, v: Value| {
        out.push((Observable { key, what, tolerance }, v));
    };
    let round = |x: f64, d: i32| {
        let p = 10f64.powi(d);
        (x * p).round() / p
    };
    add(
        "arsenal.damage".into(),
        "Arsenal: Total Damage".into(),
        Tol::Absolute { value: 0.11 },
        json!(round(m.arsenal_total, 1)),
    );
    add(
        "arsenal.crit_chance".into(),
        "Arsenal: Critical Chance (%)".into(),
        Tol::Absolute { value: 0.11 },
        json!(round(m.crit_chance * 100.0, 1)),
    );
    add(
        "arsenal.crit_multiplier".into(),
        "Arsenal: Critical Multiplier".into(),
        Tol::Absolute { value: 0.011 },
        json!(round(m.crit_multiplier, 2)),
    );
    add(
        "arsenal.status_chance".into(),
        "Arsenal: Status Chance (%)".into(),
        Tol::Absolute { value: 0.11 },
        json!(round(m.status_chance * 100.0, 1)),
    );
    add(
        "arsenal.multishot".into(),
        "Arsenal: Multishot".into(),
        Tol::Absolute { value: 0.011 },
        json!(round(m.multishot, 2)),
    );
    add(
        "arsenal.fire_rate".into(),
        "Arsenal: Fire Rate".into(),
        Tol::Absolute { value: 0.011 },
        json!(round(m.timing.fire_rate, 2)),
    );
    if let Some(mag) = m.timing.magazine {
        add("arsenal.magazine".into(), "Arsenal: Magazine".into(), Tol::Exact, json!(mag));
    }
    let elements: Vec<String> =
        m.quantized.keys().filter(|d| !d.is_physical() && **d != DamageType::Tau).map(|d| d.to_string()).collect();
    add("arsenal.elements".into(), "Arsenal: elemental damage types listed".into(), Tol::Exact, json!(elements));
    for t in r.tiers.iter().filter(|t| t.probability >= 0.01).take(3) {
        add(
            format!("hit.tier{}", t.tier),
            format!("Damage number on a body hit, {} number", tier_name(t.tier)),
            Tol::Popup,
            json!(t.health_popup.round()),
        );
        if t.damage.shield > 0.0 && t.damage.shield != t.damage.health {
            add(
                format!("shield.tier{}", t.tier),
                format!("Blue shield damage number on a body hit, {} hit", tier_name(t.tier)),
                Tol::Popup,
                json!(t.damage.shield.round()),
            );
        }
    }
    for d in &r.status.dots {
        let ty = d.damage_type.to_string();
        add(
            format!("dot.{ty}.ticks"),
            format!("Number of {ty} tick numbers from one proc (with no other {ty} proc landing)"),
            Tol::Exact,
            json!(d.ticks),
        );
        if let Some((_, _, h)) = d.tick_by_tier.iter().find(|x| x.0 == 0) {
            add(
                format!("dot.{ty}.tick"),
                format!("One {ty} tick number from a non-crit proc"),
                Tol::Popup,
                json!(h.round()),
            );
        }
    }
    for o in &r.status.odds {
        let ty = o.damage_type.to_string();
        add(
            format!("procs.{ty}.share"),
            format!("Share of rolled procs that are {ty}: give the count of {ty} procs and the total counted"),
            Tol::Share,
            json!(o.share),
        );
    }
    out
}

fn differs(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() > 1e-9 * x.abs().max(1.0),
        _ => a != b,
    }
}

/// Procs to count so a 2.5σ band around each share separates them.
pub fn samples_for(p: f64, q: f64) -> u64 {
    let d = (p - q).abs();
    if d < 1e-12 {
        return u64::MAX;
    }
    let v = p.max(q) * (1.0 - p.min(q));
    (25.0 * v / (d * d) - 1e-9).ceil() as u64
}

fn steps_for(build: &Build, target_label: &str, extra: &[String], shooting: bool) -> Vec<String> {
    let label = |m: &BuildMod| match m {
        BuildMod::Named { name, rank: Some(r) } => format!("{name} (rank {r})"),
        BuildMod::Named { name, rank: None } => name.clone(),
        BuildMod::Custom { custom } => format!("{} (custom: {})", custom.name, custom.lines.join("; ")),
    };
    let mods: Vec<String> = build.mods.iter().map(label).collect();
    let mut s = vec![format!(
        "Equip {}{} with {}{} (max rank unless given; slot order as listed).",
        build.weapon,
        if build.incarnon { " (Incarnon form)" } else { "" },
        if mods.is_empty() { "no mods".to_string() } else { mods.join(", ") },
        if build.arcanes.is_empty() {
            String::new()
        } else {
            format!(" and arcanes {}", build.arcanes.iter().map(label).collect::<Vec<_>>().join(", "))
        }
    )];
    if !build.buffs.is_empty() {
        s.push(format!(
            "Have these buffs active: {}.",
            build.buffs.iter().map(|b| b.label.clone()).collect::<Vec<_>>().join(", ")
        ));
    }
    if !target_label.is_empty() {
        s.push(format!("In the Simulacrum, spawn {target_label}; turn on damage numbers."));
    }
    s.extend(extra.iter().cloned());
    if shooting {
        s.push("Shoot the body (not the head or a weak point) unless a step says otherwise.".into());
    }
    s
}

/// Describes a target JSON for the steps: "Heavy Gunner at level 100".
pub fn target_label(v: &Value) -> String {
    let Some(e) = v.get("enemy").and_then(Value::as_str) else { return String::new() };
    let mut s = e.to_string();
    if let Some(l) = v.get("level").and_then(Value::as_f64) {
        s.push_str(&format!(" at level {l}"));
    }
    if v.get("steel_path").and_then(Value::as_bool) == Some(true) {
        s.push_str(" (Steel Path)");
    }
    s
}

pub struct PlanInput<'a> {
    pub rule: Option<&'a str>,
    pub build: Build,
    pub target: Target,
    pub target_json: Value,
    pub scenario: Option<Scenario>,
    pub extra_steps: Vec<String>,
}

/// Plans a test. For a rule: one hypothesis per reading (the default and
/// each alternative), and only the observables that differ between them.
/// For a build: the engine's predictions for everything on screen.
pub fn plan(catalog: &dyn Catalog, enemies: &dyn EnemyCatalog, input: PlanInput) -> Result<Plan, String> {
    let PlanInput { rule, build, target, target_json, scenario, extra_steps } = input;
    let resolved = wf_engine::resolve(catalog, &build)?;
    let readings: Vec<(String, String)> = match rule {
        Some(id) => {
            let r = rules::rule(id).ok_or_else(|| format!("unknown rule {id}"))?;
            let mut v = vec![("default".to_string(), r.statement.to_string())];
            v.extend(rules::alternatives_of(id).map(|a| (a.name.to_string(), a.statement.to_string())));
            v
        }
        None => vec![("predicted".to_string(), "the engine's prediction for this build".to_string())],
    };
    let mut notes = Vec::new();
    let mut per: Vec<(Vec<(Observable, Value)>, HitReport)> = Vec::new();
    for (name, _) in &readings {
        let mut b = build.clone();
        if let Some(id) = rule {
            b.assume.insert(id.to_string(), name.clone());
        }
        let r = calc::calculate(&resolved.weapon, resolved.attack(), &resolved.mods, &b, &target);
        per.push((observables(&r), r));
    }
    if let Some(id) = rule {
        if !per[0].1.rules.used.contains(&id) && scenario.is_none() {
            notes.push(format!(
                "the hit calculator does not use {id} for this setup; give a scenario to test it in a simulated fight, or a setup that uses it"
            ));
        }
    }
    notes.extend(per[0].1.notes.iter().cloned());
    // Keep observables that differ between readings (all of them for a build test).
    let base = &per[0].0;
    let mut observe = Vec::new();
    let mut samples_needed = BTreeMap::new();
    for (i, (o, v0)) in base.iter().enumerate() {
        let others: Vec<&Value> = per.iter().skip(1).filter_map(|(obs, _)| obs.get(i).map(|x| &x.1)).collect();
        let keep = rule.is_none() || others.iter().any(|v| differs(v0, v));
        if !keep {
            continue;
        }
        if o.tolerance == Tol::Share {
            let p = v0.as_f64().unwrap_or(0.0);
            let n = others.iter().filter_map(|v| v.as_f64()).map(|q| samples_for(p, q)).min().unwrap_or(u64::MAX);
            if rule.is_some() {
                samples_needed.insert(o.key.clone(), n);
            }
        }
        observe.push(o.clone());
    }
    let mut hypotheses: Vec<Hypothesis> = readings
        .iter()
        .zip(&per)
        .map(|((name, statement), (obs, _))| Hypothesis {
            name: name.clone(),
            statement: statement.clone(),
            values: obs
                .iter()
                .filter(|(o, _)| observe.iter().any(|k| k.key == o.key))
                .map(|(o, v)| (o.key.clone(), v.clone()))
                .collect(),
        })
        .collect();
    // A fight when given: time to kill the scenario's first enemy with a
    // perfect player, under each reading.
    if let Some(sc) = &scenario {
        let (units, _) = wf_sim::lookup_units(enemies, sc)?;
        let opts = SimOptions { runs: 200, seed: 1, trace_seconds: 0.0, realism: Realism::preset(Preset::Perfect) };
        let mut ranges = Vec::new();
        for (name, _) in &readings {
            let mut b = build.clone();
            if let Some(id) = rule {
                b.assume.insert(id.to_string(), name.clone());
            }
            let r = wf_sim::simulate_resolved(&resolved, &b, &units, sc, &opts)?;
            let m = wf_opt::measure(Objective::TimeToKill, &r, sc);
            ranges.push(json!([m.p10, m.median, m.p90]));
        }
        let overlap = ranges.windows(2).all(|w| {
            let (a, b) = (&w[0], &w[1]);
            a[0].as_f64() <= b[2].as_f64() && b[0].as_f64() <= a[2].as_f64()
        });
        let useful = rule.is_none() || (readings.len() > 1 && !overlap);
        if useful {
            observe.push(Observable {
                key: "fight.time_to_kill".into(),
                what: format!(
                    "Seconds from the first shot to the {} dying (stopwatch or recording; shoot continuously)",
                    sc.enemies.first().map(|e| e.unit.as_str()).unwrap_or("enemy")
                ),
                tolerance: Tol::Range,
            });
            for (h, r) in hypotheses.iter_mut().zip(ranges) {
                h.values.insert("fight.time_to_kill".into(), r);
            }
        } else if rule.is_some() {
            notes.push("in the simulated fight the readings' time-to-kill ranges overlap, so a stopwatch cannot tell them apart".into());
        }
    }
    let practical = |k: &str| samples_needed.get(k).is_none_or(|n| *n <= 2000);
    let distinguishable = rule.is_none() || readings.len() == 1 || observe.iter().any(|o| practical(&o.key));
    if rule.is_some() && readings.len() == 1 {
        notes.push("this rule has no alternative: the test checks the engine's prediction, and a mismatch marks the rule contradicted".into());
    }
    if !distinguishable {
        notes.push(if observe.is_empty() {
            "nothing on screen differs between the readings in this setup; choose another weapon, mods or target".into()
        } else {
            "the readings differ only in proc shares that need more than 2000 counted procs".into()
        });
    }
    Ok(Plan {
        kind: if rule.is_some() { "rule" } else { "build" }.into(),
        subject: rule.map(str::to_string).unwrap_or_else(|| build.weapon.clone()),
        rule_status: rule.map(rules::status),
        steps: steps_for(
            &build,
            &{
                let l = target_label(&target_json);
                match (&scenario, l.is_empty()) {
                    (Some(sc), true) => sc
                        .enemies
                        .first()
                        .map(|e| {
                            format!(
                                "{} at level {}{}",
                                e.unit,
                                sc.level,
                                if sc.steel_path { " (Steel Path)" } else { "" }
                            )
                        })
                        .unwrap_or_default(),
                    _ => l,
                }
            },
            &extra_steps,
            observe.iter().any(|o| !o.key.starts_with("arsenal.")),
        ),
        build,
        target: target_json,
        scenario,
        observe,
        hypotheses,
        distinguishable,
        samples_needed,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_grow_as_shares_get_close() {
        assert!(samples_for(0.5, 0.4) < samples_for(0.5, 0.49));
        assert_eq!(samples_for(0.3, 0.3), u64::MAX);
        // 0.5 vs 0.4: 25 × 0.5 × 0.6 / 0.01 = 750.
        assert_eq!(samples_for(0.5, 0.4), 750);
    }

    #[test]
    fn templates_name_real_rules() {
        for id in ["dot.first_tick", "timing.magazine_rounding", "defense.armor_strip", "status.distribution_quantized"]
        {
            assert!(rules::rule(id).is_some());
            assert!(template(id).is_some());
        }
    }
}
