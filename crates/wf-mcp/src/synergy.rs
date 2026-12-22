//! Synergy tools: find links (no fights), explain one pair, audit a loadout.

use crate::catalog::StoreCatalog;
use crate::tools::{build_arg, envelope, err, Out};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use wf_engine::frame::{resolve_frame, CastPlan, FrameBuild};
use wf_engine::rules::RulesUsed;
use wf_engine::{resolve, Build, CompanionBuild};
use wf_store::Store;
use wf_synergy::graph::{self, Link};
use wf_synergy::{hand, tags, Part, PartKind, Tag, Tagged};

/// Everything an item can pair with: every scripted ability, every arcane
/// with a trigger, every companion that fights with its own claws or model
/// weapon, and the hand-tagged items the engine doesn't simulate yet.
/// Abilities are cast with the given build's Warframe mods, arcanes and
/// shards (its Strength, Duration, Range and Efficiency), else at the
/// Warframe's base stats.
pub fn universe(store: &Store, with: Option<&FrameBuild>) -> Result<(Vec<Tagged>, Vec<String>), String> {
    let cat = StoreCatalog::new(store);
    let mut out: Vec<Tagged> = Vec::new();
    let mut notes = Vec::new();
    let scripted: BTreeSet<String> = cat.scripts().list().into_iter().map(|(k, _)| k).collect();
    let mut seen = BTreeSet::new();
    for w in store.all_warframes().map_err(err)? {
        for a in &w.abilities {
            let k = wf_script::key(&a.name);
            if !scripted.contains(&k) || !seen.insert(k) {
                continue;
            }
            let plan: CastPlan = serde_json::from_value(json!(a.name)).map_err(err)?;
            let fb = match with {
                Some(b) => FrameBuild {
                    warframe: w.name.clone(),
                    mods: b.mods.clone(),
                    arcanes: b.arcanes.clone(),
                    shards: b.shards.clone(),
                    casts: vec![plan],
                    ..Default::default()
                },
                None => FrameBuild { warframe: w.name.clone(), casts: vec![plan], ..Default::default() },
            };
            match resolve_frame(&cat, &fb, &mut RulesUsed::default()) {
                Ok(rf) => out.extend(rf.outcomes.iter().map(tags::of_cast)),
                Err(e) => notes.push(format!("{}: {e}", a.name)),
            }
        }
    }
    for m in store.mods_of_type("ARCANE").map_err(err)? {
        let stats = m.ranks.last().map(|r| r.stats.clone()).unwrap_or_default();
        let kind = match m.arcane.as_deref().map(str::to_ascii_lowercase).as_deref() {
            Some(a) if a.contains("warframe") => PartKind::FrameArcane,
            _ => PartKind::Arcane,
        };
        if let Some(mut t) = tags::of_mod(kind, &m.name, &stats) {
            // A weapon arcane goes on its type only (Primary, Shotgun, Kitgun...).
            if kind == PartKind::Arcane {
                t.fits = vec![m.arcane.as_deref().unwrap_or("unknown").to_ascii_lowercase()];
            }
            if !out.iter().any(|o| o.part == t.part) {
                out.push(t);
            }
        }
    }
    let base = Build::default();
    for c in store.all_companions().map_err(err)? {
        let cb = CompanionBuild { name: c.name.clone(), ..Default::default() };
        if let Ok(rc) = wf_engine::resolve::resolve_companion(&cat, &cb, &base, &mut Vec::new()) {
            out.push(tags::of_companion(&rc));
        }
    }
    for h in hand::HAND {
        if !out.iter().any(|o| o.part.name.eq_ignore_ascii_case(h.item)) {
            let mut t = Tagged::new(Part::new(h.kind, h.item));
            tags::finish(&mut t);
            out.push(t);
        }
    }
    Ok((out, notes))
}

fn link_view(l: &Link) -> Value {
    json!({"link": l.describe(), "kind": l.kind, "tags": l.tags, "generic": l.generic})
}

fn tagged_view(t: &Tagged) -> Value {
    json!({"part": t.part.label(), "produces": t.produces, "uses": t.uses, "hinders": t.hinders,
           "sources": t.sources, "not_simulated": t.not_simulated})
}

/// The item a search starts from: a part of the universe, else a weapon.
fn item_tags(store: &Store, universe: &[Tagged], item: &str) -> Result<Tagged, String> {
    if let Ok(p) = Part::parse(item) {
        if let Some(t) = universe.iter().find(|t| t.part.kind == p.kind && t.part.name.eq_ignore_ascii_case(&p.name)) {
            return Ok(t.clone());
        }
    }
    let name = item.split_once(':').map(|(_, n)| n.trim()).unwrap_or(item.trim());
    if let Some(t) = universe.iter().find(|t| t.part.name.eq_ignore_ascii_case(name)) {
        return Ok(t.clone());
    }
    let b = Build { weapon: name.to_string(), ..Default::default() };
    let r = resolve(&StoreCatalog::new(store), &b)
        .map_err(|e| format!("{name:?} is not an ability, arcane, companion or weapon the engine knows ({e})"))?;
    Ok(tags::of_weapon(Part::new(PartKind::Weapon, &r.weapon.name), &r.weapon, r.attack_index, &r.mods, &b))
}

/// Links without fights: around an item, around a mechanic, or inside a
/// build (as the graph sees them; `explain_synergy` measures them).
pub fn find(
    store: &Store,
    item: Option<&str>,
    mechanic: Option<&str>,
    build: Option<&Value>,
    generic: bool,
    limit: usize,
) -> Out {
    let cat = StoreCatalog::new(store);
    let mut notes = Vec::new();
    let mut loadout: Vec<Tagged> = Vec::new();
    let mut frame: Option<FrameBuild> = None;
    if let Some(bv) = build {
        let b = build_arg(store, bv)?;
        frame = b.frame.clone();
        let r = resolve(&cat, &b)?;
        loadout = tags::of_loadout(&cat, &r, &b);
        notes.extend(r.notes);
    }
    let v = if let Some(item) = item {
        let (universe, un) = universe(store, frame.as_ref())?;
        notes.extend(un);
        let it = item_tags(store, &universe, item)?;
        let pool: Vec<Tagged> = universe.into_iter().chain(loadout.iter().cloned()).collect();
        let cands = graph::candidates(&it, &pool, generic);
        let total = cands.len();
        json!({
            "item": tagged_view(&it),
            "candidates": cands.iter().take(limit).map(|c| json!({
                "part": c.part.label(), "specific_links": c.specific, "hinders": c.hinders,
                "links": c.links.iter().map(link_view).collect::<Vec<_>>(),
                "not_simulated": c.not_simulated,
            })).collect::<Vec<_>>(),
            "total": total,
            "next": "explain_synergy measures a pair inside a build that has both parts",
        })
    } else if let Some(m) = mechanic {
        let (universe, un) = universe(store, frame.as_ref())?;
        notes.extend(un);
        let pool: Vec<Tagged> = universe.into_iter().chain(loadout.iter().cloned()).collect();
        let mm = graph::mechanic(&pool, &Tag::new(m));
        let labels = |v: &[Part]| v.iter().take(limit).map(Part::label).collect::<Vec<_>>();
        json!({"mechanic": mm.tag, "producers": labels(&mm.producers), "users": labels(&mm.users),
               "hindered_by": labels(&mm.hindered_by),
               "counts": {"producers": mm.producers.len(), "users": mm.users.len()}})
    } else if build.is_some() {
        let ls = graph::links(&loadout);
        json!({
            "parts": loadout.iter().map(tagged_view).collect::<Vec<_>>(),
            "links": ls.iter().filter(|l| generic || !l.generic).map(link_view).collect::<Vec<_>>(),
            "next": "audit_loadout measures every linked pair; explain_synergy one pair",
        })
    } else {
        return Err("give an item, a mechanic (a tag such as proc:heat, kill, slow, status_variety) or a build".into());
    };
    Ok(envelope(store, v, &BTreeSet::new(), &notes))
}

pub fn report_view(r: &wf_synergy::measure::Report, detail: bool) -> Value {
    let round = |x: f64| (x * 10.0).round() / 10.0;
    let mut v = json!({
        "objective": r.objective, "value": r.value, "runs_per_variant": r.runs,
        "worth": r.worth.iter().map(|w| json!({"part": w.part.label(), "worth_pct": round(w.value_pct),
            "noise_pct": round(w.noise_pct), "distinguishable": w.distinguishable, "without": w.without})).collect::<Vec<_>>(),
        "pairs": r.pairs.iter().map(|p| json!({"a": p.a.label(), "b": p.b.label(), "synergy_pct": round(p.synergy_pct),
            "noise_pct": round(p.noise_pct), "distinguishable": p.distinguishable,
            "a_with_b_pct": round(p.a_with_b_pct), "a_without_b_pct": round(p.a_without_b_pct),
            "links": p.links, "not_simulated": p.not_simulated})).collect::<Vec<_>>(),
        "flags": r.flags,
    });
    if detail {
        v["parts"] = json!(r.parts.iter().map(tagged_view).collect::<Vec<_>>());
    }
    v
}
