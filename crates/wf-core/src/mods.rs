use crate::enums::{DamageType, Polarity, Rarity};
use crate::source::{ItemId, Sourced};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mod {
    pub id: ItemId,
    pub name: String,
    pub polarity: Sourced<Polarity>,
    pub rarity: Sourced<Rarity>,
    /// Capacity cost at rank 0. Negative for auras and stances (they add capacity).
    pub base_drain: Sourced<i32>,
    pub max_rank: Sourced<u32>,
    /// Export `type`: PRIMARY, SECONDARY, MELEE, WARFRAME, AURA, STANCE, ...
    pub mod_type: Option<String>,
    /// Export `compatName`: Rifle, Shotgun, Pistol, WARFRAME, a frame name, ...
    pub compat_name: Option<String>,
    /// Wiki `Type`: the item class the mod fits, as the wiki names it.
    pub wiki_type: Option<String>,
    pub compat_tags: Vec<String>,
    pub incompat_tags: Vec<String>,
    /// Internal upgrade categories (e.g. `WEAPON_DAMAGE_AMOUNT`).
    pub upgrade_types: Vec<String>,
    /// Mods that cannot be equipped together with this one.
    pub incompatible: Vec<ItemId>,
    /// Shared id for every mod in one mutually exclusive family
    /// (Hell's Chamber and Galvanized Hell share one).
    pub conflict_group: Option<String>,
    pub set: Option<ModSetRef>,
    pub is_exilus: bool,
    pub is_augment: bool,
    pub is_flawed: bool,
    pub codex_secret: bool,
    pub description: Option<String>,
    /// One entry per rank, 0..=max_rank.
    pub ranks: Vec<ModRank>,
    /// For arcanes: what they are equipped on, as the wiki names it
    /// (`Secondary`, `Primary`, `Melee`, `Warframe`, ...). `None` for mods.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arcane: Option<String>,
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Mod {
    pub fn max_rank_stats(&self) -> Option<&ModRank> {
        self.ranks.last()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModSetRef {
    pub id: ItemId,
    pub size: Option<u32>,
    /// Set bonus text per number of equipped pieces.
    pub bonus: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModRank {
    pub rank: u32,
    /// The export's text lines for this rank, unchanged.
    pub raw: Vec<String>,
    pub stats: Vec<StatMod>,
}

/// One stat change parsed from a rank's text, e.g. `+165% Damage`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatMod {
    pub stat: Stat,
    /// As a fraction when `percent` (1.65 for +165%), otherwise flat.
    pub value: f64,
    pub percent: bool,
    /// Prefix like `On Kill`, `On Headshot`, `Squad` when the stat is conditional.
    pub condition: Option<String>,
    /// Extra text after the stat (`for 20s. Stacks up to 4x.`), kept until
    /// condition parsing is modelled in Milestone 2.
    pub qualifier: Option<String>,
    pub raw: String,
    /// Chance the effect happens when its condition fires (Arcane Velocity's
    /// `90% chance for ...`); `None` means always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chance: Option<f64>,
}

/// Stats a mod can change. Text that does not match a known stat is kept
/// as `Unparsed` with the original wording, never dropped.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "stat", content = "of", rename_all = "snake_case")]
pub enum Stat {
    Damage,
    Element(DamageType),
    FactionDamage(String),
    Multishot,
    CritChance,
    CritDamage,
    StatusChance,
    StatusDuration,
    FireRate,
    AttackSpeed,
    ReloadSpeed,
    MagazineCapacity,
    AmmoMax,
    PunchThrough,
    ProjectileSpeed,
    Range,
    Zoom,
    Recoil,
    HeadshotDamage,
    HeadshotMultiplier,
    WeakPointDamage,
    StatusDamage,
    FinisherDamage,
    SlamDamage,
    HeavyAttackWindUp,
    Accuracy,
    ShieldRecharge,
    ShieldRechargeDelay,
    /// Health per second (Azure Archon Shard).
    HealthRegen,
    Overguard,
    WeakPointCritChance,
    DirectDamage,
    MeleeDamage,
    HeavyAttackEfficiency,
    InitialCombo,
    ComboDuration,
    Health,
    Shield,
    Armor,
    Energy,
    /// Energy per second (Energy Siphon's "Energy Regen/s").
    EnergyRegen,
    AbilityStrength,
    AbilityDuration,
    AbilityRange,
    AbilityEfficiency,
    CastingSpeed,
    SprintSpeed,
    Resistance(DamageType),
    Unparsed(String),
}
