//! Joint loadout search: the weapon is optimized first (its mods), then the
//! best few weapon builds are simulated together with each candidate
//! Warframe setup and companion, and the combinations are ranked. Each
//! combination also runs without its companion, so the companion's worth
//! in that loadout is measured rather than assumed.

use crate::pet::{search_companion, CompanionSearch, CompanionSearchResult};
use crate::{measure, optimize, Measure, Objective, OptCatalog, OptimizeRequest, Progress};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use wf_engine::frame::FrameBuild;
use wf_engine::{resolve, Build, CompanionBuild, Resolved};
use wf_sim::{lookup_units, simulate_resolved, SimOptions, SimReport, Spread};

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
    let sim = |r: &Resolved, b: &Build| -> Result<(SimReport, Measure), String> {
        let rep = simulate_resolved(r, b, &units, sc, &opts)?;
        let m = measure(obj, &rep, sc);
        Ok((rep, m))
    };
    let results: Vec<Result<(RankedLoadout, f64), String>> = jobs
        .par_iter()
        .map(|(b, with, without)| {
            let (r, m) = sim(with, b)?;
            let without = match without {
                Some((rw, nb)) => Some(sim(rw, nb)?.1),
                None => None,
            };
            let k = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            progress(Progress { stage: "loadouts", fraction: 0.7 + 0.3 * k as f64 / n as f64, partial: None });
            let rl = RankedLoadout {
                rank: 0,
                build: (*b).clone(),
                value: m.median,
                range: (m.p10, m.p90),
                survival_chance: r.survival.as_ref().map(|s| s.survival_chance),
                companion_share: r.companion.as_ref().map(|c| c.share),
                without_companion: without.map(|w| w.median),
                companion_gain_pct: without.map(|w| gain(obj, m.median, w.median)),
                assumed: r.rules.assumed.iter().map(|a| a.id).collect(),
            };
            Ok((rl, m.key))
        })
        .collect();
    let mut ranked = results.into_iter().collect::<Result<Vec<_>, String>>()?;
    // Survivors first (min_survival), then by the objective.
    let min = req.weapon.min_survival.filter(|m| *m > 0.0);
    ranked.sort_by(|a, b| {
        let ok = |x: &RankedLoadout| min.is_none_or(|m| x.survival_chance.is_none_or(|s| s >= m));
        ok(&b.0).cmp(&ok(&a.0)).then(a.1.total_cmp(&b.1))
    });
    let combinations: Vec<RankedLoadout> =
        ranked.into_iter().enumerate().map(|(i, (rl, _))| RankedLoadout { rank: i + 1, ..rl }).collect();
    let mut notes = vec![format!(
        "{} weapon build(s) × {} Warframe setup(s) × {} companion option(s), each simulated {} times (and again without its companion)",
        req.beam.max(1).min(weapon.builds.len()),
        frames.len(),
        pets.len(),
        opts.runs
    )];
    if req.companion_search.is_some() {
        notes.push(
            "companion mods searched greedily by simulation (only mods the fight acts on, kept within capacity: 60 at rank 30 with a Reactor or Catalyst, Forma as needed unless companion_search.max_forma); a companion mod moves the objective by about as much as the noise of companion_search.runs runs, so raise them for a firmer pick; Warframe mods are tried as given"
                .into(),
        );
    } else {
        notes.push("companion mods and Warframe mods are not searched (companion_search turns the first on)".into());
    }
    Ok(LoadoutResult {
        objective: obj,
        combinations,
        weapon_search: serde_json::to_value(&weapon).unwrap_or_default(),
        companion_search: searched,
        notes,
    })
}
