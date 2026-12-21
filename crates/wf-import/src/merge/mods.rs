use super::{index_wiki, Ctx};
use crate::modtext::parse_rank;
use crate::value::*;
use crate::wiki::WikiEntry;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use wf_core::*;
use wf_store::SourceRecord;

const K: EntityKind = EntityKind::Mod;

const EXPORT_USED: &[&str] = &[
    "uniqueName",
    "name",
    "polarity",
    "rarity",
    "codexSecret",
    "baseDrain",
    "fusionLimit",
    "compatName",
    "type",
    "levelStats",
    "isUtility",
    "description",
    "modSet",
];
const WIKI_USED: &[&str] = &[
    "Name",
    "InternalName",
    "Polarity",
    "Rarity",
    "BaseDrain",
    "MaxRank",
    "Type",
    "CompatibilityTags",
    "IncompatibilityTags",
    "UpgradeTypes",
    "Incompatible",
    "IsExilus",
    "IsAbilityAugment",
    "IsWeaponAugment",
    "IsFlawed",
    "CodexSecret",
    "Description",
    "Image",
    "Icon",
    "Link",
];

/// Disjoint-set over mod ids, for conflict groups.
struct Groups {
    parent: BTreeMap<String, String>,
}

impl Groups {
    fn find(&mut self, x: &str) -> String {
        let p = self.parent.get(x).cloned().unwrap_or_else(|| x.to_string());
        if p == x {
            return p;
        }
        let root = self.find(&p);
        self.parent.insert(x.to_string(), root.clone());
        root
    }
    fn union(&mut self, a: &str, b: &str) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            // Smaller id becomes the root, so group ids are stable.
            let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
            self.parent.insert(hi, lo);
        }
    }
}

pub fn merge_mods(
    ctx: &mut Ctx,
    export: &[Value],
    export_sets: &[Value],
    export_loc: &str,
    wiki: &[WikiEntry],
    records: &mut Vec<SourceRecord>,
) -> Vec<Mod> {
    let esrc = SourceRef::new(SourceKind::PublicExport, export_loc);
    let idx = index_wiki(wiki, &mut ctx.notes, "mods");
    let wiki_by_id = &idx.by_id;
    let wiki_srcs: BTreeMap<&str, SourceRef> =
        wiki.iter().map(|e| (e.locator.as_str(), SourceRef::new(SourceKind::Wiki, e.locator.clone()))).collect();
    let sets: BTreeMap<String, &Value> =
        export_sets.iter().filter_map(|s| Some((string(s, "uniqueName")?, s))).collect();

    let mut out: Vec<Mod> = Vec::new();
    let mut incompatible_names: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut seen = BTreeSet::new();

    let mut build = |ctx: &mut Ctx, uid: String, e: Option<&Value>, w: Option<&WikiEntry>| -> Mod {
        let id = ItemId::new(uid);
        let es = e.map(|_| &esrc);
        let ws = w.map(|w| &wiki_srcs[w.locator.as_str()]);
        let wv = w.map(|w| &w.value);
        let any = es.or(ws).expect("mod has a source");

        let name = e
            .and_then(|e| string(e, "name"))
            .or_else(|| wv.and_then(|w| string(w, "Name")))
            .unwrap_or_else(|| id.to_string());
        let polarity = ctx.pick_or(
            K,
            &id,
            "polarity",
            super::two(
                es,
                ws,
                e.and_then(|e| string(e, "polarity")).map(|p| Polarity::parse(&p)),
                wv.and_then(|w| string(w, "Polarity")).map(|p| Polarity::parse(&p)),
            ),
            any,
            Polarity::Universal,
        );
        let rarity = ctx.pick_or(
            K,
            &id,
            "rarity",
            super::two(
                es,
                ws,
                e.and_then(|e| string(e, "rarity")).map(|r| Rarity::parse(&r)),
                wv.and_then(|w| string(w, "Rarity")).map(|r| Rarity::parse(&r)),
            ),
            any,
            Rarity::Other("Unknown".into()),
        );
        let base_drain = ctx.pick_or(
            K,
            &id,
            "base_drain",
            super::two(
                es,
                ws,
                e.and_then(|e| num(e, "baseDrain")).map(|v| v as i32),
                wv.and_then(|w| num(w, "BaseDrain")).map(|v| v as i32),
            ),
            any,
            0,
        );
        let max_rank = ctx.pick_or(
            K,
            &id,
            "max_rank",
            super::two(
                es,
                ws,
                e.and_then(|e| num(e, "fusionLimit")).map(|v| v as u32),
                wv.and_then(|w| num(w, "MaxRank")).map(|v| v as u32),
            ),
            any,
            0,
        );

        let ranks: Vec<ModRank> = e
            .map(|e| array(e, "levelStats"))
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let raw = strings(r, "stats");
                ModRank { rank: i as u32, stats: parse_rank(&raw), raw }
            })
            .collect();
        if let Some(s) = es.filter(|_| !ranks.is_empty()) {
            ctx.provenance.push(FieldProvenance {
                entity: id.clone(),
                kind: K,
                field: "ranks".into(),
                chosen: s.clone(),
                value: serde_json::json!(ranks.len()),
            });
        }

        let set = e.and_then(|e| string(e, "modSet")).map(|sid| {
            let s = sets.get(&sid);
            ModSetRef {
                id: ItemId::new(sid.clone()),
                size: s.and_then(|s| num(s, "numUpgradesInSet")).map(|n| n as u32),
                bonus: s.map(|s| strings(s, "stats")).unwrap_or_default(),
            }
        });

        if let Some(w) = wv {
            let inc = strings(w, "Incompatible");
            if !inc.is_empty() {
                incompatible_names.insert(id.0.clone(), inc);
            }
        }

        let flag = |k: &str| wv.and_then(|w| boolean(w, k)).unwrap_or(false);
        let mut extra = BTreeMap::new();
        if let Some(e) = e {
            collect_extra(e, EXPORT_USED, "export", &mut extra);
        }
        if let Some(w) = wv {
            collect_extra(w, WIKI_USED, "wiki", &mut extra);
        }

        Mod {
            name,
            polarity,
            rarity,
            base_drain,
            max_rank,
            mod_type: e.and_then(|e| string(e, "type")),
            compat_name: e.and_then(|e| string(e, "compatName")),
            wiki_type: wv.and_then(|w| string(w, "Type")),
            compat_tags: wv.map(|w| strings(w, "CompatibilityTags")).unwrap_or_default(),
            incompat_tags: wv.map(|w| strings(w, "IncompatibilityTags")).unwrap_or_default(),
            upgrade_types: wv.map(|w| strings(w, "UpgradeTypes")).unwrap_or_default(),
            incompatible: vec![],
            conflict_group: None,
            set,
            is_exilus: e.and_then(|e| boolean(e, "isUtility")).unwrap_or(false) || flag("IsExilus"),
            is_augment: flag("IsAbilityAugment") || flag("IsWeaponAugment"),
            is_flawed: flag("IsFlawed"),
            codex_secret: e
                .and_then(|e| boolean(e, "codexSecret"))
                .or_else(|| wv.and_then(|w| boolean(w, "CodexSecret")))
                .unwrap_or(false),
            description: wv.and_then(|w| string(w, "Description")).or_else(|| e.and_then(|e| string(e, "description"))),
            ranks,
            arcane: None,
            extra,
            id,
        }
    };

    let mut used_wiki = BTreeSet::new();
    for e in export {
        let Some(uid) = string(e, "uniqueName") else {
            continue;
        };
        if !seen.insert(uid.clone()) {
            ctx.notes.push(format!("export mods: duplicate uniqueName {uid}, kept first"));
            continue;
        }
        records.push(SourceRecord {
            source: esrc.clone(),
            key: uid.clone(),
            item_id: Some(ItemId::new(uid.clone())),
            raw: e.clone(),
        });
        let w = wiki_by_id.get(&uid).copied();
        if w.is_some() {
            used_wiki.insert(uid.clone());
        }
        out.push(build(ctx, uid, Some(e), w));
    }
    let mut wiki_only = 0;
    for (uid, w) in wiki_by_id.iter().map(|(u, w)| (u, *w)).chain(idx.variants.iter().map(|(u, w)| (u, *w))) {
        if used_wiki.contains(uid) || !seen.insert(uid.clone()) {
            continue;
        }
        wiki_only += 1;
        out.push(build(ctx, uid.clone(), None, Some(w)));
    }
    if wiki_only > 0 {
        ctx.notes.push(format!("mods: {wiki_only} wiki entries have no Public Export match (kept, wiki-sourced)"));
    }
    for w in wiki {
        records.push(SourceRecord {
            source: wiki_srcs[w.locator.as_str()].clone(),
            key: w.key.clone(),
            item_id: string(&w.value, "InternalName").map(ItemId::new),
            raw: w.value.clone(),
        });
    }

    // Incompatibility: wiki lists names; resolve to ids through the wiki's
    // own Name -> InternalName map (wiki names are unique, export names are not).
    let name_to_id: BTreeMap<String, String> = wiki_by_id
        .iter()
        .map(|(u, w)| (u, *w))
        .chain(idx.variants.iter().map(|(u, w)| (u, *w)))
        .filter_map(|(uid, w)| Some((string(&w.value, "Name")?.to_ascii_lowercase(), uid.clone())))
        .collect();
    let mut groups = Groups { parent: BTreeMap::new() };
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut unresolved = 0;
    for (id, names) in &incompatible_names {
        for n in names {
            match name_to_id.get(&n.to_ascii_lowercase()) {
                Some(other) if other != id => {
                    edges.entry(id.clone()).or_default().insert(other.clone());
                    edges.entry(other.clone()).or_default().insert(id.clone());
                    groups.union(id, other);
                }
                Some(_) => {}
                None => unresolved += 1,
            }
        }
    }
    if unresolved > 0 {
        ctx.notes.push(format!("mods: {unresolved} wiki Incompatible names did not match a mod"));
    }
    for m in &mut out {
        if let Some(others) = edges.get(&m.id.0) {
            m.incompatible = others.iter().map(|o| ItemId::new(o.clone())).collect();
            m.conflict_group = Some(groups.find(&m.id.0));
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}
