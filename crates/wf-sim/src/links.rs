//! Which attacks follow which. The wiki links most explosions to the shot
//! that sets them off (`AttackParentIndex`), but not all: Braton's
//! "Incarnon Form AoE", Opticor's "Charged Shot AoE" and others have no
//! parent. This infers the missing links from the attack names
//! (`sim.aoe_parent_inferred`, an assumption).

use std::collections::BTreeMap;
use wf_core::{Attack, ShotType, Weapon, WeaponSlot};

/// Trailing words that mark an attack as the area part of another one.
const AREA_WORDS: [&str; 6] = ["aoe", "radial", "attack", "explosion", "detonation", "area"];

/// Child attacks by parent position in `weapon.attacks`, and a note for
/// each link that was inferred rather than given by the data.
pub fn children(weapon: &Weapon) -> (BTreeMap<usize, Vec<usize>>, Vec<String>) {
    let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut notes = Vec::new();
    for (i, a) in weapon.attacks.iter().enumerate() {
        if let Some(p) = a.parent {
            if let Some(pi) = weapon.attacks.iter().position(|x| x.index == p) {
                out.entry(pi).or_default().push(i);
            }
        } else if let Some(pi) = inferred_parent(weapon, i) {
            notes.push(format!(
                "{}: \"{}\" follows \"{}\" (inferred from the names)",
                weapon.name, a.name, weapon.attacks[pi].name
            ));
            out.entry(pi).or_default().push(i);
        }
    }
    (out, notes)
}

fn is_aoe(a: &Attack) -> bool {
    a.shot_type.as_ref().is_some_and(|s| s.value == ShotType::AoE)
}

fn words(name: &str) -> Vec<String> {
    name.split_whitespace()
        .map(|w| {
            let w = w.to_ascii_lowercase();
            // "Charged AoE" follows "Charge".
            match w.as_str() {
                "charged" => "charge".to_string(),
                _ => w,
            }
        })
        .collect()
}

/// The attack an unlinked AoE follows, when its name says so:
/// "Incarnon Form AoE" -> "Incarnon Form"; "Cluster Bomb Explosion" ->
/// "Cluster Bomb Contact"; a bare "Radial Attack" or "Explosion" -> the
/// direct attack listed just before it. `None` for standalone AoE (melee
/// slams, Balefire's shots, Glory) and whenever two attacks fit equally.
pub fn inferred_parent(weapon: &Weapon, i: usize) -> Option<usize> {
    if *weapon.slot == WeaponSlot::Melee {
        return None;
    }
    let a = &weapon.attacks[i];
    if !is_aoe(a) || a.parent.is_some() {
        return None;
    }
    let mut stem = words(&a.name);
    let full = stem.len();
    while stem.last().is_some_and(|w| AREA_WORDS.contains(&w.as_str())) {
        stem.pop();
    }
    if stem.len() == full {
        // Not named as the area part of anything ("Cryo Grenade").
        return None;
    }
    let direct: Vec<usize> = (0..weapon.attacks.len()).filter(|&j| j != i && !is_aoe(&weapon.attacks[j])).collect();
    if stem.is_empty() {
        // "Radial Attack": the nearest direct attack listed before it.
        return direct.into_iter().filter(|&j| j < i).max();
    }
    let shared = |j: usize| words(&weapon.attacks[j].name).iter().zip(&stem).take_while(|(x, y)| x == y).count();
    let scored: Vec<(usize, usize)> = direct.iter().map(|&j| (shared(j), j)).filter(|(n, _)| *n > 0).collect();
    let best = scored.iter().map(|(n, _)| *n).max()?;
    let top: Vec<usize> = scored.iter().filter(|(n, _)| *n == best).map(|(_, j)| *j).collect();
    // Exact name beats a longer one sharing the same words.
    if top.len() > 1 {
        let exact: Vec<usize> = top.iter().copied().filter(|&j| words(&weapon.attacks[j].name) == stem).collect();
        return (exact.len() == 1).then(|| exact[0]);
    }
    Some(top[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap as Map;
    use wf_core::{AttackForm, ReloadStyle, SourceKind, Sourced};

    fn s<T>(v: T) -> Sourced<T> {
        Sourced::new(v, SourceKind::Manual)
    }

    fn weapon(slot: WeaponSlot, attacks: &[(&str, ShotType, Option<u32>)]) -> Weapon {
        Weapon {
            id: wf_core::ItemId::new("/Test"),
            name: "Test".into(),
            slot: s(slot),
            mods_as: None,
            class: None,
            trigger: None,
            trigger_modes: vec![],
            magazine: None,
            reload_time: None,
            reload_style: s(ReloadStyle::Normal),
            ammo_max: None,
            ammo_pickup: None,
            disposition: None,
            mastery: None,
            spool: None,
            polarities: s(vec![]),
            exilus_polarity: None,
            stance_polarity: None,
            compat_tags: s(vec![]),
            traits: vec![],
            incarnon_charge_gain: None,
            attacks: attacks
                .iter()
                .enumerate()
                .map(|(i, (n, st, p))| Attack {
                    name: n.to_string(),
                    index: i as u32,
                    form: AttackForm::Normal,
                    parent: *p,
                    trigger: None,
                    shot_type: Some(s(st.clone())),
                    damage: s(Map::new()),
                    crit_chance: None,
                    crit_multiplier: None,
                    status_chance: None,
                    fire_rate: None,
                    multishot: None,
                    ammo_cost: None,
                    burst: None,
                    charge_time: None,
                    falloff: None,
                    punch_through: None,
                    projectile_speed: None,
                    range: None,
                    forced_procs: vec![],
                    extra_headshot_damage: None,
                    explosion_delay: None,
                    incarnon_charges: None,
                    co: None,
                    extra: Map::new(),
                })
                .collect(),
            extra: Map::new(),
        }
    }

    use ShotType::{AoE, HitScan, Projectile};

    fn parent(w: &Weapon, i: usize) -> Option<&str> {
        inferred_parent(w, i).map(|p| w.attacks[p].name.as_str())
    }

    #[test]
    fn names_that_extend_another_attack() {
        let braton = weapon(
            WeaponSlot::Primary,
            &[("Normal Attack", HitScan, None), ("Incarnon Form", HitScan, None), ("Incarnon Form AoE", AoE, None)],
        );
        assert_eq!(parent(&braton, 2), Some("Incarnon Form"));
        let opticor = weapon(
            WeaponSlot::Primary,
            &[
                ("Charged Shot", HitScan, None),
                ("Charged Shot AoE", AoE, None),
                ("Quick Shot", HitScan, None),
                ("Quick Shot AoE", AoE, None),
            ],
        );
        assert_eq!(parent(&opticor, 1), Some("Charged Shot"));
        assert_eq!(parent(&opticor, 3), Some("Quick Shot"));
        let ambassador = weapon(
            WeaponSlot::Primary,
            &[("Auto", HitScan, None), ("Charge", HitScan, None), ("Charged AoE", AoE, None)],
        );
        assert_eq!(parent(&ambassador, 2), Some("Charge"));
        let zarr = weapon(
            WeaponSlot::Primary,
            &[
                ("Cannon Mode Projectile", Projectile, None),
                ("Cannon Mode Explosion", AoE, Some(0)),
                ("Cannon Mode Cluster Bomb Contact", Projectile, None),
                ("Cannon Mode Cluster Bomb Explosion", AoE, None),
            ],
        );
        assert_eq!(parent(&zarr, 3), Some("Cannon Mode Cluster Bomb Contact"));
        assert_eq!(parent(&zarr, 1), None, "already linked by the data");
    }

    #[test]
    fn bare_area_names_follow_the_shot_before() {
        let ferrox = weapon(
            WeaponSlot::Primary,
            &[("Charged Shot", HitScan, None), ("Radial Attack", AoE, None), ("Spear Throw", Projectile, None)],
        );
        assert_eq!(parent(&ferrox, 1), Some("Charged Shot"));
        let rpg = weapon(WeaponSlot::Primary, &[("Projectile Impact", Projectile, None), ("Explosion", AoE, None)]);
        assert_eq!(parent(&rpg, 1), Some("Projectile Impact"));
    }

    #[test]
    fn standalone_area_attacks_stay_alone() {
        let slams = weapon(WeaponSlot::Melee, &[("Normal Attack", HitScan, None), ("Slam Attack", AoE, None)]);
        assert_eq!(parent(&slams, 1), None);
        let neutralizer = weapon(WeaponSlot::Primary, &[("Normal Attack", HitScan, None), ("Cryo Grenade", AoE, None)]);
        assert_eq!(parent(&neutralizer, 1), None);
        let balefire = weapon(WeaponSlot::Primary, &[("Uncharged Shot", AoE, None), ("Charged Shot", AoE, None)]);
        assert_eq!(parent(&balefire, 1), None);
        let exalted_slam = weapon(
            WeaponSlot::Primary,
            &[("Normal Attack", HitScan, None), ("Slam Attack", AoE, None), ("Heavy Slam Attack", AoE, None)],
        );
        assert_eq!(parent(&exalted_slam, 1), None);
    }
}
