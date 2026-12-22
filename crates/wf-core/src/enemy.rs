use crate::source::{ItemId, Sourced};
use crate::weapon::DamageMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// An enemy unit's base stats at its base level. Level scaling, Eximus and
/// Steel Path are applied by the simulator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Enemy {
    pub id: ItemId,
    pub name: String,
    /// Grineer, Kuva Grineer, Corpus, ... as the wiki names it.
    pub faction: String,
    /// Wiki `Type`: Ranged, Heavy, Melee, Sniper, Boss, ...
    pub kind: Option<String>,
    pub base_level: Sourced<f64>,
    pub health: Sourced<f64>,
    /// Base health when spawned as an Eximus, where the wiki lists one.
    pub eximus_health: Option<Sourced<f64>>,
    pub shield: Option<Sourced<f64>>,
    pub armor: Option<Sourced<f64>>,
    /// Base Overguard for units that always have it.
    pub overguard: Option<Sourced<f64>>,
    pub affinity: Option<f64>,
    /// Body part multipliers, e.g. `Head` ×3.
    pub body_multipliers: Vec<BodyMultiplier>,
    pub attacks: Vec<EnemyAttack>,
    /// Weapon names from the wiki's `General.Weapons` (blank entries dropped).
    #[serde(default)]
    pub weapons: Vec<String>,
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BodyMultiplier {
    pub part: String,
    pub multiplier: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnemyAttack {
    pub name: String,
    /// Damage per type at the enemy's base level.
    pub damage: DamageMap,
    pub status_chance: Option<f64>,
    pub burst_count: Option<f64>,
    pub multishot: Option<f64>,
}

impl Enemy {
    pub fn head_multiplier(&self) -> Option<f64> {
        self.body_multipliers.iter().find(|b| b.part.eq_ignore_ascii_case("head")).map(|b| b.multiplier)
    }
}
