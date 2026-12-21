use crate::enums::Polarity;
use crate::source::{ItemId, Sourced};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameKind {
    Warframe,
    Archwing,
    Necramech,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warframe {
    pub id: ItemId,
    pub name: String,
    pub kind: FrameKind,
    /// Base stats at rank 0.
    pub health: Sourced<f64>,
    pub shield: Sourced<f64>,
    pub armor: Sourced<f64>,
    pub energy: Sourced<f64>,
    pub sprint_speed: Option<Sourced<f64>>,
    pub initial_energy: Option<Sourced<f64>>,
    /// Rank-30 values where the wiki lists them explicitly.
    pub health_rank30: Option<Sourced<f64>>,
    pub shield_rank30: Option<Sourced<f64>>,
    pub energy_rank30: Option<Sourced<f64>>,
    pub mastery: Option<Sourced<u32>>,
    pub aura_polarity: Option<Sourced<Polarity>>,
    pub exilus_polarity: Option<Sourced<Polarity>>,
    pub polarities: Sourced<Vec<Polarity>>,
    pub abilities: Vec<AbilityRef>,
    /// Passive text with numbers filled in (wiki), or the export template.
    pub passive: Option<Sourced<String>>,
    /// Ability Helminth can take from this frame.
    pub subsumed: Option<String>,
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// An ability by name and id. Numbers and behaviour come later as scripts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilityRef {
    pub id: Option<ItemId>,
    pub name: String,
    pub description: Option<String>,
}
