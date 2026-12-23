//! Joint loadout search: the weapon is optimized first (its mods), then the
//! Warframe (`frame_search`: Helminth ability, mods, arcanes, shards) and
//! companions may be searched on the best weapon build, then the best few
//! weapon builds are simulated together with each candidate Warframe setup
//! and companion, and the combinations are ranked. Each combination also
//! runs without its companion, so the companion's worth in that loadout is
//! measured rather than assumed. With `levels`, every simulation runs at
//! each level and builds rank by survival, then the geometric mean
//! (`opt.levels`).

use crate::frame_search::{level_scenarios, score_levels, search_frame, Ctx, FrameSearch, FrameSearchResult};
use crate::frame_search::{LevelResult, LevelScore};
use crate::pet::{search_companion, CompanionSearch, CompanionSearchResult};
use crate::{optimize, Objective, OptCatalog, OptimizeRequest, Progress};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use wf_engine::frame::FrameBuild;
use wf_engine::{resolve, Build, CompanionBuild};
use wf_sim::{lookup_units, simulate_resolved, SimOptions, Spread};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadoutRequest {
    /// The weapon search, as for `optimize`; its build's frame and
    /// companion are the first candidates.
    #[serde(flatten)]
    pub weapon: OptimizeRequest,
    /// Other Warframe setups to try (`null` in the list: no Warframe).
    #[serde(default)]
    pub frames: Vec<Option<FrameBuild>>,
    /// Other companions to try (`null` in the list: no companion).
    #[serde(default)]
    pub companions: Vec<Option<CompanionBuild>>,
    /// Weapon builds carried into the joint stage.
    #[serde(default = "d3")]
    pub beam: usize,
    /// Also search each companion's mods and weapon mods (on the best
    /// weapon build with the first Warframe setup); the searched companion
    /// joins the candidates next to the one given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion_search: Option<CompanionSearch>,
    /// Also search the first Warframe setup (on the best weapon build):
    /// its Helminth ability, mods, arcanes and Archon Shards. The searched
    /// setup joins the candidates first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_search: Option<FrameSearch>,
    /// Enemy levels to rank on: the scenario is fought at each. Survival
    /// below `min_survival` (default 0.95 with levels) at a level ranks a
    /// build lower, then the geometric mean across levels decides. Empty:
    /// the scenario's own level.
    #[serde(default)]
    pub levels: Vec<f64>,
}

fn d3() -> usize {
    3
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadoutResult {
    pub objective: Objective,
    pub combinations: Vec<RankedLoadout>,
    /// The weapon search's own result (its top builds, notes, stats).
    pub weapon_search: serde_json::Value,
    /// What the companion mod search found, per companion searched.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub companion_search: Vec<CompanionSearchResult>,
    /// What the Warframe search found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_search: Option<FrameSearchResult>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RankedLoadout {
    pub rank: usize,
    pub build: Build,
    pub value: f64,
    pub range: (f64, f64),
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survival_chance: Option<f64>,
    /// The companion's share of all damage dealt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub companion_share: Option<Spread>,
    /// The same loadout without its companion, and how much better (+) or
    /// worse (−) the companion makes it, in percent of the objective.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub without_companion: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub companion_gain_pct: Option<f64>,
    /// The objective and survival at each level (with `levels`; `value` is
    /// then their geometric mean).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<LevelResult>,
    pub assumed: Vec<&'static str>,
}

fn gain(obj: Objective, with: f64, without: f64) -> f64 {
    let r = if obj.lower_is_better() { without / with } else { with / without };
    (r - 1.0) * 100.0
}

pub fn optimize_loadout(
    catalog: &dyn OptCatalog,
    req: &LoadoutRequest,
    progress: &(dyn Fn(Progress) + Sync),
    cancel: &AtomicBool,
) -> Result<LoadoutResult, String> {
    let mut wreq = req.weapon.clone();
    wreq.return_top = wreq.return_top.max(req.beam.max(1));
    let weapon = optimize(catalog, &wreq, &|p| progress(Progress { fraction: p.fraction * 0.7, ..p }), cancel)?;
    let obj = weapon.objective;
    let realism = match &req.weapon.realism {
        Some(r) => r.resolve()?,
        None => Default::default(),
    };
    let sc = &req.weapon.scenario;
    let mut frames: Vec<Option<FrameBuild>> = vec![req.weapon.build.frame.clone()];
    frames.extend(req.frames.iter().filter(|f| !frames.contains(f)).cloned().collect::<Vec<_>>());
    let mut pets: Vec<Option<CompanionBuild>> = vec![req.weapon.build.companion.clone()];
    pets.extend(req.companions.iter().filter(|c| !pets.contains(c)).cloned().collect::<Vec<_>>());

    let opts = SimOptions { runs: req.weapon.runs.max(1), seed: req.weapon.seed, trace_seconds: 0.0, realism };
    let (units, _) = lookup_units(catalog, sc)?;
    let scs = level_scenarios(sc, &req.levels);
    let min_survival = req.weapon.min_survival.unwrap_or(if req.levels.is_empty() { 0.0 } else { 0.95 });
    let mut frame_found = None;
    if let (Some(fs), Some(best)) = (&req.frame_search, weapon.builds.first()) {
        progress(Progress { stage: "warframe", fraction: 0.7, partial: None });
        let base = Build { frame: frames[0].clone(), companion: pets[0].clone(), ..best.build.clone() };
        let ctx = Ctx { catalog, units: &units, scenarios: &scs, opts: &opts, obj, min_survival };
        let r = search_frame(&ctx, &base, fs)?;
        let found = Some(r.frame.clone());
        frames.retain(|f| *f != found);
        frames.insert(0, found);
        frame_found = Some(r);
    }
    let mut searched = Vec::new();
    if let (Some(cs), Some(best)) = (&req.companion_search, weapon.builds.first()) {
        for c in pets.clone().into_iter().flatten() {
            let base = Build { frame: frames[0].clone(), companion: Some(c), ..best.build.clone() };
            let r = search_companion(catalog, &base, cs, &req.weapon.exclude, &units, sc, &opts, obj)?;
            let found = Some(r.build.clone());
            if !pets.contains(&found) {
                pets.push(found);
            }
            searched.push(r);
        }
    }

    let mut combos = Vec::new();
    for rb in weapon.builds.iter().take(req.beam.max(1)) {
        for f in &frames {
            for c in &pets {
                let mut b = rb.build.clone();
                b.frame = f.clone();
                b.companion = c.clone();
                combos.push(b);
            }
        }
    }
    let n = combos.len();
    // Resolve here (the catalog stays on this thread), simulate in parallel.
    let mut jobs = Vec::new();
    for b in &combos {
        let with = resolve(catalog, b)?;
        let without = match &b.companion {
            Some(_) => {
                let nb = Build { companion: None, ..b.clone() };
                Some((resolve(catalog, &nb)?, nb))
            }
            None => None,
        };
        jobs.push((b, with, without));
    }
    let done = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<Result<(RankedLoadout, LevelScore), String>> = jobs
        .par_iter()
        .map(|(b, with, without)| {
            let score = score_levels(with, b, &units, &scs, &opts, obj, min_survival)?;
            // The first level's report for the companion's share and the assumptions.
            let r = simulate_resolved(with, b, &units, &scs[0], &opts)?;
            let without = match without {
                Some((rw, nb)) => Some(score_levels(rw, nb, &units, &scs, &opts, obj, min_survival)?.value),
                None => None,
            };
            let k = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            progress(Progress { stage: "loadouts", fraction: 0.7 + 0.3 * k as f64 / n as f64, partial: None });
            let geo = |f: &dyn Fn(&LevelResult) -> f64| {
                let ls = &score.levels;
                (ls.iter().map(|l| f(l).max(1e-9).ln()).sum::<f64>() / ls.len().max(1) as f64).exp()
            };
            let mut assumed: Vec<&'static str> = r.rules.assumed.iter().map(|a| a.id).collect();
            if !req.levels.is_empty() {
                assumed.push("opt.levels");
            }
            let rl = RankedLoadout {
                rank: 0,
                build: (*b).clone(),
                value: score.value,
                range: (geo(&|l| l.range.0), geo(&|l| l.range.1)),
                survival_chance: score.survival_chance,
                companion_share: r.companion.as_ref().map(|c| c.share),
                without_companion: without,
                companion_gain_pct: without.map(|w| gain(obj, score.value, w)),
                levels: if req.levels.is_empty() { Vec::new() } else { score.levels.clone() },
                assumed,
            };
            Ok((rl, score))
        })
        .collect();
    let mut ranked = results.into_iter().collect::<Result<Vec<_>, String>>()?;
    // Survival first (min_survival, at every level), then by the objective.
    ranked.sort_by(|a, b| a.1.rank_cmp(&b.1));
    let combinations: Vec<RankedLoadout> =
        ranked.into_iter().enumerate().map(|(i, (rl, _))| RankedLoadout { rank: i + 1, ..rl }).collect();
    let mut notes = vec![format!(
        "{} weapon build(s) × {} Warframe setup(s) × {} companion option(s), each simulated {} times (and again without its companion)",
        req.beam.max(1).min(weapon.builds.len()),
        frames.len(),
        pets.len(),
        opts.runs
    )];
    if !req.levels.is_empty() {
        notes.push(format!(
            "ranked across levels {:?}: falling short of {:.0}% survival at a level ranks lower, then the geometric mean of the objective decides; the weapon's own mod search ran at the scenario's level {}",
            req.levels,
            min_survival * 100.0,
            sc.level
        ));
    }
    if let Some(f) = &frame_found {
        notes.push(format!(
            "Warframe searched greedily by simulation ({} simulations, {}): only mods and arcanes that change the frame's stats, no augments, kept within capacity (60 + aura, Forma as needed unless frame_search.max_forma)",
            f.simulations, f.stopped
        ));
        if !f.not_compared.is_empty() {
            notes.push(format!("Helminth abilities without a script were not compared: {}", f.not_compared.join(", ")));
        }
    }
    if req.companion_search.is_some() {
        notes.push(
            "companion mods searched greedily by simulation (only mods the fight acts on, kept within capacity: 60 at rank 30 with a Reactor or Catalyst, Forma as needed unless companion_search.max_forma); a companion mod moves the objective by about as much as the noise of companion_search.runs runs, so raise them for a firmer pick; Warframe mods are tried as given"
                .into(),
        );
    } else {
        notes.push("companion mods are not searched (companion_search turns it on)".into());
    }
    if req.frame_search.is_none() {
        notes.push("Warframe mods are tried as given (frame_search searches them)".into());
    }
    Ok(LoadoutResult {
        objective: obj,
        combinations,
        weapon_search: serde_json::to_value(&weapon).unwrap_or_default(),
        companion_search: searched,
        frame_search: frame_found,
        notes,
    })
}
