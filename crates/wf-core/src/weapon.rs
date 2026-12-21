use crate::enums::{DamageType, Polarity, ReloadStyle, ShotType, TriggerType, WeaponSlot};
use crate::source::{ItemId, Sourced};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Damage per type for one projectile or pellet. Zero entries are not stored.
pub type DamageMap = BTreeMap<DamageType, f64>;

pub fn total_damage(d: &DamageMap) -> f64 {
    d.values().sum()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weapon {
    pub id: ItemId,
    pub name: String,
    pub slot: Sourced<WeaponSlot>,
    /// Wiki class: Rifle, Shotgun, Bow, Pistol, Exalted Weapon, Nikana, ...
    pub class: Option<Sourced<String>>,
    /// Main trigger (first mode).
    pub trigger: Option<Sourced<TriggerType>>,
    /// All modes when the weapon has several (`Auto / Semi`).
    pub trigger_modes: Vec<TriggerType>,
    pub magazine: Option<Sourced<f64>>,
    pub reload_time: Option<Sourced<f64>>,
    pub reload_style: Sourced<ReloadStyle>,
    pub ammo_max: Option<Sourced<f64>>,
    pub ammo_pickup: Option<Sourced<f64>>,
    /// Riven disposition (`omegaAttenuation` in the export).
    pub disposition: Option<Sourced<f64>>,
    pub mastery: Option<Sourced<u32>>,
    /// Shots needed to reach full fire rate on spool-up weapons.
    pub spool: Option<Sourced<f64>>,
    pub polarities: Sourced<Vec<Polarity>>,
    pub exilus_polarity: Option<Sourced<Polarity>>,
    pub stance_polarity: Option<Sourced<Polarity>>,
    /// Wiki compatibility tags (e.g. `ASSAULT_AMMO`, `POWER_WEAPON`).
    pub compat_tags: Sourced<Vec<String>>,
    pub traits: Vec<String>,
    /// Incarnon charges gained per hit, when the weapon has an Incarnon form.
    pub incarnon_charge_gain: Option<Sourced<f64>>,
    pub attacks: Vec<Attack>,
    /// Source fields with no typed home yet, keyed `export.<field>` / `wiki.<field>`.
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Weapon {
    pub fn has_incarnon(&self) -> bool {
        self.attacks.iter().any(|a| a.form == AttackForm::Incarnon)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackForm {
    Normal,
    Incarnon,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Burst {
    pub count: f64,
    pub delay: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Falloff {
    pub start: f64,
    pub end: f64,
    /// Fraction of damage removed at `end` (wiki `Reduction`).
    pub reduction: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attack {
    pub name: String,
    /// 0-based position in the weapon's attack list.
    pub index: u32,
    pub form: AttackForm,
    /// Index of the attack this one is part of (an AoE that follows a hit).
    pub parent: Option<u32>,
    pub trigger: Option<Sourced<TriggerType>>,
    pub shot_type: Option<Sourced<ShotType>>,
    /// Damage of one projectile or pellet.
    pub damage: Sourced<DamageMap>,
    pub crit_chance: Option<Sourced<f64>>,
    pub crit_multiplier: Option<Sourced<f64>>,
    pub status_chance: Option<Sourced<f64>>,
    /// Shots per second (attacks per second for melee).
    pub fire_rate: Option<Sourced<f64>>,
    /// Pellets per shot.
    pub multishot: Option<Sourced<f64>>,
    pub ammo_cost: Option<Sourced<f64>>,
    pub burst: Option<Sourced<Burst>>,
    pub charge_time: Option<Sourced<f64>>,
    pub falloff: Option<Sourced<Falloff>>,
    pub punch_through: Option<Sourced<f64>>,
    /// Projectile speed in m/s; `None` for hitscan.
    pub projectile_speed: Option<Sourced<f64>>,
    /// Range, or radius for AoE attacks.
    pub range: Option<Sourced<f64>>,
    /// Guaranteed procs on hit (damage types or effects like `Lifted`).
    pub forced_procs: Vec<String>,
    pub extra_headshot_damage: Option<Sourced<f64>>,
    pub explosion_delay: Option<Sourced<f64>>,
    pub incarnon_charges: Option<Sourced<f64>>,
    pub extra: BTreeMap<String, serde_json::Value>,
}
