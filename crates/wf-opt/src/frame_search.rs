//! Warframe build search for `optimize_loadout` (`frame_search`), and the
//! score across enemy levels it ranks by (`levels`).
//!
//! 1. Helminth: every scripted subsumable ability in each slot worth
//!    trying (the abilities the build casts, one it doesn't cast, and the
//!    4th slot when it isn't cast, since Precision Intensify counts there).
//!    The best goes in if it beats the frame as given.
//! 2. Mods, arcanes and Archon Shards, added one at a time: each step keeps
//!    the candidate that makes the whole loadout best, as in the companion
//!    search. Mods stay within capacity (`capacity.reactor`, aura bonus
//!    `capacity.aura`, Forma up to `max_forma`) in 8 slots plus the aura
//!    and Exilus slots. Only mods and arcanes the engine reads are tried:
//!    resolving the frame with the mod changes its stats.
//! 3. The best few Helminth choices are tried again with the final mods.
//!
//! Scoring (`opt.levels`): each candidate fights the scenario at every
//! level. A level counts as survived when the survival chance reaches
//! `min_survival`; less survival always ranks lower (the shortfall summed
//! over levels), then the geometric mean of the objective across levels.

use crate::capacity::{self, Cost, Fit};
use crate::{measure, Objective, OptCatalog};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use wf_core::{Mod, Polarity};
use wf_engine::frame::{resolve_frame, CastMode, CastPlan, FrameBuild, HelminthSwap};
use wf_engine::rules::RulesUsed;
use wf_engine::{resolve, Build, BuildMod, Resolved};
use wf_sim::{simulate_resolved, Foe, Scenario, SimOptions, SimReport};

fn yes() -> bool {
    true
}
fn d500() -> usize {
    500
}
fn d20() -> u32 {
    20
}
fn d60() -> i32 {
    60
}
fn d5() -> usize {
    5
}

/// What to search on the Warframe, and how much.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameSearch {
    /// Add Warframe mods (aura and Exilus slots included). The frame's
    /// given mods stay.
    #[serde(default = "yes")]
    pub mods: bool,
    #[serde(default)]
    pub helminth: HelminthSearch,
    /// Add Archon Shards (up to 5; the given ones stay).
    #[serde(default = "yes")]
    pub shards: bool,
    /// Tauforged shard values (+15% Strength) instead of plain (+10%).
    #[serde(default = "yes")]
    pub tauforged: bool,
    /// Add Warframe arcanes (only ones whose stats the engine reads).
    #[serde(default = "yes")]
    pub arcanes: bool,
    /// Mods, arcanes and abilities never to add (names).
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Mod capacity before the aura (60: rank 30 with an Orokin Reactor).
    #[serde(default = "d60")]
    pub capacity: i32,
    /// Most Forma; `None`: as many as needed.
    #[serde(default)]
    pub max_forma: Option<u32>,
    /// Most candidate builds simulated (each at every level).
    #[serde(default = "d500")]
    pub budget: usize,
    /// Runs per simulation while searching (the final ranking uses the
    /// request's `runs`).
    #[serde(default = "d20")]
    pub runs: u32,
    /// Helminth choices tried again with the final mods.
    #[serde(default = "d5")]
    pub rerank: usize,
}

impl Default for FrameSearch {
    fn default() -> Self {
        serde_json::from_str("{}").expect("all fields have defaults")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelminthSearch {
    #[serde(default = "yes")]
    pub enabled: bool,
    /// The frame's own abilities never to replace.
    #[serde(default)]
    pub keep: Vec<String>,
}

impl Default for HelminthSearch {
    fn default() -> Self {
        HelminthSearch { enabled: true, keep: Vec::new() }
    }
}

// ------------------------------------------------------------ levels

/// One level of a candidate's score.
#[derive(Debug, Clone, Serialize)]
pub struct LevelResult {
    pub level: f64,
    /// The objective's median at this level.
    pub value: f64,
    pub range: (f64, f64),
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survival_chance: Option<f64>,
}

/// A build's score across levels: survival shortfall first, then `key`
/// (lower is better for both).
#[derive(Debug, Clone, Serialize)]
pub struct LevelScore {
    pub levels: Vec<LevelResult>,
    /// Sum over levels of how far survival falls short of the gate.
    pub shortfall: f64,
    /// Geometric mean of the objective across levels (the objective's
    /// value: seconds, or damage per second).
    pub value: f64,
    #[serde(skip)]
    pub key: f64,
    /// Survival differences smaller than this are noise: two deaths' worth
    /// over the runs, at least `SURVIVAL_STEP`.
    #[serde(skip)]
    pub step: f64,
    /// Lowest survival over the levels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survival_chance: Option<f64>,
}

/// Survival steps finer than this are noise between candidates.
const SURVIVAL_STEP: f64 = 0.02;

impl LevelScore {
    /// Whether `self` is clearly better than `other`: more survival, or as
    /// much and a real gain in the objective (not noise).
    pub fn beats(&self, other: &LevelScore) -> bool {
        let step = self.step.max(other.step).max(SURVIVAL_STEP);
        if self.shortfall < other.shortfall - step {
            return true;
        }
        if self.shortfall > other.shortfall + step {
            return false;
        }
        self.key < other.key - other.key.abs() * 0.002
    }

    pub fn rank_cmp(&self, other: &LevelScore) -> std::cmp::Ordering {
        let step = |s: f64| (s / SURVIVAL_STEP).round() as i64;
        step(self.shortfall).cmp(&step(other.shortfall)).then(self.key.total_cmp(&other.key))
    }
}

/// The scenario at each level (the scenario's own level when none are given).
pub fn level_scenarios(sc: &Scenario, levels: &[f64]) -> Vec<Scenario> {
    if levels.is_empty() {
        return vec![sc.clone()];
    }
    levels.iter().map(|&l| Scenario { level: l, ..sc.clone() }).collect()
}

/// Combines one report per level (`opt.levels`).
pub fn level_score(obj: Objective, reps: &[(&Scenario, &SimReport)], min_survival: f64) -> LevelScore {
    let mut levels = Vec::new();
    let (mut shortfall, mut logs, mut lowest) = (0.0, 0.0, None::<f64>);
    let runs = reps.iter().map(|(_, r)| r.runs).min().unwrap_or(0).max(1);
    for (sc, rep) in reps {
        let m = measure(obj, rep, sc);
        let surv = rep.survival.as_ref().map(|s| s.survival_chance);
        if let Some(s) = surv {
            shortfall += (min_survival - s).max(0.0);
            lowest = Some(lowest.map_or(s, |l| l.min(s)));
        }
        // Lower-is-better keys are seconds, with the unfinished penalty for
        // runs that did not clear. Deaths already count in the shortfall:
        // when every run the player survived cleared, the clear time of
        // those runs is the key (with a survival gate only).
        let s = surv.unwrap_or(1.0);
        let key = match rep.clear_time {
            Some(ct) if obj == Objective::ClearTime && min_survival > 0.0 && rep.cleared_share >= s - 1e-9 => ct.median,
            _ => m.key,
        };
        logs += if obj.lower_is_better() { key.max(1e-9).ln() } else { m.median.max(1e-9).ln() };
        levels.push(LevelResult { level: sc.level, value: m.median, range: (m.p10, m.p90), survival_chance: surv });
    }
    let g = (logs / reps.len().max(1) as f64).exp();
    let value = if obj.lower_is_better() {
        let medians = levels.iter().map(|l| l.value.max(1e-9).ln()).sum::<f64>();
        (medians / levels.len().max(1) as f64).exp()
    } else {
        g
    };
    LevelScore {
        levels,
        shortfall,
        value,
        key: if obj.lower_is_better() { g } else { -g },
        step: (2.0 / runs as f64).max(SURVIVAL_STEP),
        survival_chance: lowest,
    }
}

/// Simulates `r` at every level and scores it.
pub fn score_levels(
    r: &Resolved,
    b: &Build,
    units: &[Foe],
    scs: &[Scenario],
    opts: &SimOptions,
    obj: Objective,
    min_survival: f64,
) -> Result<LevelScore, String> {
    let reps: Vec<SimReport> =
        scs.par_iter().map(|sc| simulate_resolved(r, b, units, sc, opts)).collect::<Result<_, String>>()?;
    let pairs: Vec<(&Scenario, &SimReport)> = scs.iter().zip(reps.iter()).collect();
    Ok(level_score(obj, &pairs, min_survival))
}

// ------------------------------------------------------------ capacity

/// A mod's drain at max rank (`capacity.polarity`).
fn cost_of(m: &Mod) -> Cost {
    Cost::new(m.base_drain.value + m.ranks.len().saturating_sub(1) as i32, &m.polarity.value)
}

/// What an aura adds to capacity in a slot (`capacity.aura`, Aura@2830230):
/// twice its drain when the polarity matches, its drain in a slot without
/// one, 80% rounded down in a slot of another polarity.
pub fn aura_bonus(aura: &Mod, slot: Option<&Polarity>) -> i32 {
    let v = (-aura.base_drain.value).max(0) + aura.ranks.len().saturating_sub(1) as i32;
    match slot {
        None | Some(Polarity::Universal) => v,
        Some(p) if *p == aura.polarity.value => 2 * v,
        Some(_) => v * 4 / 5,
    }
}

/// How a Warframe's mods fit: the regular and Exilus slots, and the aura.
#[derive(Debug, Clone, Serialize)]
pub struct FrameFit {
    #[serde(flatten)]
    pub fit: Fit,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aura: Option<String>,
    pub aura_capacity: i32,
    /// The aura slot was polarized with a Forma (counted in `forma`).
    pub aura_forma: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exilus: Option<String>,
}

struct ModInfo {
    cost: Cost,
    aura: bool,
    exilus: bool,
    m: Mod,
}

/// Mod data by lower-case name: for names shared by several records, the
/// one with the most ranks (the one a player equips).
fn mod_infos(catalog: &dyn OptCatalog) -> BTreeMap<String, ModInfo> {
    let mut out: BTreeMap<String, ModInfo> = BTreeMap::new();
    for t in ["WARFRAME", "AURA"] {
        for m in catalog.mods_of_type(t) {
            if m.is_flawed || m.id.as_str().contains("/Randomized/") {
                continue;
            }
            let k = m.name.to_ascii_lowercase();
            let better = out.get(&k).is_none_or(|o| {
                (m.ranks.len(), m.base_drain.value.abs()) > (o.m.ranks.len(), o.m.base_drain.value.abs())
            });
            if better {
                let info = ModInfo { cost: cost_of(&m), aura: t == "AURA", exilus: m.is_exilus, m };
                out.insert(k, info);
            }
        }
    }
    out
}

fn mod_name(m: &BuildMod) -> String {
    match m {
        BuildMod::Named { name, .. } => name.clone(),
        BuildMod::Custom { custom } => custom.name.clone(),
    }
}

/// How the frame's mods fit, if they do. Custom mods count as free.
fn fit_frame(
    mods: &[BuildMod],
    infos: &BTreeMap<String, ModInfo>,
    wf: &wf_core::Warframe,
    search: &FrameSearch,
) -> Option<FrameFit> {
    let known: Vec<(&String, &ModInfo)> = mods
        .iter()
        .filter_map(|m| {
            let n = mod_name(m);
            infos.get_key_value(&n.to_ascii_lowercase())
        })
        .collect();
    let auras: Vec<&ModInfo> = known.iter().filter(|(_, i)| i.aura).map(|(_, i)| *i).collect();
    if auras.len() > 1 {
        return None;
    }
    let aura = auras.first().copied();
    let rest: Vec<&ModInfo> = known.iter().filter(|(_, i)| !i.aura).map(|(_, i)| *i).collect();
    // Aura slot as it is, or polarized to match the aura.
    let aura_pol = wf.aura_polarity.as_ref().map(|p| &p.value);
    let mut aura_opts = vec![(aura.map_or(0, |a| aura_bonus(&a.m, aura_pol)), false)];
    if let Some(a) = aura {
        if aura_pol != Some(&a.m.polarity.value) && a.m.polarity.value != Polarity::Universal {
            aura_opts.push((aura_bonus(&a.m, Some(&a.m.polarity.value)), true));
        }
    }
    // Which mod (if any) takes the Exilus slot.
    let mut ex_opts: Vec<Option<usize>> = vec![None];
    ex_opts.extend(rest.iter().enumerate().filter(|(_, i)| i.exilus).map(|(k, _)| Some(k)));
    let mut best: Option<FrameFit> = None;
    for &(bonus, aura_forma) in &aura_opts {
        let left = search.max_forma.map(|m| m.saturating_sub(u32::from(aura_forma)));
        if aura_forma && search.max_forma == Some(0) {
            continue;
        }
        for ex in &ex_opts {
            let regular: Vec<Cost> =
                rest.iter().enumerate().filter(|(k, _)| Some(*k) != *ex).map(|(_, i)| i.cost).collect();
            if regular.len() > 8 {
                continue;
            }
            let exilus = ex.map(|k| rest[k].cost);
            let Some(fit) = capacity::fit(
                &regular,
                exilus,
                &wf.polarities.value,
                wf.exilus_polarity.as_ref().map(|p| p.value.clone()),
                8,
                search.capacity + bonus,
                left,
            ) else {
                continue;
            };
            let forma = fit.forma + u32::from(aura_forma);
            let cand = FrameFit {
                fit: Fit { forma, ..fit },
                aura: aura.map(|a| a.m.name.clone()),
                aura_capacity: bonus,
                aura_forma,
                exilus: ex.map(|k| rest[k].m.name.clone()),
            };
            let better = best.as_ref().is_none_or(|b| {
                (cand.fit.forma, cand.fit.drain - bonus) < (b.fit.forma, b.fit.drain - b.aura_capacity)
            });
            if better {
                best = Some(cand);
            }
        }
    }
    best
}

// ------------------------------------------------------------ candidates

/// "Primed Flow", "Umbral Intensify" and "Archon Vitality" share a slot
/// family with the plain mod.
fn family(name: &str) -> String {
    let n = name.to_ascii_lowercase();
    for p in ["primed ", "umbral ", "archon "] {
        if let Some(rest) = n.strip_prefix(p) {
            return rest.to_string();
        }
    }
    n
}

/// Whether `m` can go next to `have` (same family, the export's
/// incompatibility list, or its conflict group).
fn compatible(m: &Mod, have: &[&Mod]) -> bool {
    have.iter().all(|h| {
        family(&h.name) != family(&m.name)
            && !m.incompatible.contains(&h.id)
            && !h.incompatible.contains(&m.id)
            && (m.conflict_group.is_none() || m.conflict_group != h.conflict_group)
    })
}

/// The frame's stats as compared for "the engine reads it": everything but
/// the list of sources.
fn stats_key(fb: &FrameBuild, catalog: &dyn OptCatalog) -> Option<(serde_json::Value, usize, usize)> {
    let mut rules = RulesUsed::default();
    let rf = resolve_frame(catalog, fb, &mut rules).ok()?;
    let mut v = serde_json::to_value(&rf.stats).ok()?;
    if let Some(o) = v.as_object_mut() {
        o.remove("sources");
    }
    Some((v, rf.weapon_lines.len(), rules.ids().count()))
}

/// Tauforged and plain Archon Shard lines the engine reads (Archon
/// Shard@2825218).
fn shard_lines(tau: bool) -> Vec<String> {
    let v = |plain: f64, t: f64| if tau { t } else { plain };
    vec![
        format!("+{}% Ability Strength", v(10.0, 15.0)),
        format!("+{}% Ability Duration", v(10.0, 15.0)),
        format!("+{}% Casting Speed", v(25.0, 37.5)),
        format!("+{} Max Health", v(150.0, 225.0)),
        format!("+{} Shield Capacity", v(150.0, 225.0)),
        format!("+{} Energy Max", v(50.0, 75.0)),
        format!("+{} Armor", v(150.0, 225.0)),
        format!("+{} Health Regen/s", v(5.0, 7.5)),
    ]
}

#[derive(Clone, Debug, PartialEq)]
enum Cand {
    Mod(String),
    Arcane(String),
    Shard(String),
}

impl Cand {
    fn apply(&self, fb: &mut FrameBuild) {
        match self {
            Cand::Mod(n) => fb.mods.push(BuildMod::Named { name: n.clone(), rank: None }),
            Cand::Arcane(n) => fb.arcanes.push(BuildMod::Named { name: n.clone(), rank: None }),
            Cand::Shard(l) => fb.shards.push(l.clone()),
        }
    }
    fn label(&self) -> String {
        match self {
            Cand::Mod(n) => n.clone(),
            Cand::Arcane(n) => format!("{n} (arcane)"),
            Cand::Shard(l) => format!("shard {l}"),
        }
    }
}

/// A Helminth choice: (replaced ability, subsumed ability).
type Swap = Option<(String, String)>;

/// The frame with `swap` in place of its Helminth choice, its casts rebuilt
/// from `casts0` (the frame's casts before any Helminth choice): the
/// subsumed ability takes the replaced one's place in the cast order, or is
/// added last.
fn with_swap(fb: &FrameBuild, swap: &Swap, casts0: &[CastPlan], catalog: &dyn OptCatalog) -> FrameBuild {
    let mut f = fb.clone();
    f.casts = casts0.to_vec();
    f.helminth = None;
    let Some((replaces, ability)) = swap else { return f };
    f.helminth = Some(HelminthSwap { replaces: replaces.clone(), ability: ability.clone() });
    let channelled = catalog.ability(ability).is_some_and(|a| a.channelled);
    let mode = if channelled { CastMode::Channel } else { CastMode::KeepUp };
    let plan = CastPlan { ability: ability.clone(), mode, variant: None };
    match f.casts.iter().position(|c| c.ability.eq_ignore_ascii_case(replaces)) {
        Some(i) => f.casts[i] = plan,
        None => f.casts.push(plan),
    }
    // A cast with nothing lasting can't be kept up: cast it once.
    let mut rules = RulesUsed::default();
    if let Err(e) = resolve_frame(catalog, &f, &mut rules) {
        if e.contains("no lasting effect") {
            if let Some(c) = f.casts.iter_mut().find(|c| c.ability.eq_ignore_ascii_case(ability)) {
                c.mode = CastMode::Once;
            }
        }
    }
    f
}

/// The result of the Warframe search.
#[derive(Debug, Clone, Serialize)]
pub struct FrameSearchResult {
    pub frame: FrameBuild,
    /// Helminth choice, mods, arcanes and shards added, in the order chosen.
    pub added: Vec<String>,
    /// The Helminth choices, best first: the best few as tried again with
    /// the final mods, then the rest as tried with the frame's given mods.
    pub helminth_ranking: Vec<HelminthChoice>,
    pub simulations: usize,
    /// Candidates considered: mods, arcanes, shard lines, Helminth choices.
    pub candidates: BTreeMap<String, usize>,
    pub stopped: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<FrameFit>,
    /// The final build's score at each level (search runs).
    pub score: LevelScore,
    /// Subsumable abilities left out because they have no script.
    pub not_compared: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HelminthChoice {
    /// "Helminth: Roar for Wormhole", or "no Helminth ability".
    pub choice: String,
    /// Geometric mean of the objective across levels.
    pub value: f64,
    /// Lowest survival over the levels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survival_chance: Option<f64>,
    /// Scored with the final mods (else with the frame's given mods).
    pub final_mods: bool,
}

fn choice(s: &Swap, sc: &LevelScore, final_mods: bool) -> HelminthChoice {
    HelminthChoice { choice: swap_label(s), value: sc.value, survival_chance: sc.survival_chance, final_mods }
}

/// Candidates carried from one step to the next (`pet::SHORTLIST`).
const SHORTLIST: usize = 12;
/// When no single addition helps, pairs of this many best are tried.
const PAIR_POOL: usize = 8;

pub struct Ctx<'a> {
    pub catalog: &'a dyn OptCatalog,
    pub units: &'a [Foe],
    pub scenarios: &'a [Scenario],
    pub opts: &'a SimOptions,
    pub obj: Objective,
    pub min_survival: f64,
}

#[allow(clippy::too_many_lines)]
pub fn search_frame(ctx: &Ctx, base: &Build, search: &FrameSearch) -> Result<FrameSearchResult, String> {
    let catalog = ctx.catalog;
    let fb0 = base.frame.clone().ok_or("frame_search needs a Warframe in the build (its casts say what is cast)")?;
    if fb0.casts.is_empty() {
        return Err("frame_search needs the Warframe's casts: the abilities the player casts, in order".into());
    }
    let wf =
        catalog.warframes(&fb0.warframe).into_iter().next().ok_or(format!("no Warframe named {:?}", fb0.warframe))?;
    let opts = SimOptions { runs: search.runs.max(1), ..ctx.opts.clone() };
    let excluded = |n: &str| search.exclude.iter().any(|e| e.eq_ignore_ascii_case(n));
    let infos = mod_infos(catalog);

    // Builds are resolved on this thread (the catalog stays here); their
    // levels simulate in parallel.
    let used = std::cell::Cell::new(0usize);
    let (units, scenarios, obj, min_survival) = (ctx.units, ctx.scenarios, ctx.obj, ctx.min_survival);
    let eval = |fbs: Vec<FrameBuild>| -> Vec<Option<LevelScore>> {
        used.set(used.get() + fbs.len());
        let jobs: Vec<Option<(Build, Resolved)>> = fbs
            .into_iter()
            .map(|f| {
                let b = Build { frame: Some(f), ..base.clone() };
                resolve(catalog, &b).ok().map(|r| (b, r))
            })
            .collect();
        jobs.par_iter()
            .map(|j| {
                let (b, r) = j.as_ref()?;
                score_levels(r, b, units, scenarios, &opts, obj, min_survival).ok()
            })
            .collect()
    };
    let mut fb = fb0.clone();
    let mut best =
        eval(vec![fb.clone()]).pop().flatten().ok_or("the Warframe build as given could not be simulated")?;
    let mut added = Vec::new();
    let mut candidates = BTreeMap::new();

    // 1. Helminth.
    let mut not_compared = Vec::new();
    let mut swaps: Vec<Swap> = Vec::new();
    if search.helminth.enabled && fb0.helminth.is_none() {
        let own: Vec<String> = wf.abilities.iter().map(|a| a.name.clone()).collect();
        let cast = |n: &str| fb0.casts.iter().any(|c| c.ability.eq_ignore_ascii_case(n));
        let keep = |n: &str| search.helminth.keep.iter().any(|k| k.eq_ignore_ascii_case(n));
        let mut slots: Vec<String> = Vec::new();
        for (i, n) in own.iter().enumerate() {
            if keep(n) {
                continue;
            }
            // Uncast slots other than the 4th are alike in the fight: one stands for all.
            let alike =
                !cast(n) && i != 3 && slots.iter().any(|s| !cast(s) && own.iter().position(|o| o == s) != Some(3));
            if !alike {
                slots.push(n.clone());
            }
        }
        let scripted = catalog.helminth_abilities();
        not_compared = catalog
            .subsumable_abilities()
            .into_iter()
            .filter(|a| !scripted.iter().any(|s| s.eq_ignore_ascii_case(a)))
            .collect();
        for a in scripted.iter().filter(|a| !own.iter().any(|o| o.eq_ignore_ascii_case(a)) && !excluded(a)) {
            for s in &slots {
                swaps.push(Some((s.clone(), a.clone())));
            }
        }
    }
    candidates.insert("helminth".to_string(), swaps.len());
    let mut helminth_ranking: Vec<(Swap, LevelScore)> = Vec::new();
    if !swaps.is_empty() {
        let fbs: Vec<FrameBuild> = swaps.iter().map(|s| with_swap(&fb, s, &fb0.casts, catalog)).collect();
        let scores = eval(fbs);
        helminth_ranking = swaps.iter().cloned().zip(scores).filter_map(|(s, sc)| sc.map(|sc| (s, sc))).collect();
        helminth_ranking.sort_by(|a, b| a.1.rank_cmp(&b.1));
        if let Some((s, sc)) = helminth_ranking.first() {
            if sc.beats(&best) {
                fb = with_swap(&fb, s, &fb0.casts, catalog);
                best = sc.clone();
                added.push(swap_label(s));
            }
        }
    }

    // 2. Mods, arcanes, shards.
    let base_key = stats_key(&FrameBuild { mods: vec![], arcanes: vec![], shards: vec![], ..fb.clone() }, catalog);
    let reads = |c: &Cand| -> bool {
        let mut f = FrameBuild { mods: vec![], arcanes: vec![], shards: vec![], ..fb.clone() };
        c.apply(&mut f);
        match (&base_key, stats_key(&f, catalog)) {
            (Some(a), Some(b)) => a.0 != b.0 || b.1 > a.1 || b.2 > a.2,
            _ => false,
        }
    };
    let mut pool: Vec<Cand> = Vec::new();
    if search.mods {
        let mut seen = BTreeSet::new();
        for i in infos.values() {
            let m = &i.m;
            if m.is_augment || excluded(&m.name) || !seen.insert(family(&m.name)) {
                continue;
            }
            let c = Cand::Mod(m.name.clone());
            if reads(&c) {
                pool.push(c);
            }
        }
    }
    let n_mods = pool.len();
    candidates.insert("mods".to_string(), n_mods);
    if search.arcanes {
        let mut seen = BTreeSet::new();
        for m in catalog.mods_of_type("ARCANE") {
            if !m.arcane.as_deref().is_some_and(|a| a.eq_ignore_ascii_case("warframe")) || excluded(&m.name) {
                continue;
            }
            if seen.insert(m.name.to_ascii_lowercase()) {
                let c = Cand::Arcane(m.name.clone());
                if reads(&c) {
                    pool.push(c);
                }
            }
        }
    }
    candidates.insert("arcanes".to_string(), pool.len() - n_mods);
    let shards: Vec<Cand> = if search.shards {
        shard_lines(search.tauforged).into_iter().map(Cand::Shard).filter(|c| reads(c)).collect()
    } else {
        Vec::new()
    };
    candidates.insert("shards".to_string(), shards.len());

    // The aura slot first: an aura adds capacity for every later mod, which
    // one step at a time can't see, so the best-scoring aura goes in.
    let has_aura = fb.mods.iter().any(|m| infos.get(&mod_name(m).to_ascii_lowercase()).is_some_and(|i| i.aura));
    let auras: Vec<Cand> = pool
        .iter()
        .filter(|c| matches!(c, Cand::Mod(n) if infos[&n.to_ascii_lowercase()].aura))
        .filter(|c| {
            let mut f = fb.clone();
            c.apply(&mut f);
            fit_frame(&f.mods, &infos, &wf, search).is_some()
        })
        .cloned()
        .collect();
    if !has_aura && !auras.is_empty() && used.get() + auras.len() <= search.budget {
        let fbs: Vec<FrameBuild> = auras
            .iter()
            .map(|c| {
                let mut f = fb.clone();
                c.apply(&mut f);
                f
            })
            .collect();
        let scores = eval(fbs);
        let mut scored: Vec<(Cand, LevelScore)> =
            auras.into_iter().zip(scores).filter_map(|(c, s)| s.map(|s| (c, s))).collect();
        scored.sort_by(|a, b| a.1.rank_cmp(&b.1));
        // Among auras within noise of the best, the one adding most capacity.
        let top = scored.first().map(|s| s.1.clone());
        let capacity_of = |c: &Cand| {
            let mut f = fb.clone();
            c.apply(&mut f);
            fit_frame(&f.mods, &infos, &wf, search).map_or(0, |x| x.aura_capacity)
        };
        let pick = scored
            .into_iter()
            .filter(|s| top.as_ref().is_some_and(|t| !t.beats(&s.1)))
            .max_by_key(|s| capacity_of(&s.0));
        if let Some((c, sc)) = pick {
            c.apply(&mut fb);
            best = sc;
            added.push(format!("{} (aura: adds capacity)", c.label()));
        }
    }

    let mut shortlist: Option<Vec<Cand>> = None;
    // The best mods of the first full step, for the swap pass.
    let mut runners: Vec<Cand> = Vec::new();
    let mut chosen: Vec<Cand> = Vec::new();
    let stopped = loop {
        let have: Vec<&Mod> =
            fb.mods.iter().filter_map(|m| infos.get(&mod_name(m).to_ascii_lowercase()).map(|i| &i.m)).collect();
        let have_arc: BTreeSet<String> = fb.arcanes.iter().map(|a| mod_name(a).to_ascii_lowercase()).collect();
        let mut cands: Vec<Cand> = pool
            .iter()
            .filter(|c| match c {
                Cand::Mod(n) => {
                    let i = &infos[&n.to_ascii_lowercase()];
                    fb.mods.len() < 10 && compatible(&i.m, &have) && {
                        let mut ms = fb.mods.clone();
                        ms.push(BuildMod::Named { name: n.clone(), rank: None });
                        fit_frame(&ms, &infos, &wf, search).is_some()
                    }
                }
                Cand::Arcane(n) => fb.arcanes.len() < 2 && !have_arc.contains(&n.to_ascii_lowercase()),
                Cand::Shard(_) => false,
            })
            .filter(|c| shortlist.as_ref().is_none_or(|k| k.contains(c)))
            .cloned()
            .collect();
        if fb.shards.len() < 5 {
            cands.extend(shards.iter().cloned());
        }
        if cands.is_empty() {
            break "slots or capacity full, or no candidates left".to_string();
        }
        let left = search.budget.saturating_sub(used.get());
        if left == 0 {
            break format!("budget of {} simulations spent", search.budget);
        }
        let cut = cands.len() > left;
        cands.truncate(left);
        let fbs: Vec<FrameBuild> = cands
            .iter()
            .map(|c| {
                let mut f = fb.clone();
                c.apply(&mut f);
                f
            })
            .collect();
        let scores = eval(fbs);
        let mut scored: Vec<(Cand, LevelScore)> =
            cands.into_iter().zip(scores).filter_map(|(c, s)| s.map(|s| (c, s))).collect();
        scored.sort_by(|a, b| a.1.rank_cmp(&b.1));
        if shortlist.is_none() {
            runners = scored
                .iter()
                .filter(|s| matches!(s.0, Cand::Mod(_)))
                .take(2 * SHORTLIST)
                .map(|s| s.0.clone())
                .collect();
        }
        shortlist = Some(scored.iter().skip(1).take(SHORTLIST).map(|s| s.0.clone()).collect());
        for (c, _) in scored.iter().skip(1).take(SHORTLIST) {
            if matches!(c, Cand::Mod(_)) && !runners.contains(c) {
                runners.push(c.clone());
            }
        }
        let top: Vec<Cand> = scored.iter().take(PAIR_POOL).map(|s| s.0.clone()).collect();
        let Some((c, sc)) = scored.into_iter().next() else {
            break "no candidate could be simulated".to_string();
        };
        if sc.beats(&best) {
            c.apply(&mut fb);
            best = sc;
            added.push(c.label());
            chosen.push(c);
            continue;
        }
        if cut {
            break format!("budget of {} simulations spent", search.budget);
        }
        // No single addition helps: pairs of the best few may (Blind Rage
        // only pays with Flow to fund it).
        let mut pairs: Vec<(Cand, Cand, FrameBuild)> = Vec::new();
        for (i, a) in top.iter().enumerate() {
            for b in &top[i + 1..] {
                if matches!((a, b), (Cand::Mod(x), Cand::Mod(y)) if family(x) == family(y)) {
                    continue;
                }
                let mut f = fb.clone();
                a.apply(&mut f);
                b.apply(&mut f);
                let mods_ok = {
                    let ms: Vec<&Mod> = f
                        .mods
                        .iter()
                        .filter_map(|m| infos.get(&mod_name(m).to_ascii_lowercase()).map(|i| &i.m))
                        .collect();
                    ms.iter().enumerate().all(|(k, m)| compatible(m, &ms[..k]))
                };
                if f.mods.len() <= 10
                    && f.arcanes.len() <= 2
                    && f.shards.len() <= 5
                    && mods_ok
                    && fit_frame(&f.mods, &infos, &wf, search).is_some()
                {
                    pairs.push((a.clone(), b.clone(), f));
                }
            }
        }
        if pairs.is_empty() || used.get() + pairs.len() > search.budget {
            break "nothing left improves the loadout by more than noise (free slots stay empty)".to_string();
        }
        let scores = eval(pairs.iter().map(|p| p.2.clone()).collect());
        let best_pair =
            pairs.into_iter().zip(scores).filter_map(|(p, s)| s.map(|s| (p, s))).min_by(|a, b| a.1.rank_cmp(&b.1));
        match best_pair {
            Some(((a, b, f), sc)) if sc.beats(&best) => {
                fb = f;
                best = sc;
                added.push(format!("{} + {} (as a pair)", a.label(), b.label()));
                chosen.push(a);
                chosen.push(b);
                shortlist = None;
            }
            _ => {
                break "nothing left improves the loadout by more than noise, alone or in pairs (free slots stay empty)"
                    .to_string()
            }
        }
    };

    // Swap pass: each mod the search added, replaced by each runner-up that
    // fits in its place; a swap stays when it beats the build.
    for old in chosen.iter().filter(|c| matches!(c, Cand::Mod(_))) {
        let Cand::Mod(old_name) = old else { continue };
        let Some(pos) = fb.mods.iter().position(|m| mod_name(m).eq_ignore_ascii_case(old_name)) else { continue };
        let mut rest = fb.mods.clone();
        rest.remove(pos);
        let have: Vec<&Mod> =
            rest.iter().filter_map(|m| infos.get(&mod_name(m).to_ascii_lowercase()).map(|i| &i.m)).collect();
        let swaps: Vec<FrameBuild> = runners
            .iter()
            .filter_map(|c| {
                let Cand::Mod(n) = c else { return None };
                let i = infos.get(&n.to_ascii_lowercase())?;
                if n.eq_ignore_ascii_case(old_name) || !compatible(&i.m, &have) {
                    return None;
                }
                let mut f = fb.clone();
                f.mods[pos] = BuildMod::Named { name: n.clone(), rank: None };
                fit_frame(&f.mods, &infos, &wf, search).map(|_| f)
            })
            .collect();
        if swaps.is_empty() || used.get() + swaps.len() > search.budget {
            continue;
        }
        let scores = eval(swaps.clone());
        let best_swap =
            swaps.into_iter().zip(scores).filter_map(|(f, s)| s.map(|s| (f, s))).min_by(|a, b| a.1.rank_cmp(&b.1));
        if let Some((f, sc)) = best_swap {
            if sc.beats(&best) {
                added.push(format!("swap {} for {}", mod_name(&f.mods[pos]), old_name));
                fb = f;
                best = sc;
            }
        }
    }

    // 3. The best Helminth choices again, with the final mods.
    let mut ranking: Vec<HelminthChoice> = Vec::new();
    if helminth_ranking.len() > 1 && search.rerank > 0 {
        let mut tops: Vec<Swap> = helminth_ranking.iter().take(search.rerank).map(|(s, _)| s.clone()).collect();
        tops.push(None);
        let current = fb.helminth.as_ref().map(|h| (h.replaces.clone(), h.ability.clone()));
        tops.retain(|s| *s != current);
        let fbs: Vec<FrameBuild> = tops.iter().map(|s| with_swap(&fb, s, &fb0.casts, catalog)).collect();
        let scores = eval(fbs);
        let mut alt: Vec<(Swap, LevelScore)> =
            tops.into_iter().zip(scores).filter_map(|(s, sc)| sc.map(|sc| (s, sc))).collect();
        alt.push((current.clone(), best.clone()));
        alt.sort_by(|a, b| a.1.rank_cmp(&b.1));
        ranking = alt.iter().map(|(s, sc)| choice(s, sc, true)).collect();
        if let Some((s, sc)) = alt.into_iter().next().filter(|(s, _)| *s != current) {
            if sc.beats(&best) {
                fb = with_swap(&fb, &s, &fb0.casts, catalog);
                best = sc;
                added.push(format!("{} (with the final mods)", swap_label(&s)));
            }
        }
    }

    let fit = fit_frame(&fb.mods, &infos, &wf, search);
    Ok(FrameSearchResult {
        frame: fb,
        added,
        helminth_ranking: {
            let seen: Vec<String> = ranking.iter().map(|c| c.choice.clone()).collect();
            ranking
                .into_iter()
                .chain(
                    helminth_ranking.iter().map(|(s, sc)| choice(s, sc, false)).filter(|c| !seen.contains(&c.choice)),
                )
                .collect()
        },
        simulations: used.get(),
        candidates,
        stopped,
        fit,
        score: best,
        not_compared,
    })
}

fn swap_label(s: &Swap) -> String {
    match s {
        Some((replaces, ability)) => format!("Helminth: {ability} for {replaces}"),
        None => "no Helminth ability".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Energy Siphon from the database (base drain -2, ranks 0-5).
    fn aura(pol: Polarity) -> Mod {
        let mut m: Mod = serde_json::from_str(include_str!("../tests/fixtures/energy_siphon.json")).unwrap();
        m.polarity.value = pol;
        m
    }

    /// capacity.aura (Aura@2830230): drain 2 at rank 5 is worth 7; 14 in a
    /// matching slot, 7 in a plain one, 5 (80% rounded down) otherwise.
    #[test]
    fn aura_capacity_follows_polarity() {
        let a = aura(Polarity::Naramon);
        assert_eq!(aura_bonus(&a, Some(&Polarity::Naramon)), 14);
        assert_eq!(aura_bonus(&a, None), 7);
        assert_eq!(aura_bonus(&a, Some(&Polarity::Madurai)), 5);
    }

    /// opt.levels: less survival ranks lower whatever the speed; with the
    /// same survival the geometric mean of clear times decides.
    #[test]
    fn levels_gate_on_survival_then_geomean() {
        let score = |short: f64, times: &[f64]| {
            let g = (times.iter().map(|t| t.ln()).sum::<f64>() / times.len() as f64).exp();
            LevelScore { levels: vec![], shortfall: short, value: g, key: g, step: 0.0, survival_chance: None }
        };
        let fast_dies = score(0.5, &[10.0, 20.0, 40.0]);
        let slow_lives = score(0.0, &[30.0, 60.0, 120.0]);
        assert!(slow_lives.beats(&fast_dies));
        assert!(!fast_dies.beats(&slow_lives));
        // 10, 20, 40 (geomean 20) beats 5, 20, 100 (geomean 21.5).
        assert!(score(0.0, &[10.0, 20.0, 40.0]).beats(&score(0.0, &[5.0, 20.0, 100.0])));
        assert_eq!(slow_lives.rank_cmp(&fast_dies), std::cmp::Ordering::Less);
    }

    struct Empty;
    impl wf_engine::Catalog for Empty {
        fn weapons(&self, _: &str) -> Vec<wf_core::Weapon> {
            vec![]
        }
        fn mods(&self, _: &str) -> Vec<Mod> {
            vec![]
        }
    }
    impl wf_sim::EnemyCatalog for Empty {
        fn enemies(&self, _: &str) -> Vec<wf_core::Enemy> {
            vec![]
        }
        fn enemy_weapon(&self, _: &str) -> Option<wf_core::Weapon> {
            None
        }
    }
    impl OptCatalog for Empty {
        fn mods_of_type(&self, _: &str) -> Vec<Mod> {
            vec![]
        }
    }

    fn plan(a: &str) -> CastPlan {
        CastPlan { ability: a.into(), mode: CastMode::KeepUp, variant: None }
    }

    /// A Helminth swap rebuilds the casts from the frame's own: moving
    /// Ensnare from Null Star's place to an uncast slot gives Null Star back.
    #[test]
    fn helminth_swaps_restore_the_casts() {
        let casts0 = vec![plan("Null Star"), plan("Molecular Prime")];
        let fb = FrameBuild { warframe: "Nova Prime".into(), casts: casts0.clone(), ..Default::default() };
        let first = with_swap(&fb, &Some(("Null Star".into(), "Ensnare".into())), &casts0, &Empty);
        let names = |f: &FrameBuild| f.casts.iter().map(|c| c.ability.clone()).collect::<Vec<_>>();
        assert_eq!(names(&first), ["Ensnare", "Molecular Prime"]);
        let second = with_swap(&first, &Some(("Antimatter Drop".into(), "Ensnare".into())), &casts0, &Empty);
        assert_eq!(names(&second), ["Null Star", "Molecular Prime", "Ensnare"]);
        assert_eq!(second.helminth.as_ref().map(|h| h.replaces.as_str()), Some("Antimatter Drop"));
        let none = with_swap(&second, &None, &casts0, &Empty);
        assert_eq!(names(&none), ["Null Star", "Molecular Prime"]);
        assert!(none.helminth.is_none());
    }

    #[test]
    fn families_join_primed_umbral_archon() {
        assert_eq!(family("Umbral Intensify"), "intensify");
        assert_eq!(family("Archon Vitality"), "vitality");
        assert_eq!(family("Primed Flow"), "flow");
        assert_eq!(family("Precision Intensify"), "precision intensify");
    }
}
