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
    /// A count or amount from a fight: inside the simulated 10–90% range,
    /// widened by 10% of the median (at least 0.5 for counts of 1 or more).
    Spread,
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
    let list = |ms: &[BuildMod]| {
        if ms.is_empty() {
            "no mods".to_string()
        } else {
            ms.iter().map(label).collect::<Vec<_>>().join(", ")
        }
    };
    if let Some(f) = &build.frame {
        s.push(format!(
            "Use {} with {}{}{}.",
            f.warframe,
            list(&f.mods),
            if f.arcanes.is_empty() { String::new() } else { format!(" and arcanes {}", list(&f.arcanes)) },
            if f.casts.is_empty() { ", casting nothing unless a step says so" } else { ", casting as the build plans" }
        ));
    }
    if let Some(c) = &build.companion {
        s.push(format!(
            "Bring {}{} with {}{}.",
            c.name,
            c.weapon.as_deref().map(|w| format!(" ({w})")).unwrap_or_default(),
            list(&c.mods),
            if c.precepts.is_empty() { String::new() } else { format!(" and precepts {}", list(&c.precepts)) }
        ));
    }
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
    /// Observable keys or key prefixes to read (e.g. `fight.survival.hits_taken`,
    /// `fight.enemies_per_swing`, `hit.`). Needed for a rule with no
    /// alternative; for a build with a scenario, the default is time to kill.
    pub observe: Vec<String>,
    /// Realism for the simulated fight; perfect play when not given.
    pub realism: Option<Realism>,
}

/// Fight report sections that are settings or bookkeeping, not readings.
const NOT_READINGS: &[&str] = &[
    "weapon",
    "attack",
    "scenario",
    "realism",
    "runs",
    "seed",
    "enemies",
    "timeline",
    "histograms",
    "trace",
    "check",
    "notes",
    "rules",
];

fn is_spread(m: &serde_json::Map<String, Value>) -> bool {
    ["median", "p10", "p90"].iter().all(|k| m.get(*k).is_some_and(Value::is_number))
}

fn is_time(key: &str) -> bool {
    key.contains("time") || key.ends_with("_at") || key.ends_with(".held")
}

/// What to read in the Simulacrum for a fight observable.
fn describe(key: &str, sc: &Scenario) -> String {
    let whole = format!("over the whole fight ({} s, or until every enemy is dead)", sc.duration);
    let known = [
        ("fight.clear_time", "Seconds from the first shot until every enemy is dead".to_string()),
        ("fight.kills", format!("Kills {whole}")),
        ("fight.enemies_per_swing", "Enemies hit per melee swing (count damage-number groups per swing on a recording; average over the swings)".to_string()),
        ("fight.ammo.shots", format!("Shots fired {whole}")),
        ("fight.ammo.reloads", format!("Reloads {whole}")),
        ("fight.survival.time_to_death", "Seconds from the first enemy attack until the player is downed".to_string()),
        ("fight.survival.hits_taken", format!("Enemy hits that landed on the player {whole}")),
        ("fight.survival.enemy_attacks", format!("Enemy attacks (shots and swings) at the player {whole}")),
        ("fight.survival.shield_gates", format!("Shield gates triggered {whole}")),
        ("fight.companion.attacks", format!("Companion attacks {whole}")),
        ("fight.weapons.swaps", format!("Weapon swaps {whole}")),
        ("fight.combo.peak", "Highest melee combo counter reached".to_string()),
    ];
    if let Some((_, w)) = known.iter().find(|(k, _)| *k == key) {
        return w.clone();
    }
    if let Some(unit) = key.strip_prefix("fight.time_to_kill.") {
        return format!("Seconds from the first shot until the {unit} dies");
    }
    let words = key.trim_start_matches("fight.").replace('.', " / ").replace('_', " ");
    if key.contains("_10s") {
        return format!(
            "{} (a rate per 10 s, averaged over the fight)",
            words.replace(" per 10s", "").replace(" 10s", "")
        );
    }
    if key.contains("share") || key.contains("per_hit") {
        return format!("{words} (averaged over the fight)");
    }
    if is_time(key) {
        format!("Seconds: {words}")
    } else {
        format!("{words} {whole}")
    }
}

/// Every reading of a simulated fight the player can check in the
/// Simulacrum: each 10–90% spread in the report, keyed `fight.<path>`
/// (e.g. `fight.survival.hits_taken`, `fight.companion.attacks`), valued
/// [p10, median, p90]. New report sections show up here by themselves.
pub fn fight_observables(r: &wf_sim::SimReport) -> Vec<(Observable, Value)> {
    serde_json::to_value(r).map(|v| fight_observables_of(&v, &r.scenario)).unwrap_or_default()
}

fn walk(path: &str, v: &Value, sc: &Scenario, out: &mut Vec<(Observable, Value)>) {
    let Value::Object(m) = v else { return };
    if is_spread(m) {
        let g = |k: &str| {
            let x = m.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            (x * 1000.0).round() / 1000.0
        };
        let tolerance = if is_time(path) { Tol::Range } else { Tol::Spread };
        out.push((
            Observable { key: path.to_string(), what: describe(path, sc), tolerance },
            json!([g("p10"), g("median"), g("p90")]),
        ));
        return;
    }
    for (k, x) in m {
        walk(&format!("{path}.{k}"), x, sc, out);
    }
}

/// `fight_observables` on a report already turned into JSON.
pub fn fight_observables_of(report: &Value, sc: &Scenario) -> Vec<(Observable, Value)> {
    let mut out = Vec::new();
    if let Value::Object(m) = report {
        for (k, x) in m {
            if !NOT_READINGS.contains(&k.as_str()) {
                walk(&format!("fight.{k}"), x, sc, &mut out);
            }
        }
    }
    out
}

fn wanted(key: &str, prefixes: &[String]) -> bool {
    prefixes.iter().any(|p| key == p || key.starts_with(p.as_str()))
}

fn ranges_overlap(a: &Value, b: &Value) -> bool {
    let f = |v: &Value, i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(0.0);
    f(a, 0) <= f(b, 2) && f(b, 0) <= f(a, 2)
}

/// Plans a test. For a rule: one hypothesis per reading (the default and
/// each alternative), and only the observables that differ between them.
/// For a build: the engine's predictions for everything on screen.
pub fn plan(catalog: &dyn Catalog, enemies: &dyn EnemyCatalog, input: PlanInput) -> Result<Plan, String> {
    let PlanInput { rule, build, target, target_json, scenario, mut extra_steps, observe: prefixes, realism } = input;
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
    let single = rule.is_some() && readings.len() == 1;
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
    let hit_uses_rule = rule.is_none_or(|id| per[0].1.rules.used.contains(&id));
    if let Some(id) = rule {
        if !hit_uses_rule && scenario.is_none() {
            notes.push(format!(
                "the hit calculator does not use {id} for this setup; give a scenario to test it in a simulated fight, or a setup that uses it"
            ));
        }
    }
    notes.extend(per[0].1.notes.iter().cloned());
    // Keep observables that differ between readings (all of them for a build
    // test). A rule with no alternative keeps the ones asked for, when the
    // calculation uses the rule: the reading is then checked on its own.
    let base = &per[0].0;
    let mut observe = Vec::new();
    let mut samples_needed = BTreeMap::new();
    for (i, (o, v0)) in base.iter().enumerate() {
        let others: Vec<&Value> = per.iter().skip(1).filter_map(|(obs, _)| obs.get(i).map(|x| &x.1)).collect();
        let keep = if rule.is_none() {
            prefixes.is_empty() || wanted(&o.key, &prefixes)
        } else if single {
            hit_uses_rule && wanted(&o.key, &prefixes)
        } else {
            others.iter().any(|v| differs(v0, v))
        };
        if !keep {
            continue;
        }
        if o.tolerance == Tol::Share {
            let p = v0.as_f64().unwrap_or(0.0);
            let n = others.iter().filter_map(|v| v.as_f64()).map(|q| samples_for(p, q)).min().unwrap_or(u64::MAX);
            if rule.is_some() && !single {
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
    // A fight when given: the scenario simulated under each reading. Time to
    // kill the first enemy is read as before; any other number in the fight
    // report can be asked for with `observe`, and for a rule with
    // alternatives every number whose 10–90% ranges separate is kept.
    if let Some(sc) = &scenario {
        // Simulacrum enemies drop no orbs (`realism.no_orbs_simulacrum`).
        let sc = &Scenario { orbs: false, ..sc.clone() };
        let (units, _) = wf_sim::lookup_units(enemies, sc)?;
        let realism = realism.clone().unwrap_or_else(|| Realism::preset(Preset::Perfect));
        let opts = SimOptions { runs: 200, seed: 1, trace_seconds: 0.0, realism };
        let mut fights: Vec<Vec<(Observable, Value)>> = Vec::new();
        let mut sim_uses_rule = rule.is_none();
        for (name, _) in &readings {
            let mut b = build.clone();
            if let Some(id) = rule {
                b.assume.insert(id.to_string(), name.clone());
            }
            let r = wf_sim::simulate_resolved(&resolved, &b, &units, sc, &opts)?;
            if let Some(id) = rule {
                sim_uses_rule |= r.rules.used.contains(&id);
            }
            let m = wf_opt::measure(Objective::TimeToKill, &r, sc);
            let mut obs = vec![(
                Observable {
                    key: "fight.time_to_kill".into(),
                    what: format!(
                        "Seconds from the first shot to the {} dying (stopwatch or recording; shoot continuously)",
                        sc.enemies.first().map(|e| e.unit.as_str()).unwrap_or("enemy")
                    ),
                    tolerance: Tol::Range,
                },
                json!([m.p10, m.median, m.p90]),
            )];
            obs.extend(fight_observables(&r));
            fights.push(obs);
        }
        if let Some(id) = rule {
            if !sim_uses_rule {
                notes.push(format!("the simulated fight does not use {id} either; choose a setup that uses it"));
            }
        }
        let mut kept = Vec::new();
        let mut overlapping = Vec::new();
        for (i, (o, v0)) in fights[0].iter().enumerate() {
            let others: Vec<&Value> = fights.iter().skip(1).filter_map(|f| f.get(i).map(|x| &x.1)).collect();
            let keep = if rule.is_none() {
                if prefixes.is_empty() {
                    o.key == "fight.time_to_kill"
                } else {
                    wanted(&o.key, &prefixes)
                }
            } else if single {
                sim_uses_rule && wanted(&o.key, &prefixes)
            } else {
                let separate = !others.iter().any(|v| ranges_overlap(v0, v));
                if !separate && (o.key == "fight.time_to_kill" || wanted(&o.key, &prefixes)) {
                    overlapping.push(o.key.clone());
                }
                separate && (prefixes.is_empty() || wanted(&o.key, &prefixes))
            };
            if keep {
                kept.push(i);
            }
        }
        for i in kept {
            observe.push(fights[0][i].0.clone());
            for (h, f) in hypotheses.iter_mut().zip(&fights) {
                if let Some((o, v)) = f.get(i) {
                    h.values.insert(o.key.clone(), v.clone());
                }
            }
        }
        if !overlapping.is_empty() {
            notes.push(format!(
                "in the simulated fight the readings' 10–90% ranges overlap for {}, so those cannot tell them apart",
                overlapping.join(", ")
            ));
        }
        if observe.iter().any(|o| o.key.starts_with("fight.") && o.key != "fight.time_to_kill") {
            notes.push(format!(
                "fight readings are for the whole fight: {} s, or until every enemy is dead; give the median of your tries",
                sc.duration
            ));
        }
    }
    if observe.iter().any(|o| o.key.starts_with("fight.") && o.key != "fight.time_to_kill") {
        let attacks = observe
            .iter()
            .any(|o| ["fight.survival", "fight.incoming", "fight.companion"].iter().any(|p| o.key.starts_with(p)));
        extra_steps.push(format!(
            "{}Record the whole fight (start on the first shot); repeat 5 times from a fresh spawn.",
            if attacks { "Keep enemy AI on (not frozen). " } else { "" }
        ));
    }
    let practical = |k: &str| samples_needed.get(k).is_none_or(|n| *n <= 2000);
    let distinguishable = if single {
        !observe.is_empty()
    } else {
        rule.is_none() || readings.len() == 1 || observe.iter().any(|o| practical(&o.key))
    };
    if single {
        notes.push(if observe.is_empty() {
            "this rule has no alternative: name what to read with observe (a key or prefix such as fight.survival.hits_taken), in a setup that uses the rule".into()
        } else {
            "this rule has no alternative: the test checks the engine's prediction; a fit marks it measured, a mismatch contradicted".into()
        });
    }
    if !distinguishable && !single {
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
                    (Some(sc), true) => format!(
                        "{} at level {}{}{}",
                        sc.enemies
                            .iter()
                            .map(|e| if e.count > 1 { format!("{} × {}", e.count, e.unit) } else { e.unit.clone() })
                            .collect::<Vec<_>>()
                            .join(" and "),
                        sc.level,
                        if sc.steel_path { " (Steel Path)" } else { "" },
                        if sc.distance > 0.0 { format!(", about {:.0} m away", sc.distance) } else { String::new() }
                    ),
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
    fn fight_readings_come_from_every_spread() {
        let sc: Scenario =
            serde_json::from_value(json!({"level": 100, "duration": 30, "enemies": [{"unit": "Lancer"}]})).unwrap();
        let spread = |a: f64, b: f64, c: f64| json!({"p10": a, "median": b, "p90": c, "mean": b});
        let report = json!({
            "weapon": "Soma Prime",
            "realism": {"accuracy": spread(1.0, 1.0, 1.0)},
            "kills": spread(3.0, 4.0, 5.0),
            "clear_time": spread(10.0, 12.0, 15.0),
            "survival": {"hits_taken": spread(6.0, 8.0, 9.0), "survival_chance": 0.5},
            "incoming": {"shots_10s": {"Lancer": spread(20.0, 24.0, 30.0)}},
        });
        let obs = fight_observables_of(&report, &sc);
        let mut keys: Vec<&str> = obs.iter().map(|(o, _)| o.key.as_str()).collect();
        keys.sort();
        assert_eq!(
            keys,
            ["fight.clear_time", "fight.incoming.shots_10s.Lancer", "fight.kills", "fight.survival.hits_taken"]
        );
        let get = |k: &str| obs.iter().find(|(o, _)| o.key == k).unwrap();
        assert_eq!(get("fight.clear_time").0.tolerance, Tol::Range);
        assert_eq!(get("fight.survival.hits_taken").0.tolerance, Tol::Spread);
        assert_eq!(get("fight.survival.hits_taken").1, json!([6.0, 8.0, 9.0]));
        assert!(wanted("fight.incoming.shots_10s.Lancer", &["fight.incoming".to_string()]));
        assert!(!ranges_overlap(&json!([1, 2, 3]), &json!([4, 5, 6])));
        assert!(ranges_overlap(&json!([1, 2, 4]), &json!([4, 5, 6])));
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
