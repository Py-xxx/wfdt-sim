//! Turns a build's names into data: the weapon, the attack, and each mod's
//! stats at its rank. Lookups go through [`Catalog`] so the engine stays
//! free of I/O; the store implements it.

use crate::build::{AttackRef, Build, BuildMod};
use crate::calc::ResolvedMod;
use wf_core::modtext::parse_rank;
use wf_core::{Attack, AttackForm, Mod, Weapon, WeaponSlot};

pub trait Catalog {
    /// Weapons with this name or uniqueName (case-insensitive).
    fn weapons(&self, name: &str) -> Vec<Weapon>;
    /// Mods with this name or uniqueName (case-insensitive).
    fn mods(&self, name: &str) -> Vec<Mod>;
    /// Warframes with this name (case-insensitive).
    fn warframes(&self, _name: &str) -> Vec<wf_core::Warframe> {
        Vec::new()
    }
    /// An ability's numbers by name (case-insensitive).
    fn ability(&self, _name: &str) -> Option<wf_core::Ability> {
        None
    }
    /// Runs the ability's script for a frame with these stats.
    fn cast(
        &self,
        slot: &crate::frame::SlotAbility,
        _stats: &crate::frame::FrameStats,
    ) -> Result<crate::frame::CastOutcome, String> {
        Err(format!("no ability scripts available to cast {}", slot.ability.name))
    }
}

#[derive(Debug, Clone)]
pub struct Resolved {
    pub weapon: Weapon,
    pub attack_index: usize,
    /// Mods in slot order, then arcanes.
    pub mods: Vec<ResolvedMod>,
    /// How many of `mods` are mods (the rest are arcanes).
    pub mod_count: usize,
    pub frame: Option<crate::frame::ResolvedFrame>,
    /// Rules the frame and its casts used.
    pub frame_rules: Vec<&'static str>,
    pub notes: Vec<String>,
}

impl Resolved {
    pub fn attack(&self) -> &Attack {
        &self.weapon.attacks[self.attack_index]
    }
}

pub fn resolve(catalog: &dyn Catalog, build: &Build) -> Result<Resolved, String> {
    crate::rules::check_alternatives(&build.assume)?;
    let mut notes = Vec::new();
    let mut weapons = catalog.weapons(&build.weapon);
    if weapons.is_empty() {
        return Err(format!("no weapon named {:?}", build.weapon));
    }
    if weapons.len() > 1 {
        notes.push(format!("{} weapons named {:?}; using {}", weapons.len(), build.weapon, weapons[0].id));
    }
    let weapon = weapons.remove(0);
    let attack_index = pick_attack(&weapon, build)?;
    let mut mods = Vec::new();
    for m in &build.mods {
        mods.push(match m {
            BuildMod::Named { name, rank } => {
                let candidates: Vec<Mod> = catalog.mods(name).into_iter().filter(|m| m.arcane.is_none()).collect();
                let chosen = pick_mod(&weapon, candidates).ok_or_else(|| {
                    if catalog.mods(name).iter().any(|m| m.arcane.is_some()) {
                        format!("{name:?} is an arcane: list it under \"arcanes\", not \"mods\"")
                    } else {
                        format!("no mod named {name:?}")
                    }
                })?;
                let max = chosen.ranks.len().saturating_sub(1) as u32;
                let r = rank.unwrap_or(max);
                if r > max {
                    notes.push(format!("{} has max rank {max}; using {max}", chosen.name));
                }
                let r = r.min(max);
                let raw = chosen.ranks.get(r as usize).map(|x| x.raw.clone()).unwrap_or_default();
                ResolvedMod { name: chosen.name.clone(), rank: Some(r), stats: parse_rank(&raw) }
            }
            BuildMod::Custom { custom } => {
                ResolvedMod { name: custom.name.clone(), rank: None, stats: parse_rank(&custom.lines) }
            }
        });
    }
    let mod_count = mods.len();
    let (mut weapon_arcanes, mut frame_arcanes) = (0, 0);
    for a in &build.arcanes {
        let r = match a {
            BuildMod::Named { name, rank } => {
                let found: Vec<Mod> = catalog.mods(name).into_iter().filter(|m| m.arcane.is_some()).collect();
                let chosen = found.into_iter().next().ok_or_else(|| format!("no arcane named {name:?}"))?;
                let on = chosen.arcane.clone().unwrap_or_default();
                if on.eq_ignore_ascii_case("warframe") {
                    frame_arcanes += 1;
                } else {
                    if !arcane_fits(&weapon, &on) {
                        return Err(format!("{} is a {on} arcane; it does not fit {}", chosen.name, weapon.name));
                    }
                    weapon_arcanes += 1;
                }
                let max = chosen.ranks.len().saturating_sub(1) as u32;
                let r = rank.unwrap_or(max).min(max);
                let raw = chosen.ranks.get(r as usize).map(|x| x.raw.clone()).unwrap_or_default();
                let stats = parse_rank(&raw);
                if stats.iter().all(|s| matches!(s.stat, wf_core::Stat::Unparsed(_))) {
                    notes.push(format!(
                        "{}: no effect the engine models yet ({})",
                        chosen.name,
                        raw.join(" ").replace(['\r', '\n'], " ")
                    ));
                }
                ResolvedMod { name: chosen.name.clone(), rank: Some(r), stats }
            }
            BuildMod::Custom { custom } => {
                ResolvedMod { name: custom.name.clone(), rank: None, stats: parse_rank(&custom.lines) }
            }
        };
        mods.push(r);
    }
    if weapon_arcanes > 1 {
        return Err(format!("a weapon takes one arcane; the build lists {weapon_arcanes}"));
    }
    if frame_arcanes > 2 {
        return Err(format!("a Warframe takes two arcanes; the build lists {frame_arcanes}"));
    }
    let mut frame_rules = crate::rules::RulesUsed::default();
    let frame = match &build.frame {
        Some(fb) => {
            let rf = crate::frame::resolve_frame(catalog, fb, &mut frame_rules)?;
            notes.extend(rf.notes.iter().cloned());
            Some(rf)
        }
        None => None,
    };
    Ok(Resolved { weapon, attack_index, mods, mod_count, frame, frame_rules: frame_rules.ids().collect(), notes })
}

/// The slot whose mods and arcanes a weapon takes: its own, or for Exalted
/// weapons the wiki's Slot (Dex Pixia and Regulators take secondary mods).
pub fn mod_slot(weapon: &Weapon) -> WeaponSlot {
    match (&*weapon.slot, &weapon.mods_as) {
        (WeaponSlot::Exalted, Some(s)) => s.value.clone(),
        (s, _) => s.clone(),
    }
}

/// Whether a weapon is of a kind an effect names: `primary`, `secondary`,
/// `melee`, or its class (`rifle`, `shotgun`, `bow`, `pistol`, ...).
pub fn weapon_is(weapon: &Weapon, kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    let slot = match mod_slot(weapon) {
        WeaponSlot::Primary => "primary",
        WeaponSlot::Secondary => "secondary",
        WeaponSlot::Melee => "melee",
        _ => "",
    };
    let class = weapon.class.as_ref().map(|c| c.value.to_ascii_lowercase()).unwrap_or_default();
    kind == slot || (!class.is_empty() && class.contains(&kind)) || (kind == "pistol" && slot == "secondary")
}

/// Whether an arcane for `on` (the wiki's Type) fits this weapon.
pub fn arcane_fits(weapon: &Weapon, on: &str) -> bool {
    match on.to_ascii_lowercase().as_str() {
        "primary" => mod_slot(weapon) == WeaponSlot::Primary,
        "secondary" => mod_slot(weapon) == WeaponSlot::Secondary,
        "melee" => mod_slot(weapon) == WeaponSlot::Melee,
        "shotgun" | "bow" => weapon_is(weapon, on),
        "kitgun" => weapon.compat_tags.iter().any(|t| t.contains("KITGUN")) || weapon.name.contains("Kitgun"),
        "zaw" => weapon.compat_tags.iter().any(|t| t.contains("ZAW")),
        _ => false,
    }
}

fn pick_attack(weapon: &Weapon, build: &Build) -> Result<usize, String> {
    let form = if build.incarnon { AttackForm::Incarnon } else { AttackForm::Normal };
    let in_form: Vec<usize> = (0..weapon.attacks.len()).filter(|&i| weapon.attacks[i].form == form).collect();
    if in_form.is_empty() {
        return Err(format!("{} has no {:?} attacks", weapon.name, form));
    }
    match &build.attack {
        None => Ok(in_form[0]),
        Some(AttackRef::Index(i)) => in_form
            .get(*i as usize)
            .copied()
            .ok_or_else(|| format!("{} has {} attacks; index {i} is out of range", weapon.name, in_form.len())),
        Some(AttackRef::Name(n)) => {
            let n = n.to_ascii_lowercase();
            in_form
                .iter()
                .copied()
                .find(|&i| weapon.attacks[i].name.to_ascii_lowercase() == n)
                .or_else(|| in_form.iter().copied().find(|&i| weapon.attacks[i].name.to_ascii_lowercase().contains(&n)))
                .ok_or_else(|| {
                    let names: Vec<&str> = in_form.iter().map(|&i| weapon.attacks[i].name.as_str()).collect();
                    format!("no attack {n:?} on {}; attacks: {}", weapon.name, names.join(", "))
                })
        }
    }
}

pub fn slot_mod_type(slot: &WeaponSlot) -> Option<&'static str> {
    Some(match slot {
        WeaponSlot::Primary => "PRIMARY",
        WeaponSlot::Secondary => "SECONDARY",
        WeaponSlot::Melee => "MELEE",
        WeaponSlot::ArchGun => "ARCH-GUN",
        WeaponSlot::ArchMelee => "ARCH-MELEE",
        _ => return None,
    })
}

/// Among mods sharing a name, picks the one a player would equip on this
/// weapon: the right slot type, not Flawed, not a beginner/expert copy.
pub fn pick_mod(weapon: &Weapon, mut candidates: Vec<Mod>) -> Option<Mod> {
    if let Some(t) = slot_mod_type(&mod_slot(weapon)) {
        let fits: Vec<Mod> = candidates
            .iter()
            .filter(|m| m.mod_type.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(t)))
            .cloned()
            .collect();
        if !fits.is_empty() {
            candidates = fits;
        }
    }
    let class = weapon.class.as_ref().map(|c| c.value.to_ascii_lowercase());
    let score = |m: &Mod| {
        let id = m.id.as_str();
        let mut s = 0;
        if !m.is_flawed {
            s += 4;
        }
        if !(id.contains("/Beginner/") || id.contains("/Intermediate/") || id.contains("/Expert/")) {
            s += 2;
        }
        if let Some(c) = m.compat_name.as_deref().map(str::to_ascii_lowercase) {
            if Some(&c) == class.as_ref() || c == weapon.name.to_ascii_lowercase() {
                s += 1;
            }
        }
        s
    };
    candidates.into_iter().enumerate().max_by_key(|(i, m)| (score(m), std::cmp::Reverse(*i))).map(|(_, m)| m)
}
