//! Arcanes: rank stats from the Public Export (`ExportRelicArcane`, entries
//! with `levelStats`), what they are equipped on from the wiki's
//! `Module:Arcane/data` (`Type`). Stored as [`Mod`]s with `arcane` set, so
//! builds and lookups treat them like mods.

use super::Ctx;
use crate::modtext::parse_rank;
use crate::value::*;
use crate::wiki::WikiEntry;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use wf_core::*;
use wf_store::SourceRecord;

const K: EntityKind = EntityKind::Mod;

pub fn merge_arcanes(
    ctx: &mut Ctx,
    export: &[Value],
    export_loc: &str,
    wiki: &[WikiEntry],
    records: &mut Vec<SourceRecord>,
) -> Vec<Mod> {
    let esrc = SourceRef::new(SourceKind::PublicExport, export_loc);
    let wiki_by_id: BTreeMap<String, &WikiEntry> =
        wiki.iter().filter_map(|w| Some((string(&w.value, "InternalName")?.trim().to_string(), w))).collect();
    let wiki_by_name: BTreeMap<String, &WikiEntry> = wiki
        .iter()
        .filter_map(|w| Some((string(&w.value, "Name").unwrap_or_else(|| w.key.clone()).to_ascii_lowercase(), w)))
        .collect();
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut no_type = Vec::new();
    for e in export {
        let (Some(uid), Some(levels)) = (string(e, "uniqueName"), e.get("levelStats").and_then(Value::as_array)) else {
            continue; // relics and other entries
        };
        if !seen.insert(uid.clone()) {
            continue;
        }
        let id = ItemId::new(uid.clone());
        let name = string(e, "name").unwrap_or_else(|| uid.clone());
        // By InternalName; some wiki entries carry an older path, so fall
        // back to the name.
        let w = wiki_by_id.get(&uid).copied().or_else(|| wiki_by_name.get(&name.to_ascii_lowercase()).copied());
        let ranks: Vec<ModRank> = levels
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let raw = strings(r, "stats");
                ModRank { rank: i as u32, stats: parse_rank(&raw), raw }
            })
            .collect();
        let kind = w.and_then(|w| string(&w.value, "Type"));
        if kind.is_none() {
            no_type.push(name.clone());
        }
        ctx.provenance.push(FieldProvenance {
            entity: id.clone(),
            kind: K,
            field: "ranks".into(),
            chosen: esrc.clone(),
            value: serde_json::json!(ranks.len()),
        });
        if let (Some(w), Some(k)) = (w, &kind) {
            ctx.provenance.push(FieldProvenance {
                entity: id.clone(),
                kind: K,
                field: "arcane".into(),
                chosen: SourceRef::new(SourceKind::Wiki, w.locator.clone()),
                value: serde_json::json!(k),
            });
        }
        records.push(SourceRecord {
            source: esrc.clone(),
            key: uid.clone(),
            item_id: Some(id.clone()),
            raw: e.clone(),
        });
        if let Some(w) = w {
            records.push(SourceRecord {
                source: SourceRef::new(SourceKind::Wiki, w.locator.clone()),
                key: w.key.clone(),
                item_id: Some(id.clone()),
                raw: w.value.clone(),
            });
        }
        let max = ranks.len().saturating_sub(1) as u32;
        out.push(Mod {
            name,
            polarity: Sourced::new(Polarity::Universal, SourceKind::PublicExport),
            rarity: Sourced::new(
                string(e, "rarity").map(|r| Rarity::parse(&r)).unwrap_or(Rarity::Other("Unknown".into())),
                SourceKind::PublicExport,
            ),
            base_drain: Sourced::new(0, SourceKind::PublicExport),
            max_rank: Sourced::new(max, SourceKind::PublicExport),
            mod_type: Some("ARCANE".into()),
            compat_name: kind.clone(),
            wiki_type: kind.clone(),
            compat_tags: vec![],
            incompat_tags: w.map(|w| strings(&w.value, "IncompatibilityTags")).unwrap_or_default(),
            upgrade_types: w.map(|w| strings(&w.value, "UpgradeTypes")).unwrap_or_default(),
            incompatible: vec![],
            conflict_group: None,
            set: None,
            is_exilus: false,
            is_augment: false,
            is_flawed: false,
            codex_secret: e.get("codexSecret").and_then(Value::as_bool).unwrap_or(false),
            description: w.and_then(|w| string(&w.value, "Description")),
            ranks,
            arcane: Some(kind.unwrap_or_else(|| "Unknown".into())),
            extra: BTreeMap::new(),
            id,
        });
    }
    if !no_type.is_empty() {
        no_type.sort();
        ctx.notes.push(format!(
            "arcanes: {} have no wiki Type (equipped on: unknown): {}",
            no_type.len(),
            no_type.iter().take(6).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    out
}
