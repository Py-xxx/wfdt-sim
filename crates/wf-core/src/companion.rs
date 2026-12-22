//! Companions: sentinels, MOAs, hounds and beasts (Kubrows, Kavats,
//! Vulpaphylas, Predasites). Their weapons are ordinary weapons (slot
//! `Companion`); a beast's claws are the weapon named in its `Attacks`.

use crate::enums::Polarity;
use crate::source::{ItemId, Sourced};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionKind {
    Sentinel,
    Moa,
    Hound,
    Kubrow,
    Kavat,
    Vulpaphyla,
    Predasite,
    Other,
}

impl CompanionKind {
    pub fn parse(s: &str) -> CompanionKind {
        match s.trim().to_ascii_lowercase().as_str() {
            "sentinel" => CompanionKind::Sentinel,
            "moa" => CompanionKind::Moa,
            "hound" => CompanionKind::Hound,
            "kubrow" => CompanionKind::Kubrow,
            "kavat" => CompanionKind::Kavat,
            "vulpaphyla" => CompanionKind::Vulpaphyla,
            "predasite" => CompanionKind::Predasite,
            _ => CompanionKind::Other,
        }
    }

    /// Robotic companions carry an equipped weapon; beasts fight with claws.
    pub fn robotic(self) -> bool {
        matches!(self, CompanionKind::Sentinel | CompanionKind::Moa | CompanionKind::Hound)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            CompanionKind::Sentinel => "sentinel",
            CompanionKind::Moa => "moa",
            CompanionKind::Hound => "hound",
            CompanionKind::Kubrow => "kubrow",
            CompanionKind::Kavat => "kavat",
            CompanionKind::Vulpaphyla => "vulpaphyla",
            CompanionKind::Predasite => "predasite",
            CompanionKind::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Companion {
    pub id: ItemId,
    pub name: String,
    pub kind: CompanionKind,
    /// Base stats at rank 0. Modular companions (hounds, MOAs) list none:
    /// their parts set them.
    pub health: Option<Sourced<f64>>,
    pub shield: Option<Sourced<f64>>,
    pub armor: Option<Sourced<f64>>,
    pub energy: Option<Sourced<f64>>,
    pub polarities: Vec<Polarity>,
    /// `KAVAT_MOD`, `SENTINEL_MOD`...: which mods fit.
    pub compat_tags: Vec<String>,
    /// A beast's claws: the weapon named by its wiki `Attacks`.
    pub claws: Option<String>,
    pub extra: BTreeMap<String, serde_json::Value>,
}
