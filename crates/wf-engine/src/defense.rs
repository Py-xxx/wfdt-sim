//! The player's defences (Armor, Shield, Damage Reduction and Overguard
//! pages): what an enemy hit does to Overguard, overshields, shields and
//! health, in game order. Pure functions; the simulator keeps the state.

/// Warframe overshields stop at this (`player.overshield`).
pub const OVERSHIELD_CAP: f64 = 1200.0;
/// Shields start recharging this long after a hit that leaves some shield,
/// and this long after the last hit during a gate (`player.shield_recharge`).
pub const RECHARGE_DELAY: f64 = 1.0;
pub const RECHARGE_DELAY_GATED: f64 = 4.0;
/// Shields take this share of damage (`player.shields`).
pub const SHIELD_SHARE: f64 = 0.5;

/// Damage reduction from armor, on health only (`player.armor`).
pub fn armor_reduction(armor: f64) -> f64 {
    let a = armor.max(0.0);
    a / (a + 300.0)
}

/// Shield recharge per second (`player.shield_recharge`).
pub fn recharge_rate(max_shield: f64, bonus: f64) -> f64 {
    (15.0 + 0.05 * max_shield) * (1.0 + bonus)
}

/// Seconds of invulnerability when shields break, for this much shield
/// (`player.shield_gate`).
pub fn gate_seconds(shield: f64) -> f64 {
    let s = shield.max(0.0);
    if s < 53.0 {
        s / 180.0 + 1.0 / 3.0
    } else if s <= 1150.0 {
        (s / 350.0).powf(0.65) + 1.0 / 3.0
    } else {
        2.5
    }
}

/// Effective hit points against non-Toxin damage: health behind armor
/// plus shields at half damage, then every other reduction.
pub fn ehp(health: f64, shield: f64, armor: f64, reduction: f64) -> f64 {
    let raw = health / (1.0 - armor_reduction(armor)) + shield / SHIELD_SHARE;
    raw / (1.0 - reduction.clamp(0.0, 0.999))
}

/// The player's pools at one moment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pools {
    pub health: f64,
    pub shield: f64,
    pub overshield: f64,
    pub overguard: f64,
    pub armor: f64,
}

/// What one hit did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HitResult {
    pub to_overguard: f64,
    pub to_shield: f64,
    pub to_health: f64,
    /// The hit emptied shields that had something in them: a gate starts.
    pub gate: bool,
}

/// Applies a hit of `other` non-Toxin and `toxin` Toxin damage.
/// `keep` = Π(1 − reduction) of every active damage reduction.
///
/// Overguard takes everything first with no reduction; damage past it on
/// the breaking hit is lost (`player.overguard`). Then shields (overshield
/// first) take non-Toxin damage at half, with reductions but not armor;
/// a hit that empties them starts a gate and nothing leaks to health.
/// Toxin, and everything once shields are empty, goes to health through
/// armor and reductions.
pub fn apply_hit(p: &mut Pools, other: f64, toxin: f64, keep: f64) -> HitResult {
    apply_hit_with(p, other, toxin, keep, HitMods::default())
}

/// [`apply_hit`] with shields taking `shield_share` of non-Toxin damage:
/// companions' shields take it all (Hound (Companion) article, rule
/// companion.body).
pub fn apply_hit_shared(p: &mut Pools, other: f64, toxin: f64, keep: f64, shield_share: f64) -> HitResult {
    apply_hit_full(p, other, toxin, keep, shield_share, HitMods::default())
}

/// Status effects on the player that change how a hit lands
/// (`player_status.*`): Magnetic and Viral multiply damage to shields and
/// health; bleed ticks skip armor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitMods {
    pub shield: f64,
    pub health: f64,
    pub skip_armor: bool,
}

impl Default for HitMods {
    fn default() -> Self {
        HitMods { shield: 1.0, health: 1.0, skip_armor: false }
    }
}

/// [`apply_hit`] with status modifiers; `HitMods::default()` changes nothing.
pub fn apply_hit_with(p: &mut Pools, other: f64, toxin: f64, keep: f64, m: HitMods) -> HitResult {
    apply_hit_full(p, other, toxin, keep, SHIELD_SHARE, m)
}

/// The hit with both a shield share and status modifiers.
pub fn apply_hit_full(p: &mut Pools, other: f64, toxin: f64, keep: f64, shield_share: f64, m: HitMods) -> HitResult {
    let mut r = HitResult::default();
    if p.overguard > 0.0 {
        let total = other + toxin;
        r.to_overguard = total.min(p.overguard);
        p.overguard -= r.to_overguard;
        return r;
    }
    let armor_keep = if m.skip_armor { 1.0 } else { 1.0 - armor_reduction(p.armor) } * m.health;
    let mut to_health = toxin * keep * armor_keep;
    if other > 0.0 {
        let had = p.shield + p.overshield;
        if had > 0.0 {
            let d = other * keep * shield_share * m.shield;
            let from_over = d.min(p.overshield);
            p.overshield -= from_over;
            let from_shield = (d - from_over).min(p.shield);
            p.shield -= from_shield;
            r.to_shield = from_over + from_shield;
            if p.shield + p.overshield <= 1e-9 {
                p.shield = 0.0;
                p.overshield = 0.0;
                r.gate = true;
            }
        } else {
            to_health += other * keep * armor_keep;
        }
    }
    r.to_health = to_health.min(p.health.max(0.0));
    p.health -= to_health;
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armor_matches_the_wiki_examples() {
        // Armor page: 100 armor = 25% (1000 health -> 1333 EHP); 600 = 66.7%.
        assert!((armor_reduction(100.0) - 0.25).abs() < 1e-12);
        assert!((armor_reduction(600.0) - 2.0 / 3.0).abs() < 1e-12);
        assert!((ehp(1000.0, 0.0, 100.0, 0.0) - 4000.0 / 3.0).abs() < 1e-9);
        assert!((ehp(1000.0, 0.0, 600.0, 0.0) - 3000.0).abs() < 1e-9);
    }

    #[test]
    fn gate_follows_the_three_pieces() {
        assert!((gate_seconds(0.0) - 1.0 / 3.0).abs() < 1e-12);
        assert!((gate_seconds(36.0) - (0.2 + 1.0 / 3.0)).abs() < 1e-12);
        assert!((gate_seconds(350.0) - (1.0 + 1.0 / 3.0)).abs() < 1e-12);
        assert_eq!(gate_seconds(5000.0), 2.5);
        // Close to 2.5 at the 1150 joint.
        assert!((gate_seconds(1150.0) - 2.5).abs() < 0.02);
        assert!((recharge_rate(300.0, 0.0) - 30.0).abs() < 1e-12);
    }

    #[test]
    fn hits_go_overguard_shield_health() {
        let mut p = Pools { health: 100.0, shield: 50.0, overshield: 10.0, overguard: 30.0, armor: 300.0 };
        // Overguard eats the whole 40-damage hit; the 10 past it is lost.
        let r = apply_hit(&mut p, 40.0, 0.0, 1.0);
        assert_eq!((r.to_overguard, p.overguard, p.shield), (30.0, 0.0, 50.0));
        // 40 non-Toxin at half: 10 from overshield, 10 from shield.
        let r = apply_hit(&mut p, 40.0, 0.0, 1.0);
        assert_eq!((r.to_shield, p.overshield, p.shield, r.gate), (20.0, 0.0, 40.0, false));
        // Toxin skips shields; 300 armor halves it.
        let r = apply_hit(&mut p, 0.0, 20.0, 1.0);
        assert_eq!((r.to_health, p.health, p.shield), (10.0, 90.0, 40.0));
        // A big hit empties shields: gate, nothing leaks.
        let r = apply_hit(&mut p, 1000.0, 0.0, 1.0);
        assert!(r.gate && r.to_health == 0.0 && p.health == 90.0);
        // Shields empty: health takes it through armor and 50% reduction.
        let r = apply_hit(&mut p, 40.0, 0.0, 0.5);
        assert_eq!((r.to_health, p.health), (10.0, 80.0));
    }

    #[test]
    fn status_mods_scale_shields_and_health() {
        let mut p = Pools { health: 100.0, shield: 50.0, overshield: 0.0, overguard: 0.0, armor: 300.0 };
        // Magnetic x2 on shields: 20 non-Toxin -> 20 shield points, not 10.
        let mag = HitMods { shield: 2.0, ..HitMods::default() };
        assert_eq!(apply_hit_with(&mut p, 20.0, 0.0, 1.0, mag).to_shield, 20.0);
        // Viral x2 on health, through 50% armor: 20 Toxin -> 20.
        let viral = HitMods { health: 2.0, ..HitMods::default() };
        assert_eq!(apply_hit_with(&mut p, 0.0, 20.0, 1.0, viral).to_health, 20.0);
        // A bleed tick skips armor: 10 Toxin-path damage -> 10.
        let bleed = HitMods { skip_armor: true, ..HitMods::default() };
        assert_eq!(apply_hit_with(&mut p, 0.0, 10.0, 1.0, bleed).to_health, 10.0);
    }
}
