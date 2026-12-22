//! Mod capacity and Forma (`capacity.polarity`, `capacity.catalyst`).

use serde::Serialize;
use wf_core::Polarity;

/// A polarity as a small code: 0 is Universal (fits any slot at full
/// drain, never matches), others index `NAMES`.
pub type Pol = u8;
const NAMES: [Polarity; 8] = [
    Polarity::Universal,
    Polarity::Madurai,
    Polarity::Vazarin,
    Polarity::Naramon,
    Polarity::Zenurik,
    Polarity::Unairu,
    Polarity::Penjaga,
    Polarity::Umbra,
];
const UNIVERSAL: Pol = 0;

pub fn code(p: &Polarity) -> Pol {
    NAMES.iter().position(|n| n == p).unwrap_or(0) as Pol
}

pub fn name(p: Pol) -> Polarity {
    NAMES[p as usize].clone()
}

/// A mod's drain at the rank used and its polarity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cost {
    pub drain: i32,
    pub polarity: Pol,
}

impl Cost {
    pub fn new(drain: i32, polarity: &Polarity) -> Cost {
        Cost { drain, polarity: code(polarity) }
    }
}

/// Drain in a slot: half (rounded up) when the polarity matches, 25% more
/// (rounded up) when it does not, full drain in a slot without polarity.
pub fn in_slot(c: Cost, slot: Option<Pol>) -> i32 {
    match slot {
        None | Some(UNIVERSAL) => c.drain,
        Some(_) if c.polarity == UNIVERSAL => c.drain,
        Some(p) if p == c.polarity => (c.drain + 1) / 2,
        Some(_) => (5 * c.drain + 3) / 4,
    }
}

fn matched(c: Cost) -> i32 {
    if c.polarity == UNIVERSAL {
        c.drain
    } else {
        (c.drain + 1) / 2
    }
}

/// The least drain the mods could ever cost: every one in a matching slot.
pub fn min_drain(costs: impl IntoIterator<Item = Cost>) -> i32 {
    costs.into_iter().map(matched).sum()
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Fit {
    pub drain: i32,
    pub capacity: i32,
    /// Slots polarized beyond the weapon's own.
    pub forma: u32,
    /// The slot polarity each mod sits in, in mod order (`None`: no polarity).
    pub slots: Vec<Option<Polarity>>,
    /// Per mod: its slot was polarized with a Forma (not the weapon's own).
    pub formaed: Vec<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exilus: Option<Option<Polarity>>,
}

/// The fewest Forma that fit the mods in `capacity`, then the least drain.
/// `innate` lists the weapon's slot polarities in any order
/// (`opt.polarity_slots`); slots beyond them have none.
pub fn fit(
    mods: &[Cost],
    exilus: Option<Cost>,
    innate: &[Polarity],
    exilus_innate: Option<Polarity>,
    slots: usize,
    capacity: i32,
    max_forma: Option<u32>,
) -> Option<Fit> {
    let n = slots.max(mods.len()).min(12);
    if mods.len() > n {
        return None;
    }
    let mut slot_pol: Vec<Option<Pol>> = innate.iter().map(|p| Some(code(p))).collect();
    let exilus_innate = exilus_innate.map(|p| code(&p));
    slot_pol.resize(n, None);
    slot_pol.truncate(n);
    let fmax = n + 1;
    const INF: i32 = i32::MAX / 4;
    // dp[mask][f]: least drain with the first popcount(mask) mods placed
    // in `mask`'s slots using f Forma; parent for the way back.
    let size = 1usize << n;
    let mut dp = vec![INF; size * (fmax + 1)];
    let mut parent: Vec<(u32, u8, u8, bool)> = vec![(0, 0, 0, false); size * (fmax + 1)];
    let at = |mask: usize, f: usize| mask * (fmax + 1) + f;
    dp[at(0, 0)] = 0;
    let mut layer = vec![0usize];
    for c in mods {
        let mut next = Vec::new();
        for &mask in &layer {
            for f in 0..=fmax {
                let cur = dp[at(mask, f)];
                if cur >= INF {
                    continue;
                }
                for (s, &pol) in slot_pol.iter().enumerate() {
                    if mask & (1 << s) != 0 {
                        continue;
                    }
                    let m2 = mask | (1 << s);
                    let mut try_set = |f2: usize, cost: i32, formaed: bool| {
                        if f2 <= fmax && cur + cost < dp[at(m2, f2)] {
                            if dp[at(m2, f2)] >= INF && !next.contains(&m2) {
                                next.push(m2);
                            }
                            dp[at(m2, f2)] = cur + cost;
                            parent[at(m2, f2)] = (mask as u32, f as u8, s as u8, formaed);
                        }
                    };
                    try_set(f, in_slot(*c, pol), false);
                    if c.polarity != UNIVERSAL && pol != Some(c.polarity) {
                        try_set(f + 1, matched(*c), true);
                    }
                }
            }
        }
        next.sort_unstable();
        next.dedup();
        layer = next;
    }
    // Exilus: as it is, or polarized to match.
    let ex_options: Vec<(i32, u32, Option<Pol>)> = match exilus {
        None => vec![(0, 0, exilus_innate)],
        Some(c) => {
            let mut v = vec![(in_slot(c, exilus_innate), 0, exilus_innate)];
            if c.polarity != UNIVERSAL && exilus_innate != Some(c.polarity) {
                v.push((matched(c), 1, Some(c.polarity)));
            }
            v
        }
    };
    let mut best: Option<(u32, i32, usize, usize, usize)> = None; // forma, drain, mask, f, exilus option
    for &mask in &layer {
        for f in 0..=fmax {
            let d = dp[at(mask, f)];
            if d >= INF {
                continue;
            }
            for (k, &(ed, ef, _)) in ex_options.iter().enumerate() {
                let forma = f as u32 + ef;
                let drain = d + ed;
                if drain > capacity || max_forma.is_some_and(|m| forma > m) {
                    continue;
                }
                if best.is_none_or(|b| (forma, drain) < (b.0, b.1)) {
                    best = Some((forma, drain, mask, f, k));
                }
            }
        }
    }
    let (forma, drain, mut mask, mut f, k) = best?;
    let mut placed = vec![None; mods.len()];
    let mut formaed_at = vec![false; mods.len()];
    for i in (0..mods.len()).rev() {
        let (pm, pf, s, formaed) = parent[at(mask, f)];
        placed[i] = if formaed { Some(name(mods[i].polarity)) } else { slot_pol[s as usize].map(name) };
        formaed_at[i] = formaed;
        mask = pm as usize;
        f = pf as usize;
    }
    Some(Fit {
        drain,
        capacity,
        forma,
        slots: placed,
        formaed: formaed_at,
        exilus: exilus.map(|_| ex_options[k].2.map(name)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Polarity::*;

    fn c(drain: i32, polarity: Polarity) -> Cost {
        Cost::new(drain, &polarity)
    }

    fn p(x: Polarity) -> Option<Pol> {
        Some(code(&x))
    }

    #[test]
    fn slot_costs_follow_the_wiki() {
        assert_eq!(in_slot(c(15, Madurai), p(Madurai)), 8);
        assert_eq!(in_slot(c(15, Madurai), p(Naramon)), 19);
        assert_eq!(in_slot(c(15, Madurai), None), 15);
        assert_eq!(in_slot(c(16, Madurai), p(Vazarin)), 20);
    }

    #[test]
    fn fewest_forma_then_least_drain() {
        // Two 15-drain Madurai mods, one Madurai slot, capacity 30.
        let mods = [c(15, Madurai), c(15, Madurai)];
        let f = fit(&mods, None, &[Madurai], None, 8, 30, None).unwrap();
        assert_eq!((f.forma, f.drain), (0, 23));
        // Capacity 20 needs the second slot polarized.
        let f = fit(&mods, None, &[Madurai], None, 8, 20, None).unwrap();
        assert_eq!((f.forma, f.drain), (1, 16));
        assert!(fit(&mods, None, &[Madurai], None, 8, 20, Some(0)).is_none());
        // A mismatched innate slot is avoided when a plain one is free.
        let f = fit(&[c(10, Vazarin)], None, &[Madurai], None, 8, 60, None).unwrap();
        assert_eq!((f.drain, f.slots.clone()), (10, vec![None]));
    }

    #[test]
    fn forma_flags_count_the_forma() {
        // Regulators Prime-like: one Madurai and two Naramon slots, eight mods.
        let mods = [
            c(14, Madurai),
            c(11, Madurai),
            c(12, Madurai),
            c(14, Madurai),
            c(9, Naramon),
            c(16, Naramon),
            c(7, Madurai),
            c(12, Vazarin),
        ];
        let f = fit(&mods, None, &[Madurai, Naramon, Naramon], None, 8, 60, None).unwrap();
        assert_eq!(f.formaed.iter().filter(|x| **x).count() as u32, f.forma, "{f:?}");
        let innate_madurai = f.slots.iter().zip(&f.formaed).filter(|(s, x)| **s == Some(Madurai) && !**x).count();
        assert!(innate_madurai <= 1, "{f:?}");
    }
}
