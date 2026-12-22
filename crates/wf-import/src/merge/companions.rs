//! Companions from the wiki's `Module:Companions/data` and the Public
//! Export's `ExportSentinels` (sentinels, Kubrows, Kavats, Vulpaphylas,
//! Predasites; hounds and MOAs are built from parts and only the wiki lists
//! them). Stats from both are compared; the export wins on disagreement.

use super::{index_wiki, Ctx};
use crate::value::*;
use crate::wiki::WikiEntry;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use wf_core::num::clean_f32_noise;
use wf_core::*;
use wf_store::SourceRecord;

const K: EntityKind = EntityKind::Companion;

const WIKI_USED: &[&str] = &[
    "Name",
    "InternalName",
    "Type",
    "Health",
    "Shield",
    "Armor",
    "Energy",
    "Polarities",
    "CompatibilityTags",
    "Attacks",
];

fn kind_from_export(e: &Value) -> Option<CompanionKind> {
    let name = string(e, "name").unwrap_or_default().to_ascii_lowercase();
    match string(e, "productCategory")?.as_str() {
        "Sentinels" => Some(CompanionKind::Sentinel),
        "KubrowPets" | "SpecialItems" => Some(if name.contains("kavat") || name.starts_with("venari") {
            CompanionKind::Kavat
        } else if name.contains("vulpaphyla") {
            CompanionKind::Vulpaphyla
        } else if name.contains("predasite") {
            CompanionKind::Predasite
        } else if name.contains("kubrow") || name.contains("charger") {
            CompanionKind::Kubrow
        } else {
            CompanionKind::Other
        }),
        _ => None,
    }
}

fn build(ctx: &mut Ctx, id: ItemId, e: Option<(&SourceRef, &Value)>, w: Option<(&SourceRef, &WikiEntry)>) -> Companion {
    let ev = e.map(|(_, v)| v);
    let es = e.map(|(s, _)| s);
    let wv = w.map(|(_, w)| &w.value);
    let ws = w.map(|(s, _)| s);
    let id = &id;
    let two = |a: Option<f64>, b: Option<f64>| {
        let mut c = Vec::new();
        if let Some(s) = es {
            c.push((s, a.map(clean_f32_noise)));
        }
        if let Some(s) = ws {
            c.push((s, b));
        }
        c
    };
    let en = |k: &str| ev.and_then(|e| num(e, k));
    let wn = |k: &str| wv.and_then(|w| num(w, k));
    let name = wv
        .and_then(|w| string(w, "Name"))
        .or_else(|| ev.and_then(|e| string(e, "name")))
        .unwrap_or_else(|| id.to_string());
    let kind = wv
        .and_then(|w| string(w, "Type"))
        .map(|t| CompanionKind::parse(&t))
        .filter(|k| *k != CompanionKind::Other)
        .or_else(|| ev.and_then(kind_from_export))
        .unwrap_or(CompanionKind::Other);
    let health = ctx.pick(K, id, "health", two(en("health"), wn("Health")));
    let shield = ctx.pick(K, id, "shield", two(en("shield"), wn("Shield")));
    let armor = ctx.pick(K, id, "armor", two(en("armor"), wn("Armor")));
    let energy = ctx.pick(K, id, "energy", two(en("power"), wn("Energy")));
    let polarities =
        wv.map(|w| strings(w, "Polarities")).unwrap_or_default().iter().map(|p| Polarity::parse(p)).collect();
    let compat_tags = wv.map(|w| strings(w, "CompatibilityTags")).unwrap_or_default();
    let claws = wv.and_then(|w| array(w, "Attacks").first().and_then(|a| string(a, "AttackName")));
    let mut extra = BTreeMap::new();
    if let Some(w) = wv {
        collect_extra(w, WIKI_USED, "wiki", &mut extra);
    }
    Companion { id: id.clone(), name, kind, health, shield, armor, energy, polarities, compat_tags, claws, extra }
}

pub fn merge_companions(
    ctx: &mut Ctx,
    export: &[Value],
    export_loc: &str,
    wiki: &[WikiEntry],
    records: &mut Vec<SourceRecord>,
) -> Vec<Companion> {
    let esrc = SourceRef::new(SourceKind::PublicExport, export_loc);
    let idx = index_wiki(wiki, &mut ctx.notes, "companions");
    let wiki_srcs: BTreeMap<&str, SourceRef> =
        wiki.iter().map(|e| (e.locator.as_str(), SourceRef::new(SourceKind::Wiki, e.locator.clone()))).collect();
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut by_name = BTreeSet::new();
    for e in export {
        let Some(uid) = string(e, "uniqueName") else {
            continue;
        };
        if kind_from_export(e).is_none() || !seen.insert(uid.clone()) {
            continue;
        }
        records.push(SourceRecord {
            source: esrc.clone(),
            key: uid.clone(),
            item_id: Some(ItemId::new(uid.clone())),
            raw: e.clone(),
        });
        // By internal name, else by name: the wiki's Wyrm Prime carries
        // Wyrm's internal name (revision checked 2026-12-22).
        let name = string(e, "name");
        let w = idx.by_id.get(&uid).copied().or_else(|| {
            let hit = wiki.iter().find(|w| string(&w.value, "Name") == name && !idx.by_id.contains_key(&uid))?;
            ctx.notes.push(format!(
                "companions: {} matched the wiki by name (wiki internal name {})",
                name.clone().unwrap_or_default(),
                string(&hit.value, "InternalName").unwrap_or_default()
            ));
            Some(hit)
        });
        if let Some(w) = w {
            by_name.insert(w.key.clone());
        }
        let w = w.map(|w| (&wiki_srcs[w.locator.as_str()], w));
        out.push(build(ctx, ItemId::new(uid), Some((&esrc, e)), w));
    }
    for (uid, w) in
        idx.by_id.iter().map(|(u, w)| (u.clone(), *w)).chain(idx.variants.iter().map(|(u, w)| (u.clone(), *w)))
    {
        if by_name.contains(&w.key) || !seen.insert(uid.clone()) {
            continue;
        }
        out.push(build(ctx, ItemId::new(uid), None, Some((&wiki_srcs[w.locator.as_str()], w))));
    }
    for w in wiki {
        records.push(SourceRecord {
            source: wiki_srcs[w.locator.as_str()].clone(),
            key: w.key.clone(),
            item_id: string(&w.value, "InternalName").map(ItemId::new),
            raw: w.value.clone(),
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn export_kinds_follow_the_name() {
        let k = |n: &str, c: &str| kind_from_export(&json!({"name": n, "productCategory": c}));
        assert_eq!(k("Carrier Prime", "Sentinels"), Some(CompanionKind::Sentinel));
        assert_eq!(k("Adarza Kavat", "KubrowPets"), Some(CompanionKind::Kavat));
        assert_eq!(k("Venari Prime", "SpecialItems"), Some(CompanionKind::Kavat));
        assert_eq!(k("Panzer Vulpaphyla", "KubrowPets"), Some(CompanionKind::Vulpaphyla));
        assert_eq!(k("Helminth Charger", "KubrowPets"), Some(CompanionKind::Kubrow));
        assert_eq!(k("Braton", "LongGuns"), None);
    }
}
