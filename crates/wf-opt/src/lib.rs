//! Build optimizer (Milestone 4).
//!
//! 1. The pool: every mod the weapon's slot takes, from the data (no
//!    Rivens, no Conclave-only or Flawed mods), minus mods that change
//!    nothing in screening and mods another one dominates.
//! 2. The search (`search`): element plans in slot order, beam fill, exilus,
//!    single-mod swaps, all scored by the hit calculator (`opt.screening`).
//! 3. The best few hundred builds are simulated (same seed for all, so they
//!    face the same rolls) and ranked by the objective's median.
//! 4. The top builds are analyzed: what each mod and arcane is worth (the
//!    share of performance kept without it, and its best replacement), and
//!    how the build does in the other scenarios.

pub mod capacity;
pub mod frame_search;
pub mod loadout;
pub mod pet;
pub mod pool;
pub mod screen;
pub mod search;

use capacity::Fit;
pub use frame_search::{FrameSearch, FrameSearchResult, HelminthChoice, HelminthSearch, LevelResult, LevelScore};
pub use loadout::{optimize_loadout, LoadoutRequest, LoadoutResult};
pub use pet::{CompanionSearch, CompanionSearchResult};
use pool::{PoolMod, Skipped};
use rayon::prelude::*;
use search::{Cand, Space};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;
use wf_core::{Mod, Stat};
use wf_engine::calc::ResolvedMod;
use wf_engine::resolve::{mod_slot, slot_mod_type};
use wf_engine::rules::RulesUsed;
use wf_engine::target::Target;
use wf_engine::{resolve, Build, BuildMod, Catalog, Resolved};
use wf_sim::Foe;
use wf_sim::{lookup_units, simulate_resolved, EnemyCatalog, RealismInput, Scenario, ScenarioKind, SimOptions};
use wf_sim::{SimReport, Spread};

/// Everything the optimizer reads from the data.
pub trait OptCatalog: Catalog + EnemyCatalog {
    /// Every mod of an export type (`SECONDARY`, ...).
    fn mods_of_type(&self, mod_type: &str) -> Vec<Mod>;
    /// Every ability the Helminth can give.
    fn subsumable_abilities(&self) -> Vec<String> {
        Vec::new()
    }
    /// The subsumable abilities that have a script (the frame search tries these).
    fn helminth_abilities(&self) -> Vec<String> {
        Vec::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Objective {
    /// Seconds until every enemy is dead (rooms).
    ClearTime,
    /// Seconds to kill the scenario's first enemy (single targets).
    TimeToKill,
    SustainedDps,
    BurstDps,
    KillsPerMinute,
    TotalDamage,
}

impl Objective {
    pub fn default_for(kind: ScenarioKind) -> Objective {
        match kind {
            ScenarioKind::Room => Objective::ClearTime,
            ScenarioKind::SingleTarget => Objective::TimeToKill,
            ScenarioKind::Dummy => Objective::SustainedDps,
        }
    }

    pub fn lower_is_better(self) -> bool {
        matches!(self, Objective::ClearTime | Objective::TimeToKill)
    }
}

fn d8() -> usize {
    8
}
fn d4() -> usize {
    4
}
fn d3() -> usize {
    3
}
fn d60() -> i32 {
    60
}
fn d200() -> usize {
    200
}
fn d100() -> u32 {
    100
}
fn d1() -> u64 {
    1
}
fn survive_95() -> Option<f64> {
    Some(0.95)
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizeRequest {
    /// Weapon, attack, buffs, ability strength and arcanes; `mods` lists
    /// mods every result must keep.
    pub build: Build,
    /// Alternative arcane lists to try instead of `build.arcanes`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arcane_options: Vec<Vec<BuildMod>>,
    pub scenario: Scenario,
    /// Other scenarios the top builds are checked in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<Scenario>,
    /// Default: clear time for rooms, time to kill for single targets,
    /// sustained DPS for dummies.
    #[serde(default)]
    pub objective: Option<Objective>,
    #[serde(default)]
    pub realism: Option<RealismInput>,
    /// When enemies attack (the build has a Warframe): builds whose player
    /// survives in fewer than this share of runs rank below every build
    /// that makes it. Default 0.95; null or 0 turns the filter off.
    #[serde(default = "survive_95")]
    pub min_survival: Option<f64>,
    /// Mod names never to use.
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default = "d8")]
    pub slots: usize,
    #[serde(default = "yes")]
    pub exilus: bool,
    #[serde(default = "d60")]
    pub capacity: i32,
    #[serde(default)]
    pub max_forma: Option<u32>,
    /// Builds to simulate after screening.
    #[serde(default = "d200")]
    pub simulate_top: usize,
    #[serde(default = "d100")]
    pub runs: u32,
    /// Builds to analyze (mod worth, other scenarios).
    #[serde(default = "d3")]
    pub analyze_top: usize,
    /// Builds to return.
    #[serde(default = "d3")]
    pub return_top: usize,
    #[serde(default = "d1")]
    pub seed: u64,
    #[serde(default = "d4")]
    pub max_element_mods: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct OptimizeResult {
    pub weapon: String,
    pub attack: String,
    pub objective: Objective,
    pub scenario: Scenario,
    pub builds: Vec<RankedBuild>,
    /// Best simulated build of each element combination (one line each).
    pub by_elements: Vec<ElementBest>,
    pub search: SearchStats,
    pub notes: Vec<String>,
    /// Assumed rules the ranking depends on (ids; see `get_mechanic`).
    pub assumed: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElementBest {
    pub elements: String,
    pub arcanes: Vec<String>,
    pub value: f64,
    pub mods: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchStats {
    pub pool: Vec<String>,
    pub skipped: Vec<Skipped>,
    pub pruned: Vec<Skipped>,
    pub element_plans: usize,
    pub screened: usize,
    pub simulated: usize,
    pub runs_each: u32,
    pub seconds: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RankedBuild {
    pub rank: usize,
    pub build: Build,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exilus: Option<String>,
    pub elements: Vec<String>,
    /// The objective's median and 10–90% range.
    pub value: f64,
    pub range: (f64, f64),
    pub summary: Summary,
    /// The screening score (health damage per second, estimated).
    pub screen: f64,
    pub fit: Option<Fit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub analysis: Option<Analysis>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub burst_dps: Spread,
    pub sustained_dps: Spread,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clear_time: Option<Spread>,
    pub cleared_share: f64,
    pub kills: Spread,
    pub time_to_kill: BTreeMap<String, Spread>,
    /// Share of runs the player survived, when enemies attack.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survival_chance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_to_death: Option<Spread>,
}

impl Summary {
    fn of(r: &SimReport) -> Summary {
        Summary {
            survival_chance: r.survival.as_ref().map(|s| s.survival_chance),
            time_to_death: r.survival.as_ref().and_then(|s| s.time_to_death),
            burst_dps: r.burst_dps,
            sustained_dps: r.sustained_dps,
            clear_time: r.clear_time,
            cleared_share: r.cleared_share,
            kills: r.kills,
            time_to_kill: r.time_to_kill.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Analysis {
    /// Per mod and arcane: performance kept without it (1 = no loss).
    pub worth: Vec<Worth>,
    pub scenarios: Vec<ScenarioCheck>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Worth {
    pub name: String,
    pub arcane: bool,
    pub kept_without: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best_replacement: Option<Replacement>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Replacement {
    pub name: String,
    /// Performance relative to the build (1 = as good).
    pub relative: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScenarioCheck {
    pub scenario: String,
    pub objective: Objective,
    pub value: f64,
    pub range: (f64, f64),
}

/// Progress for a job: stage name, share done, and the best so far.
pub struct Progress<'a> {
    pub stage: &'a str,
    pub fraction: f64,
    pub partial: Option<serde_json::Value>,
}

/// One measurement of the objective: median, range, and a sort key where
/// lower is better (runs that did not finish count against the build).
#[derive(Debug, Clone, Copy)]
pub struct Measure {
    pub median: f64,
    pub p10: f64,
    pub p90: f64,
    pub key: f64,
}

pub fn measure(obj: Objective, r: &SimReport, sc: &Scenario) -> Measure {
    let total: f64 =
        sc.enemies.iter().map(|s| f64::from(s.count.max(1))).sum::<f64>() * f64::from(sc.waves.unwrap_or(1).max(1));
    let unfinished = |share: f64| sc.duration * (2.0 - share) + sc.duration * (1.0 - r.kills.median / total.max(1.0));
    let dps = |s: Spread| Measure { median: s.median, p10: s.p10, p90: s.p90, key: -s.median };
    match obj {
        Objective::ClearTime => match r.clear_time {
            Some(ct) if r.cleared_share >= 0.999 => {
                Measure { median: ct.median, p10: ct.p10, p90: ct.p90, key: ct.median }
            }
            Some(ct) => Measure { median: ct.median, p10: ct.p10, p90: ct.p90, key: unfinished(r.cleared_share) },
            None => Measure { median: sc.duration, p10: sc.duration, p90: sc.duration, key: unfinished(0.0) },
        },
        Objective::TimeToKill => {
            let first = sc.enemies.first().map(|s| s.unit.as_str()).unwrap_or("");
            match r.time_to_kill.iter().find(|(k, _)| k.eq_ignore_ascii_case(first)).map(|(_, v)| *v) {
                Some(t)
                    if r.cleared_share >= 0.999 || sc.kind == ScenarioKind::SingleTarget && r.kills.median >= 1.0 =>
                {
                    Measure { median: t.median, p10: t.p10, p90: t.p90, key: t.median }
                }
                Some(t) => Measure { median: t.median, p10: t.p10, p90: t.p90, key: unfinished(r.cleared_share) },
                None => Measure { median: sc.duration, p10: sc.duration, p90: sc.duration, key: unfinished(0.0) },
            }
        }
        Objective::SustainedDps => dps(r.sustained_dps),
        Objective::BurstDps => dps(r.burst_dps),
        Objective::KillsPerMinute => dps(r.kills_per_minute),
        Objective::TotalDamage => dps(r.total_damage),
    }
}

/// Share of the build's performance a variant keeps (1 = as good).
fn relative(obj: Objective, with: Measure, variant: Measure) -> f64 {
    let r = if obj.lower_is_better() { with.key / variant.key } else { variant.key / with.key };
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

struct Ctx<'a> {
    resolved_base: Resolved,
    base: Build,
    space: Space<'a>,
    units: Vec<Foe>,
    scenario: &'a Scenario,
    opts: SimOptions,
    obj: Objective,
    arcane_names: Vec<Vec<String>>,
}

impl Ctx<'_> {
    fn sim_mods(&self, mods: Vec<ResolvedMod>, mod_count: usize, units: &[Foe], sc: &Scenario) -> Option<SimReport> {
        let r = Resolved { mods, mod_count, notes: vec![], ..self.resolved_base.clone() };
        simulate_resolved(&r, &self.base, units, sc, &self.opts).ok()
    }

    fn sim(&self, c: &Cand) -> Option<SimReport> {
        self.sim_mods(self.space.resolved(c), c.used().count(), &self.units, self.scenario)
    }

    fn build_of(&self, c: &Cand) -> Build {
        let pool = self.space.pool;
        Build {
            mods: c.mods.iter().map(|&i| BuildMod::named(&pool[i].name, None)).collect(),
            arcanes: self.arcane_names[c.arcanes].iter().map(|n| BuildMod::named(n, None)).collect(),
            ..self.base.clone()
        }
    }
}

/// Runs the whole optimization. `cancel` stops it between steps.
pub fn optimize(
    catalog: &dyn OptCatalog,
    req: &OptimizeRequest,
    progress: &(dyn Fn(Progress) + Sync),
    cancel: &AtomicBool,
) -> Result<OptimizeResult, String> {
    let started = Instant::now();
    let mut notes = Vec::new();
    let realism = match &req.realism {
        Some(r) => r.resolve()?,
        None => Default::default(),
    };
    let obj = req.objective.unwrap_or(Objective::default_for(req.scenario.kind));
    progress(Progress { stage: "preparing", fraction: 0.0, partial: None });

    // The weapon, required mods and each arcane option, through the normal resolver.
    let base_resolved = resolve(catalog, &Build { arcanes: vec![], ..req.build.clone() })?;
    notes.extend(base_resolved.notes.iter().cloned());
    let weapon = base_resolved.weapon.clone();
    let options: Vec<Vec<BuildMod>> =
        if req.arcane_options.is_empty() { vec![req.build.arcanes.clone()] } else { req.arcane_options.clone() };
    let mut arcane_sets = Vec::new();
    let mut arcane_names = Vec::new();
    for o in &options {
        let r = resolve(catalog, &Build { mods: vec![], arcanes: o.clone(), ..req.build.clone() })?;
        notes.extend(r.notes.iter().filter(|n| !notes.contains(n)).cloned().collect::<Vec<_>>());
        arcane_names.push(r.mods.iter().map(|m| m.name.clone()).collect::<Vec<_>>());
        arcane_sets.push(r.mods);
    }

    // The pool.
    let slot = mod_slot(&weapon);
    let mod_type = slot_mod_type(&slot).ok_or_else(|| format!("{} takes no mods the optimizer knows", weapon.name))?;
    let (mut pool, skipped) = pool::build(catalog.mods_of_type(mod_type), &weapon, &req.exclude);
    let mut required = Vec::new();
    for m in &base_resolved.mods {
        match pool.iter().position(|p| p.name.eq_ignore_ascii_case(&m.name)) {
            Some(i) => required.push(i),
            None => return Err(format!("required mod {:?} does not fit {}", m.name, weapon.name)),
        }
    }

    // Enemies and the screening target.
    let (units, unit_notes) = lookup_units(catalog, &req.scenario)?;
    notes.extend(unit_notes);
    let mut rules = RulesUsed::default();
    let spawn = &req.scenario.enemies[0];
    let scaled =
        wf_sim::scaling::scale(&units[0].enemy, req.scenario.level, spawn.eximus, req.scenario.steel_path, &mut rules);
    let kind = units[0].enemy.kind.as_deref().unwrap_or("").to_ascii_lowercase();
    let screener = screen::Screener {
        weapon: weapon.clone(),
        attack_index: base_resolved.attack_index,
        base: Build { mods: vec![], arcanes: vec![], ..req.build.clone() },
        target: Target {
            faction: Some(scaled.faction.clone()),
            armor: scaled.armor,
            boss: kind.contains("boss"),
            ..Default::default()
        },
        aiming: realism.aiming,
        max_semi_rate: realism.max_semi_rate,
    };

    // Prune: mods that change nothing, and mods another dominates.
    let mut pruned = Vec::new();
    let gain_of = |pool: &[PoolMod], req_idx: &[usize]| -> (f64, Vec<f64>) {
        let tmp = Space {
            pool,
            screener: &screener,
            arcane_sets: &arcane_sets,
            required: req_idx,
            slots: req.slots,
            exilus: req.exilus,
            capacity: req.capacity,
            evals: AtomicUsize::new(0),
            cancel,
        };
        let base = Cand { mods: req_idx.to_vec(), exilus: None, arcanes: 0 };
        let s0 = tmp.eval(&base).value;
        let g = (0..pool.len())
            .into_par_iter()
            .map(|j| {
                let mut c = base.clone();
                if !c.mods.contains(&j) {
                    c.mods.push(j);
                }
                tmp.eval(&c).value
            })
            .collect();
        (s0, g)
    };
    let (s0, gain) = gain_of(&pool, &required);
    let room = req.scenario.kind == ScenarioKind::Room;
    let keep: Vec<bool> = (0..pool.len())
        .map(|j| {
            let p = &pool[j];
            if required.contains(&j) || !p.elements.is_empty() {
                return true;
            }
            if gain[j] <= s0 * 1.0005 && !(room && p.resolved.stats.iter().any(|s| s.stat == Stat::PunchThrough)) {
                pruned.push(Skipped { name: p.name.clone(), reason: "no effect in screening".into() });
                return false;
            }
            if let Some(b) = (0..pool.len()).find(|&k| {
                k != j
                    && !required.contains(&j)
                    && pool[k].elements.is_empty()
                    && gain[k] >= gain[j]
                    && search::dominated(p, &pool[k])
                    && !(gain[k] == gain[j] && search::dominated(&pool[k], p) && k > j)
            }) {
                pruned.push(Skipped { name: p.name.clone(), reason: format!("never better than {}", pool[b].name) });
                return false;
            }
            true
        })
        .collect();
    let mut gains = Vec::new();
    let mut new_pool = Vec::new();
    let mut remap = HashMap::new();
    for (j, p) in pool.drain(..).enumerate() {
        if keep[j] {
            remap.insert(j, new_pool.len());
            gains.push(gain[j]);
            new_pool.push(p);
        }
    }
    let pool = new_pool;
    let required: Vec<usize> = required.iter().map(|j| remap[j]).collect();
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    progress(Progress {
        stage: "searching",
        fraction: 0.05,
        partial: Some(serde_json::json!({ "pool": pool.len(), "pruned": pruned.len() })),
    });

    let space = Space {
        pool: &pool,
        screener: &screener,
        arcane_sets: &arcane_sets,
        required: &required,
        slots: req.slots,
        exilus: req.exilus,
        capacity: req.capacity,
        evals: AtomicUsize::new(0),
        cancel,
    };
    let mut found = Vec::new();
    let mut plans = 0;
    for a in 0..arcane_sets.len() {
        let out = space.run(a, &gains, req.max_element_mods);
        plans += out.plans;
        found.extend(out.builds);
        progress(Progress {
            stage: "searching",
            fraction: 0.05 + 0.35 * (a + 1) as f64 / arcane_sets.len() as f64,
            partial: None,
        });
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    found.sort_by(|a, b| b.1.value.total_cmp(&a.1.value));

    // Pick what to simulate: the best 3 of each element combination among
    // the top combinations, then the best overall; each must fit.
    let fit_of = |c: &Cand| {
        let costs: Vec<_> = c.mods.iter().map(|&i| pool[i].cost).collect();
        let innate: &[wf_core::Polarity] = &weapon.polarities.value;
        capacity::fit(
            &costs,
            c.exilus.map(|i| pool[i].cost),
            innate,
            weapon.exilus_polarity.as_ref().map(|p| p.value.clone()),
            req.slots,
            req.capacity,
            req.max_forma,
        )
    };
    let mut picked: Vec<(Cand, screen::Screen, Fit)> = Vec::new();
    let mut per_sig: HashMap<(usize, String), usize> = HashMap::new();
    for (c, s) in &found {
        let sig = (c.arcanes, s.elements.join("+"));
        let full = per_sig.len() >= 30 && !per_sig.contains_key(&sig);
        let n = per_sig.entry(sig.clone()).or_insert(0);
        if *n < 3 && !full {
            if let Some(f) = fit_of(c) {
                *n += 1;
                picked.push((c.clone(), s.clone(), f));
            }
        }
        if full {
            per_sig.remove(&sig);
        }
    }
    for (c, s) in &found {
        if picked.len() >= req.simulate_top {
            break;
        }
        if !picked.iter().any(|p| &p.0 == c) {
            if let Some(f) = fit_of(c) {
                picked.push((c.clone(), s.clone(), f));
            }
        }
    }
    picked.truncate(req.simulate_top.max(1));
    if picked.is_empty() {
        return Err("no legal build fits the capacity and Forma limits".into());
    }

    // Simulate.
    let ctx = Ctx {
        resolved_base: base_resolved.clone(),
        base: Build { mods: vec![], arcanes: vec![], ..req.build.clone() },
        space,
        units,
        scenario: &req.scenario,
        opts: SimOptions { runs: req.runs, seed: req.seed, trace_seconds: 0.0, realism: realism.clone() },
        obj,
        arcane_names,
    };
    let done = AtomicUsize::new(0);
    let total = picked.len();
    let mut simulated: Vec<(Cand, screen::Screen, Fit, SimReport, Measure)> = picked
        .into_par_iter()
        .filter_map(|(c, s, f)| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let r = ctx.sim(&c)?;
            let m = measure(obj, &r, &req.scenario);
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(10) {
                progress(Progress {
                    stage: "simulating",
                    fraction: 0.4 + 0.4 * n as f64 / total as f64,
                    partial: None,
                });
            }
            Some((c, s, f, r, m))
        })
        .collect();
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    simulated.sort_by(|a, b| a.4.key.total_cmp(&b.4.key));
    // Survival filter: builds that keep the player alive often enough first.
    let chance = |r: &SimReport| r.survival.as_ref().map(|s| s.survival_chance);
    let min = req.min_survival.filter(|m| *m > 0.0);
    let mut survival_note = None;
    if let Some(min) = min {
        if simulated.iter().any(|x| chance(&x.3).is_some()) {
            let ok = |x: &(Cand, screen::Screen, Fit, SimReport, Measure)| chance(&x.3).unwrap_or(1.0) + 1e-9 >= min;
            let passing = simulated.iter().filter(|x| ok(x)).count();
            // Stable: within each group the objective order stays.
            simulated.sort_by_key(|x| !ok(x));
            if passing == 0 {
                simulated.sort_by(|a, b| chance(&b.3).unwrap_or(0.0).total_cmp(&chance(&a.3).unwrap_or(0.0)));
                survival_note = Some(format!(
                    "no build kept the player alive in {:.0}% of runs; ranked by survival instead (set min_survival lower or null to rank by the objective)",
                    min * 100.0
                ));
            } else {
                survival_note = Some(format!(
                    "{passing} of {} simulated builds kept the player alive in at least {:.0}% of runs; they rank first",
                    simulated.len(),
                    min * 100.0
                ));
            }
        }
    }
    let mod_names = |c: &Cand| c.mods.iter().map(|&i| pool[i].name.clone()).collect::<Vec<_>>();
    progress(Progress {
        stage: "analyzing",
        fraction: 0.8,
        partial: Some(serde_json::json!(simulated
            .iter()
            .take(5)
            .map(|x| serde_json::json!({"mods": mod_names(&x.0), "value": x.4.median}))
            .collect::<Vec<_>>())),
    });

    let mut by_elements: Vec<ElementBest> = Vec::new();
    for (c, s, _, _, m) in &simulated {
        let e = if s.elements.is_empty() { "(none)".to_string() } else { s.elements.join("+") };
        let arcanes = ctx.arcane_names[c.arcanes].clone();
        if !by_elements.iter().any(|b| b.elements == e && b.arcanes == arcanes) {
            by_elements.push(ElementBest { elements: e, arcanes, value: m.median, mods: mod_names(c) });
        }
    }

    // Analyze and assemble the top builds.
    let mut also_units = Vec::new();
    for sc in &req.also {
        also_units.push(lookup_units(catalog, sc)?.0);
    }
    let mut builds = Vec::new();
    let mut assumed = BTreeSet::new();
    for (rank, (c, s, f, r, m)) in simulated.iter().take(req.return_top.max(req.analyze_top)).enumerate() {
        for rule in &r.rules.assumed {
            if rule.status.uncertain() {
                assumed.insert(rule.id.to_string());
            }
        }
        let analysis = (rank < req.analyze_top).then(|| analyze(&ctx, c, *m, &req.also, &also_units));
        builds.push(RankedBuild {
            rank: rank + 1,
            build: ctx.build_of(c),
            exilus: c.exilus.map(|i| pool[i].name.clone()),
            elements: s.elements.clone(),
            value: m.median,
            range: (m.p10, m.p90),
            summary: Summary::of(r),
            screen: s.value,
            fit: Some(f.clone()),
            analysis,
        });
        progress(Progress {
            stage: "analyzing",
            fraction: (0.8 + 0.2 * (rank + 1) as f64 / req.analyze_top.max(1) as f64).min(1.0),
            partial: None,
        });
    }
    builds.truncate(req.return_top.max(1));
    assumed.insert("opt.screening".into());
    assumed.insert("opt.polarity_slots".into());
    notes.extend(survival_note);
    let mut search_notes =
        vec!["Capacity and Forma follow capacity.polarity with the weapon's innate polarities; mods are max rank."
            .to_string()];
    notes.append(&mut search_notes);
    let attack = weapon.attacks[base_resolved.attack_index].name.clone();
    Ok(OptimizeResult {
        weapon: weapon.name.clone(),
        attack,
        objective: obj,
        scenario: req.scenario.clone(),
        builds,
        by_elements,
        search: SearchStats {
            pool: pool.iter().map(|p| p.name.clone()).collect(),
            skipped,
            pruned,
            element_plans: plans,
            screened: ctx.space.evals.load(Ordering::Relaxed),
            simulated: total,
            runs_each: req.runs,
            seconds: started.elapsed().as_secs_f64(),
        },
        notes,
        assumed: assumed.into_iter().collect(),
    })
}

/// What each mod and arcane is worth, and the build in other scenarios.
fn analyze(ctx: &Ctx, c: &Cand, with: Measure, also: &[Scenario], also_units: &[Vec<Foe>]) -> Analysis {
    let pool = ctx.space.pool;
    let used: Vec<usize> = c.used().collect();
    // (name, is arcane, build without a mod, or mods without an arcane)
    type Variant = (String, bool, Option<Cand>, Option<Vec<ResolvedMod>>);
    let mut jobs: Vec<Variant> = Vec::new();
    for (pos, &i) in used.iter().enumerate() {
        let mut w = c.clone();
        if pos < c.mods.len() {
            w.mods.remove(pos);
        } else {
            w.exilus = None;
        }
        jobs.push((pool[i].name.clone(), false, Some(w), None));
    }
    let arcanes = &ctx.space.arcane_sets[c.arcanes];
    for k in 0..arcanes.len() {
        let mut mods = ctx.space.resolved(c);
        let at = used.len() + k;
        let name = mods.remove(at).name;
        jobs.push((name, true, None, Some(mods)));
    }
    let worth: Vec<Worth> = jobs
        .into_par_iter()
        .map(|(name, arcane, without, mods)| {
            let report = match (&without, mods) {
                (Some(w), _) => ctx.sim(w),
                (None, Some(m)) => ctx.sim_mods(m, used.len(), &ctx.units, ctx.scenario),
                _ => None,
            };
            let kept = report.map(|r| relative(ctx.obj, with, measure(ctx.obj, &r, ctx.scenario))).unwrap_or(0.0);
            // Best replacement: the three best by screen, simulated.
            let best_replacement = without.and_then(|w| {
                let exilus_slot = c.exilus.is_some() && w.exilus.is_none();
                let pos = c.mods.iter().position(|m| !w.mods.contains(m));
                let mut options: Vec<(Cand, f64)> = (0..pool.len())
                    .filter(|&j| pool[j].name != name && (!exilus_slot || pool[j].exilus) && ctx.space.can_add(&w, j))
                    .map(|j| {
                        let mut r = w.clone();
                        match (exilus_slot, pos) {
                            (true, _) => r.exilus = Some(j),
                            (false, Some(p)) => r.mods.insert(p, j),
                            (false, None) => r.mods.push(j),
                        }
                        let s = ctx.space.eval(&r).value;
                        (r, s)
                    })
                    .collect();
                options.sort_by(|a, b| b.1.total_cmp(&a.1));
                options
                    .into_iter()
                    .take(3)
                    .filter_map(|(r, _)| {
                        let rep = ctx.sim(&r)?;
                        let new = r.used().find(|j| !c.used().any(|x| x == *j))?;
                        Some(Replacement {
                            name: pool[new].name.clone(),
                            relative: relative(ctx.obj, with, measure(ctx.obj, &rep, ctx.scenario)),
                        })
                    })
                    .max_by(|a, b| a.relative.total_cmp(&b.relative))
            });
            Worth { name, arcane, kept_without: kept, best_replacement }
        })
        .collect();
    let scenarios = also
        .iter()
        .zip(also_units)
        .filter_map(|(sc, units)| {
            let r = ctx.sim_mods(ctx.space.resolved(c), c.used().count(), units, sc)?;
            let obj = Objective::default_for(sc.kind);
            let m = measure(obj, &r, sc);
            Some(ScenarioCheck {
                scenario: sc.name.clone().unwrap_or_else(|| format!("{:?} level {}", sc.kind, sc.level)),
                objective: obj,
                value: m.median,
                range: (m.p10, m.p90),
            })
        })
        .collect();
    Analysis { worth, scenarios }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_share_follows_the_objective_direction() {
        let m = |key: f64| Measure { median: key.abs(), p10: 0.0, p90: 0.0, key };
        // Time: 10 s with, 20 s without -> keeps half.
        assert_eq!(relative(Objective::ClearTime, m(10.0), m(20.0)), 0.5);
        // DPS keys are negated medians: 1000 with, 460 without -> 0.46.
        assert!((relative(Objective::SustainedDps, m(-1000.0), m(-460.0)) - 0.46).abs() < 1e-12);
    }

    #[test]
    fn request_defaults() {
        let r: OptimizeRequest = serde_json::from_value(serde_json::json!({
            "build": {"weapon": "Dex Pixia"},
            "scenario": {"kind": "room", "level": 100, "enemies": [{"unit": "Heavy Gunner", "count": 3}]}
        }))
        .unwrap();
        assert_eq!((r.slots, r.capacity, r.simulate_top, r.runs, r.exilus), (8, 60, 200, 100, true));
        assert_eq!(Objective::default_for(r.scenario.kind), Objective::ClearTime);
    }
}
