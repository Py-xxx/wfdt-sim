use super::{index_wiki, Ctx, ATTACK_PRECEDENCE};
use crate::value::*;
use crate::wiki::WikiEntry;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use wf_core::num::clean_f32_noise;
use wf_core::*;
use wf_store::SourceRecord;

const K: EntityKind = EntityKind::Weapon;

const EXPORT_USED: &[&str] = &[
    "name",
    "uniqueName",
    "damagePerShot",
    "totalDamage",
    "criticalChance",
    "criticalMultiplier",
    "procChance",
    "fireRate",
    "masteryReq",
    "productCategory",
    "slot",
    "omegaAttenuation",
    "trigger",
    "magazineSize",
    "reloadTime",
    "multishot",
    "description",
];

const WIKI_USED: &[&str] = &[
    "Name",
    "InternalName",
    "Attacks",
    "Class",
    "Slot",
    "Trigger",
    "Magazine",
    "Reload",
    "ReloadStyle",
    "ReloadRate",
    "ReloadDelay",
    "AmmoMax",
    "AmmoPickup",
    "Disposition",
    "Mastery",
    "Spool",
    "Polarities",
    "ExilusPolarity",
    "StancePolarity",
    "CompatibilityTags",
    "Traits",
    "IncarnonChargeGain",
    "Image",
    "IncarnonImage",
    "Link",
    "_TooltipAttackDisplay",
];

const ATTACK_USED: &[&str] = &[
    "AttackName",
    "AttackIndex",
    "AttackParentIndex",
    "Trigger",
    "ShotType",
    "Damage",
    "CritChance",
    "CritMultiplier",
    "StatusChance",
    "FireRate",
    "Multishot",
    "AmmoCost",
    "BurstCount",
    "BurstDelay",
    "ChargeTime",
    "Falloff",
    "PunchThrough",
    "ShotSpeed",
    "ProjectileSpeed",
    "Range",
    "ForcedProcs",
    "ForcedProc",
    "ExtraHeadshotDmg",
    "ExplosionDelay",
    "IncarnonCharges",
];

fn export_slot(e: &Value) -> Option<WeaponSlot> {
    Some(match string(e, "productCategory")?.as_str() {
        "LongGuns" => WeaponSlot::Primary,
        "Pistols" => WeaponSlot::Secondary,
        "Melee" => WeaponSlot::Melee,
        "SpecialItems" => WeaponSlot::Exalted,
        "SpaceGuns" => WeaponSlot::ArchGun,
        "SpaceMelee" => WeaponSlot::ArchMelee,
        "SentinelWeapons" => WeaponSlot::Companion,
        "OperatorAmps" => WeaponSlot::Amp,
        other => WeaponSlot::Other(other.to_string()),
    })
}

fn wiki_slot(w: &Value) -> Option<WeaponSlot> {
    if string(w, "Class").is_some_and(|c| c.to_ascii_lowercase().contains("exalted")) {
        return Some(WeaponSlot::Exalted);
    }
    wiki_listed_slot(w)
}

/// The wiki's `Slot` as written, even for Exalted weapons.
fn wiki_listed_slot(w: &Value) -> Option<WeaponSlot> {
    let slot = string(w, "Slot")?;
    Some(match slot.to_ascii_lowercase().as_str() {
        "primary" => WeaponSlot::Primary,
        "secondary" => WeaponSlot::Secondary,
        "melee" => WeaponSlot::Melee,
        "archgun" | "archgun (atmosphere)" => WeaponSlot::ArchGun,
        "archmelee" => WeaponSlot::ArchMelee,
        "robotic" | "hound" | "beast" => WeaponSlot::Companion,
        "railjack turret" | "railjack ordnance" => WeaponSlot::Railjack,
        "amp" => WeaponSlot::Amp,
        _ => WeaponSlot::Other(slot),
    })
}

fn clean(v: Option<f64>) -> Option<f64> {
    v.map(clean_f32_noise)
}

fn export_damage(e: &Value) -> Option<DamageMap> {
    let arr = e.get("damagePerShot")?.as_array()?;
    let mut m = DamageMap::new();
    for (i, v) in arr.iter().enumerate() {
        let d = f64_of(v).unwrap_or(0.0);
        if d != 0.0 {
            m.insert(DamageType::from_export_index(i), clean_f32_noise(d));
        }
    }
    Some(m)
}

fn wiki_damage(a: &Value) -> Option<DamageMap> {
    let obj = a.get("Damage")?.as_object()?;
    let mut m = DamageMap::new();
    for (k, v) in obj {
        if let Some(d) = f64_of(v).filter(|d| *d != 0.0) {
            *m.entry(DamageType::parse_name(k)).or_insert(0.0) += d;
        }
    }
    Some(m)
}

fn reload_style(w: &Value) -> Option<ReloadStyle> {
    let style = string(w, "ReloadStyle");
    let rate = num(w, "ReloadRate");
    let delay = num(w, "ReloadDelay");
    Some(match style.as_deref() {
        Some(s) if s.starts_with("Regenerate") => ReloadStyle::Regen { rate, delay },
        Some("ByRound") => ReloadStyle::ByRound,
        Some(_) | None if rate.is_some() => ReloadStyle::Regen { rate, delay },
        Some(_) => ReloadStyle::Normal,
        None => return None,
    })
}

fn polarities(w: &Value, key: &str) -> Option<Vec<Polarity>> {
    w.get(key)?;
    Some(strings(w, key).iter().map(|p| Polarity::parse(p)).collect())
}

/// Builds one attack. `export` overlays the export's stats on the main attack.
fn build_attack(
    ctx: &mut Ctx,
    id: &ItemId,
    index: usize,
    wiki: Option<(&SourceRef, &Value)>,
    export: Option<(&SourceRef, &Value)>,
) -> Attack {
    let f = |field: &str| format!("attacks[{index}].{field}");
    let wv = wiki.map(|(_, v)| v);
    let ws = wiki.map(|(s, _)| s);
    let ev = export.map(|(_, v)| v);
    let es = export.map(|(s, _)| s);
    let both = |e: Option<f64>, w: Option<f64>| -> Vec<(&SourceRef, Option<f64>)> {
        let mut c = Vec::new();
        if let Some(s) = es {
            c.push((s, clean(e)));
        }
        if let Some(s) = ws {
            c.push((s, w));
        }
        c
    };
    let wnum = |k: &str| wv.and_then(|v| num(v, k));
    let wonly = |ctx: &mut Ctx, field: &str, val: Option<f64>| match ws {
        Some(s) => ctx.pick(K, id, &f(field), vec![(s, val)]),
        None => None,
    };

    let name = wv.and_then(|v| string(v, "AttackName")).unwrap_or_else(|| "Normal Attack".to_string());
    let form = if name.to_ascii_lowercase().contains("incarnon") { AttackForm::Incarnon } else { AttackForm::Normal };

    let mut dmg_c = Vec::new();
    if let Some(s) = es {
        dmg_c.push((s, ev.and_then(export_damage)));
    }
    if let Some(s) = ws {
        dmg_c.push((s, wv.and_then(wiki_damage)));
    }
    let order = Some(ATTACK_PRECEDENCE);
    let fallback = ws.or(es).expect("attack has a source");
    let damage = match ctx.pick_ordered(K, id, &f("damage"), dmg_c, order) {
        Some(d) => d,
        None => ctx.pick(K, id, &f("damage"), vec![(fallback, Some(DamageMap::new()))]).expect("default"),
    };

    let crit_chance = ctx.pick_ordered(
        K,
        id,
        &f("crit_chance"),
        both(ev.and_then(|e| num(e, "criticalChance")), wnum("CritChance")),
        order,
    );
    let crit_multiplier = ctx.pick_ordered(
        K,
        id,
        &f("crit_multiplier"),
        both(ev.and_then(|e| num(e, "criticalMultiplier")), wnum("CritMultiplier")),
        order,
    );
    let status_chance = ctx.pick_ordered(
        K,
        id,
        &f("status_chance"),
        both(ev.and_then(|e| num(e, "procChance")), wnum("StatusChance")),
        order,
    );
    let fire_rate =
        ctx.pick_ordered(K, id, &f("fire_rate"), both(ev.and_then(|e| num(e, "fireRate")), wnum("FireRate")), order);
    let multishot =
        ctx.pick_ordered(K, id, &f("multishot"), both(ev.and_then(|e| num(e, "multishot")), wnum("Multishot")), order);

    let trigger = ws.and_then(|s| {
        let t = wv.and_then(|v| string(v, "Trigger")).map(|t| TriggerType::parse(&t));
        ctx.pick(K, id, &f("trigger"), vec![(s, t)])
    });
    let shot_type = ws.and_then(|s| {
        let t = wv.and_then(|v| string(v, "ShotType")).map(|t| ShotType::parse(&t));
        ctx.pick(K, id, &f("shot_type"), vec![(s, t)])
    });
    let burst = ws.and_then(|s| {
        let b = wnum("BurstCount").map(|count| Burst { count, delay: wnum("BurstDelay") });
        ctx.pick(K, id, &f("burst"), vec![(s, b)])
    });
    let falloff = ws.and_then(|s| {
        let fo = wv.and_then(|v| v.get("Falloff")).and_then(|fo| {
            Some(Falloff {
                start: num(fo, "StartRange").unwrap_or(0.0),
                end: num(fo, "EndRange")?,
                reduction: num(fo, "Reduction").unwrap_or(0.0),
            })
        });
        ctx.pick(K, id, &f("falloff"), vec![(s, fo)])
    });
    let speed = wnum("ShotSpeed").or_else(|| wnum("ProjectileSpeed")).filter(|v| *v > 0.0);

    let mut forced_procs = wv.map(|v| strings(v, "ForcedProcs")).unwrap_or_default();
    if let Some(v) = wv {
        forced_procs.extend(strings(v, "ForcedProc"));
    }

    let mut extra = BTreeMap::new();
    if let Some(v) = wv {
        collect_extra(v, ATTACK_USED, "wiki", &mut extra);
    }

    Attack {
        name,
        index: index as u32,
        form,
        parent: wnum("AttackParentIndex").map(|p| (p as u32).saturating_sub(1)),
        trigger,
        shot_type,
        damage,
        crit_chance,
        crit_multiplier,
        status_chance,
        fire_rate,
        multishot,
        ammo_cost: wonly(ctx, "ammo_cost", wnum("AmmoCost")),
        burst,
        charge_time: wonly(ctx, "charge_time", wnum("ChargeTime")),
        falloff,
        punch_through: wonly(ctx, "punch_through", wnum("PunchThrough")),
        projectile_speed: wonly(ctx, "projectile_speed", speed),
        range: wonly(ctx, "range", wnum("Range")),
        forced_procs,
        extra_headshot_damage: wonly(ctx, "extra_headshot_damage", wnum("ExtraHeadshotDmg")),
        explosion_delay: wonly(ctx, "explosion_delay", wnum("ExplosionDelay")),
        incarnon_charges: wonly(ctx, "incarnon_charges", wnum("IncarnonCharges")),
        co: None,
        extra,
    }
}

fn build_weapon(
    ctx: &mut Ctx,
    id: ItemId,
    export: Option<(&SourceRef, &Value)>,
    wiki: Option<(&SourceRef, &Value)>,
) -> Weapon {
    let ev = export.map(|(_, v)| v);
    let es = export.map(|(s, _)| s);
    let wv = wiki.map(|(_, v)| v);
    let ws = wiki.map(|(s, _)| s);
    let any_src = es.or(ws).expect("weapon has a source");
    let id = &id;

    let cands = |e: Option<f64>, w: Option<f64>| -> Vec<(&SourceRef, Option<f64>)> {
        let mut c = Vec::new();
        if let Some(s) = es {
            c.push((s, clean(e)));
        }
        if let Some(s) = ws {
            c.push((s, w));
        }
        c
    };
    let enm = |k: &str| ev.and_then(|e| num(e, k));
    let wnm = |k: &str| wv.and_then(|w| num(w, k));
    let wonly = |ctx: &mut Ctx, field: &str, val: Option<f64>| ws.and_then(|s| ctx.pick(K, id, field, vec![(s, val)]));

    let name = ev
        .and_then(|e| string(e, "name"))
        .or_else(|| wv.and_then(|w| string(w, "Name")))
        .unwrap_or_else(|| id.to_string());

    let mut slot_c = Vec::new();
    if let Some(s) = es {
        slot_c.push((s, ev.and_then(export_slot)));
    }
    if let Some(s) = ws {
        slot_c.push((s, wv.and_then(wiki_slot)));
    }
    let slot = ctx.pick_or(K, id, "slot", slot_c, any_src, WeaponSlot::Other("Unknown".into()));
    let mods_as = if *slot == WeaponSlot::Exalted {
        ws.and_then(|s| ctx.pick(K, id, "mods_as", vec![(s, wv.and_then(wiki_listed_slot))]))
    } else {
        None
    };

    let class = ws.and_then(|s| ctx.pick(K, id, "class", vec![(s, wv.and_then(|w| string(w, "Class")))]));

    let wiki_modes = wv.and_then(|w| string(w, "Trigger")).map(|t| TriggerType::parse_modes(&t)).unwrap_or_default();
    let mut export_trigger = ev.and_then(|e| string(e, "trigger")).map(|t| TriggerType::parse(&t));
    // The export names one mode of a multi-mode weapon and has no spool
    // variant. Use the wiki's more specific mode when it is the same trigger.
    if export_trigger == Some(TriggerType::Auto) && wiki_modes.contains(&TriggerType::AutoSpool) {
        export_trigger = Some(TriggerType::AutoSpool);
    }
    if export_trigger == Some(TriggerType::Burst) && wiki_modes.contains(&TriggerType::AutoBurst) {
        export_trigger = Some(TriggerType::AutoBurst);
    }
    let wiki_main = match &export_trigger {
        Some(t) if wiki_modes.contains(t) => Some(t.clone()),
        _ => wiki_modes.first().cloned(),
    };
    let mut trig_c = Vec::new();
    if let Some(s) = es {
        trig_c.push((s, export_trigger.clone()));
    }
    if let Some(s) = ws {
        trig_c.push((s, wiki_main));
    }
    let trigger = ctx.pick(K, id, "trigger", trig_c);
    let trigger_modes = if !wiki_modes.is_empty() { wiki_modes } else { export_trigger.into_iter().collect() };

    let magazine = ctx.pick(K, id, "magazine", cands(enm("magazineSize"), wnm("Magazine")));
    let reload_time = ctx.pick(K, id, "reload_time", cands(enm("reloadTime"), wnm("Reload")));
    let style_c = match ws {
        Some(s) => vec![(s, wv.and_then(reload_style))],
        None => vec![],
    };
    let reload_style = ctx.pick_or(K, id, "reload_style", style_c, any_src, ReloadStyle::Normal);
    let disposition = ctx.pick(K, id, "disposition", cands(enm("omegaAttenuation"), wnm("Disposition")));
    let mut mastery_c = Vec::new();
    if let Some(s) = es {
        mastery_c.push((s, enm("masteryReq").map(|v| v as u32)));
    }
    if let Some(s) = ws {
        mastery_c.push((s, wnm("Mastery").map(|v| v as u32)));
    }
    let mastery = ctx.pick(K, id, "mastery", mastery_c);

    let pol_c = match ws {
        Some(s) => vec![(s, wv.and_then(|w| polarities(w, "Polarities")))],
        None => vec![],
    };
    let polarities_v = ctx.pick_or(K, id, "polarities", pol_c, any_src, Vec::new());
    let one_pol = |ctx: &mut Ctx, field: &str, key: &str| {
        ws.and_then(|s| ctx.pick(K, id, field, vec![(s, wv.and_then(|w| string(w, key)).map(|p| Polarity::parse(&p)))]))
    };
    let exilus_polarity = one_pol(ctx, "exilus_polarity", "ExilusPolarity");
    let stance_polarity = one_pol(ctx, "stance_polarity", "StancePolarity");
    let tags_c = match ws {
        Some(s) => {
            vec![(s, wv.filter(|w| w.get("CompatibilityTags").is_some()).map(|w| strings(w, "CompatibilityTags")))]
        }
        None => vec![],
    };
    let compat_tags = ctx.pick_or(K, id, "compat_tags", tags_c, any_src, Vec::new());

    // Attacks: wiki list, export stats on the first one.
    let mut wiki_attacks: Vec<&Value> = wv.map(|w| array(w, "Attacks").iter().collect()).unwrap_or_default();
    wiki_attacks.sort_by(|a, b| {
        num(a, "AttackIndex").unwrap_or(f64::MAX).total_cmp(&num(b, "AttackIndex").unwrap_or(f64::MAX))
    });
    let attacks = if wiki_attacks.is_empty() {
        vec![build_attack(ctx, id, 0, None, export)]
    } else {
        wiki_attacks
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let w = ws.map(|s| (s, *a));
                build_attack(ctx, id, i, w, if i == 0 { export } else { None })
            })
            .collect()
    };

    let mut extra = BTreeMap::new();
    if let Some(e) = ev {
        collect_extra(e, EXPORT_USED, "export", &mut extra);
        if let Some(d) = string(e, "description") {
            extra.insert("export.description".into(), Value::String(d));
        }
    }
    if let Some(w) = wv {
        collect_extra(w, WIKI_USED, "wiki", &mut extra);
    }

    Weapon {
        id: id.clone(),
        name,
        slot,
        mods_as,
        class,
        trigger,
        trigger_modes,
        magazine,
        reload_time,
        reload_style,
        ammo_max: wonly(ctx, "ammo_max", wnm("AmmoMax")),
        ammo_pickup: wonly(ctx, "ammo_pickup", wnm("AmmoPickup")),
        disposition,
        mastery,
        spool: wonly(ctx, "spool", wnm("Spool")),
        polarities: polarities_v,
        exilus_polarity,
        stance_polarity,
        compat_tags,
        traits: wv.map(|w| strings(w, "Traits")).unwrap_or_default(),
        incarnon_charge_gain: wonly(ctx, "incarnon_charge_gain", wnm("IncarnonChargeGain")),
        attacks,
        extra,
    }
}

/// Joins export weapons and wiki weapons on uniqueName / InternalName.
pub fn merge_weapons(
    ctx: &mut Ctx,
    export: &[Value],
    export_loc: &str,
    wiki: &[WikiEntry],
    records: &mut Vec<SourceRecord>,
) -> Vec<Weapon> {
    let esrc = SourceRef::new(SourceKind::PublicExport, export_loc);
    let idx = index_wiki(wiki, &mut ctx.notes, "weapons");
    let (wiki_by_id, wiki_no_id) = (&idx.by_id, &idx.no_id);
    let wiki_srcs: BTreeMap<&str, SourceRef> =
        wiki.iter().map(|e| (e.locator.as_str(), SourceRef::new(SourceKind::Wiki, e.locator.clone()))).collect();

    let mut used_wiki: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();

    for e in export {
        let Some(uid) = string(e, "uniqueName") else {
            continue;
        };
        if !seen.insert(uid.clone()) {
            ctx.notes.push(format!("export weapons: duplicate uniqueName {uid}, kept first"));
            continue;
        }
        let id = ItemId::new(uid.clone());
        records.push(SourceRecord {
            source: esrc.clone(),
            key: uid.clone(),
            item_id: Some(id.clone()),
            raw: e.clone(),
        });
        let w = wiki_by_id.get(&uid).copied().or_else(|| {
            // No InternalName match: try an entry without one, by exact name.
            let name = string(e, "name")?;
            wiki_no_id.iter().copied().find(|w| w.key == name && !used_wiki.contains(&w.locator_key()))
        });
        if let Some(w) = w {
            used_wiki.insert(w.locator_key());
        }
        let wiki_pair = w.map(|w| (&wiki_srcs[w.locator.as_str()], &w.value));
        out.push(build_weapon(ctx, id, Some((&esrc, e)), wiki_pair));
    }

    let mut wiki_only = 0;
    let leftovers = wiki_by_id
        .iter()
        .map(|(u, w)| (u.clone(), *w))
        .chain(wiki_no_id.iter().map(|w| (format!("wiki:{}", w.key), *w)))
        .chain(idx.variants.iter().map(|(u, w)| (u.clone(), *w)));
    for (uid, w) in leftovers {
        if used_wiki.contains(&w.locator_key()) {
            continue;
        }
        let id = ItemId::new(uid);
        if !seen.insert(id.0.clone()) {
            continue;
        }
        wiki_only += 1;
        out.push(build_weapon(ctx, id, None, Some((&wiki_srcs[w.locator.as_str()], &w.value))));
    }
    if wiki_only > 0 {
        ctx.notes.push(format!("weapons: {wiki_only} wiki entries have no Public Export match (kept, wiki-sourced)"));
    }
    for w in wiki {
        let item_id = string(&w.value, "InternalName").map(ItemId::new);
        records.push(SourceRecord {
            source: wiki_srcs[w.locator.as_str()].clone(),
            key: w.key.clone(),
            item_id,
            raw: w.value.clone(),
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

impl WikiEntry {
    pub(crate) fn locator_key(&self) -> String {
        format!("{}#{}", self.locator, self.key)
    }
}
