//! Enemy level scaling (Enemy Level Scaling page): faction curves in
//! binary32, smoothstep blending, the armor cap, Eximus base increases,
//! Overguard and Steel Path.

use serde::Serialize;
use wf_core::Enemy;
use wf_engine::rules::RulesUsed;

/// One stat's two endpoint curves: g(q) = C·q^E.
#[derive(Debug, Clone, Copy)]
pub struct Curves {
    pub c1: f32,
    pub e1: f32,
    pub c2: f32,
    pub e2: f32,
    /// Blend range in q.
    pub lower: f32,
    pub upper: f32,
}

const fn curves(c1: f32, e1: f32, c2: f32, e2: f32, lower: f32, upper: f32) -> Curves {
    Curves { c1, e1, c2, e2, lower, upper }
}

impl Curves {
    /// The multiplier at q, in the page's exact binary32 order.
    pub fn multiplier(&self, q: f64) -> f32 {
        let q = (q.max(0.0)) as f32;
        let g1 = self.c1 * q.powf(self.e1);
        let g2 = self.c2 * q.powf(self.e2);
        let t = ((q - self.lower) / (self.upper - self.lower)).clamp(0.0, 1.0);
        ((((g2 - g1) * (3.0 - 2.0 * t)) * (t * t)) + g1) + 1.0
    }
}

pub const ARMOR: Curves = curves(0.005, 1.75, 0.4, 0.75, 70.0, 80.0);
pub const OVERGUARD: Curves = curves(0.0015, 4.0, 260.0, 0.9, 45.0, 50.0);
pub const ARMOR_CAP: f64 = 2700.0;
pub const ARMOR_MIN: f64 = 200.0;
pub const EXIMUS_OVERGUARD: f64 = 12.0;
pub const STEEL_PATH_MULTIPLIER: f64 = 2.5;

/// Health curves by faction (Grineer when the faction is not listed).
pub fn health_curves(faction: &str) -> Curves {
    match faction_key(faction) {
        "corpus" => curves(0.015, 2.12, 13.4165, 0.55, 70.0, 80.0),
        "infested" => curves(0.0225, 2.12, 16.0998, 0.72, 70.0, 80.0),
        "anarchs" | "corrupted" => curves(0.015, 2.1, 10.7332, 0.685, 70.0, 80.0),
        "murmur" | "sentient" | "unaffiliated" => curves(0.015, 2.0, 10.7332, 0.5, 70.0, 80.0),
        "techrot" => curves(0.02, 2.12, 15.0998, 0.7, 70.0, 80.0),
        _ => curves(0.015, 2.12, 10.7332, 0.72, 70.0, 80.0),
    }
}

/// Shield curves by faction (Grineer when the faction is not listed).
pub fn shield_curves(faction: &str) -> Curves {
    match faction_key(faction) {
        "corpus" => curves(0.02, 1.76, 2.0, 0.76, 70.0, 80.0),
        "anarchs" | "corrupted" => curves(0.02, 1.75, 2.0, 0.75, 70.0, 80.0),
        "techrot" => curves(0.02, 1.76, 3.5, 0.76, 70.0, 80.0),
        _ => curves(0.02, 1.75, 1.6, 0.75, 70.0, 80.0),
    }
}

/// The page's faction group for a wiki faction name, and whether the page
/// names it (others fall back to the Grineer curves).
fn faction_group(f: &str) -> (&'static str, bool) {
    let f = f.to_ascii_lowercase();
    for (k, group) in [
        ("corpus", "corpus"),
        ("infested", "infested"),
        ("anarchs", "anarchs"),
        ("corrupted", "corrupted"),
        ("orokin", "corrupted"),
        ("murmur", "murmur"),
        ("sentient", "sentient"),
        ("unaffiliated", "unaffiliated"),
        ("techrot", "techrot"),
        ("scaldra", "scaldra"),
        ("grineer", "grineer"),
    ] {
        if f.contains(k) {
            return (group, true);
        }
    }
    ("grineer", false)
}

fn faction_key(f: &str) -> &'static str {
    faction_group(f).0
}

/// Whether the Enemy Level Scaling page names this faction's curves.
pub fn faction_listed(f: &str) -> bool {
    faction_group(f).1
}

/// Corpus, Grineer and Techrot damage curve: 1 + 0.015q^1.75 blended into
/// 1 + 0.0075q^1.55 by smoothstep over q = 1..25.
pub const DAMAGE_MODIFIED: Curves = curves(0.015, 1.75, 0.0075, 1.55, 1.0, 25.0);

/// An enemy's attack damage multiplier at q = level − base level: the level
/// curve times the faction multiplier (×2 Corpus, Grineer, Techrot; ×3
/// Infested). Steel Path adds no multiplier of its own.
pub fn damage_multiplier(faction: &str, q: f64) -> f64 {
    match faction_key(faction) {
        "corpus" | "grineer" | "techrot" if faction_listed(faction) => 2.0 * f64::from(DAMAGE_MODIFIED.multiplier(q)),
        "infested" => 3.0 * (1.0 + 0.015 * q.max(0.0).powf(1.55)),
        _ => 1.0 + 0.015 * q.max(0.0).powf(1.55),
    }
}

/// Eximus base increase factor by level (shared by health and shields).
fn eximus_level_factor(level: f64) -> f64 {
    let x = level;
    if x <= 15.0 {
        1.0
    } else if x <= 25.0 {
        1.0 + 0.025 * (x - 15.0)
    } else if x <= 35.0 {
        1.25 + 0.125 * (x - 25.0)
    } else if x <= 50.0 {
        2.5 + 2.0 / 15.0 * (x - 35.0)
    } else if x <= 100.0 {
        4.5 + 0.03 * (x - 50.0)
    } else {
        6.0
    }
}

/// Eximus base health before level scaling.
pub fn eximus_health(base: f64, level: f64, armored_or_shielded: bool) -> f64 {
    let k = if armored_or_shielded { 0.25 } else { 0.375 };
    (base * 1.1).max(k * (base + 900.0) * eximus_level_factor(level))
}

/// Eximus base shields before level scaling.
pub fn eximus_shield(base: f64, level: f64) -> f64 {
    (base * 1.1).max(base * eximus_level_factor(level))
}

/// An enemy's stats at a level.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scaled {
    pub name: String,
    pub faction: String,
    pub level: f64,
    pub eximus: bool,
    pub health: f64,
    pub shield: f64,
    pub armor: f64,
    pub overguard: f64,
    pub head_multiplier: Option<f64>,
}

pub fn scale(enemy: &Enemy, level: f64, eximus: bool, steel_path: bool, rules: &mut RulesUsed) -> Scaled {
    rules.add("enemy.scaling_curves");
    let q = level - enemy.base_level.value;
    let base_shield = enemy.shield.as_ref().map(|s| s.value).unwrap_or(0.0);
    let base_armor = enemy.armor.as_ref().map(|s| s.value).unwrap_or(0.0);
    let mut base_health = enemy.health.value;
    let mut shield_base = base_shield;
    if eximus {
        rules.add("enemy.eximus_base");
        let b = enemy.eximus_health.as_ref().map(|v| v.value).unwrap_or(base_health);
        base_health = eximus_health(b, level, base_armor > 0.0 || base_shield > 0.0);
        shield_base = eximus_shield(base_shield, level);
    }
    let f32m = |base: f64, m: f32| f64::from(base as f32 * m);
    let mut health = f32m(base_health, health_curves(&enemy.faction).multiplier(q));
    let mut shield = f32m(shield_base, shield_curves(&enemy.faction).multiplier(q));
    let mut armor = 0.0;
    if base_armor > 0.0 {
        rules.add("enemy.armor_cap");
        armor = f32m(base_armor, ARMOR.multiplier(q)).clamp(ARMOR_MIN, ARMOR_CAP);
    }
    let og_base = enemy.overguard.as_ref().map(|v| v.value).unwrap_or(if eximus { EXIMUS_OVERGUARD } else { 0.0 });
    let overguard = if og_base > 0.0 {
        rules.add("enemy.overguard");
        f32m(og_base, OVERGUARD.multiplier(level - 1.0))
    } else {
        0.0
    };
    if steel_path {
        rules.add("enemy.steel_path");
        health *= STEEL_PATH_MULTIPLIER;
        shield *= STEEL_PATH_MULTIPLIER;
    }
    Scaled {
        name: enemy.name.clone(),
        faction: enemy.faction.clone(),
        level,
        eximus,
        health,
        shield,
        armor,
        overguard,
        head_multiplier: enemy.head_multiplier(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f64_curve(c: f64, e: f64, q: f64) -> f64 {
        c * q.powf(e)
    }

    #[test]
    fn curves_match_endpoints_and_blend() {
        let h = health_curves("Grineer");
        // Below the blend range the lower curve alone applies.
        for q in [0.0, 1.0, 10.0, 50.0, 70.0] {
            let want = 1.0 + f64_curve(0.015, 2.12, q);
            assert!((f64::from(h.multiplier(q)) - want).abs() / want < 1e-5, "q={q}");
        }
        // Above it, the upper curve.
        for q in [80.0, 100.0, 500.0] {
            let want = 1.0 + f64_curve(10.7332, 0.72, q);
            assert!((f64::from(h.multiplier(q)) - want).abs() / want < 1e-5, "q={q}");
        }
        // Halfway: smoothstep weight 0.5.
        let (g1, g2) = (f64_curve(0.015, 2.12, 75.0), f64_curve(10.7332, 0.72, 75.0));
        let want = 1.0 + g1 + (g2 - g1) * 0.5;
        assert!((f64::from(h.multiplier(75.0)) - want).abs() / want < 1e-5);
        assert_eq!(h.multiplier(-5.0), 1.0);
    }

    #[test]
    fn eximus_health_steps() {
        // Base 300 with armor: max(330, 0.25 × 1200 × factor).
        assert!((eximus_health(300.0, 10.0, true) - 330.0).abs() < 1e-9);
        assert!((eximus_health(300.0, 30.0, true) - 300.0 * 1.875).abs() < 1e-9);
        assert!((eximus_health(300.0, 200.0, true) - 1800.0).abs() < 1e-9);
        assert!((eximus_health(300.0, 200.0, false) - 2700.0).abs() < 1e-9);
        assert!((eximus_shield(100.0, 10.0) - 110.0).abs() < 1e-9);
        assert!((eximus_shield(100.0, 75.0) - 525.0).abs() < 1e-9);
    }

    #[test]
    fn faction_keys() {
        assert_eq!(faction_key("Kuva Grineer"), "grineer");
        assert_eq!(faction_key("Corpus Amalgam"), "corpus");
        assert_eq!(faction_key("The Murmur"), "murmur");
        assert_eq!(faction_key("Orokin"), "corrupted");
        assert!(!faction_listed("Narmer"));
    }

    #[test]
    fn damage_scaling() {
        // Default curve: 1 + 0.015 × 99^1.55 at level 100 from base 1.
        let want = 1.0 + 0.015 * 99f64.powf(1.55);
        assert!((damage_multiplier("Sentient", 99.0) - want).abs() < 1e-9);
        assert!((damage_multiplier("Infested", 99.0) - 3.0 * want).abs() < 1e-9);
        // Grineer: ×2 on the blended curve; above q = 25 the upper curve alone.
        let up = 1.0 + 0.0075 * 99f64.powf(1.55);
        assert!((damage_multiplier("Grineer", 99.0) - 2.0 * up).abs() / up < 1e-5);
        let low = 1.0 + 0.015;
        assert!((damage_multiplier("Kuva Grineer", 1.0) - 2.0 * low).abs() < 1e-5);
        assert_eq!(damage_multiplier("Corpus", 0.0), 2.0);
    }
}
