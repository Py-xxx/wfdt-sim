//! Enemies from the wiki's `Module:Enemies/data/<faction>` modules. The
//! Public Export has no enemy stats, so the wiki is the only source.

use super::Ctx;
use crate::value::*;
use crate::wiki::WikiEntry;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use wf_core::*;
use wf_store::SourceRecord;

const K: EntityKind = EntityKind::Enemy;

const GENERAL_USED: &[&str] = &["Name", "InternalName", "Faction", "Type", "Weapons"];
const STATS_USED: &[&str] =
    &["Health", "EximusHealth", "Shield", "Armor", "Overguard", "Affinity", "BaseLevel", "Multis", "Attacks"];

/// `"Head: 3.0x"` -> (Head, 3.0)
fn body_multiplier(s: &str) -> Option<BodyMultiplier> {
    let (part, m) = s.split_once(':')?;
    let m: f64 = m.trim().trim_end_matches(['x', 'X']).trim().parse().ok()?;
    Some(BodyMultiplier { part: part.trim().to_string(), multiplier: m })
}

fn attack(a: &Value) -> Option<EnemyAttack> {
    let total = num(a, "TotalDamage")?;
    let mut damage = DamageMap::new();
    if let Value::Object(dist) = &a["DamageDistribution"] {
        for (k, v) in dist {
            if let Some(share) = f64_of(v) {
                *damage.entry(DamageType::parse_name(k)).or_default() += total * share;
            }
        }
    }
    Some(EnemyAttack {
        name: string(a, "AttackName").unwrap_or_default(),
        damage,
        status_chance: num(a, "StatusChance"),
        burst_count: num(a, "BurstCount"),
        multishot: num(a, "Multishot"),
    })
}

fn build(ctx: &mut Ctx, id: &ItemId, src: &SourceRef, w: &WikiEntry) -> Option<Enemy> {
    let g = &w.value["General"];
    let st = &w.value["Stats"];
    let one = |ctx: &mut Ctx, field: &str, key: &str| ctx.pick(K, id, field, vec![(src, num(st, key))]);
    let health = one(ctx, "health", "Health")?;
    let base_level = one(ctx, "base_level", "BaseLevel").unwrap_or_else(|| Sourced::new(1.0, SourceKind::Wiki));
    let eximus_health = one(ctx, "eximus_health", "EximusHealth");
    let shield = one(ctx, "shield", "Shield").filter(|v| v.value > 0.0);
    let armor = one(ctx, "armor", "Armor").filter(|v| v.value > 0.0);
    let overguard = one(ctx, "overguard", "Overguard").filter(|v| v.value > 0.0);
    let mut extra = BTreeMap::new();
    collect_extra(g, GENERAL_USED, "General", &mut extra);
    collect_extra(st, STATS_USED, "Stats", &mut extra);
    Some(Enemy {
        id: id.clone(),
        name: string(g, "Name").unwrap_or_else(|| w.key.clone()),
        faction: string(g, "Faction").unwrap_or_default(),
        kind: string(g, "Type").filter(|s| !s.is_empty()),
        base_level,
        health,
        eximus_health,
        shield,
        armor,
        overguard,
        affinity: num(st, "Affinity"),
        body_multipliers: strings(st, "Multis").iter().filter_map(|s| body_multiplier(s)).collect(),
        attacks: array(st, "Attacks").iter().filter_map(attack).collect(),
        weapons: strings(g, "Weapons").into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        extra,
    })
}

pub fn merge_enemies(ctx: &mut Ctx, wiki: &[WikiEntry], records: &mut Vec<SourceRecord>) -> Vec<Enemy> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut no_stats = 0;
    for w in wiki {
        let internal = string(&w.value["General"], "InternalName").filter(|s| !s.is_empty());
        // Several wiki entries can share one InternalName (variants); keep
        // each, keyed by name when the id repeats.
        let id = match &internal {
            Some(i) if seen.insert(i.clone()) => i.clone(),
            Some(i) => format!("{i}#{}", w.key),
            None => format!("wiki:{}", w.key),
        };
        let src = SourceRef::new(SourceKind::Wiki, w.locator.clone());
        records.push(SourceRecord {
            source: src.clone(),
            key: w.key.clone(),
            item_id: Some(ItemId::new(id.clone())),
            raw: w.value.clone(),
        });
        match build(ctx, &ItemId::new(id), &src, w) {
            Some(e) => out.push(e),
            None => no_stats += 1,
        }
    }
    if no_stats > 0 {
        ctx.notes.push(format!("enemies: skipped {no_stats} wiki entries without health"));
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_multipliers_parse() {
        assert_eq!(body_multiplier("Head: 3.0x"), Some(BodyMultiplier { part: "Head".into(), multiplier: 3.0 }));
        assert_eq!(body_multiplier("Back: 2x").unwrap().multiplier, 2.0);
        assert_eq!(body_multiplier("nonsense"), None);
    }
}
