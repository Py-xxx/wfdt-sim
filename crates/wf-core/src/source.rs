//! Identity, sources and provenance.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Stable identity of any game item: the Public Export `uniqueName`
/// (e.g. `/Lotus/Weapons/Tenno/Rifle/Rifle`). The wiki carries the same
/// value as `InternalName`, which is how the two sources are joined.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(pub String);

impl ItemId {
    pub fn new(s: impl Into<String>) -> Self {
        ItemId(s.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Where a value came from. The derived `Ord` is the precedence order:
/// a smaller value beats a larger one when sources disagree
/// (measured > manual > official export > wiki > third party).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Measured,
    Manual,
    PublicExport,
    Wiki,
    ThirdParty,
}

impl SourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SourceKind::Measured => "measured",
            SourceKind::Manual => "manual",
            SourceKind::PublicExport => "public_export",
            SourceKind::Wiki => "wiki",
            SourceKind::ThirdParty => "third_party",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "measured" => SourceKind::Measured,
            "manual" => SourceKind::Manual,
            "public_export" => SourceKind::PublicExport,
            "wiki" => SourceKind::Wiki,
            "third_party" => SourceKind::ThirdParty,
            _ => return None,
        })
    }

    /// True when content from this source is CC BY-SA and needs attribution.
    pub fn needs_attribution(&self) -> bool {
        matches!(self, SourceKind::Wiki)
    }
}

impl fmt::Display for SourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A specific source document: the kind plus a locator that pins the exact
/// version, e.g. `ExportWeapons_en.json!00_CoKz...` or
/// `Module:Weapons/data/primary@2825505`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceRef {
    pub kind: SourceKind,
    pub locator: String,
}

impl SourceRef {
    pub fn new(kind: SourceKind, locator: impl Into<String>) -> Self {
        SourceRef { kind, locator: locator.into() }
    }
}

/// A merged value with the kind of source that won. The exact document
/// (locator) and any disagreement live in the store's `field_provenance`
/// and `conflicts` tables, so records stay compact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sourced<T> {
    pub value: T,
    pub source: SourceKind,
}

impl<T> Sourced<T> {
    pub fn new(value: T, source: SourceKind) -> Self {
        Sourced { value, source }
    }
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Sourced<U> {
        Sourced { value: f(self.value), source: self.source }
    }
}

impl<T> std::ops::Deref for Sourced<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

/// What kind of record a provenance row or conflict belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Weapon,
    Mod,
    Warframe,
    Enemy,
    Companion,
}

impl EntityKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EntityKind::Weapon => "weapon",
            EntityKind::Mod => "mod",
            EntityKind::Warframe => "warframe",
            EntityKind::Enemy => "enemy",
            EntityKind::Companion => "companion",
        }
    }
}

/// Which source document supplied one field of one merged record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldProvenance {
    pub entity: ItemId,
    pub kind: EntityKind,
    /// Path inside the record, e.g. `magazine` or `attacks[1].crit_chance`.
    pub field: String,
    pub chosen: SourceRef,
    pub value: serde_json::Value,
}

/// Two or more sources gave different values for the same field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Conflict {
    pub entity: ItemId,
    pub kind: EntityKind,
    pub field: String,
    pub values: Vec<(SourceRef, serde_json::Value)>,
    /// The source whose value was kept.
    pub resolution: SourceKind,
}

/// One import of the game data. Every merged record belongs to exactly one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataVersion {
    pub id: i64,
    pub created_at: String,
    /// Hash over the Public Export index content; changes with every game update.
    pub index_hash: String,
    /// Manifest file name -> hash, as listed in the index.
    pub manifest_hashes: std::collections::BTreeMap<String, String>,
    /// Wiki page -> revision id.
    pub wiki_revisions: std::collections::BTreeMap<String, String>,
}
