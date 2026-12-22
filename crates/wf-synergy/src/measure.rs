//! Measuring links. For parts A and B of a loadout, four fights on the same
//! seeds: the loadout, without A, without B, without both. With goodness g
//! (1 / time for times, the value for DPS-like objectives):
//!
//!   synergy = g(AB) × g(neither) / (g(A only) × g(B only)) − 1
//!
//! = how much more A is worth with B there than without it. Negative is an
//! anti-synergy. The runs are split into batches with their own seeds; the
//! spread across batches says whether a value stands out from the noise.

use crate::graph::{self, Link};
use crate::{tags, Part, PartKind, Tagged};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::BTreeMap;
use wf_engine::frame::CastPlan;
use wf_engine::resolve::Catalog;
use wf_engine::{resolve, Build, BuildMod, Resolved};
use wf_opt::{measure, Objective};
use wf_sim::{lookup_units, simulate_resolved, EnemyCatalog, Foe, Realism, Scenario, SimOptions};

/// Batches the runs are split into (for the spread).
pub const BATCHES: u32 = 5;

fn name_of(m: &BuildMod) -> &str {
    match m {
        BuildMod::Named { name, .. } => name,
        BuildMod::Custom { custom } => &custom.name,
    }
}

fn drop_named(list: &mut Vec<BuildMod>, name: &str) -> bool {
    let n = list.len();
    list.retain(|m| !name_of(m).eq_ignore_ascii_case(name));
    list.len() != n
}

/// The build without one part; an error if the build has no such part.
pub fn without(b: &Build, p: &Part) -> Result<Build, String> {
    let mut b = b.clone();
    let missing = || format!("the build has no {}", p.label());
    let found = match p.kind {
        PartKind::Weapon => return Err("the fired weapon can't be taken out".into()),
        PartKind::Mod | PartKind::Arcane => drop_named(&mut b.mods, &p.name) | drop_named(&mut b.arcanes, &p.name),
        PartKind::Cast => match b.frame.as_mut() {
            Some(f) => {
                let n = f.casts.len();
                f.casts.retain(|c: &CastPlan| !c.ability.eq_ignore_ascii_case(&p.name));
                n != f.casts.len()
            }
            None => false,
        },
        PartKind::FrameMod | PartKind::FrameArcane => match b.frame.as_mut() {
            Some(f) => drop_named(&mut f.mods, &p.name) | drop_named(&mut f.arcanes, &p.name),
            None => false,
        },
        PartKind::Companion => b.companion.take().is_some(),
        PartKind::CompanionMod | PartKind::Precept => match b.companion.as_mut() {
            Some(c) => drop_named(&mut c.mods, &p.name) | drop_named(&mut c.precepts, &p.name),
            None => false,
        },
        PartKind::Carried => match b.loadout.as_mut() {
            Some(l) => match p.name.to_ascii_lowercase().as_str() {
                "primary" => l.primary.take().is_some(),
                "secondary" => l.secondary.take().is_some(),
                "melee" => l.melee.take().is_some(),
                _ => false,
            },
            None => false,
        },
        PartKind::Frame => b.frame.take().is_some(),
    };
    if found {
        Ok(b)
    } else {
        Err(missing())
    }
}

/// How good a result is, higher better, from the objective's sort key
/// (unfinished runs count against it, as in the optimizer).
fn goodness(obj: Objective, key: f64) -> f64 {
    if obj.lower_is_better() {
        1.0 / key.max(1e-9)
    } else {
        (-key).max(1e-9)
    }
}

/// One variant of the loadout: resolved, with its goodness per batch.
struct Variant {
    build: Build,
    resolved: Resolved,
    batches: Vec<f64>,
    median: f64,
    assumed: Vec<&'static str>,
}

/// Runs every variant in parallel (resolving stays on this thread).
struct Bench<'a> {
    scenario: Scenario,
    units: Vec<Foe>,
    obj: Objective,
    runs: u32,
    seed: u64,
    realism: &'a Realism,
}

impl Bench<'_> {
    fn run(&self, cat: &dyn Catalog, builds: Vec<Build>) -> Result<Vec<Variant>, String> {
        let mut vs = Vec::new();
        for b in builds {
            let r = resolve(cat, &b)?;
            vs.push(Variant { build: b, resolved: r, batches: vec![], median: 0.0, assumed: vec![] });
        }
        let per = (self.runs / BATCHES).max(1);
        let jobs: Vec<(usize, u32)> = (0..vs.len()).flat_map(|i| (0..BATCHES).map(move |k| (i, k))).collect();
        type One = (usize, u32, f64, f64, Vec<&'static str>);
        let out: Vec<Result<One, String>> = jobs
            .par_iter()
            .map(|&(i, k)| {
                let v = &vs[i];
                let opts = SimOptions {
                    runs: per,
                    seed: self.seed.wrapping_add(u64::from(k) * 7919),
                    trace_seconds: 0.0,
                    realism: self.realism.clone(),
                };
                let rep = simulate_resolved(&v.resolved, &v.build, &self.units, &self.scenario, &opts)?;
                let m = measure(self.obj, &rep, &self.scenario);
                let assumed = rep.rules.assumed.iter().map(|a| a.id).collect();
                Ok((i, k, goodness(self.obj, m.key), m.median, assumed))
            })
            .collect();
        let mut medians: Vec<Vec<f64>> = vec![vec![]; vs.len()];
        for o in out {
            let (i, _, g, med, assumed) = o?;
            vs[i].batches.push(g);
            for a in assumed {
                if !vs[i].assumed.contains(&a) {
                    vs[i].assumed.push(a);
                }
            }
            medians[i].push(med);
        }
        for (v, m) in vs.iter_mut().zip(medians) {
            let mut m = m;
            m.sort_by(f64::total_cmp);
            v.median = m.get(m.len() / 2).copied().unwrap_or(0.0);
        }
        Ok(vs)
    }
}

fn mean_se(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    if n == 0.0 {
        return (0.0, 0.0);
    }
    let m = xs.iter().sum::<f64>() / n;
    if n < 2.0 {
        return (m, 0.0);
    }
    let var = xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0);
    (m, (var / n).sqrt())
}

/// A part's own worth: how much better the loadout is with it (percent).
#[derive(Debug, Clone, Serialize)]
pub struct Worth {
    pub part: Part,
    pub value_pct: f64,
    /// Two standard errors across batches.
    pub noise_pct: f64,
    pub distinguishable: bool,
    /// The objective's median without the part.
    pub without: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PairValue {
    pub a: Part,
    pub b: Part,
    /// Positive: worth more together; negative: an anti-synergy.
    pub synergy_pct: f64,
    pub noise_pct: f64,
    pub distinguishable: bool,
    /// A's worth with B there, and without it.
    pub a_with_b_pct: f64,
    pub a_without_b_pct: f64,
    pub links: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_simulated: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub objective: Objective,
    /// The full loadout's median.
    pub value: f64,
    pub parts: Vec<Tagged>,
    pub worth: Vec<Worth>,
    pub pairs: Vec<PairValue>,
    /// Anti-synergies and parts worth nothing, with what to do.
    pub flags: Vec<String>,
    pub runs: u32,
    pub notes: Vec<String>,
    pub assumed: Vec<String>,
}

pub struct Request<'a> {
    pub build: &'a Build,
    pub scenario: &'a Scenario,
    pub objective: Option<Objective>,
    pub realism: &'a Realism,
    pub runs: u32,
    pub seed: u64,
}

/// The pair's interaction per batch, in percent: g(AB)·g(none)/(g(A)·g(B)) − 1,
/// zero when the two parts' gains multiply independently; its mean and
/// standard error across batches.
fn interaction(both: &[f64], a_only: &[f64], b_only: &[f64], none: &[f64]) -> (f64, f64) {
    let xs: Vec<f64> = (0..both.len()).map(|i| (both[i] * none[i] / (a_only[i] * b_only[i]) - 1.0) * 100.0).collect();
    mean_se(&xs)
}

/// A value stands out when it is beyond two standard errors and over 1%.
fn stands_out(v: f64, noise: f64) -> bool {
    v.abs() > noise && v.abs() >= 1.0
}

/// Measures pairs (and every part's own worth) in one loadout. `pairs`
/// empty: every pair of parts the graph links through a specific tag (or
/// hinders); `all_pairs` adds the rest.
pub fn audit(
    cat: &dyn Catalog,
    enemies: &dyn EnemyCatalog,
    req: &Request,
    pairs: &[(Part, Part)],
    all_pairs: bool,
    progress: &(dyn Fn(f64) + Sync),
) -> Result<Report, String> {
    let r0 = resolve(cat, req.build)?;
    let parts = tags::of_loadout(cat, &r0, req.build);
    let links = graph::links(&parts);
    let removable: Vec<Part> = parts.iter().map(|t| t.part.clone()).filter(|p| p.kind != PartKind::Weapon).collect();
    let mut wanted: Vec<(Part, Part)> = pairs.to_vec();
    if wanted.is_empty() {
        for (a, b, ls) in graph::pairs(&links) {
            if a.kind == PartKind::Weapon || b.kind == PartKind::Weapon {
                continue;
            }
            let specific = ls.iter().any(|l| !l.generic || l.kind == graph::LinkKind::Hinders);
            if specific || all_pairs {
                wanted.push((a, b));
            }
        }
        if all_pairs {
            for (i, a) in removable.iter().enumerate() {
                for b in &removable[i + 1..] {
                    if !wanted.iter().any(|(x, y)| (x == a && y == b) || (x == b && y == a)) {
                        wanted.push((a.clone(), b.clone()));
                    }
                }
            }
        }
    }
    let mut sc = req.scenario.clone();
    let mut notes = Vec::new();
    // Taking the whole frame out would also stop enemies attacking; keep
    // that the same in every variant.
    if wanted.iter().any(|(a, b)| a.kind == PartKind::Frame || b.kind == PartKind::Frame) {
        sc.enemies_attack = Some(false);
        notes.push("the Warframe is one of the parts: enemies don't attack in any variant".into());
    }
    let obj = req.objective.unwrap_or(Objective::default_for(sc.kind));
    let (units, unit_notes) = lookup_units(enemies, &sc)?;
    notes.extend(unit_notes);
    let bench = Bench { scenario: sc, units, obj, runs: req.runs.max(BATCHES), seed: req.seed, realism: req.realism };

    // Variants: full, each part out, each wanted pair out.
    let mut singles: Vec<Part> = Vec::new();
    for (a, b) in &wanted {
        for p in [a, b] {
            if !singles.contains(p) {
                singles.push(p.clone());
            }
        }
    }
    for p in &removable {
        if !singles.contains(p) {
            singles.push(p.clone());
        }
    }
    let mut builds = vec![req.build.clone()];
    for p in &singles {
        builds.push(without(req.build, p)?);
    }
    for (a, b) in &wanted {
        builds.push(without(&without(req.build, a)?, b)?);
    }
    progress(0.05);
    let vs = bench.run(cat, builds)?;
    progress(0.95);
    let full = &vs[0];
    let single = |p: &Part| &vs[1 + singles.iter().position(|q| q == p).unwrap_or(0)];

    let worth: Vec<Worth> = removable
        .iter()
        .map(|p| {
            let w = single(p);
            let xs: Vec<f64> = full.batches.iter().zip(&w.batches).map(|(f, o)| (f / o - 1.0) * 100.0).collect();
            let (m, se) = mean_se(&xs);
            Worth {
                part: p.clone(),
                value_pct: m,
                noise_pct: 2.0 * se,
                distinguishable: stands_out(m, 2.0 * se),
                without: w.median,
            }
        })
        .collect();

    let tagged = |p: &Part| parts.iter().find(|t| &t.part == p);
    let mut out_pairs = Vec::new();
    for (k, (a, b)) in wanted.iter().enumerate() {
        let none = &vs[1 + singles.len() + k];
        let (wa, wb) = (single(b), single(a)); // without B = A only; without A = B only
        let n = full.batches.len().min(none.batches.len());
        let (m, se) = interaction(&full.batches[..n], &wa.batches[..n], &wb.batches[..n], &none.batches[..n]);
        let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
        let a_with = (avg(&full.batches) / avg(&wb.batches) - 1.0) * 100.0;
        let a_without = (avg(&wa.batches) / avg(&none.batches) - 1.0) * 100.0;
        let ls: Vec<String> = links
            .iter()
            .filter(|l: &&Link| (&l.from == a && &l.to == b) || (&l.from == b && &l.to == a))
            .map(Link::describe)
            .collect();
        let mut ns: Vec<String> = Vec::new();
        for p in [a, b] {
            if let Some(t) = tagged(p) {
                ns.extend(t.not_simulated.iter().cloned());
            }
        }
        out_pairs.push(PairValue {
            a: a.clone(),
            b: b.clone(),
            synergy_pct: m,
            noise_pct: 2.0 * se,
            distinguishable: stands_out(m, 2.0 * se),
            a_with_b_pct: a_with,
            a_without_b_pct: a_without,
            links: ls,
            not_simulated: ns,
        });
    }
    out_pairs.sort_by(|x, y| y.synergy_pct.abs().total_cmp(&x.synergy_pct.abs()));

    let mut flags = Vec::new();
    for p in &out_pairs {
        if p.distinguishable && p.synergy_pct < 0.0 {
            flags.push(format!(
                "anti-synergy: {} and {} ({:+.1}%): {} is worth {:+.1}% with {} and {:+.1}% without it",
                p.a, p.b, p.synergy_pct, p.a, p.a_with_b_pct, p.b, p.a_without_b_pct
            ));
        }
        if !p.not_simulated.is_empty() {
            flags.push(format!("{} + {}: not measurable yet ({})", p.a, p.b, p.not_simulated.join("; ")));
        }
    }
    for w in &worth {
        if w.value_pct <= w.noise_pct.max(1.0) {
            flags.push(format!(
                "{} is worth {:+.1}% (noise ±{:.1}%) here: its slot could go to something else",
                w.part, w.value_pct, w.noise_pct
            ));
        }
    }
    progress(1.0);
    let mut assumed: Vec<String> = vs.iter().flat_map(|v| v.assumed.iter().map(|a| a.to_string())).collect();
    assumed.sort();
    assumed.dedup();
    Ok(Report {
        objective: obj,
        value: full.median,
        parts,
        worth,
        pairs: out_pairs,
        flags,
        runs: (bench.runs / BATCHES).max(1) * BATCHES,
        notes,
        assumed,
    })
}

/// One pair's value (and the two parts' worth), as `audit` with one pair.
pub fn explain(
    cat: &dyn Catalog,
    enemies: &dyn EnemyCatalog,
    req: &Request,
    a: &Part,
    b: &Part,
) -> Result<Report, String> {
    let mut r = audit(cat, enemies, req, &[(a.clone(), b.clone())], false, &|_| {})?;
    r.worth.retain(|w| &w.part == a || &w.part == b);
    let keep: BTreeMap<Part, ()> = [(a.clone(), ()), (b.clone(), ())].into_iter().collect();
    r.flags.retain(|f| keep.keys().any(|p| f.contains(&p.label())));
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_parts_have_no_interaction() {
        // A gives +50%, B gives +20%, independently: 1.5 * 1.2 together.
        let none = [1.0, 2.0, 4.0];
        let a: Vec<f64> = none.iter().map(|x| x * 1.5).collect();
        let b: Vec<f64> = none.iter().map(|x| x * 1.2).collect();
        let both: Vec<f64> = none.iter().map(|x| x * 1.5 * 1.2).collect();
        let (m, se) = interaction(&both, &a, &b, &none);
        assert!(m.abs() < 1e-9 && se < 1e-9);
    }

    #[test]
    fn feeding_and_clashing_pairs_show_up() {
        let none = [1.0, 1.0];
        // B is worth nothing alone but doubles A's worth: +25% interaction.
        let (m, _) = interaction(&[1.5, 1.5], &[1.2, 1.2], &[1.0, 1.0], &none);
        assert!((m - 25.0).abs() < 1e-9);
        // Either alone gives +50%, both together +50%: they overlap (anti-synergy).
        let (m, _) = interaction(&[1.5, 1.5], &[1.5, 1.5], &[1.5, 1.5], &none);
        assert!((m - (1.5 / 2.25 - 1.0) * 100.0).abs() < 1e-9 && m < 0.0);
        // Batches that disagree give a standard error.
        let (_, se) = interaction(&[1.4, 1.6], &[1.2, 1.2], &[1.0, 1.0], &none);
        assert!(se > 0.0);
        assert!(stands_out(-10.0, 4.0) && !stands_out(3.0, 4.0) && !stands_out(0.5, 0.1));
    }
}
