use super::{index_wiki, Ctx};
use crate::value::*;
use crate::wiki::WikiEntry;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use wf_core::num::clean_f32_noise;
use wf_core::*;
use wf_store::SourceRecord;

const K: EntityKind = EntityKind::Warframe;

const EXPORT_USED: &[&str] = &[
    "uniqueName",
    "name",
    "health",
    "shield",
    "armor",
    "power",
    "sprintSpeed",
    "masteryReq",
    "abilities",
    "passiveDescription",
    "productCategory",
    "description",
];
const WIKI_USED: &[&str] = &[
    "Name",
    "InternalName",
    "Health",
    "Shield",
    "Armor",
    "Energy",
    "Sprint",
    "Mastery",
    "InitialEnergy",
    "HealthRank30",
    "ShieldRank30",
    "EnergyRank30",
    "AuraPolarity",
    "ExilusPolarity",
    "Polarities",
    "Abilities",
    "Passive",
    "Subsumed",
    "Image",
    "Portrait",
    "FullImages",
    "Link",
];

fn kind_from_export(e: &Value) -> Option<FrameKind> {
    match string(e, "productCategory")?.as_str() {
        "Suits" => Some(FrameKind::Warframe),
        "SpaceSuits" => Some(FrameKind::Archwing),
        "MechSuits" => Some(FrameKind::Necramech),
        _ => None,
    }
}

fn kind_from_group(g: Option<&str>) -> FrameKind {
    match g {
        Some("Archwings") => FrameKind::Archwing,
        Some("Necramechs") => FrameKind::Necramech,
        _ => FrameKind::Warframe,
    }
}

fn build(ctx: &mut Ctx, id: ItemId, e: Option<(&SourceRef, &Value)>, w: Option<(&SourceRef, &WikiEntry)>) -> Warframe {
    let ev = e.map(|(_, v)| v);
    let es = e.map(|(s, _)| s);
    let wv = w.map(|(_, w)| &w.value);
    let ws = w.map(|(s, _)| s);
    let any = es.or(ws).expect("frame has a source");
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
    let wonly = |ctx: &mut Ctx, field: &str, v: Option<f64>| ws.and_then(|s| ctx.pick(K, id, field, vec![(s, v)]));
    let pol = |ctx: &mut Ctx, field: &str, key: &str| {
        ws.and_then(|s| ctx.pick(K, id, field, vec![(s, wv.and_then(|w| string(w, key)).map(|p| Polarity::parse(&p)))]))
    };

    let name = ev
        .and_then(|e| string(e, "name"))
        .or_else(|| wv.and_then(|w| string(w, "Name")))
        .unwrap_or_else(|| id.to_string());
    let kind =
        ev.and_then(kind_from_export).unwrap_or_else(|| kind_from_group(w.and_then(|(_, w)| w.group.as_deref())));

    let health = ctx.pick_or(K, id, "health", two(en("health"), wn("Health")), any, 0.0);
    let shield = ctx.pick_or(K, id, "shield", two(en("shield"), wn("Shield")), any, 0.0);
    let armor = ctx.pick_or(K, id, "armor", two(en("armor"), wn("Armor")), any, 0.0);
    let energy = ctx.pick_or(K, id, "energy", two(en("power"), wn("Energy")), any, 0.0);
    let sprint_speed = ctx.pick(K, id, "sprint_speed", two(en("sprintSpeed"), wn("Sprint")));
    let mut mc = Vec::new();
    if let Some(s) = es {
        mc.push((s, en("masteryReq").map(|v| v as u32)));
    }
    if let Some(s) = ws {
        mc.push((s, wn("Mastery").map(|v| v as u32)));
    }
    let mastery = ctx.pick(K, id, "mastery", mc);

    // Abilities: export carries ids; the wiki only names. Compare names.
    let export_abilities: Vec<AbilityRef> = ev
        .map(|e| array(e, "abilities"))
        .unwrap_or_default()
        .iter()
        .filter_map(|a| {
            Some(AbilityRef {
                id: string(a, "abilityUniqueName").map(ItemId::new),
                name: string(a, "abilityName")?,
                description: string(a, "description"),
            })
        })
        .collect();
    let wiki_ability_names = wv.filter(|w| w.get("Abilities").is_some()).map(|w| strings(w, "Abilities"));
    let mut names_c = Vec::new();
    if let Some(s) = es {
        names_c.push((
            s,
            Some(export_abilities.iter().map(|a| a.name.clone()).collect::<Vec<_>>()).filter(|v| !v.is_empty()),
        ));
    }
    if let Some(s) = ws {
        names_c.push((s, wiki_ability_names.clone()));
    }
    ctx.pick(K, id, "ability_names", names_c);
    let abilities = if !export_abilities.is_empty() {
        export_abilities
    } else {
        wiki_ability_names
            .unwrap_or_default()
            .into_iter()
            .map(|name| AbilityRef { id: None, name, description: None })
            .collect()
    };

    // Passive: the wiki fills in numbers the export leaves as |CHANCE|
    // placeholders, so the two never match as text. Prefer the wiki here and
    // keep the template in `extra`; this is a representation choice, not a
    // disagreement, so no conflict is logged.
    let passive = match (wv.and_then(|w| string(w, "Passive")), ev.and_then(|e| string(e, "passiveDescription"))) {
        (Some(p), _) => ctx.pick(K, id, "passive", vec![(ws.unwrap(), Some(p))]),
        (None, Some(p)) => ctx.pick(K, id, "passive", vec![(es.unwrap(), Some(p))]),
        _ => None,
    };

    let pol_c = match ws {
        Some(s) => vec![(
            s,
            wv.filter(|w| w.get("Polarities").is_some())
                .map(|w| strings(w, "Polarities").iter().map(|p| Polarity::parse(p)).collect::<Vec<_>>()),
        )],
        None => vec![],
    };
    let polarities = ctx.pick_or(K, id, "polarities", pol_c, any, Vec::new());

    let mut extra = BTreeMap::new();
    if let Some(e) = ev {
        collect_extra(e, EXPORT_USED, "export", &mut extra);
        if let Some(p) = string(e, "passiveDescription") {
            extra.insert("export.passiveDescription".into(), Value::String(p));
        }
    }
    if let Some(w) = wv {
        collect_extra(w, WIKI_USED, "wiki", &mut extra);
    }

    Warframe {
        id: id.clone(),
        name,
        kind,
        health,
        shield,
        armor,
        energy,
        sprint_speed,
        initial_energy: wonly(ctx, "initial_energy", wn("InitialEnergy")),
        health_rank30: wonly(ctx, "health_rank30", wn("HealthRank30")),
        shield_rank30: wonly(ctx, "shield_rank30", wn("ShieldRank30")),
        energy_rank30: wonly(ctx, "energy_rank30", wn("EnergyRank30")),
        mastery,
        aura_polarity: pol(ctx, "aura_polarity", "AuraPolarity"),
        exilus_polarity: pol(ctx, "exilus_polarity", "ExilusPolarity"),
        polarities,
        abilities,
        passive,
        subsumed: wv.and_then(|w| string(w, "Subsumed")),
        extra,
    }
}

pub fn merge_frames(
    ctx: &mut Ctx,
    export: &[Value],
    export_loc: &str,
    wiki: &[WikiEntry],
    records: &mut Vec<SourceRecord>,
) -> Vec<Warframe> {
    let esrc = SourceRef::new(SourceKind::PublicExport, export_loc);
    let idx = index_wiki(wiki, &mut ctx.notes, "warframes");
    let wiki_by_id = &idx.by_id;
    let wiki_srcs: BTreeMap<&str, SourceRef> =
        wiki.iter().map(|e| (e.locator.as_str(), SourceRef::new(SourceKind::Wiki, e.locator.clone()))).collect();
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut used = BTreeSet::new();
    let mut skipped = 0;
    for e in export {
        let Some(uid) = string(e, "uniqueName") else {
            continue;
        };
        if kind_from_export(e).is_none() {
            skipped += 1;
            continue;
        }
        if !seen.insert(uid.clone()) {
            continue;
        }
        records.push(SourceRecord {
            source: esrc.clone(),
            key: uid.clone(),
            item_id: Some(ItemId::new(uid.clone())),
            raw: e.clone(),
        });
        let w = wiki_by_id.get(&uid).map(|w| (&wiki_srcs[w.locator.as_str()], *w));
        if w.is_some() {
            used.insert(uid.clone());
        }
        out.push(build(ctx, ItemId::new(uid), Some((&esrc, e)), w));
    }
    if skipped > 0 {
        ctx.notes.push(format!("warframes: skipped {skipped} export suits outside Warframe/Archwing/Necramech"));
    }
    for (uid, w) in wiki_by_id.iter().map(|(u, w)| (u, *w)).chain(idx.variants.iter().map(|(u, w)| (u, *w))) {
        if used.contains(uid) || !seen.insert(uid.clone()) {
            continue;
        }
        out.push(build(ctx, ItemId::new(uid.clone()), None, Some((&wiki_srcs[w.locator.as_str()], w))));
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
