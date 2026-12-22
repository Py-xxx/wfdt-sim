//! Merging sources into typed records with provenance per field.
//!
//! For every field, each source offers a value (or nothing). The source
//! with the highest precedence (`SourceKind` order) wins; the winning
//! document is recorded in `field_provenance`; if another source offered a
//! value that does not agree, a `Conflict` is logged.

mod arcanes;
mod companions;
mod enemies;
mod frames;
mod mods;
mod weapons;

pub use arcanes::merge_arcanes;
pub use companions::merge_companions;
pub use enemies::merge_enemies;
pub use frames::merge_frames;
pub use mods::merge_mods;
pub use weapons::merge_weapons;

use serde::Serialize;
use std::collections::BTreeMap;
use wf_core::num::approx_eq;
use wf_core::*;

/// Whether two values from different sources count as the same.
pub trait Agree {
    fn agree(&self, other: &Self) -> bool;
}

impl Agree for f64 {
    fn agree(&self, o: &Self) -> bool {
        approx_eq(*self, *o)
    }
}

macro_rules! agree_by_eq {
    ($($t:ty),*) => { $(impl Agree for $t { fn agree(&self, o: &Self) -> bool { self == o } })* };
}
agree_by_eq!(u32, i32, bool, String, WeaponSlot, TriggerType, Polarity, Rarity, ShotType, ReloadStyle);

impl<T: Agree> Agree for Vec<T> {
    fn agree(&self, o: &Self) -> bool {
        self.len() == o.len() && self.iter().zip(o).all(|(a, b)| a.agree(b))
    }
}

impl Agree for DamageMap {
    fn agree(&self, o: &Self) -> bool {
        self.keys()
            .chain(o.keys())
            .all(|k| approx_eq(self.get(k).copied().unwrap_or(0.0), o.get(k).copied().unwrap_or(0.0)))
    }
}

impl Agree for Falloff {
    fn agree(&self, o: &Self) -> bool {
        approx_eq(self.start, o.start) && approx_eq(self.end, o.end) && approx_eq(self.reduction, o.reduction)
    }
}

impl Agree for Burst {
    fn agree(&self, o: &Self) -> bool {
        approx_eq(self.count, o.count) && self.delay.zip(o.delay).is_none_or(|(a, b)| approx_eq(a, b))
    }
}

/// Collects provenance and conflicts while records are built.
#[derive(Debug, Default)]
pub struct Ctx {
    pub provenance: Vec<FieldProvenance>,
    pub conflicts: Vec<Conflict>,
    pub notes: Vec<String>,
}

impl Ctx {
    /// Picks the winning value for one field and records where it came from.
    pub fn pick<T: Agree + Serialize + Clone>(
        &mut self,
        kind: EntityKind,
        id: &ItemId,
        field: &str,
        candidates: Vec<(&SourceRef, Option<T>)>,
    ) -> Option<Sourced<T>> {
        self.pick_ordered(kind, id, field, candidates, None)
    }

    /// `pick` with an explicit precedence for this field instead of the
    /// default `SourceKind` order. Used where a source does not hold the
    /// same quantity (see `ATTACK_PRECEDENCE`).
    pub fn pick_ordered<T: Agree + Serialize + Clone>(
        &mut self,
        kind: EntityKind,
        id: &ItemId,
        field: &str,
        candidates: Vec<(&SourceRef, Option<T>)>,
        order: Option<&[SourceKind]>,
    ) -> Option<Sourced<T>> {
        let mut present: Vec<(&SourceRef, T)> = candidates.into_iter().filter_map(|(s, v)| v.map(|v| (s, v))).collect();
        if present.is_empty() {
            return None;
        }
        match order {
            Some(o) => present.sort_by_key(|(s, _)| o.iter().position(|k| *k == s.kind).unwrap_or(usize::MAX)),
            None => present.sort_by_key(|(s, _)| s.kind),
        }
        let (winner_src, winner) = (present[0].0.clone(), present[0].1.clone());
        let json = |v: &T| serde_json::to_value(v).unwrap_or(serde_json::Value::Null);
        self.provenance.push(FieldProvenance {
            entity: id.clone(),
            kind,
            field: field.to_string(),
            chosen: winner_src.clone(),
            value: json(&winner),
        });
        if present.iter().skip(1).any(|(_, v)| !winner.agree(v)) {
            self.conflicts.push(Conflict {
                entity: id.clone(),
                kind,
                field: field.to_string(),
                values: present.iter().map(|(s, v)| ((*s).clone(), json(v))).collect(),
                resolution: winner_src.kind,
            });
        }
        Some(Sourced::new(winner, winner_src.kind))
    }

    /// `pick` for a field that must exist; falls back to `default` from `src`.
    pub fn pick_or<T: Agree + Serialize + Clone>(
        &mut self,
        kind: EntityKind,
        id: &ItemId,
        field: &str,
        candidates: Vec<(&SourceRef, Option<T>)>,
        src: &SourceRef,
        default: T,
    ) -> Sourced<T> {
        match self.pick(kind, id, field, candidates) {
            Some(v) => v,
            None => self.pick(kind, id, field, vec![(src, Some(default))]).expect("default present"),
        }
    }
}

/// Precedence for per-attack stats. The Public Export has no attack-level
/// data: its damage, fire rate and chances summarise the weapon's main fire
/// mode (a rocket's impact and explosion summed, a burst weapon's cycle
/// rate). The wiki records each attack separately, so it is preferred for
/// attack fields; the export value is still compared and any disagreement
/// is logged as a conflict. Measured and manual values still win.
pub const ATTACK_PRECEDENCE: &[SourceKind] =
    &[SourceKind::Measured, SourceKind::Manual, SourceKind::Wiki, SourceKind::PublicExport, SourceKind::ThirdParty];

/// Merge output for one import.
#[derive(Debug, Default)]
pub struct Merged {
    pub weapons: Vec<Weapon>,
    pub mods: Vec<Mod>,
    pub warframes: Vec<Warframe>,
    pub enemies: Vec<Enemy>,
    pub companions: Vec<Companion>,
    pub ctx: Ctx,
    pub source_records: Vec<wf_store::SourceRecord>,
}

/// Wiki entries keyed for joining.
pub(crate) struct WikiIndex<'a> {
    /// By `InternalName` (first entry when several share one).
    pub by_id: BTreeMap<String, &'a crate::wiki::WikiEntry>,
    /// Entries without an `InternalName`.
    pub no_id: Vec<&'a crate::wiki::WikiEntry>,
    /// Further entries sharing an `InternalName` (an archgun's atmosphere
    /// variant, a kitgun chamber's secondary variant). Each becomes its own
    /// record with id `<InternalName>#<wiki key>`.
    pub variants: Vec<(String, &'a crate::wiki::WikiEntry)>,
}

/// Indexes wiki entries by `InternalName`, skipping `_IgnoreEntry` rows.
pub(crate) fn index_wiki<'a>(
    entries: &'a [crate::wiki::WikiEntry],
    notes: &mut Vec<String>,
    what: &str,
) -> WikiIndex<'a> {
    let mut idx = WikiIndex { by_id: BTreeMap::new(), no_id: Vec::new(), variants: Vec::new() };
    let mut ignored = 0;
    for e in entries {
        if crate::value::boolean(&e.value, "_IgnoreEntry") == Some(true) {
            ignored += 1;
            continue;
        }
        match crate::value::string(&e.value, "InternalName").filter(|s| !s.is_empty()) {
            Some(id) => {
                if idx.by_id.contains_key(&id) {
                    idx.variants.push((format!("{id}#{}", e.key), e));
                } else {
                    idx.by_id.insert(id, e);
                }
            }
            None => idx.no_id.push(e),
        }
    }
    if ignored > 0 {
        notes.push(format!("wiki {what}: skipped {ignored} entries marked _IgnoreEntry"));
    }
    if !idx.variants.is_empty() {
        let examples: Vec<&str> = idx.variants.iter().take(3).map(|(_, e)| e.key.as_str()).collect();
        notes.push(format!(
            "wiki {what}: {} entries share an InternalName with another entry; kept as variants with id <InternalName>#<name> (e.g. {})",
            idx.variants.len(),
            examples.join(", ")
        ));
    }
    idx
}

/// Candidate list for a field offered by the export and/or the wiki.
pub(crate) fn two<'a, T>(
    es: Option<&'a SourceRef>,
    ws: Option<&'a SourceRef>,
    export: Option<T>,
    wiki: Option<T>,
) -> Vec<(&'a SourceRef, Option<T>)> {
    let mut c = Vec::new();
    if let Some(s) = es {
        c.push((s, export));
    }
    if let Some(s) = ws {
        c.push((s, wiki));
    }
    c
}
