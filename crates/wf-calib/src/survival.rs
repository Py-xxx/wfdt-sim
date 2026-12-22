//! A quick survivability check for a Warframe build, without a fight.

use crate::catalog::StoreCatalog;
use serde_json::{json, Value};
use wf_engine::defense;
use wf_engine::rules::RulesUsed;
use wf_engine::Build;

/// A quick survivability check: EHP with and without the build's defensive
/// casts up, shield gate and recharge, and against an enemy at a level the
/// damage per hit and hits to go down. No fight is simulated.
pub fn check(
    cat: &StoreCatalog,
    b: &Build,
    enemy: Option<&str>,
    level: f64,
) -> Result<(Value, Vec<&'static str>), String> {
    let fb = b.frame.as_ref().ok_or("the build has no \"frame\"")?;
    let mut rules = RulesUsed::default();
    let rf = wf_engine::frame::resolve_frame(cat, fb, &mut rules)?;
    for id in ["player.armor", "player.shields", "player.shield_gate", "player.shield_recharge"] {
        rules.add(id);
    }
    let st = &rf.stats;
    // Every defensive effect at its strongest (all charges, no decay).
    let mut keep = 1.0;
    let mut keep_ranged = 1.0;
    let (mut overguard, mut overshield, mut health_bonus, mut armor_bonus, mut heal) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut effects = Vec::new();
    for o in &rf.outcomes {
        for d in &o.defense {
            let dr = d.reduction(d.damage_reduction, d.charges);
            keep_ranged *= 1.0 - dr;
            if !d.ranged_only {
                keep *= 1.0 - dr;
            }
            overguard += d.overguard;
            overshield += d.overshield;
            health_bonus += d.health_bonus;
            armor_bonus += d.armor_bonus;
            heal += d.heal_per_s;
            effects.push(json!({"ability": o.ability, "damage_reduction": dr, "ranged_only": d.ranged_only,
                "overguard": d.overguard, "overshield": d.overshield, "invulnerable": d.invulnerable,
                "heal_per_s": d.heal_per_s, "health_bonus": d.health_bonus, "armor_bonus": d.armor_bonus}));
        }
    }
    if !effects.is_empty() {
        rules.add("player.damage_reduction");
    }
    let (health, armor) = (st.health + health_bonus, st.armor + armor_bonus);
    let shield_all = st.shield + overshield.min(defense::OVERSHIELD_CAP);
    let base = defense::ehp(st.health, st.shield, st.armor, 0.0);
    let up = |keep: f64| defense::ehp(health, shield_all, armor, 1.0 - keep) + overguard;
    let rate = defense::recharge_rate(st.shield, 0.0);
    let mut v = json!({
        "warframe": rf.warframe.name,
        "health": st.health, "shield": st.shield, "armor": st.armor,
        "armor_reduction": defense::armor_reduction(st.armor),
        "ehp": base,
        "ehp_vs_toxin": st.health / (1.0 - defense::armor_reduction(st.armor)),
        "with_abilities": {
            "effects": effects,
            "ehp_vs_melee": up(keep),
            "ehp_vs_ranged": up(keep_ranged),
            "heal_per_s": heal,
        },
        "shield_gate_s": if st.shield > 0.0 { json!(defense::gate_seconds(st.shield)) } else { json!(null) },
        "shield_recharge_per_s": rate,
        "shield_full_recharge_s": if st.shield > 0.0 { json!(1.0 + st.shield / rate) } else { json!(null) },
        "how": "EHP counts health behind armor plus shields at half damage, against non-Toxin damage; with_abilities has every defensive cast up at full strength. Shield gates add time, not EHP: for a fight, use evaluate_build with a Warframe build (enemies attack by default).",
    });
    if let Some(name) = enemy {
        let sc = wf_sim::Scenario {
            enemies: vec![wf_sim::Spawn { unit: name.to_string(), count: 1, eximus: false }],
            ..wf_sim::Scenario::single(name, level)
        };
        let (units, unit_notes) = wf_sim::lookup_units(cat, &sc)?;
        let foe = &units[0];
        let melee = foe.enemy.kind.as_deref().unwrap_or("").to_ascii_lowercase().contains("melee");
        let gun = wf_sim::enemy_gun(foe, level, melee).ok_or_else(|| format!("{name} has no attack in the data"))?;
        rules.add("enemy.damage_scaling");
        rules.add("enemy.attack_data");
        if !wf_sim::scaling::faction_listed(&foe.enemy.faction) {
            rules.add("enemy.faction_fallback");
        }
        let hit = gun.other + gun.toxin;
        let k = if gun.melee { keep } else { keep_ranged };
        let to_health = |keep: f64, armor: f64| hit * keep * (1.0 - defense::armor_reduction(armor));
        let hits = |pool: f64, per: f64| if per > 0.0 { (pool / per).ceil() } else { f64::INFINITY };
        let shield_hits = |keep: f64, sh: f64| hits(sh, gun.other * keep * defense::SHIELD_SHARE);
        v["enemy"] = json!({
            "name": foe.enemy.name, "faction": foe.enemy.faction, "level": level,
            "attack": gun,
            "damage_per_hit": hit,
            "bare": {"hits_to_break_shields": shield_hits(1.0, st.shield), "hits_to_kill_after": hits(st.health, to_health(1.0, st.armor))},
            "with_abilities": {"hits_to_break_shields": shield_hits(k, shield_all),
                "hits_to_kill_after": hits(health + overguard, to_health(k, armor))},
            "notes": unit_notes,
        });
    }
    let ids: Vec<&'static str> = rules.ids().collect();
    v["rules"] = json!(ids);
    Ok((v, ids))
}

