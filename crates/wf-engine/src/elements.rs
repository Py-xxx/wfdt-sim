//! Combining physical, elemental and Tau damage in slot order.

use serde::Serialize;
use std::collections::BTreeMap;
use wf_core::DamageType;

/// One damage contribution in hierarchy order: a mod's element, a buff's
/// element, or the weapon's innate damage.
#[derive(Debug, Clone, PartialEq)]
pub struct Contribution {
    pub damage_type: DamageType,
    /// Absolute damage (base damage × bonus for mods, the base value for innate).
    pub amount: f64,
    pub innate: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Combined {
    /// Unrounded damage per type, before base damage bonuses.
    pub damage: BTreeMap<DamageType, f64>,
    /// How each combined type formed, for the breakdown: `Viral = Cold + Toxin`.
    pub formed: Vec<String>,
}

/// HCET: the order two innate primary elements take.
fn hcet(dt: &DamageType) -> u8 {
    match dt {
        DamageType::Heat => 0,
        DamageType::Cold => 1,
        DamageType::Electricity => 2,
        DamageType::Toxin => 3,
        _ => 4,
    }
}

/// Combines `modded` contributions (slot order) with the weapon's base
/// damage. `physical` holds each physical type's modded amount (base ×
/// (1 + bonus)) and the order physical mods appeared in, for Tau.
pub fn combine(
    base: &BTreeMap<DamageType, f64>,
    modded: &[Contribution],
    physical: &BTreeMap<DamageType, f64>,
    physical_order: &[DamageType],
) -> Combined {
    let mut out = Combined::default();
    // Primary elements in hierarchy order.
    let mut prim: Vec<(DamageType, f64)> = Vec::new();
    let mut direct: BTreeMap<DamageType, f64> = BTreeMap::new();
    let mut tau = 0.0;
    for c in modded {
        if c.damage_type.is_primary_element() {
            match prim.iter_mut().find(|(t, _)| *t == c.damage_type) {
                Some(slot) => slot.1 += c.amount,
                None => prim.push((c.damage_type.clone(), c.amount)),
            }
        } else if c.damage_type == DamageType::Tau {
            tau += c.amount;
        } else {
            *direct.entry(c.damage_type.clone()).or_default() += c.amount;
        }
    }
    // Innate damage: physical types come from `physical`, primary elements
    // join the hierarchy last (HCET order), everything else stays as is.
    let mut innate_prim: Vec<(&DamageType, f64)> =
        base.iter().filter(|(t, _)| t.is_primary_element()).map(|(t, v)| (t, *v)).collect();
    innate_prim.sort_by_key(|(t, _)| hcet(t));
    for (t, v) in innate_prim {
        match prim.iter_mut().find(|(p, _)| p == t) {
            Some(slot) => slot.1 += v,
            None => prim.push((t.clone(), v)),
        }
    }
    for (t, v) in base {
        if t.is_physical() || t.is_primary_element() {
            continue;
        }
        if *t == DamageType::Tau {
            tau += v;
        } else {
            *direct.entry(t.clone()).or_default() += v;
        }
    }
    // Pair primaries in order.
    let mut i = 0;
    while i < prim.len() {
        if let Some(next) = prim.get(i + 1) {
            let (a, b) = (&prim[i], next);
            let c = a.0.combine(&b.0).expect("distinct primary elements combine");
            out.formed.push(format!("{c} = {} + {}", a.0, b.0));
            *out.damage.entry(c).or_default() += a.1 + b.1;
            i += 2;
        } else {
            *out.damage.entry(prim[i].0.clone()).or_default() += prim[i].1;
            i += 1;
        }
    }
    for (t, v) in direct {
        *out.damage.entry(t).or_default() += v;
    }
    // Physical types, with Tau joining the first modded one.
    let mut phys = physical.clone();
    if tau != 0.0 {
        let partner = physical_order.iter().find(|t| phys.get(*t).is_some_and(|v| *v != 0.0)).cloned();
        match partner {
            Some(p) => {
                let amount = phys.remove(&p).unwrap_or(0.0) + tau;
                let c = p.tau_combination().expect("physical type");
                out.formed.push(format!("{c} = {p} + Tau"));
                *out.damage.entry(c).or_default() += amount;
            }
            None => *out.damage.entry(DamageType::Tau).or_default() += tau,
        }
    }
    for (t, v) in phys {
        *out.damage.entry(t).or_default() += v;
    }
    out.damage.retain(|_, v| *v != 0.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use DamageType::*;

    fn c(t: DamageType, a: f64) -> Contribution {
        Contribution { damage_type: t, amount: a, innate: false }
    }

    fn base(v: &[(DamageType, f64)]) -> BTreeMap<DamageType, f64> {
        v.iter().cloned().collect()
    }

    #[test]
    fn innate_electricity_goes_last() {
        // Damage page: Prova with Cold, Toxin, Heat -> Viral and Radiation.
        let r =
            combine(&base(&[(Electricity, 10.0)]), &[c(Cold, 1.0), c(Toxin, 1.0), c(Heat, 1.0)], &BTreeMap::new(), &[]);
        assert_eq!(r.damage.keys().cloned().collect::<Vec<_>>(), vec![Radiation, Viral]);
        assert_eq!(r.damage[&Radiation], 11.0);
    }

    #[test]
    fn amprex_heat_cold_keeps_electricity() {
        let r = combine(&base(&[(Electricity, 10.0)]), &[c(Heat, 1.0), c(Cold, 1.0)], &BTreeMap::new(), &[]);
        assert_eq!(r.damage, base(&[(Blast, 2.0), (Electricity, 10.0)]));
        // A second Heat mod joins the first Heat position.
        let r =
            combine(&base(&[(Electricity, 10.0)]), &[c(Heat, 1.0), c(Cold, 1.0), c(Heat, 1.0)], &BTreeMap::new(), &[]);
        assert_eq!(r.damage, base(&[(Blast, 3.0), (Electricity, 10.0)]));
        // Stormbringer first pulls the innate Electricity forward.
        let r = combine(
            &base(&[(Electricity, 10.0)]),
            &[c(Electricity, 1.0), c(Heat, 1.0), c(Cold, 1.0)],
            &BTreeMap::new(),
            &[],
        );
        assert_eq!(r.damage, base(&[(Cold, 1.0), (Radiation, 12.0)]));
    }

    #[test]
    fn innate_secondary_stays() {
        let r = combine(&base(&[(Blast, 10.0)]), &[c(Heat, 1.0)], &BTreeMap::new(), &[]);
        assert_eq!(r.damage, base(&[(Blast, 10.0), (Heat, 1.0)]));
    }

    #[test]
    fn two_innate_primaries_use_hcet() {
        // Kuva weapon with innate Toxin and a Heat progenitor: Heat second to
        // last, Toxin last, so a Cold mod pairs with Heat.
        let r = combine(&base(&[(Toxin, 5.0), (Heat, 3.0)]), &[c(Cold, 1.0)], &BTreeMap::new(), &[]);
        assert_eq!(r.damage, base(&[(Blast, 4.0), (Toxin, 5.0)]));
    }

    #[test]
    fn tau_joins_first_modded_physical() {
        let phys = base(&[(Impact, 5.0), (Puncture, 6.0), (Slash, 7.0)]);
        let r = combine(&BTreeMap::new(), &[c(Tau, 2.0)], &phys, &[Puncture, Slash, Impact]);
        assert_eq!(r.damage, base(&[(Impact, 5.0), (Marrow, 8.0), (Slash, 7.0)]));
        // No modded physical type: Tau stays Tau.
        let r = combine(&BTreeMap::new(), &[c(Tau, 2.0)], &phys, &[]);
        assert_eq!(r.damage[&Tau], 2.0);
    }
}
