//! Tags derived from what the engine already knows: a weapon's status odds,
//! a mod's condition (`On Kill`, `per Status Type`), an ability script's
//! outcome (buffs, marks, procs, energy), a precept's effect. Hand-tagged
//! links ([`crate::hand`]) are added on top by name.

use crate::hand;
use crate::{Part, PartKind, Tagged};
use wf_core::{DamageType, Mod, StatMod, Weapon, WeaponSlot};
use wf_engine::calc::{calculate, ResolvedMod};
use wf_engine::frame::{CastOutcome, EnemyEffect};
use wf_engine::precept::{precept, PreceptEffect};
use wf_engine::resolve::{mod_slot, Catalog};
use wf_engine::target::Target;
use wf_engine::{Build, BuildMod, Resolved, ResolvedCompanion};

pub fn dt_name(dt: &DamageType) -> String {
    match dt {
        DamageType::Other(s) => s.to_ascii_lowercase(),
        _ => format!("{dt:?}").to_ascii_lowercase(),
    }
}

/// `buff:crit_chance`, `buff:element:heat`, `buff:vulnerability`.
fn buff_tag(kind: &wf_engine::build::BuffKind) -> String {
    match serde_json::to_value(kind).unwrap_or_default() {
        serde_json::Value::String(s) => format!("buff:{s}"),
        // Tagged: {"kind": "element", "damage_type": "Heat"}.
        serde_json::Value::Object(o) if o.get("kind").is_some_and(|k| k.is_string()) => {
            let k = o["kind"].as_str().unwrap_or_default();
            if k == "vulnerability" {
                return "vulnerability".into();
            }
            match o.get("damage_type").and_then(|d| d.as_str()) {
                Some(d) => format!("buff:{k}:{}", d.to_ascii_lowercase()),
                None => format!("buff:{k}"),
            }
        }
        serde_json::Value::Object(o) => {
            let (k, v) = o.iter().next().map(|(k, v)| (k.clone(), v.clone())).unwrap_or_default();
            if k == "vulnerability" {
                return "vulnerability".into();
            }
            match v.get("damage_type").and_then(|d| d.as_str()) {
                Some(d) => format!("buff:{k}:{}", d.to_ascii_lowercase()),
                None => format!("buff:{k}"),
            }
        }
        _ => "buff:other".into(),
    }
}

/// The tag a mod condition's trigger uses: `On Kill` → `kill`,
/// `On Heat Status Effect` → `proc:heat`. `None` for always-on wording
/// (`When Aiming`, a bare duration).
pub fn trigger_tag(trigger: &str) -> Option<String> {
    let s = trigger.trim().to_ascii_lowercase();
    if matches!(s.as_str(), "when aiming" | "timed" | "squad" | "on aim") {
        return None;
    }
    // "On Primary Weapon Kill", "On Melee Kill", "On Pistol Weak Point Kill":
    // only that slot's (or class's) kills count.
    let slot = [
        ("primary", "primary"),
        ("pistol", "secondary"),
        ("secondary", "secondary"),
        ("melee", "melee"),
        ("shotgun", "shotgun"),
        ("bow", "bow"),
    ]
    .into_iter()
    .find(|(w, _)| s.split(|c: char| !c.is_ascii_alphabetic()).any(|x| x == *w))
    .map(|(_, f)| format!(":{f}"))
    .unwrap_or_default();
    if s.contains("heavy attack") {
        return Some(if s.contains("kill") { "heavy_kill" } else { "heavy_hit" }.into());
    }
    if s.contains("finisher") || s.contains("mercy") {
        return Some(format!("trigger:{s}"));
    }
    if s.contains("headshot kill") || s.contains("weak point kill") {
        return Some(format!("headshot_kill{slot}"));
    }
    if s.contains("headshot") || s.contains("weak point") {
        return Some(format!("headshot{slot}"));
    }
    if s == "on kill" || s.contains(" kill") {
        return Some(format!("kill{slot}"));
    }
    if s == "on status effect" {
        return Some("proc:*".into());
    }
    if s.contains("reload") {
        return Some("reload".into());
    }
    if s.contains("critical") || s == "on crit" {
        return Some("crit".into());
    }
    if s == "on hit" || s == "on damage" {
        return Some("hit".into());
    }
    if let Some(rest) = s.strip_prefix("on ").map(|r| r.strip_prefix("weapon ").unwrap_or(r)) {
        if let Some(name) = rest.strip_suffix(" status effect").or_else(|| rest.strip_suffix(" proc")) {
            let dt = DamageType::parse_name(name);
            if !matches!(dt, DamageType::Other(_)) {
                return Some(format!("proc:{}", dt_name(&dt)));
            }
        }
    }
    Some(format!("trigger:{s}"))
}

/// What one stat line uses, and what its effect goes on (`to Pistols`,
/// Melee Damage).
fn stat_uses(t: &mut Tagged, s: &StatMod) {
    let c = wf_engine::condition::parse(s);
    // "+45% Fire Rate for Secondary Weapons" (Amalgam Furax Body Count) is a
    // melee mod reaching the loadout's secondary (`mods.other_slot`), not a
    // mod that only fits secondaries.
    let other_slot = s.qualifier.as_deref().is_some_and(|q| q.to_ascii_lowercase().contains(" weapons"))
        && s.qualifier.as_deref().is_some_and(|q| q.to_ascii_lowercase().contains("for "));
    if s.stat == wf_core::Stat::ComboDuration && c.trigger.is_none() {
        t.produce("combo_time");
    }
    if c.combo_scaled {
        t.use_("combo_time");
    }
    let applies = if other_slot { None } else { c.applies_to.clone() };
    let on = applies.or_else(|| match s.stat {
        wf_core::Stat::MeleeDamage => Some("melee".to_string()),
        _ => None,
    });
    if let Some(f) = on {
        if !t.fits.contains(&f) {
            t.fits.push(f);
        }
    }
    if let Some(tr) = c.trigger.as_deref().and_then(trigger_tag) {
        t.use_(tr);
    }
    if c.per_status_type {
        t.use_("status_variety");
    }
}

/// Adds hand-tagged links and tag hinders.
pub fn finish(t: &mut Tagged) {
    if t.uses.iter().any(|u| {
        u.as_str().starts_with("trigger:") && (u.as_str().contains("finisher") || u.as_str().contains("mercy"))
    }) {
        let n = "finisher and mercy kills are not simulated: this part links to nothing in a fight";
        if !t.not_simulated.iter().any(|x| x == n) {
            t.not_simulated.push(n.into());
        }
    }
    if let Some(h) = hand::find(&t.part.name) {
        h.produces.iter().for_each(|x| t.produce(*x));
        h.uses.iter().for_each(|x| t.use_(*x));
        h.hinders.iter().for_each(|x| t.hinder(*x));
        if !t.sources.iter().any(|s| s == h.source) {
            t.sources.push(h.source.into());
        }
        if let Some(n) = h.not_simulated {
            t.not_simulated.push(n.into());
        }
        for f in h.fits {
            if !t.fits.iter().any(|x| x == f) {
                t.fits.push(f.to_string());
            }
        }
    }
    for th in hand::TAG_HINDERS {
        if t.produces.iter().any(|p| p.as_str() == th.tag) {
            t.hinder(th.against);
            if !t.sources.iter().any(|s| s == th.source) {
                t.sources.push(th.source.into());
            }
        }
    }
}

/// A mod or arcane: its triggers (`On Kill` uses `kill`). `None` when it is
/// always on and not hand-tagged: nothing outside its weapon matters to it.
pub fn of_mod(kind: PartKind, name: &str, stats: &[StatMod]) -> Option<Tagged> {
    let mut t = Tagged::new(Part::new(kind, name));
    for s in stats {
        stat_uses(&mut t, s);
    }
    finish(&mut t);
    (!t.is_empty()).then_some(t)
}

/// A weapon's hits: kills, crits, headshots, reloads, and a proc tag for
/// each status type it can cause (after its mods).
pub fn of_weapon(part: Part, weapon: &Weapon, attack: usize, mods: &[ResolvedMod], build: &Build) -> Tagged {
    let mut t = Tagged::new(part);
    let Some(a) = weapon.attacks.get(attack) else { return t };
    let hit = calculate(weapon, a, mods, build, &Target::default());
    t.produce("hit");
    let fits = weapon_fits(weapon);
    for k in ["kill", "headshot", "headshot_kill"] {
        t.produce(k);
        for f in &fits {
            t.produce(format!("{k}:{f}"));
        }
    }
    if hit.modded.crit_chance > 0.0 {
        t.produce("crit");
    }
    if hit.modded.timing.magazine.is_some_and(|m| m > 0.0) {
        t.produce("reload");
    }
    for o in &hit.status.odds {
        if o.per_shot > 0.0 {
            t.produce(format!("proc:{}", dt_name(&o.damage_type)));
        }
    }
    if hit.status.odds.iter().any(|o| o.per_shot > 0.0) {
        t.produce("status_variety");
    }
    if mod_slot(weapon) == WeaponSlot::Primary {
        t.produce("primary_crit");
    }
    // Heavy attacks only happen when the build does them (`heavy_at`).
    if mod_slot(weapon) == WeaponSlot::Melee && build.heavy_at.is_some() {
        t.produce("heavy_hit");
        t.produce("heavy_kill");
    }
    t.fits = weapon_fits(weapon);
    t.use_("buff:*");
    t.use_("vulnerability");
    t.use_("armor_strip");
    finish(&mut t);
    t
}

/// What a weapon is, in the words arcanes and mods are typed with:
/// its slot, then `shotgun` or `bow` from its class.
pub fn weapon_fits(weapon: &Weapon) -> Vec<String> {
    let mut f = vec![match mod_slot(weapon) {
        WeaponSlot::Primary => "primary",
        WeaponSlot::Secondary => "secondary",
        WeaponSlot::Melee => "melee",
        _ => "other",
    }
    .to_string()];
    let class = weapon.class.as_ref().map(|c| c.value.to_ascii_lowercase()).unwrap_or_default();
    for k in ["shotgun", "bow"] {
        if class.contains(k) {
            f.push(k.to_string());
        }
    }
    f
}

/// An ability cast, from its script's outcome.
pub fn of_cast(o: &CastOutcome) -> Tagged {
    let mut t = Tagged::new(Part::new(PartKind::Cast, &o.ability));
    for b in &o.effects {
        t.produce(buff_tag(&b.buff.kind));
    }
    for e in &o.enemy {
        match e {
            EnemyEffect::Mark(m) => {
                if m.vulnerability > 0.0 {
                    t.produce("vulnerability");
                }
                if m.slow > 0.0 {
                    t.produce("slow");
                }
                if m.immobilize {
                    t.produce("immobilize");
                }
                if m.disarm {
                    t.produce("disarm");
                    t.produce("survival");
                }
                if m.growth {
                    t.produce("crit");
                }
                if let Some(x) = &m.explosion {
                    t.use_("kill");
                    t.produce("kill");
                    t.produce(format!("damage:{}", dt_name(&x.damage_type)));
                }
                if let Some(sp) = &m.sparks {
                    t.use_("hit");
                    if sp.status_chance > 0.0 {
                        t.produce(format!("proc:{}", dt_name(&sp.damage_type)));
                    }
                }
            }
            EnemyEffect::Strike { hits, procs, .. } => {
                t.produce("kill");
                if *procs {
                    for h in hits {
                        t.produce(format!("proc:{}", dt_name(&h.damage_type)));
                    }
                }
            }
            EnemyEffect::Pulse { hit, status_chance, .. } => {
                t.produce("kill");
                if *status_chance > 0.0 {
                    t.produce(format!("proc:{}", dt_name(&hit.damage_type)));
                }
            }
            EnemyEffect::Beam { hits, procs, .. } => {
                t.use_("hit");
                if *procs {
                    for h in hits {
                        t.produce(format!("proc:{}", dt_name(&h.damage_type)));
                    }
                }
            }
            // Spores: spread on kills, burst by weapon hits under Toxic Lash.
            EnemyEffect::Infect(x) => {
                t.produce("infection");
                t.produce("kill");
                t.use_("kill");
                if x.status_chance > 0.0 {
                    t.produce(format!("proc:{}", dt_name(&x.damage_type)));
                }
            }
            EnemyEffect::Burst { .. } => {
                t.use_("infection");
                t.use_("hit");
            }
            // Holograms copy weapon hits: more hits, kills and procs.
            EnemyEffect::Clones { .. } => {
                t.use_("hit");
                t.produce("hit");
                t.produce("kill");
            }
        }
        if let EnemyEffect::Pulse { infected_multiplier, .. } = e {
            if *infected_multiplier > 0.0 {
                t.use_("infection");
            }
        }
        if let EnemyEffect::Mark(m) = e {
            if m.spread_on_death {
                t.use_("infection");
            }
        }
    }
    for g in &o.grows {
        match &g.buff {
            Some(b) => t.produce(buff_tag(&b.kind)),
            None => t.produce("survival"),
        }
        if g.per_kill > 0.0 {
            t.use_(match g.kills.as_deref() {
                Some("melee") => "kill:melee",
                Some("ranged") => "kill",
                _ => "kill",
            });
        }
        if g.per_health_lost > 0.0 || g.per_shield_lost > 0.0 || g.per_absorbed > 0.0 {
            t.use_("damage_taken");
        }
    }
    if o.weapon_attack.is_some() {
        t.use_("energy");
    }
    if t.produces.iter().any(|p| p.as_str().starts_with("proc:")) {
        t.produce("status_variety");
    }
    if o.energy_multiplier.is_some() {
        t.produce("energy");
    }
    if o.drain.is_some() {
        t.use_("energy");
    }
    if o.cost > 0.0 {
        t.use_("energy_cost");
    }
    if !o.defense.is_empty() {
        t.produce("survival");
    }
    if let Some(w) = &o.exalted_weapon {
        t.produce(format!("exalted:{}", w.to_ascii_lowercase()));
        t.use_("buff:*");
    }
    finish(&mut t);
    t
}

/// The companion: its weapon's procs and hits (which count as companion
/// hits for the Prismatic Gem), and the player's Vulnerability buffs.
pub fn of_companion(rc: &ResolvedCompanion) -> Tagged {
    let mut t =
        of_weapon(Part::new(PartKind::Companion, &rc.companion.name), &rc.weapon, rc.attack_index, &rc.mods, &rc.build);
    // It uses only Vulnerability from the player (companion.no_frame_buffs),
    // and its hits are not the player's headshots or reloads.
    t.uses.retain(|u| u.as_str() == "vulnerability" || u.as_str() == "armor_strip");
    t.produces.retain(|p| !p.as_str().contains(':') || p.as_str().starts_with("proc:"));
    t.fits.clear();
    t.produces.retain(|p| !(p.as_str().starts_with("headshot") || matches!(p.as_str(), "reload" | "primary_crit")));
    t.produce("companion_hit");
    t
}

/// A precept, from its effect if the engine reads it.
pub fn of_precept(name: &str, lines: &[String]) -> Tagged {
    let mut t = Tagged::new(Part::new(PartKind::Precept, name));
    match precept(name, lines) {
        Some(p) => match p.effect {
            PreceptEffect::Attack { strip, .. } => {
                t.produce("companion_hit");
                if strip > 0.0 {
                    t.produce("armor_strip");
                }
            }
            PreceptEffect::PlayerBuff { buff, .. } => t.produce(buff_tag(&buff.kind)),
            PreceptEffect::Charm { .. } => t.produce(buff_tag(&wf_engine::build::BuffKind::CritChanceFloor)),
            PreceptEffect::Strike(s) => {
                t.produce("companion_hit");
                for d in &s.forced {
                    t.produce(format!("proc:{}", d.as_str().to_ascii_lowercase()));
                }
            }
            PreceptEffect::StripOnHit { .. } => t.produce("armor_strip"),
            PreceptEffect::Mark { .. } | PreceptEffect::Specters { .. } | PreceptEffect::WeaponAttack { .. } => {
                t.produce("companion_hit")
            }
            // Survival effects: nothing else in the loadout feeds on them.
            PreceptEffect::Decoy { .. } | PreceptEffect::Heal { .. } | PreceptEffect::ShieldRestore { .. } => {}
        },
        None => t.not_simulated.push(format!("{name}: not simulated")),
    }
    finish(&mut t);
    t
}

fn first_mod(cat: &dyn Catalog, name: &str) -> Option<Mod> {
    let mut list = cat.mods(name);
    let i = list
        .iter()
        .enumerate()
        .filter(|(_, m)| m.name.eq_ignore_ascii_case(name))
        .max_by_key(|(_, m)| m.max_rank.value)
        .map(|(i, _)| i)?;
    Some(list.swap_remove(i))
}

fn name_of(m: &BuildMod) -> String {
    match m {
        BuildMod::Named { name, .. } => name.clone(),
        BuildMod::Custom { custom } => custom.name.clone(),
    }
}

/// Every part of a resolved loadout with its tags. Mods and arcanes that
/// are always on (and not hand-tagged) are left out: nothing outside their
/// weapon feeds them.
pub fn of_loadout(cat: &dyn Catalog, r: &Resolved, b: &Build) -> Vec<Tagged> {
    let mut out = vec![of_weapon(Part::new(PartKind::Weapon, &r.weapon.name), &r.weapon, r.attack_index, &r.mods, b)];
    for (i, m) in r.mods.iter().enumerate() {
        let kind = if i < r.mod_count { PartKind::Mod } else { PartKind::Arcane };
        out.extend(of_mod(kind, &m.name, &m.stats));
    }
    if let Some(f) = &r.frame {
        for o in &f.outcomes {
            out.push(of_cast(o));
        }
        if let Some(fb) = &b.frame {
            for (list, kind) in [(&fb.mods, PartKind::FrameMod), (&fb.arcanes, PartKind::FrameArcane)] {
                for m in list {
                    let n = name_of(m);
                    let stats = first_mod(cat, &n).and_then(|m| m.ranks.last().map(|r| r.stats.clone()));
                    out.extend(of_mod(kind, &n, &stats.unwrap_or_default()));
                }
            }
        }
    }
    if let Some(rc) = &r.companion {
        out.push(of_companion(rc));
        let precepts: Vec<String> =
            b.companion.as_ref().map(|c| c.precepts.iter().map(name_of).collect()).unwrap_or_default();
        for (n, lines) in &rc.precepts {
            if precepts.iter().any(|p| p.eq_ignore_ascii_case(n)) {
                out.push(of_precept(n, lines));
            }
        }
        for m in &rc.mods {
            if let Some(mut t) = of_mod(PartKind::CompanionMod, &m.name, &m.stats) {
                finish(&mut t);
                out.push(t);
            }
        }
    }
    if let Some(l) = &b.loadout {
        for (slot, w) in [("primary", &l.primary), ("secondary", &l.secondary), ("melee", &l.melee)] {
            if w.is_some() {
                let mut t = Tagged::new(Part::new(PartKind::Carried, slot));
                if slot == "primary" {
                    t.produce("primary_crit");
                }
                t.not_simulated.push(format!("the {slot} is carried, not fired"));
                out.push(t);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::trigger_tag;

    #[test]
    fn triggers_read_their_slot() {
        let t = |s: &str| trigger_tag(s);
        assert_eq!(t("On Kill").as_deref(), Some("kill"));
        assert_eq!(t("On Primary Weapon Kill").as_deref(), Some("kill:primary"));
        assert_eq!(t("On Melee Kill").as_deref(), Some("kill:melee"));
        assert_eq!(t("On Pistol Weak Point Kill").as_deref(), Some("headshot_kill:secondary"));
        assert_eq!(t("On Heat Status Effect").as_deref(), Some("proc:heat"));
        assert_eq!(t("On Weapon Impact Status Effect").as_deref(), Some("proc:impact"));
        assert_eq!(t("On Status Effect").as_deref(), Some("proc:*"));
        assert_eq!(t("On Finisher Kill").as_deref(), Some("trigger:on finisher kill"));
        assert_eq!(t("On Heavy Attack Hit").as_deref(), Some("heavy_hit"));
        assert_eq!(t("On Heavy Attack Kill").as_deref(), Some("heavy_kill"));
        assert_eq!(t("When Aiming"), None);
    }
}
