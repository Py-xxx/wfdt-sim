//! The mods a weapon can take, read from the data: slot type, compat name
//! and tags, no Rivens, no Conclave-only or Flawed mods, one per name.

use crate::capacity::Cost;
use std::collections::BTreeMap;
use wf_core::modtext::parse_rank;
use wf_core::{DamageType, Mod, Stat, Weapon, WeaponSlot};
use wf_engine::calc::ResolvedMod;
use wf_engine::condition;
use wf_engine::resolve::{mod_slot, pick_mod};

#[derive(Debug, Clone)]
pub struct PoolMod {
    pub name: String,
    pub id: String,
    pub resolved: ResolvedMod,
    pub cost: Cost,
    /// Unconditional element types it adds.
    pub elements: Vec<DamageType>,
    pub exilus: bool,
    pub conflict_group: Option<String>,
    pub incompatible: Vec<String>,
}

impl PoolMod {
    pub fn from_mod(m: &Mod) -> PoolMod {
        let rank = m.ranks.len().saturating_sub(1) as u32;
        let raw = m.ranks.last().map(|r| r.raw.clone()).unwrap_or_default();
        let stats = parse_rank(&raw);
        let elements = stats
            .iter()
            .filter(|s| condition::parse(s).is_always_on())
            .filter_map(|s| match &s.stat {
                Stat::Element(dt) if dt.is_primary_element() || dt.is_secondary_element() => Some(dt.clone()),
                _ => None,
            })
            .collect();
        PoolMod {
            name: m.name.clone(),
            id: m.id.as_str().to_string(),
            resolved: ResolvedMod { name: m.name.clone(), rank: Some(rank), stats },
            cost: Cost { drain: m.base_drain.value + rank as i32, polarity: m.polarity.value.clone() },
            elements,
            exilus: m.is_exilus,
            conflict_group: m.conflict_group.clone(),
            incompatible: m.incompatible.iter().map(|i| i.as_str().to_string()).collect(),
        }
    }

    pub fn conflicts(&self, other: &PoolMod) -> bool {
        self.name == other.name
            || self.conflict_group.as_ref().is_some_and(|g| other.conflict_group.as_ref() == Some(g))
            || self.incompatible.contains(&other.id)
            || other.incompatible.contains(&self.id)
    }
}

/// Why a mod was left out.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Skipped {
    pub name: String,
    pub reason: String,
}

fn conclave(m: &Mod) -> bool {
    m.extra.get("wiki.Conclave").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Whether the mod's compat name and tags fit the weapon.
pub fn fits(m: &Mod, w: &Weapon) -> bool {
    let tags: Vec<String> = w.compat_tags.value.iter().map(|t| t.to_ascii_uppercase()).collect();
    if m.compat_tags.iter().any(|t| !tags.contains(&t.to_ascii_uppercase())) {
        return false;
    }
    if m.incompat_tags.iter().any(|t| tags.contains(&t.to_ascii_uppercase())) {
        return false;
    }
    let Some(c) = m.compat_name.as_deref().map(str::to_ascii_lowercase) else {
        return true;
    };
    let class = w.class.as_ref().map(|c| c.value.to_ascii_lowercase()).unwrap_or_default();
    let name = w.name.to_ascii_lowercase();
    let generic: &[&str] = match mod_slot(w) {
        WeaponSlot::Secondary => &["pistol", "secondary"],
        WeaponSlot::Primary if class.contains("shotgun") => &["shotgun", "primary"],
        WeaponSlot::Primary if class.contains("bow") => &["rifle", "primary", "bow"],
        WeaponSlot::Primary if class.contains("sniper") => &["rifle", "primary", "sniper"],
        WeaponSlot::Primary => &["rifle", "primary"],
        WeaponSlot::Melee => &["melee"],
        _ => &[],
    };
    generic.contains(&c.as_str())
        || c == class
        || name == c
        || name.strip_prefix(&c).is_some_and(|rest| rest.starts_with(' '))
}

/// Mods for the weapon's slot, one per name, with what was left out and why.
pub fn build(all: Vec<Mod>, weapon: &Weapon, exclude: &[String]) -> (Vec<PoolMod>, Vec<Skipped>) {
    let mut skipped = Vec::new();
    let mut by_name: BTreeMap<String, Vec<Mod>> = BTreeMap::new();
    for m in all {
        let reason = if m.arcane.is_some() {
            None // never listed: arcanes are chosen separately
        } else if m.id.as_str().contains("/Randomized/") {
            Some("Riven (excluded)")
        } else if conclave(&m) {
            Some("Conclave only")
        } else if exclude.iter().any(|e| e.eq_ignore_ascii_case(&m.name)) {
            Some("excluded by the request")
        } else if !fits(&m, weapon) {
            None // another weapon's mod; too many to list
        } else {
            by_name.entry(m.name.clone()).or_default().push(m);
            continue;
        };
        if let Some(r) = reason {
            if !skipped.iter().any(|s: &Skipped| s.name == m.name) {
                skipped.push(Skipped { name: m.name.clone(), reason: r.into() });
            }
        }
    }
    let mut pool = Vec::new();
    for (_, group) in by_name {
        if let Some(m) = pick_mod(weapon, group) {
            if m.is_flawed {
                skipped.push(Skipped { name: m.name.clone(), reason: "Flawed".into() });
                continue;
            }
            pool.push(PoolMod::from_mod(&m));
        }
    }
    (pool, skipped)
}
