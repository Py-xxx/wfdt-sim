//! Ability realism in the fight: one-handed casts, energy regeneration,
//! recasts only when useful, cone geometry, Immolation's heat, Toxic Lash's
//! forced procs, Electric Shield's wall, Penance's sacrifice, Whipclaw
//! against held enemies, and Magnetize's worked example.

use std::collections::BTreeMap;
use wf_core::DamageType::{self, *};
use wf_core::*;
use wf_engine::build::{Buff, BuffKind};
use wf_engine::calc::ResolvedMod;
use wf_engine::frame::{
    CastMode, CastOutcome, CastPlan, Casting, Defense, EnemyEffect, Field, FrameStats, HeatChange, Mark, PerTarget,
    ResolvedFrame, Sacrifice, TimedBuff, TypedDamage, Wall,
};
use wf_engine::{Build, Resolved};
use wf_sim::*;

// ------------------------------------------------------------ helpers

fn s<T>(v: T) -> Sourced<T> {
    Sourced::new(v, SourceKind::Manual)
}

/// A hitscan auto rifle: `damage` Impact per shot, 10 shots a second,
/// a magazine that does not run out in these fights.
fn rifle(damage: f64) -> Weapon {
    let attack = Attack {
        name: "Normal Attack".into(),
        index: 0,
        form: AttackForm::Normal,
        parent: None,
        trigger: Some(s(TriggerType::Auto)),
        shot_type: Some(s(ShotType::HitScan)),
        damage: s([(Impact, damage)].into_iter().collect::<BTreeMap<_, _>>()),
        crit_chance: Some(s(0.0)),
        crit_multiplier: Some(s(2.0)),
        status_chance: Some(s(0.0)),
        fire_rate: Some(s(10.0)),
        multishot: Some(s(1.0)),
        ammo_cost: None,
        burst: None,
        charge_time: None,
        falloff: None,
        punch_through: None,
        projectile_speed: None,
        range: None,
        forced_procs: vec![],
        extra_headshot_damage: None,
        explosion_delay: None,
        incarnon_charges: None,
        co: None,
        extra: BTreeMap::new(),
    };
    Weapon {
        id: ItemId::new("/Test/Weapon"),
        name: "Test Weapon".into(),
        slot: s(WeaponSlot::Primary),
        mods_as: None,
        class: None,
        trigger: Some(s(TriggerType::Auto)),
        trigger_modes: vec![],
        magazine: Some(s(100_000.0)),
        reload_time: Some(s(2.0)),
        reload_style: s(ReloadStyle::Normal),
        ammo_max: Some(s(1_000_000.0)),
        ammo_pickup: None,
        disposition: None,
        mastery: None,
        spool: None,
        polarities: s(vec![]),
        exilus_polarity: None,
        stance_polarity: None,
        compat_tags: s(vec![]),
        traits: vec![],
        incarnon_charge_gain: None,
        attacks: vec![attack],
        extra: BTreeMap::new(),
    }
}

fn stats() -> FrameStats {
    FrameStats {
        strength: 1.0,
        duration: 1.0,
        range: 1.0,
        efficiency: 1.0,
        casting_speed: 0.0,
        energy_max: 100.0,
        health: 100.0,
        shield: 100.0,
        armor: 100.0,
        base_health: 0.0,
        base_shield: 0.0,
        base_armor: 0.0,
        battery: 0.75,
        energy_regen: 0.0,
        sources: vec![],
        slot_strength: [0.0; 4],
        health_regen: 0.0,
        fixed_gate: None,
        adaptation: None,
        orbs: Default::default(),
    }
}

/// A cast named "Test Ability" with no cost and no cast time.
fn cast() -> CastOutcome {
    CastOutcome {
        ability: "Test Ability".into(),
        helminth: false,
        cost: 0.0,
        drain: None,
        cast_time: 0.0,
        effects: vec![],
        refreshable: false,
        exalted_weapon: None,
        energy_multiplier: None,
        placed: false,
        enemy: vec![],
        defense: vec![],
        grows: vec![],
        weapon_attack: None,
        casting: Casting::default(),
        rules: vec![],
        notes: vec![],
    }
}

/// The rifle with a Warframe casting `outcomes` (kept up, in order).
fn frame(damage: f64, stats: FrameStats, outcomes: Vec<CastOutcome>) -> Resolved {
    let warframe = Warframe {
        id: ItemId::new("/Test/Frame"),
        name: "Test Frame".into(),
        kind: FrameKind::Warframe,
        health: s(100.0),
        shield: s(100.0),
        armor: s(100.0),
        energy: s(100.0),
        sprint_speed: None,
        initial_energy: None,
        health_rank30: None,
        shield_rank30: None,
        energy_rank30: None,
        mastery: None,
        aura_polarity: None,
        exilus_polarity: None,
        polarities: s(vec![]),
        abilities: vec![],
        passive: None,
        subsumed: None,
        extra: BTreeMap::new(),
    };
    let casts = outcomes
        .iter()
        .map(|o| CastPlan { ability: o.ability.clone(), mode: CastMode::KeepUp, variant: None })
        .collect();
    Resolved {
        weapon: rifle(damage),
        attack_index: 0,
        mods: Vec::<ResolvedMod>::new(),
        mod_count: 0,
        arcane_on: vec![],
        frame: Some(ResolvedFrame {
            warframe,
            abilities: vec![],
            stats,
            casts,
            outcomes,
            notes: vec![],
            weapon_lines: vec![],
        }),
        frame_rules: vec![],
        notes: vec![],
        companion: None,
        loadout: vec![],
    }
}

fn mark(m: impl FnOnce(&mut Mark)) -> EnemyEffect {
    let mut x = Mark {
        seconds: 1000.0,
        radius: 1000.0,
        wave_start: 0.0,
        wave_speed: 0.0,
        vulnerability: 0.0,
        explosion: None,
        sparks: None,
        growth: false,
        immobilize: false,
        disarm: false,
        slow: 0.0,
        spread_on_death: false,
        armor_strip: 0.0,
        targets: 0,
        cone: 0.0,
        line_width: 0.0,
        recast_unaffected: false,
        recast_wave: false,
        aura: false,
        drain_per_enemy: 0.0,
        drain_cap: 0,
        pillage: 0.0,
        armor_reduction: 0.0,
        curse: 0.0,
        field: None,
        pull: None,
        weapon_cast_multiplier: 0.0,
        weapon_cast_share: 0.0,
        weapon_cast_immune: false,
        spread: 0.0,
    };
    m(&mut x);
    EnemyEffect::Mark(x)
}

fn enemy(name: &str, health: f64) -> Foe {
    Foe::from(Enemy {
        id: ItemId::new(format!("/Test/{name}")),
        name: name.into(),
        faction: "Test".into(),
        kind: Some("Ranged".into()),
        base_level: s(1.0),
        health: s(health),
        eximus_health: None,
        shield: None,
        armor: None,
        overguard: None,
        affinity: None,
        body_multipliers: vec![],
        attacks: vec![],
        weapons: vec![],
        extra: BTreeMap::new(),
    })
}

fn steady() -> Realism {
    Realism {
        accuracy: 1.0,
        headshot_rate: 0.0,
        retarget_delay: 0.0,
        downtime: 0.0,
        max_semi_rate: 100.0,
        manual_reload: true,
        ammo_pickup_chance: 0.0,
        aiming: false,
        energy_per_s: 0.0,
        growth_hit_rate: 0.0,
        incoming_hit_rate: 1.0,
        enemy_fire_share: 1.0,
        melee_arc: 180.0,
        // No orbs: these fights check other things.
        orb_pickup: 0.0,
        orb_delay: 3.0,
        enemy_ai: false,
        player_movement: 0.0,
    }
}

fn build() -> Build {
    serde_json::from_str(r#"{"weapon": "Test Weapon"}"#).unwrap()
}

fn dummy(duration: f64) -> Scenario {
    Scenario::dummy("Dummy", 1.0, duration)
}

/// `count` enemies named Tank scattered up to `spread` m around the player.
fn crowd(count: u32, spread: f64, duration: f64) -> Scenario {
    Scenario {
        kind: ScenarioKind::Room,
        enemies: vec![Spawn { unit: "Tank".into(), count, eximus: false }],
        distance: 0.0,
        spread,
        moving: false,
        enemies_attack: Some(false),
        duration,
        ..Scenario::single("Tank", 1.0)
    }
}

fn run(r: &Resolved, sc: &Scenario, units: &[Foe], runs: u32) -> SimReport {
    run_with(r, &build(), sc, units, runs)
}

fn run_with(r: &Resolved, b: &Build, sc: &Scenario, units: &[Foe], runs: u32) -> SimReport {
    let opts = SimOptions { runs, seed: 42, trace_seconds: 0.0, realism: steady() };
    simulate_resolved(r, b, units, sc, &opts).unwrap()
}

fn source(r: &SimReport, k: &str) -> f64 {
    r.damage_by_source.get(k).map(|s| s.median).unwrap_or(0.0)
}

fn ability(r: &SimReport, k: &str) -> f64 {
    r.frame.as_ref().and_then(|f| f.abilities.get(k)).map(|s| s.median).unwrap_or(0.0)
}

fn casts(r: &SimReport) -> f64 {
    r.frame.as_ref().and_then(|f| f.casts.get("Test Ability")).map(|s| s.median).unwrap_or(0.0)
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1e-9)
}

// ------------------------------------------------------------ casting

/// frame.one_handed: a one-handed cast does not stop the weapon; a
/// two-handed 2 s cast costs 2 s of firing (20 shots of 100).
#[test]
fn one_handed_casts_keep_the_weapon_firing() {
    let mut two = cast();
    two.cast_time = 2.0;
    two.enemy = vec![mark(|_| {})];
    let mut one = two.clone();
    one.casting.one_handed = true;
    let units = [enemy("Dummy", 1e12)];
    let a = run(&frame(100.0, stats(), vec![two]), &dummy(10.0), &units, 1);
    let b = run(&frame(100.0, stats(), vec![one]), &dummy(10.0), &units, 1);
    let lost = source(&b, "direct") - source(&a, "direct");
    assert!(close(lost, 2000.0, 0.06), "lost {lost}");
    assert!(b.rules.used.contains(&"frame.one_handed"));
    assert!(close(ability(&b, "cast_seconds_one_handed"), 2.0, 1e-9));
    assert!(close(ability(&a, "cast_seconds"), 2.0, 1e-9));
}

/// frame.energy_regen: no regeneration by default; Energy Siphon-style
/// regeneration refills energy after a 1 s pause following each cast.
#[test]
fn energy_regen_pays_for_recasts() {
    let mut c = cast();
    c.cost = 50.0;
    c.enemy = vec![mark(|m| m.seconds = 2.0)];
    let units = [enemy("Dummy", 1e12)];
    let dry = run(&frame(1.0, stats(), vec![c.clone()]), &dummy(20.0), &units, 1);
    // 100 energy: casts at 0 and 2 s, then nothing comes in.
    assert_eq!(casts(&dry), 2.0);
    assert_eq!(ability(&dry, "energy_from_regen"), 0.0);
    let wet = run(&frame(1.0, FrameStats { energy_regen: 10.0, ..stats() }, vec![c]), &dummy(20.0), &units, 1);
    // From 3 s (1 s after the cast at 2 s), 50 energy every 5 s + 1 s pause.
    assert!(casts(&wet) >= 4.0, "{} casts", casts(&wet));
    assert!(ability(&wet, "energy_from_regen") > 100.0);
    assert!(wet.rules.used.contains(&"frame.energy_regen"));
}

/// frame.recast: a cast whose effect needs an enemy in reach waits for one.
#[test]
fn casts_wait_for_an_enemy_in_reach() {
    let mut c = cast();
    c.cost = 10.0;
    c.enemy = vec![mark(|m| m.radius = 5.0)];
    // The dummy stands at the scenario's default distance, beyond 5 m.
    let rep = run(&frame(1.0, stats(), vec![c]), &dummy(10.0), &[enemy("Dummy", 1e12)], 1);
    assert_eq!(casts(&rep), 0.0);
}

// ------------------------------------------------------------ geometry

/// ability.cone_aim: a strike with a cone hits only enemies around the
/// nearest one's direction; without a cone, everyone in range.
#[test]
fn cones_hit_only_enemies_in_front() {
    let strike = |cone: f64| {
        let mut c = cast();
        c.enemy = vec![EnemyEffect::Strike {
            hits: vec![TypedDamage { damage_type: DamageType::True, damage: 1.0 }],
            radius: 1000.0,
            procs: false,
            cone,
        }];
        frame(1e-6, stats(), vec![c])
    };
    let units = [enemy("Tank", 1e12)];
    let sc = crowd(60, 30.0, 1.0);
    let all = run(&strike(0.0), &sc, &units, 20);
    let front = run(&strike(60.0), &sc, &units, 20);
    assert_eq!(source(&all, "Test Ability"), 60.0);
    // A 60 degree cone holds about a sixth of a crowd all around.
    let hit = source(&front, "Test Ability");
    assert!((5.0..=20.0).contains(&hit), "{hit} hit");
    assert!(front.rules.used.contains(&"ability.cone_aim"));
}

/// Inferno: a cast that costs energy per enemy reached pays for each one,
/// up to its cap.
#[test]
fn per_target_cost_counts_the_enemies_reached() {
    let mut c = cast();
    c.casting.per_target = Some(PerTarget { energy: 10.0, cap: 3 });
    c.enemy = vec![EnemyEffect::Strike {
        hits: vec![TypedDamage { damage_type: DamageType::True, damage: 1.0 }],
        radius: 1000.0,
        procs: false,
        cone: 0.0,
    }];
    let rep = run(&frame(1e-6, stats(), vec![c]), &crowd(5, 10.0, 1.0), &[enemy("Tank", 1e12)], 1);
    assert_eq!(rep.frame.as_ref().unwrap().energy_spent.median, 30.0);
}

/// ability.wall_placement: Electric Shield's buffs reach gun shots through
/// the wall only; with every enemy behind the player, none get through.
#[test]
fn wall_buffs_only_shots_through_it() {
    let mut c = cast();
    c.effects = vec![TimedBuff {
        buff: Buff { label: "Test Ability".into(), kind: BuffKind::Multiplier, value: 1.0 },
        duration: 1000.0,
    }];
    let plain = run(&frame(100.0, stats(), vec![c.clone()]), &dummy(5.0), &[enemy("Dummy", 1e12)], 1);
    c.casting.wall = Some(Wall { width: 6.0, distance: 2.0 });
    let walled = run(&frame(100.0, stats(), vec![c]), &dummy(5.0), &[enemy("Dummy", 1e12)], 1);
    // The dummy stands straight ahead: every shot goes through.
    assert!(close(source(&walled, "direct"), source(&plain, "direct"), 1e-9));
    assert!(walled.rules.used.contains(&"ability.wall_placement"));
}

// ------------------------------------------------------------ heat

/// ability.immolation: heat fills at its rate; reduction follows it, and
/// at full heat the drain grows until energy runs out.
#[test]
fn heat_fills_then_drains_energy() {
    let mut c = cast();
    c.defense = vec![Defense {
        seconds: Some(1e6),
        damage_reduction: 0.4,
        heat_reduction: 0.85,
        heat_rate: 0.1,
        heat_drain: 1.0,
        ..Default::default()
    }];
    let rep = run(&frame(1.0, stats(), vec![c]), &dummy(60.0), &[enemy("Dummy", 1e12)], 1);
    // Full at 10 s; 100 energy lasts sqrt(2 x 100) = 14.1 s more.
    assert!(close(ability(&rep, "immolation_full_heat_at"), 10.0, 1e-6), "{:?}", rep.frame);
    assert!(close(ability(&rep, "immolation_heat_drain_energy"), 100.0, 0.02));
    // It ends there; recast for free, it fills again and ends again at once.
    assert!(rep.frame.as_ref().unwrap().channel_drops.median >= 1.0);
    assert!(rep.rules.used.contains(&"ability.immolation"));
}

/// Inferno raises the heat rate (`ability.immolation`).
#[test]
fn heat_changes_from_other_casts() {
    let mut imm = cast();
    imm.ability = "Immolation".into();
    imm.defense = vec![Defense {
        seconds: Some(1e6),
        damage_reduction: 0.4,
        heat_reduction: 0.85,
        heat_rate: 0.05,
        heat_drain: 1.0,
        ..Default::default()
    }];
    let mut inferno = cast();
    inferno.ability = "Inferno".into();
    inferno.casting.heat = Some(HeatChange { rate: 0.05, take: 0.0 });
    inferno.enemy = vec![mark(|m| m.seconds = 1000.0)];
    let fast = frame(1.0, stats(), vec![imm, inferno]);
    let rep = run(&fast, &dummy(60.0), &[enemy("Dummy", 1e12)], 1);
    // 0.05 + 0.05 per second: full at 10 s instead of 20 s.
    assert!(close(ability(&rep, "immolation_full_heat_at"), 10.0, 1e-6), "{:?}", rep.frame);
}

// ------------------------------------------------------------ Extra Hits

/// extra_hit.forced_proc: Toxic Lash's Extra Hit forces a Toxin proc that
/// ticks on the Extra Hit's own damage.
#[test]
fn forced_extra_hit_procs_tick() {
    let lash = |forced: bool| {
        let mut c = cast();
        c.effects = vec![TimedBuff {
            buff: Buff {
                label: "Test Ability".into(),
                kind: BuffKind::ExtraHit { damage_type: Toxin, only: None, forced_proc: forced, infected_twice: false },
                value: 0.3,
            },
            duration: 1000.0,
        }];
        frame(100.0, stats(), vec![c])
    };
    let units = [enemy("Dummy", 1e12)];
    let plain = run(&lash(false), &dummy(5.0), &units, 1);
    let forced = run(&lash(true), &dummy(5.0), &units, 1);
    assert_eq!(source(&plain, "Toxin"), 0.0, "{:?}", plain.damage_by_source);
    assert!(source(&forced, "Toxin") > 0.0, "{:?}", forced.damage_by_source);
    assert!(ability(&forced, "extra_hit_procs") >= 49.0);
    assert!(forced.rules.used.contains(&"extra_hit.forced_proc"));
}

/// An Extra Hit for melee does nothing for a gun.
#[test]
fn melee_only_extra_hit_skips_guns() {
    let mut c = cast();
    c.effects = vec![TimedBuff {
        buff: Buff {
            label: "Test Ability".into(),
            kind: BuffKind::ExtraHit {
                damage_type: Toxin,
                only: Some("melee".into()),
                forced_proc: false,
                infected_twice: false,
            },
            value: 1.0,
        },
        duration: 1000.0,
    }];
    let units = [enemy("Dummy", 1e12)];
    let with = run(&frame(100.0, stats(), vec![c]), &dummy(3.0), &units, 1);
    let without = run(&frame(100.0, stats(), vec![cast()]), &dummy(3.0), &units, 1);
    assert!(close(with.total_damage.median, without.total_damage.median, 1e-9));
}

// ------------------------------------------------------------ Penance

/// ability.penance_sacrifice: the duration comes from the shields at the
/// cast (100 here, the frame's when enemies do not attack).
#[test]
fn penance_lasts_by_shields_sacrificed() {
    let mut c = cast();
    c.effects = vec![TimedBuff {
        buff: Buff { label: "Test Ability".into(), kind: BuffKind::Multiplier, value: 1.0 },
        duration: 120.0,
    }];
    c.casting.sacrifice = Some(Sacrifice { base: 1.0, per_shield: 0.02, max: 120.0 });
    let rep = run(&frame(100.0, stats(), vec![c]), &dummy(10.0), &[enemy("Dummy", 1e12)], 1);
    // 1 + 0.02 x 100 = 3 s of the buff, recast every 3 s: on the whole time.
    assert!(close(ability(&rep, "penance_shields_sacrificed") / casts(&rep), 100.0, 1e-9));
    assert!(casts(&rep) >= 3.0);
}

// ------------------------------------------------------------ Magnetize

/// ability.magnetize_no_drain, Magnetize@2821494's worked example: one
/// 1000-damage shot stores 250, and every half-second tick deals half of
/// it (125) for the whole field, with nothing draining away.
#[test]
fn magnetize_keeps_what_it_stored() {
    let mut w = frame(
        1000.0,
        stats(),
        vec![CastOutcome {
            enemy: vec![mark(|m| {
                m.targets = 1;
                m.seconds = 10.0;
                m.field = Some(Box::new(Field {
                    radius: 4.0,
                    absorb: 0.25,
                    damage_type: Magnetic,
                    edge: 0.5,
                    explosion: None,
                }));
            })],
            ..cast()
        }],
    );
    w.weapon.magazine = Some(s(1.0));
    w.weapon.reload_time = Some(s(1000.0));
    let rep = run(&w, &dummy(10.0), &[enemy("Dummy", 1e12)], 1);
    assert!(close(ability(&rep, "magnetize_stored"), 250.0, 1e-9));
    let ticks = source(&rep, "Test Ability") / 125.0;
    assert!((19.0..=20.0).contains(&ticks), "{ticks} ticks of 125");
    assert!(ticks.fract() < 1e-9, "every tick is the full 125");
    assert!(rep.rules.used.contains(&"ability.magnetize_no_drain"));
}

// ------------------------------------------------------------ Spores

fn spores(dps: f64) -> EnemyEffect {
    EnemyEffect::Infect(wf_engine::frame::Infect {
        damage_type: Corrosive,
        dps,
        growth: 0.0,
        growth_cap: 7,
        status_chance: 0.0,
        spores: 3,
        range: 1000.0,
        spread_radius: 1.0,
        spread_max: 3,
        reset_decay: 0.2,
        decay: 0.1,
        decay_every: 0.5,
    })
}

/// ability.spores_recast: with enemies too far apart to spread, Spores is
/// recast on a live outbreak at half cost, on a new host each time.
#[test]
fn spores_recast_on_a_live_outbreak() {
    let mut c = cast();
    c.cost = 20.0;
    c.enemy = vec![spores(1.0)];
    let mut b = build();
    b.assume.insert("ability.spore_shots".into(), "never".into());
    let rep = run_with(&frame(1e-6, stats(), vec![c]), &b, &crowd(4, 200.0, 12.0), &[enemy("Tank", 1e12)], 1);
    let recasts = ability(&rep, "spores_live_recasts");
    // Every 2 s until all four carry spores: three recasts at 10 energy.
    assert_eq!(recasts, 3.0);
    assert!(close(rep.frame.as_ref().unwrap().energy_spent.median, 20.0 + 3.0 * 10.0, 1e-9));
    assert_eq!(ability(&rep, "spores_infected_peak"), 4.0);
    assert!(rep.rules.used.contains(&"ability.spores_recast"));
}

/// ability.spore_shots: weapon hits on a spored enemy burst spores now and
/// then; with the alternative "never" they do not.
#[test]
fn shots_burst_spores_sometimes() {
    let mut c = cast();
    c.enemy = vec![spores(1.0)];
    let r = frame(1e-6, stats(), vec![c]);
    let sc = crowd(3, 0.0, 3.0);
    let units = [enemy("Tank", 1e12)];
    let shots = run(&r, &sc, &units, 1);
    assert!(ability(&shots, "spores_shot_bursts") > 0.0);
    let mut b = build();
    b.assume.insert("ability.spore_shots".into(), "never".into());
    let never = run_with(&r, &b, &sc, &units, 1);
    assert_eq!(ability(&never, "spores_shot_bursts"), 0.0);
}

// ------------------------------------------------------------ Inferno, Scream

/// ability.inferno_rings: rings spread to enemies near a ringed one, and
/// every enemy near a ring burns once per ring each second.
#[test]
fn inferno_rings_spread_and_overlap() {
    let mut c = cast();
    c.enemy = vec![
        mark(|m| {
            m.seconds = 5.0;
            m.targets = 1;
            m.spread = 8.0;
        }),
        EnemyEffect::Pulse {
            hit: TypedDamage { damage_type: DamageType::True, damage: 1.0 },
            every: 1.0,
            targets: 1000,
            radius: 1000.0,
            seconds: 5.0,
            count: None,
            status_chance: 0.0,
            infected_multiplier: 0.0,
            ramp: 0.0,
            cone: 0.0,
            heat_bonus: 0.0,
            chain: 0.0,
            around_marked: 8.0,
        },
    ];
    // Three enemies on one spot: one ringed at the cast, two more at the
    // first pulse; then each takes three hits a second.
    let rep = run(&frame(1e-6, stats(), vec![c]), &crowd(3, 0.0, 2.5), &[enemy("Tank", 1e12)], 1);
    assert_eq!(ability(&rep, "inferno_ring_spreads"), 2.0);
    assert_eq!(source(&rep, "Test Ability"), 2.0 * 9.0);
}

/// Spectral Scream holsters guns while it is on.
#[test]
fn holstering_channel_stops_guns() {
    let mut c = cast();
    c.drain = Some(1.0);
    c.casting.holsters = true;
    c.enemy = vec![mark(|_| {})];
    let mut r = frame(100.0, stats(), vec![c]);
    r.frame.as_mut().unwrap().casts[0].mode = CastMode::Channel;
    let rep = run(&r, &dummy(10.0), &[enemy("Dummy", 1e12)], 1);
    // 100 energy at 1/s outlasts the fight: no shot fired.
    assert_eq!(source(&rep, "direct"), 0.0, "{:?}", rep.damage_by_source);
    assert!(ability(&rep, "holstered_seconds") > 9.0);
}

/// ability.line_wave (Condemn): a mark with a strip takes only the enemies
/// in a narrow band toward the nearest one; without it, everyone in range.
#[test]
fn a_wave_strip_takes_only_enemies_in_its_band() {
    let held = |width: f64| {
        let mut c = cast();
        c.enemy = vec![mark(|m| {
            m.seconds = 1000.0;
            m.radius = 40.0;
            m.line_width = width;
        })];
        frame(1e-6, stats(), vec![c])
    };
    let units = [enemy("Tank", 1e12)];
    let sc = crowd(60, 30.0, 1.0);
    let all = run(&held(0.0), &sc, &units, 20);
    let strip = run(&held(2.5), &sc, &units, 20);
    let (a, b) = (ability(&all, "test_ability_marked"), ability(&strip, "test_ability_marked"));
    assert_eq!(a, 60.0);
    assert!((1.0..=15.0).contains(&b), "{b} in the strip");
    assert!(strip.rules.used.contains(&"ability.line_wave"));
}

/// ability.recast_unaffected (Ensnare): kept up, it is cast again while it
/// lasts when a new wave brings enemies it doesn't hold.
#[test]
fn holds_are_recast_on_new_enemies() {
    let held = |recast: bool| {
        let mut c = cast();
        c.enemy = vec![mark(|m| {
            m.seconds = 1000.0;
            m.radius = 1000.0;
            m.targets = 3;
            m.recast_unaffected = recast;
        })];
        frame(1e-6, stats(), vec![c])
    };
    let units = [enemy("Tank", 1e12)];
    let sc = crowd(9, 10.0, 10.0);
    let once = run(&held(false), &sc, &units, 1);
    let again = run(&held(true), &sc, &units, 1);
    assert_eq!(ability(&once, "test_ability_marked"), 3.0);
    assert_eq!(ability(&again, "test_ability_marked"), 9.0);
    assert!(again.rules.used.contains(&"ability.recast_unaffected"));
}

/// ability.recast_wave (Molecular Prime): a new wave walking in unmarked
/// brings a recast while the old marks still last; without it, none.
#[test]
fn primes_are_recast_for_a_new_wave() {
    let primed = |wave: bool| {
        let mut c = cast();
        c.enemy = vec![mark(|m| {
            m.seconds = 1000.0;
            m.radius = 1000.0;
            m.recast_wave = wave;
        })];
        frame(1e-6, stats(), vec![c])
    };
    let units = [enemy("Tank", 1e12)];
    let sc = Scenario { wave_interval: Some(10.0), waves: Some(2), ..crowd(4, 10.0, 30.0) };
    let once = run(&primed(false), &sc, &units, 1);
    let again = run(&primed(true), &sc, &units, 1);
    assert_eq!(casts(&once), 1.0);
    assert_eq!(casts(&again), 2.0);
    assert_eq!(ability(&again, "test_ability_marked"), 8.0);
    assert!(again.rules.used.contains(&"ability.recast_wave"));
}
