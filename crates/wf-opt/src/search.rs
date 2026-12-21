//! Search over legal mod sets, scored by the screen (`opt.screening`).
//!
//! Elements depend on slot order, so the search first fixes an element
//! plan (which element mods, in which order), then fills the other slots by
//! beam search, adds the best exilus mod, and finally tries every single
//! mod swap on the best builds until none helps.

use crate::capacity::{min_drain, Cost};
use crate::pool::PoolMod;
use crate::screen::{Screen, Screener};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use wf_core::{DamageType, Stat};
use wf_engine::calc::ResolvedMod;

/// A full or partial build: pool indices in slot order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cand {
    pub mods: Vec<usize>,
    pub exilus: Option<usize>,
    /// Index into the arcane options.
    pub arcanes: usize,
}

impl Cand {
    pub fn used(&self) -> impl Iterator<Item = usize> + '_ {
        self.mods.iter().copied().chain(self.exilus)
    }
}

/// Same mods and same elements formed: the same build for our purposes.
pub type Key = (usize, Vec<usize>, Option<usize>, String);

pub fn key(c: &Cand, s: &Screen) -> Key {
    let mut m = c.mods.clone();
    m.sort_unstable();
    (c.arcanes, m, c.exilus, s.elements.join("+"))
}

pub struct Space<'a> {
    pub pool: &'a [PoolMod],
    pub screener: &'a Screener,
    pub arcane_sets: &'a [Vec<ResolvedMod>],
    pub required: &'a [usize],
    pub slots: usize,
    pub exilus: bool,
    pub capacity: i32,
    pub evals: AtomicUsize,
    pub cancel: &'a AtomicBool,
}

impl Space<'_> {
    pub fn resolved(&self, c: &Cand) -> Vec<ResolvedMod> {
        c.used().map(|i| self.pool[i].resolved.clone()).chain(self.arcane_sets[c.arcanes].iter().cloned()).collect()
    }

    pub fn eval(&self, c: &Cand) -> Screen {
        self.evals.fetch_add(1, Ordering::Relaxed);
        self.screener.score(self.resolved(c))
    }

    fn costs(&self, c: &Cand) -> Vec<Cost> {
        c.used().map(|i| self.pool[i].cost).collect()
    }

    /// Whether mod `j` can join `c`: not there yet, no conflict, and the
    /// capacity could hold it with every slot polarized.
    pub fn can_add(&self, c: &Cand, j: usize) -> bool {
        let m = &self.pool[j];
        if c.used().any(|i| i == j || self.pool[i].conflicts(m)) {
            return false;
        }
        let mut costs = self.costs(c);
        costs.push(m.cost);
        min_drain(costs) <= self.capacity
    }

    /// Element plans: sequences of element types (each type at most twice,
    /// as many as there are mods for it), mapped to that type's best mods.
    pub fn plans(&self, gain: &[f64], max_len: usize) -> Vec<Vec<usize>> {
        let mut by_type: BTreeMap<DamageType, Vec<usize>> = BTreeMap::new();
        for (i, m) in self.pool.iter().enumerate() {
            if let Some(dt) = m.elements.first() {
                if !self.required.contains(&i) {
                    by_type.entry(dt.clone()).or_default().push(i);
                }
            }
        }
        for v in by_type.values_mut() {
            v.sort_by(|a, b| gain[*b].total_cmp(&gain[*a]));
        }
        let types: Vec<(DamageType, Vec<usize>)> = by_type.into_iter().collect();
        let mut out = Vec::new();
        let mut seq: Vec<usize> = Vec::new();
        fn rec(types: &[(DamageType, Vec<usize>)], seq: &mut Vec<usize>, max_len: usize, out: &mut Vec<Vec<usize>>) {
            // `seq` holds type indices; map each occurrence to the next-best mod.
            let mut used = vec![0usize; types.len()];
            let mods: Vec<usize> = seq
                .iter()
                .map(|&t| {
                    used[t] += 1;
                    types[t].1[used[t] - 1]
                })
                .collect();
            out.push(mods);
            if seq.len() == max_len {
                return;
            }
            for t in 0..types.len() {
                let n = seq.iter().filter(|&&x| x == t).count();
                if n < 2 && n < types[t].1.len() {
                    seq.push(t);
                    rec(types, seq, max_len, out);
                    seq.pop();
                }
            }
        }
        rec(&types, &mut seq, max_len, &mut out);
        out
    }

    /// Fills the free slots with non-element mods, keeping the `width` best
    /// partial builds per step. Returns every complete build reached.
    pub fn beam(&self, start: (Cand, Screen), width: usize) -> Vec<(Cand, Screen)> {
        let fixed = start.0.mods.len();
        let mut frontier = vec![start];
        let mut done = Vec::new();
        while !frontier.is_empty() && !self.cancel.load(Ordering::Relaxed) {
            let mut next: Vec<(Cand, Screen)> = Vec::new();
            for (st, sc) in frontier {
                let last = st.mods[fixed..].last().copied();
                let mut grew = false;
                if st.mods.len() < self.slots {
                    for j in 0..self.pool.len() {
                        if !self.pool[j].elements.is_empty() || last.is_some_and(|l| j <= l) || !self.can_add(&st, j) {
                            continue;
                        }
                        let mut c = st.clone();
                        c.mods.push(j);
                        let s = self.eval(&c);
                        next.push((c, s));
                        grew = true;
                    }
                }
                if !grew {
                    done.push((st, sc));
                }
            }
            next.sort_by(|a, b| b.1.value.total_cmp(&a.1.value));
            next.truncate(width);
            frontier = next;
        }
        done
    }

    /// Adds the best exilus mod, if any helps.
    pub fn with_exilus(&self, (c, s): (Cand, Screen)) -> (Cand, Screen) {
        if !self.exilus || c.exilus.is_some() {
            return (c, s);
        }
        let mut best = (c.clone(), s);
        for j in 0..self.pool.len() {
            if self.pool[j].exilus && self.can_add(&c, j) {
                let mut c2 = c.clone();
                c2.exilus = Some(j);
                let s2 = self.eval(&c2);
                if s2.value > best.1.value {
                    best = (c2, s2);
                }
            }
        }
        best
    }

    /// Single-mod swaps (and exilus swaps) until none improves the screen.
    /// Every build tried goes into `seen`.
    pub fn improve(&self, start: (Cand, Screen), seen: &mut Vec<(Cand, Screen)>) -> (Cand, Screen) {
        let mut cur = start;
        for _ in 0..4 {
            if self.cancel.load(Ordering::Relaxed) {
                break;
            }
            let mut best = cur.clone();
            let positions = cur.0.mods.len() + usize::from(cur.0.exilus.is_some());
            for i in 0..positions {
                let mut without = cur.0.clone();
                let is_exilus = i == cur.0.mods.len();
                if is_exilus {
                    without.exilus = None;
                } else {
                    without.mods.remove(i);
                }
                for j in 0..self.pool.len() {
                    if (is_exilus && !self.pool[j].exilus) || self.required.contains(&cur.0.used().nth(i).unwrap()) {
                        continue;
                    }
                    if !self.can_add(&without, j) {
                        continue;
                    }
                    let mut c = cur.0.clone();
                    if is_exilus {
                        c.exilus = Some(j);
                    } else {
                        c.mods[i] = j;
                    }
                    let s = self.eval(&c);
                    if s.value > best.1.value {
                        best = (c.clone(), s.clone());
                    }
                    seen.push((c, s));
                }
            }
            if best.1.value <= cur.1.value * (1.0 + 1e-9) {
                break;
            }
            cur = best;
        }
        cur
    }

    /// The whole search for one arcane option. `report(stage, fraction)`.
    pub fn run(&self, arcanes: usize, gain: &[f64], max_elements: usize) -> SearchOut {
        let start_mods: Vec<usize> = self.required.to_vec();
        let max_len = max_elements.min(self.slots.saturating_sub(start_mods.len()));
        // Plans, deduplicated by the elements they form.
        let raw = self.plans(gain, max_len);
        let evaluated: Vec<(Cand, Screen)> = raw
            .into_par_iter()
            .filter_map(|p| {
                let mut c = Cand { mods: p, exilus: None, arcanes };
                c.mods.extend(start_mods.iter().copied());
                let ok = {
                    let mut probe = Cand { mods: vec![], exilus: None, arcanes };
                    c.mods.iter().all(|&j| {
                        let fits = self.can_add(&probe, j);
                        probe.mods.push(j);
                        fits
                    })
                };
                ok.then(|| {
                    let s = self.eval(&c);
                    (c, s)
                })
            })
            .collect();
        let mut seen_plan: HashMap<Key, (Cand, Screen)> = HashMap::new();
        for (c, s) in evaluated {
            seen_plan.entry(key(&c, &s)).or_insert((c, s));
        }
        let plans: Vec<(Cand, Screen)> = seen_plan.into_values().collect();
        let plan_count = plans.len();
        // Stage A: a narrow fill ranks the plans.
        let mut ranked: Vec<((Cand, Screen), f64, String)> = plans
            .into_par_iter()
            .map(|p| {
                let best = self.beam(p.clone(), 3).into_iter().map(|x| x.1.value).fold(0.0, f64::max);
                let sig = p.1.elements.join("+");
                (p, best, sig)
            })
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        // Keep the best plans, plus the best plan of each element combination.
        let mut chosen: Vec<(Cand, Screen)> = Vec::new();
        let mut sigs: Vec<String> = Vec::new();
        for (p, _, sig) in &ranked {
            let top = chosen.len() < 16;
            let new_sig = !sigs.contains(sig);
            if top || (new_sig && chosen.len() < 40) {
                chosen.push(p.clone());
            }
            if new_sig {
                sigs.push(sig.clone());
            }
        }
        // Stage B: a wide fill of the chosen plans, then the exilus.
        let filled: Vec<(Cand, Screen)> = chosen
            .into_par_iter()
            .flat_map_iter(|p| self.beam(p, 16).into_iter().map(|x| self.with_exilus(x)))
            .collect();
        let mut all: HashMap<Key, (Cand, Screen)> = HashMap::new();
        for (c, s) in filled {
            all.entry(key(&c, &s)).or_insert((c, s));
        }
        // Stage C: swaps on the 40 best.
        let mut top: Vec<(Cand, Screen)> = all.values().cloned().collect();
        top.sort_by(|a, b| b.1.value.total_cmp(&a.1.value));
        top.truncate(40);
        let improved: Vec<Vec<(Cand, Screen)>> = top
            .into_par_iter()
            .map(|t| {
                let mut seen = Vec::new();
                let best = self.improve(t, &mut seen);
                seen.push(best);
                seen
            })
            .collect();
        for v in improved {
            for (c, s) in v {
                if c.mods.len() + usize::from(c.exilus.is_some()) >= self.slots.min(self.pool.len()) {
                    all.entry(key(&c, &s)).or_insert((c, s));
                }
            }
        }
        SearchOut { builds: all.into_values().collect(), plans: plan_count }
    }
}

pub struct SearchOut {
    pub builds: Vec<(Cand, Screen)>,
    pub plans: usize,
}

/// `a` never beats `b`: every stat of `a` appears in `b` with the same
/// condition and at least its value, and `b` costs no more.
pub fn dominated(a: &PoolMod, b: &PoolMod) -> bool {
    if b.cost.drain > a.cost.drain || a.resolved.stats.is_empty() {
        return false;
    }
    a.resolved.stats.iter().all(|sa| {
        if matches!(sa.stat, Stat::Unparsed(_)) {
            return false;
        }
        b.resolved.stats.iter().any(|sb| {
            sb.stat == sa.stat && sb.condition == sa.condition && sb.qualifier == sa.qualifier && sb.value >= sa.value
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wf_core::{Mod, ModRank};

    fn m(name: &str, drain: i32, lines: &[&str]) -> PoolMod {
        let mut x: Mod = serde_json::from_value(serde_json::json!({
            "id": format!("/Test/{name}"), "name": name,
            "polarity": {"value": "Madurai", "source": "public_export"},
            "rarity": {"value": "Common", "source": "public_export"},
            "base_drain": {"value": drain - 5, "source": "public_export"},
            "max_rank": {"value": 5, "source": "public_export"},
            "mod_type": "SECONDARY", "compat_name": "Pistol", "wiki_type": null,
            "compat_tags": [], "incompat_tags": [], "upgrade_types": [], "incompatible": [],
            "conflict_group": null, "set": null, "is_exilus": false, "is_augment": false,
            "is_flawed": false, "codex_secret": false, "description": null, "ranks": [], "extra": {}
        }))
        .unwrap();
        x.ranks = (0..=5)
            .map(|r| ModRank { rank: r, raw: lines.iter().map(|l| l.to_string()).collect(), stats: vec![] })
            .collect();
        PoolMod::from_mod(&x)
    }

    #[test]
    fn dominance_needs_every_stat_at_least_as_high_and_no_more_drain() {
        let weak = m("Weak", 9, &["+90% Multishot"]);
        let strong = m("Strong", 9, &["+120% Multishot"]);
        let dear = m("Dear", 14, &["+120% Multishot"]);
        let dual = m("Dual", 9, &["+120% Multishot", "+20% Fire Rate"]);
        assert!(dominated(&weak, &strong));
        assert!(!dominated(&strong, &weak));
        assert!(!dominated(&weak, &dear), "costs more");
        assert!(dominated(&weak, &dual));
        assert!(!dominated(&dual, &strong), "Fire Rate is missing");
    }

    #[test]
    fn same_conflict_group_or_name_conflicts() {
        let mut a = m("Barrel Diffusion", 11, &["+120% Multishot"]);
        let mut b = m("Galvanized Diffusion", 14, &["+110% Multishot"]);
        assert!(!a.conflicts(&b));
        a.conflict_group = Some("diffusion".into());
        b.conflict_group = Some("diffusion".into());
        assert!(a.conflicts(&b));
    }
}
