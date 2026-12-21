//! The enemy side of a hit: faction, armor, status stacks already on it,
//! and where the hit lands. Enemies are not imported yet, so callers
//! describe the target directly.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wf_core::DamageType;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Target {
    /// Faction as the wiki's damage table names it: Grineer, Kuva Grineer,
    /// Corpus, Corpus Amalgam, Infested, Infested Deimos, Orokin, Sentient,
    /// Fornax Drowners, Narmer, The Murmur, Zariman, Scaldra, Techrot,
    /// Anarchs, Sump Dazannah, Tenno. `None` = no faction modifiers.
    #[serde(default)]
    pub faction: Option<String>,
    /// Current armor before any strips.
    #[serde(default)]
    pub armor: f64,
    /// Fraction of total armor removed by abilities and mods (0..1).
    #[serde(default)]
    pub armor_strip: f64,
    #[serde(default)]
    pub statuses: Statuses,
    #[serde(default)]
    pub location: Location,
    /// Bosses cap Blast at 4 stacks.
    #[serde(default)]
    pub boss: bool,
    /// Replace the faction table's modifier for these types (×, so 1.5 = weak).
    #[serde(default)]
    pub type_modifiers: BTreeMap<DamageType, f64>,
    /// For AoE attacks: this target is not the one the shot hit directly
    /// (explosions give Condition Overload bonuses to the direct target only).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub splash: bool,
}

/// Status stacks already on the target.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Statuses {
    pub viral: u32,
    pub magnetic: u32,
    pub corrosive: u32,
    pub heat: bool,
    pub cold: u32,
    pub puncture: u32,
    pub tau: u32,
    /// Other status types present (for "per Status Type" bonuses).
    pub other_types: u32,
}

impl Statuses {
    /// Number of different status effects on the target.
    pub fn distinct_types(&self) -> u32 {
        [self.viral, self.magnetic, self.corrosive, u32::from(self.heat), self.cold, self.puncture, self.tau]
            .iter()
            .filter(|&&n| n > 0)
            .count() as u32
            + self.other_types
    }

    /// Health damage multiplier from Viral: +100%, +25% per further stack, max 10.
    pub fn viral_multiplier(&self) -> f64 {
        stack_amp(self.viral)
    }

    /// Shield/Overguard damage multiplier from Magnetic.
    pub fn magnetic_multiplier(&self) -> f64 {
        stack_amp(self.magnetic)
    }

    /// Fraction of armor removed by Corrosive: 26% + 6% per further stack, max 80%.
    pub fn corrosive_strip(&self) -> f64 {
        match self.corrosive.min(10) {
            0 => 0.0,
            n => 0.26 + 0.06 * f64::from(n - 1),
        }
    }

    /// Flat critical multiplier from Cold stacks.
    pub fn cold_crit_damage(&self) -> f64 {
        match self.cold {
            0 => 0.0,
            n if n >= 10 => 1.0,
            n => 0.1 + 0.05 * f64::from(n.min(9) - 1),
        }
    }

    /// Flat critical chance from Puncture stacks.
    pub fn puncture_crit_chance(&self) -> f64 {
        0.05 * f64::from(self.puncture.min(5))
    }

    /// Status chance multiplier from Tau stacks.
    pub fn tau_multiplier(&self) -> f64 {
        1.0 + 0.1 * f64::from(self.tau.min(10))
    }
}

fn stack_amp(n: u32) -> f64 {
    match n.min(10) {
        0 => 1.0,
        n => 2.0 + 0.25 * f64::from(n - 1),
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    #[default]
    Body,
    /// A head: weak point and headshot.
    Head,
    /// A weak point that is not a head (backpacks, glue sacs).
    WeakPoint,
    /// A Crystallize growth: not a weak point; sets crit chance
    /// (`ability.crystallize`).
    Growth,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Location {
    pub part: Part,
    /// Built-in part multiplier; defaults to 1 for a body, 3 for heads
    /// (1.5 for The Murmur and Techrot), 1 for other weak points.
    pub multiplier: Option<f64>,
    /// Whether a crit here is a critical headshot; defaults to true on heads
    /// except Corpus.
    pub headcrit: Option<bool>,
    /// Critical multiplier factor on a headcrit (2 for most enemies).
    pub headcrit_multiplier: Option<f64>,
    /// Weak points that raise crit tiers (Scaldra backpacks): tiers added.
    pub crit_promotion: u32,
}

impl Target {
    pub fn faction_family(&self) -> Option<&str> {
        self.faction.as_deref().map(family)
    }

    /// Damage-type modifier against this target's faction.
    pub fn type_modifier(&self, dt: &DamageType) -> f64 {
        if let Some(m) = self.type_modifiers.get(dt) {
            return *m;
        }
        let Some(f) = self.faction.as_deref() else {
            return 1.0;
        };
        let f = canonical_faction(f);
        let dt = dt.as_str();
        FACTION_MODIFIERS.iter().find(|(fac, t, _)| *fac == f && *t == dt).map(|(_, _, m)| *m).unwrap_or(1.0)
    }

    /// Does a mod's "Damage to X" apply to this target?
    pub fn faction_bonus_applies(&self, mod_faction: &str) -> bool {
        match self.faction.as_deref() {
            Some(f) => {
                family(f).eq_ignore_ascii_case(canonical_faction(mod_faction))
                    || family(f).eq_ignore_ascii_case(family(mod_faction))
            }
            None => false,
        }
    }

    pub fn part_multiplier(&self) -> f64 {
        if let Some(m) = self.location.multiplier {
            return m;
        }
        match self.location.part {
            Part::Head => match self.faction.as_deref().map(canonical_faction) {
                Some("The Murmur") | Some("Techrot") => 1.5,
                _ => 3.0,
            },
            Part::Body | Part::WeakPoint | Part::Growth => 1.0,
        }
    }

    pub fn is_headcrit(&self) -> bool {
        if self.location.part != Part::Head {
            return self.location.headcrit.unwrap_or(false);
        }
        self.location.headcrit.unwrap_or_else(|| self.faction_family() != Some("Corpus"))
    }

    /// Armor after strips: total-armor strips, then Corrosive and Heat on
    /// what remains.
    pub fn net_armor(&self) -> f64 {
        self.net_armor_with(false)
    }

    /// Net armor; `additive` sums the strips instead of multiplying them
    /// (the `additive` alternative of rule defense.armor_strip).
    pub fn net_armor_with(&self, additive: bool) -> f64 {
        let ability = self.armor_strip.clamp(0.0, 1.0);
        let corrosive = self.statuses.corrosive_strip();
        let heat = if self.statuses.heat { 0.5 } else { 0.0 };
        let a = if additive {
            self.armor * (1.0 - (ability + corrosive + heat)).max(0.0)
        } else {
            self.armor * (1.0 - ability) * (1.0 - corrosive) * (1.0 - heat)
        };
        a.max(0.0)
    }

    /// Health damage multiplier from armor.
    pub fn armor_multiplier(&self) -> f64 {
        self.armor_multiplier_with(false)
    }

    pub fn armor_multiplier_with(&self, additive: bool) -> f64 {
        let ar = self.net_armor_with(additive);
        if ar <= 0.0 {
            1.0
        } else if ar <= 2700.0 {
            1.0 - 0.9 * (ar / 2700.0).sqrt()
        } else {
            1.0 - ar / (ar + 300.0)
        }
    }
}

/// Table names for factions written in other ways.
fn canonical_faction(f: &str) -> &str {
    match f.trim() {
        "Murmur" | "the murmur" | "murmur" => "The Murmur",
        "Corrupted" => "Orokin",
        "Sentients" => "Sentient",
        other => other,
    }
}

/// The faction a faction-damage mod targets: Kuva Grineer count as
/// Grineer, Corpus Amalgam as Corpus, Infested Deimos as Infested, Fornax
/// Drowners as Sentient.
fn family(f: &str) -> &str {
    match canonical_faction(f) {
        "Kuva Grineer" => "Grineer",
        "Corpus Amalgam" => "Corpus",
        "Infested Deimos" => "Infested",
        "Fornax Drowners" => "Sentient",
        "The Murmur" => "Murmur",
        other => other,
    }
}

/// Generated from https://wiki.warframe.com/w/Damage/Overview_Table (Update 36+ values).
pub const FACTION_MODIFIERS: &[(&str, &str, f64)] = &[
    ("Grineer", "Impact", 1.5),
    ("Kuva Grineer", "Impact", 1.5),
    ("Scaldra", "Impact", 1.5),
    ("Anarchs", "Impact", 1.5),
    ("Sump Dazannah", "Impact", 1.5),
    ("Corpus", "Puncture", 1.5),
    ("Orokin", "Puncture", 1.5),
    ("Infested", "Slash", 1.5),
    ("Narmer", "Slash", 1.5),
    ("Sentient", "Cold", 1.5),
    ("Fornax Drowners", "Cold", 1.5),
    ("Techrot", "Cold", 0.5),
    ("Corpus Amalgam", "Electricity", 1.5),
    ("Fornax Drowners", "Electricity", 1.5),
    ("The Murmur", "Electricity", 1.5),
    ("Anarchs", "Electricity", 1.5),
    ("Kuva Grineer", "Heat", 0.5),
    ("Infested", "Heat", 1.5),
    ("Fornax Drowners", "Toxin", 0.5),
    ("Narmer", "Toxin", 1.5),
    ("Corpus Amalgam", "Blast", 0.5),
    ("Infested Deimos", "Blast", 1.5),
    ("Grineer", "Corrosive", 1.5),
    ("Kuva Grineer", "Corrosive", 1.5),
    ("Sentient", "Corrosive", 0.5),
    ("Scaldra", "Corrosive", 1.5),
    ("Infested Deimos", "Gas", 1.5),
    ("Scaldra", "Gas", 0.5),
    ("Techrot", "Gas", 1.5),
    ("Corpus", "Magnetic", 1.5),
    ("Corpus Amalgam", "Magnetic", 1.5),
    ("Narmer", "Magnetic", 0.5),
    ("Techrot", "Magnetic", 1.5),
    ("Orokin", "Radiation", 0.5),
    ("Sentient", "Radiation", 1.5),
    ("The Murmur", "Radiation", 1.5),
    ("Anarchs", "Radiation", 0.5),
    ("Sump Dazannah", "Radiation", 0.5),
    ("Infested Deimos", "Viral", 0.5),
    ("Orokin", "Viral", 1.5),
    ("The Murmur", "Viral", 0.5),
    ("Zariman", "Void", 1.5),
    ("Sump Dazannah", "Tau", 1.5),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn t(faction: &str) -> Target {
        Target { faction: Some(faction.into()), ..Default::default() }
    }

    #[test]
    fn table_lookups() {
        assert_eq!(t("Infested").type_modifier(&DamageType::Slash), 1.5);
        assert_eq!(t("Infested").type_modifier(&DamageType::Heat), 1.5);
        assert_eq!(t("Infested").type_modifier(&DamageType::Viral), 1.0);
        assert_eq!(t("Kuva Grineer").type_modifier(&DamageType::Heat), 0.5);
        assert_eq!(t("Murmur").type_modifier(&DamageType::Radiation), 1.5);
    }

    #[test]
    fn faction_mods_reach_variants_only() {
        assert!(t("Kuva Grineer").faction_bonus_applies("Grineer"));
        assert!(t("Grineer").faction_bonus_applies("Grineer"));
        assert!(!t("Narmer").faction_bonus_applies("Grineer"));
        assert!(t("Fornax Drowners").faction_bonus_applies("Sentient"));
        assert!(t("The Murmur").faction_bonus_applies("Murmur"));
    }

    #[test]
    fn stacks() {
        let s = Statuses { viral: 10, corrosive: 10, magnetic: 1, cold: 9, puncture: 7, ..Default::default() };
        assert_eq!(s.viral_multiplier(), 4.25);
        assert_eq!(s.magnetic_multiplier(), 2.0);
        assert!((s.corrosive_strip() - 0.8).abs() < 1e-12);
        assert!((s.cold_crit_damage() - 0.5).abs() < 1e-12);
        assert_eq!(s.puncture_crit_chance(), 0.25);
    }

    #[test]
    fn armor_curve() {
        let mut t = Target { armor: 2700.0, ..Default::default() };
        assert!((t.armor_multiplier() - 0.1).abs() < 1e-12);
        t.armor = 300.0;
        assert!((t.armor_multiplier() - (1.0 - 0.9 * (300.0f64 / 2700.0).sqrt())).abs() < 1e-12);
        t.armor = 3000.0;
        assert!((t.armor_multiplier() - 0.0909090909).abs() < 1e-9);
        t.statuses.heat = true;
        t.armor = 1000.0;
        assert_eq!(t.net_armor(), 500.0);
    }
}
