//! Simulacrum plans for damage the player takes: what one enemy hit costs,
//! how often the enemy fires, and how long a Warframe with no abilities
//! lasts against a group. The first two check the enemy data and damage
//! scaling; the last tells which realism preset's incoming fire fits.

use crate::catalog::StoreCatalog;
use crate::plan::{Hypothesis, Observable, Plan, Tol};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use wf_engine::defense;
use wf_engine::rules::RulesUsed;
use wf_engine::Build;
use wf_sim::{Gun, Preset, Realism, Scenario, SimOptions, Spawn};

/// Shots a gun fires in `seconds` of steady fire from a full magazine.
pub fn shots_in(g: &Gun, seconds: f64) -> u32 {
    let full = g.magazine.unwrap_or(u32::MAX).max(1);
    let (mut t, mut n, mut mag) = (0.0, 0u32, full);
    while t <= seconds + 1e-9 {
        n += 1;
        mag -= 1;
        if mag == 0 {
            t += g.reload;
            mag = full;
        } else {
            t += g.interval;
        }
    }
    n
}

pub struct IncomingInput<'a> {
    pub build: Build,
    pub enemy: &'a str,
    pub level: f64,
    /// Enemies for the time-to-down run.
    pub count: u32,
}

pub fn plan(cat: &StoreCatalog, input: IncomingInput) -> Result<Plan, String> {
    let IncomingInput { mut build, enemy, level, count } = input;
    let fb = build.frame.as_mut().ok_or("an incoming-damage test needs a build with a \"frame\"")?;
    // No abilities: the test measures the bare Warframe.
    fb.casts.clear();
    let fb = fb.clone();
    let mut rules = RulesUsed::default();
    let rf = wf_engine::frame::resolve_frame(cat, &fb, &mut rules)?;
    let st = &rf.stats;
    let sc = Scenario {
        enemies: vec![Spawn { unit: enemy.to_string(), count: count.max(1), eximus: false }],
        duration: 120.0,
        enemies_attack: Some(true),
        // A Simulacrum test: no orbs (`realism.no_orbs_simulacrum`).
        orbs: false,
        ..Scenario::single(enemy, level)
    };
    let (units, mut notes) = wf_sim::lookup_units(cat, &sc)?;
    let foe = &units[0];
    let gun = wf_sim::enemy_gun(foe, level, false).ok_or_else(|| format!("{enemy} has no attack in the data"))?;
    let dr = defense::armor_reduction(st.armor);
    let shield_hit = gun.other * defense::SHIELD_SHARE;
    let health_hit = (gun.other + gun.toxin) * (1.0 - dr);
    let shots = shots_in(&gun, 10.0);

    let mut observe = vec![
        Observable {
            key: "incoming.shield_per_hit".into(),
            what: format!(
                "shield points lost to one {} hit on full shields ({} shields)",
                gun.weapon.as_deref().unwrap_or("enemy"),
                st.shield.round()
            ),
            tolerance: Tol::Popup,
        },
        Observable {
            key: "incoming.health_per_hit".into(),
            what: format!(
                "health lost to one hit with shields empty and the gate over ({} health, {} armor)",
                st.health.round(),
                st.armor.round()
            ),
            tolerance: Tol::Popup,
        },
    ];
    if !gun.melee {
        observe.push(Observable {
            key: "incoming.shots_10s".into(),
            what: "shots the enemy fires in 10 s of steady fire, counted from its first shot (a recording helps)"
                .into(),
            tolerance: Tol::Absolute { value: (shots as f64 * 0.15).max(1.0) },
        });
    }
    observe.push(Observable {
        key: "incoming.time_to_down".into(),
        what: format!(
            "seconds from spawning {} {} until you are downed, standing in the open, casting nothing and not shooting",
            count.max(1),
            enemy
        ),
        tolerance: Tol::Range,
    });

    // One reading per preset; the per-hit and timing numbers are the same in all.
    let mut hypotheses = Vec::new();
    for (name, p) in [("default", Preset::Good), ("casual", Preset::Casual), ("perfect", Preset::Perfect)] {
        let mut real = Realism::preset(p);
        real.accuracy = 0.0;
        let opts = SimOptions { runs: 200, seed: 7, trace_seconds: 0.0, realism: real.clone() };
        let r = wf_sim::simulate(cat, cat, &build, &sc, &opts)?;
        let s = r.survival.as_ref().ok_or("the fight had no incoming fire")?;
        let mut values = BTreeMap::new();
        values.insert("incoming.shield_per_hit".into(), json!(round2(shield_hit)));
        values.insert("incoming.health_per_hit".into(), json!(round2(health_hit)));
        if !gun.melee {
            values.insert("incoming.shots_10s".into(), json!(shots));
        }
        let ttd: Value = match &s.time_to_death {
            Some(t) => json!([round2(t.p10), round2(t.median), round2(t.p90)]),
            None => json!(null),
        };
        if s.survival_chance > 0.1 {
            notes.push(format!(
                "{name}: the player lives through 120 s in {:.0}% of runs; use more enemies or a higher level",
                s.survival_chance * 100.0
            ));
        }
        values.insert("incoming.time_to_down".into(), ttd);
        hypotheses.push(Hypothesis {
            name: name.into(),
            statement: format!(
                "{} preset: enemy AI fire, player moving {:.0}% of the time, hit chance x{:.2}, bursts going ahead {:.0}%",
                if name == "default" { "good (default)" } else { name },
                real.player_movement * 100.0,
                real.incoming_hit_rate,
                real.enemy_fire_share * 100.0
            ),
            values,
        });
    }
    notes.push(format!(
        "{} at level {}: {:.1} per hit ({} other, {} Toxin) from \"{}\"{}, {} s between shots, magazine {}, reload {} s",
        foe.enemy.name,
        level,
        gun.other + gun.toxin,
        round2(gun.other),
        round2(gun.toxin),
        gun.attack,
        gun.weapon.as_ref().map(|w| format!(" ({w})")).unwrap_or_default(),
        round2(gun.interval),
        gun.magazine.map(|m| m.to_string()).unwrap_or_else(|| "none".into()),
        gun.reload
    ));
    notes.push(
        "the per-hit numbers check enemy.damage_scaling and player.armor/player.shields; shots in 10 s checks \
         enemy.fire_timing (with the enemy AI: enemy.burst_fire, enemy.heavy_sustained); time to down picks \
         the preset whose incoming fire fits (enemy.aim_graph and enemy.player_movement; without the AI, \
         realism.incoming_hits and enemy.fire_share). Enemy status procs on the player are simulated \
         (player_status.*)."
            .into(),
    );
    if gun.pellets > 1 {
        notes.push(format!("the attack fires {} pellets; a hit here is one pellet", gun.pellets));
    }
    let steps = vec![
        format!(
            "Equip {} with these mods and no abilities in use. In the Simulacrum, set {} to level {}.",
            rf.warframe.name, enemy, level
        ),
        "Spawn one, let a single shot land on full shields, and read the shield number before and after.".into(),
        "Let the shields break, wait out the gate (about 1-2 s with no hits), then read health before and after one hit."
            .into(),
        "Record 10 s of the enemy firing and count its shots.".into(),
        format!(
            "Reset, spawn {} at once, start a stopwatch, and stand in the open without shooting until downed. Repeat 3-5 times.",
            count.max(1)
        ),
    ];
    Ok(Plan {
        kind: "incoming".into(),
        subject: format!("incoming {} L{}", foe.enemy.name, level),
        rule_status: None,
        build,
        target: json!({"enemy": enemy, "level": level, "count": count.max(1)}),
        scenario: Some(sc),
        steps,
        observe,
        hypotheses,
        distinguishable: true,
        samples_needed: BTreeMap::new(),
        notes,
    })
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gun(interval: f64, magazine: u32, reload: f64) -> Gun {
        Gun {
            attack: "Shot".into(),
            weapon: None,
            other: 10.0,
            toxin: 0.0,
            pellets: 1,
            interval,
            magazine: Some(magazine),
            reload,
            melee: false,
            ..Default::default()
        }
    }

    #[test]
    fn shots_count_reloads() {
        // 1 s apart, no reload in 10 s: shots at 0..=10.
        assert_eq!(shots_in(&gun(1.0, 100, 2.0), 10.0), 11);
        // Magazine 5 at 1 s, 5 s reload: 0-4, reload to 9, 9-10.
        assert_eq!(shots_in(&gun(1.0, 5, 5.0), 10.0), 7);
    }
}
