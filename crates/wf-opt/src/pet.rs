//! Companion mod search for `optimize_loadout`: companion mods (precepts and
//! body mods) and the companion weapon's mods, added one at a time, each
//! step keeping the candidate that makes the whole loadout's simulation
//! best. The search stops when nothing helps, the slots are full or the
//! budget of simulations is spent. After the first step only the best
//! dozen candidates of the step before are tried again.
//!
//! Only mods the fight acts on are candidates (`precept::support` says
//! Modelled). Every step keeps the mods within capacity (`capacity.reactor`:
//! 60 at rank 30 with an Orokin Reactor or Catalyst), placing them in the
//! companion's (or its weapon's) innate polarities, Forma allowed up to
//! `max_forma`.

use crate::capacity::{self, Cost, Fit};
use crate::pool;
use crate::{measure, Objective, OptCatalog};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use wf_core::{Companion, Mod};
use wf_engine::precept::{support, Support};
use wf_engine::{resolve, Build, BuildMod, CompanionBuild};
use wf_sim::{simulate_resolved, Foe, Scenario, SimOptions};

fn yes() -> bool {
    true
}
fn d10() -> usize {
    10
}
fn d8() -> usize {
    8
}
fn d80() -> usize {
    80
}
fn d20() -> u32 {
    20
}
fn d60() -> i32 {
    60
}

/// What to search on each companion, and how much.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionSearch {
    /// Search companion mods (precepts, Link and stat mods).
    #[serde(default = "yes")]
    pub precepts: bool,
    /// Search the companion weapon's mods (claws for beasts).
    #[serde(default = "yes")]
    pub weapon_mods: bool,
    /// Companion mod slots to fill (the given mods count).
    #[serde(default = "d10")]
    pub precept_slots: usize,
    /// Weapon mod slots to fill (the given mods count).
    #[serde(default = "d8")]
    pub weapon_slots: usize,
    /// Most simulations per companion.
    #[serde(default = "d80")]
    pub budget: usize,
    /// Runs per simulation while searching (the final ranking uses the
    /// request's `runs`).
    #[serde(default = "d20")]
    pub runs: u32,
    /// Mod capacity of the companion and of its weapon (60: rank 30 with a
    /// Reactor or Catalyst).
    #[serde(default = "d60")]
    pub capacity: i32,
    /// Most Forma per companion and per weapon; `None`: as many as needed.
    #[serde(default)]
    pub max_forma: Option<u32>,
}

impl Default for CompanionSearch {
    fn default() -> Self {
        CompanionSearch {
            precepts: true,
            weapon_mods: true,
            precept_slots: 10,
            weapon_slots: 8,
            budget: 80,
            runs: 20,
            capacity: 60,
            max_forma: None,
        }
    }
}

/// A mod's drain at max rank (`capacity.polarity`).
fn cost_of(m: &Mod) -> Cost {
    Cost::new(m.base_drain.value + m.ranks.len().saturating_sub(1) as i32, &m.polarity.value)
}

/// How `mods` fit `slots` slots with these innate polarities, if they fit.
/// A mod with no known cost counts as free.
fn fit_mods(
    mods: &[BuildMod],
    costs: &BTreeMap<String, Cost>,
    innate: &[wf_core::Polarity],
    slots: usize,
    search: &CompanionSearch,
) -> Option<Fit> {
    let c: Vec<Cost> = mods
        .iter()
        .filter_map(|m| match m {
            BuildMod::Named { name, .. } => costs.get(&name.to_ascii_lowercase()).copied(),
            BuildMod::Custom { .. } => None,
        })
        .collect();
    capacity::fit(&c, None, innate, None, slots.max(mods.len()), search.capacity, search.max_forma)
}

const COMPANION_MOD_TYPES: [&str; 4] = ["SENTINEL", "KUBROW", "KAVAT", "HELMINTH CHARGER"];
const WEAPON_MOD_TYPES: [&str; 2] = ["PRIMARY", "MELEE"];

/// Whether a companion mod's export `compatName` fits this companion:
/// COMPANION (all), BEAST, ROBOTIC, its kind (Kavat, Sentinel, ...) or its
/// own name (Carrier fits Carrier Prime).
pub fn fits_companion(m: &Mod, c: &Companion) -> bool {
    let Some(compat) = m.compat_name.as_deref().map(str::to_ascii_lowercase) else {
        return false;
    };
    let name = c.name.to_ascii_lowercase();
    match compat.as_str() {
        "companion" => true,
        "beast" => !c.kind.robotic(),
        "robotic" => c.kind.robotic(),
        "claws" => false,
        k if k == c.kind.as_str() => true,
        k => name == k || name.strip_prefix(k).is_some_and(|rest| rest.starts_with(' ')),
    }
}

/// "Primed Regen" and "Regen" share a slot family: only one of them fits.
fn family(name: &str) -> String {
    name.trim_start_matches("Primed ").to_ascii_lowercase()
}

fn names(mods: &[BuildMod]) -> BTreeSet<String> {
    mods.iter()
        .map(|m| match m {
            BuildMod::Named { name, .. } => family(name),
            BuildMod::Custom { custom } => family(&custom.name),
        })
        .collect()
}

fn one_per_name(mods: Vec<Mod>, exclude: &[String]) -> Vec<Mod> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for m in mods {
        if m.arcane.is_some() || m.is_flawed || m.id.as_str().contains("/Randomized/") {
            continue;
        }
        if exclude.iter().any(|e| e.eq_ignore_ascii_case(&m.name)) {
            continue;
        }
        if seen.insert(family(&m.name)) {
            out.push(m);
        }
    }
    out
}

/// The result of one companion's search.
#[derive(Debug, Clone, Serialize)]
pub struct CompanionSearchResult {
    pub companion: String,
    pub build: CompanionBuild,
    /// Mods added, in the order the search chose them.
    pub added: Vec<String>,
    pub simulations: usize,
    /// Candidates considered: companion mods, weapon mods.
    pub candidates: (usize, usize),
    pub stopped: String,
    /// How the companion mods and the weapon mods fit their capacity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon_fit: Option<Fit>,
}

#[derive(Clone)]
enum Cand {
    Precept(String),
    Weapon(String),
}

impl Cand {
    fn name(&self) -> String {
        match self {
            Cand::Precept(n) => format!("p:{n}"),
            Cand::Weapon(n) => format!("w:{n}"),
        }
    }
}

/// Candidates carried from one step to the next (the best after the one
/// chosen); a mod that did little last step rarely becomes best.
const SHORTLIST: usize = 12;

#[allow(clippy::too_many_arguments)]
pub fn search_companion(
    catalog: &dyn OptCatalog,
    base: &Build,
    search: &CompanionSearch,
    exclude: &[String],
    units: &[Foe],
    sc: &Scenario,
    opts: &SimOptions,
    obj: Objective,
) -> Result<CompanionSearchResult, String> {
    let Some(cb0) = base.companion.clone() else {
        return Err("no companion to search".into());
    };
    let resolved = resolve(catalog, base)?;
    let rc = resolved.companion.as_ref().ok_or("the companion did not resolve")?;
    let mut costs: BTreeMap<String, Cost> = BTreeMap::new();
    for m in COMPANION_MOD_TYPES.iter().chain(WEAPON_MOD_TYPES.iter()).flat_map(|t| catalog.mods_of_type(t)) {
        costs.entry(m.name.to_ascii_lowercase()).or_insert_with(|| cost_of(&m));
    }
    let pet_pol = rc.companion.polarities.clone();
    let weapon_pol = rc.weapon.polarities.value.clone();
    let precepts: Vec<String> = if search.precepts {
        let all = COMPANION_MOD_TYPES.iter().flat_map(|t| catalog.mods_of_type(t)).collect::<Vec<_>>();
        one_per_name(all, exclude)
            .into_iter()
            .filter(|m| fits_companion(m, &rc.companion))
            .filter(|m| {
                let lines = m.ranks.last().map(|r| r.raw.clone()).unwrap_or_default();
                support(&m.name, &lines) == Support::Modelled
            })
            .map(|m| m.name)
            .collect()
    } else {
        Vec::new()
    };
    let weapon: Vec<String> = if search.weapon_mods {
        let all = WEAPON_MOD_TYPES.iter().flat_map(|t| catalog.mods_of_type(t)).collect::<Vec<_>>();
        if rc.companion.kind.robotic() {
            let (p, _) = pool::build(all, &rc.weapon, exclude);
            p.into_iter().map(|m| m.name).collect()
        } else {
            // Beast claws take the claw mods (export compatName "Claws": Bite, Maul, ...).
            let claws =
                all.into_iter().filter(|m| m.compat_name.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("claws")));
            one_per_name(claws.collect(), exclude).into_iter().map(|m| m.name).collect()
        }
    } else {
        Vec::new()
    };
    let candidates = (precepts.len(), weapon.len());
    let opts = SimOptions { runs: search.runs.max(1), ..opts.clone() };
    let score = |b: &Build| -> Result<f64, String> {
        let r = resolve(catalog, b)?;
        let rep = simulate_resolved(&r, b, units, sc, &opts)?;
        Ok(measure(obj, &rep, sc).key)
    };
    let mut cb = cb0;
    let mut best = score(base)?;
    let mut used = 1;
    let mut added = Vec::new();
    let mut shortlist: Option<Vec<String>> = None;
    let stopped = loop {
        let (have_p, have_w) = (names(&cb.precepts), names(&cb.mods));
        let mut cands: Vec<Cand> = Vec::new();
        if cb.precepts.len() < search.precept_slots {
            cands.extend(precepts.iter().filter(|n| !have_p.contains(&family(n))).cloned().map(Cand::Precept));
        }
        if cb.mods.len() < search.weapon_slots {
            cands.extend(weapon.iter().filter(|n| !have_w.contains(&family(n))).cloned().map(Cand::Weapon));
        }
        // Only candidates that still fit the capacity.
        cands.retain(|c| match c {
            Cand::Precept(n) => {
                let mut m = cb.precepts.clone();
                m.push(BuildMod::Named { name: n.clone(), rank: None });
                fit_mods(&m, &costs, &pet_pol, search.precept_slots, search).is_some()
            }
            Cand::Weapon(n) => {
                let mut m = cb.mods.clone();
                m.push(BuildMod::Named { name: n.clone(), rank: None });
                fit_mods(&m, &costs, &weapon_pol, search.weapon_slots, search).is_some()
            }
        });
        // After the first step only the best few of the last step stay in.
        if let Some(keep) = &shortlist {
            cands.retain(|c| keep.contains(&c.name()));
        }
        if cands.is_empty() {
            break "slots or capacity full, or no candidates left".to_string();
        }
        let left = search.budget.saturating_sub(used);
        if left == 0 {
            break format!("budget of {} simulations spent", search.budget);
        }
        let cut = cands.len() > left;
        cands.truncate(left);
        used += cands.len();
        // Resolving reads the catalog, which stays on this thread.
        let builds: Vec<(Cand, Build)> = cands
            .into_iter()
            .map(|c| {
                let mut nc = cb.clone();
                match &c {
                    Cand::Precept(n) => nc.precepts.push(BuildMod::Named { name: n.clone(), rank: None }),
                    Cand::Weapon(n) => nc.mods.push(BuildMod::Named { name: n.clone(), rank: None }),
                }
                (c, Build { companion: Some(nc), ..base.clone() })
            })
            .collect();
        let jobs: Vec<(Cand, Build, wf_engine::Resolved)> =
            builds.into_iter().filter_map(|(c, b)| resolve(catalog, &b).ok().map(|r| (c, b, r))).collect();
        let scored: Vec<(Cand, Build, f64)> = jobs
            .into_par_iter()
            .filter_map(|(c, b, r)| {
                let rep = simulate_resolved(&r, &b, units, sc, &opts).ok()?;
                Some((c, b.clone(), measure(obj, &rep, sc).key))
            })
            .collect();
        let mut scored = scored;
        scored.sort_by(|a, b| a.2.total_cmp(&b.2));
        shortlist = Some(scored.iter().skip(1).take(SHORTLIST).map(|s| s.0.name()).collect());
        let Some((c, b, key)) = scored.into_iter().next() else {
            break "no candidate could be simulated".to_string();
        };
        // Same seed for every candidate; ask for a real gain, not noise.
        if key >= best - best.abs() * 0.002 {
            break if cut {
                format!("budget of {} simulations spent", search.budget)
            } else {
                "no remaining mod improves the loadout".to_string()
            };
        }
        best = key;
        cb = b.companion.expect("set above");
        added.push(match c {
            Cand::Precept(n) => n,
            Cand::Weapon(n) => format!("{n} (weapon)"),
        });
    };
    let fit = fit_mods(&cb.precepts, &costs, &pet_pol, search.precept_slots, search);
    let weapon_fit = fit_mods(&cb.mods, &costs, &weapon_pol, search.weapon_slots, search);
    Ok(CompanionSearchResult {
        companion: rc.companion.name.clone(),
        build: cb,
        added,
        simulations: used,
        candidates,
        stopped,
        fit,
        weapon_fit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wf_core::Polarity;

    fn named(n: &str) -> BuildMod {
        BuildMod::Named { name: n.into(), rank: None }
    }

    /// capacity.reactor: five 14-drain mods (70) don't fit 60 without
    /// Forma; four do, and two matching innate polarities make room (7 + 7 + 42).
    #[test]
    fn companion_mods_stay_within_capacity() {
        let costs: BTreeMap<String, Cost> =
            (1..=5).map(|i| (format!("m{i}"), Cost::new(14, &Polarity::Vazarin))).collect();
        let no_forma = CompanionSearch { max_forma: Some(0), ..Default::default() };
        let four: Vec<BuildMod> = (1..=4).map(|i| named(&format!("m{i}"))).collect();
        let five: Vec<BuildMod> = (1..=5).map(|i| named(&format!("m{i}"))).collect();
        assert_eq!(fit_mods(&four, &costs, &[], 10, &no_forma).map(|f| f.drain), Some(56));
        assert!(fit_mods(&five, &costs, &[], 10, &no_forma).is_none());
        assert!(fit_mods(&five, &costs, &[Polarity::Vazarin], 10, &no_forma).is_none()); // 7 + 56 = 63
        assert!(fit_mods(&five, &costs, &[Polarity::Vazarin, Polarity::Vazarin], 10, &no_forma).is_some());
        // With Forma allowed the search may polarize slots.
        assert!(fit_mods(&five, &costs, &[], 10, &CompanionSearch::default()).is_some_and(|f| f.forma > 0));
    }
}
