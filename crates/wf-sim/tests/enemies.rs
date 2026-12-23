//! Enemy realism: AI fire (bursts, heavies, cover, aim by range and player
//! movement), movement (melee closing in, gunners' range band, slows,
//! pulls) and enemy status effects on the player, on synthetic enemies.

use std::collections::BTreeMap;
use wf_core::DamageType::{self, *};
use wf_core::*;
use wf_engine::frame::{
    CastMode, CastOutcome, CastPlan, Defense, EnemyEffect, FrameStats, Mark, Pull, ResolvedFrame, TypedDamage,
};
use wf_engine::Resolved;
use wf_sim::fight::enemy_ai::expected_shots;
use wf_sim::*;

fn s<T>(v: T) -> Sourced<T> {
    Sourced::new(v, SourceKind::Manual)
}

/// A gun: `damage` per shot at `rate`/s, `magazine` rounds, `reload` s.
fn gun(damage: f64, rate: f64, magazine: f64, reload: f64) -> Weapon {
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
        fire_rate: Some(s(rate)),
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
        id: ItemId::new("/Test/Gun"),
        name: "Test Gun".into(),
        slot: s(WeaponSlot::Primary),
        mods_as: None,
        class: Some(s("Rifle".into())),
        trigger: Some(s(TriggerType::Auto)),
        trigger_modes: vec![],
        magazine: Some(s(magazine)),
        reload_time: Some(s(reload)),
        reload_style: s(ReloadStyle::Normal),
        ammo_max: Some(s(1e9)),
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

/// An unkillable enemy of `kind` ("Ranged", "Heavy Ranged", "Melee")
/// whose attack does `damage` with `status` chance.
fn foe(kind: &str, damage: &[(DamageType, f64)], status: f64, weapon: Option<Weapon>) -> Foe {
    let melee = kind.contains("Melee");
    Foe {
        enemy: Enemy {
            id: ItemId::new("/Test/Tank"),
            name: "Tank".into(),
            faction: "Test".into(),
            kind: Some(kind.into()),
            base_level: s(1.0),
            health: s(1e12),
            eximus_health: None,
            shield: None,
            armor: None,
            overguard: None,
            affinity: None,
            body_multipliers: vec![],
            attacks: vec![EnemyAttack {
                name: if melee { "Melee Damage" } else { "Shot Damage" }.into(),
                damage: damage.iter().cloned().collect(),
                status_chance: Some(status),
                burst_count: None,
                multishot: None,
            }],
            weapons: vec![],
            extra: BTreeMap::new(),
        },
        weapon,
    }
}

fn rifle() -> Option<Weapon> {
    Some(gun(10.0, 10.0, 20.0, 2.0))
}

/// The player: a weapon that does nothing, and a Warframe with 100 health,
/// shields and armor whose one free cast does `enemy` and `defense`.
fn player(enemy: Vec<EnemyEffect>, defense: Vec<Defense>) -> Resolved {
    let weapon = gun(0.0, 1.0, 1e6, 1.0);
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
    let stats = FrameStats {
        strength: 1.0,
        duration: 1.0,
        range: 1.0,
        efficiency: 1.0,
        casting_speed: 0.0,
        energy_max: 100.0,
        energy_regen: 0.0,
        health: 100.0,
        shield: 100.0,
        armor: 100.0,
        base_health: 0.0,
        base_shield: 0.0,
        base_armor: 0.0,
        battery: 0.75,
        sources: vec![],
        slot_strength: [0.0; 4],
        health_regen: 0.0,
        fixed_gate: None,
        adaptation: None,
        orbs: Default::default(),
    };
    let outcome = CastOutcome {
        ability: "Test Ability".into(),
        helminth: false,
        cost: 0.0,
        drain: None,
        cast_time: 0.0,
        casting: Default::default(),
        effects: vec![],
        refreshable: false,
        exalted_weapon: None,
        energy_multiplier: None,
        placed: false,
        enemy,
        defense,
        grows: vec![],
        weapon_attack: None,
        rules: vec![],
        notes: vec![],
    };
    Resolved {
        weapon,
        attack_index: 0,
        mods: vec![],
        mod_count: 0,
        arcane_on: vec![],
        frame: Some(ResolvedFrame {
            warframe,
            abilities: vec![],
            stats,
            casts: vec![CastPlan { ability: "Test Ability".into(), mode: CastMode::KeepUp, variant: None }],
            outcomes: vec![outcome],
            notes: vec![],
            weapon_lines: vec![],
        }),
        frame_rules: vec![],
        notes: vec![],
        companion: None,
        loadout: vec![],
    }
}

/// Nothing ever gets through: every hit is blocked, so fights run long.
fn untouchable() -> Vec<Defense> {
    vec![Defense { invulnerable: 1e6, seconds: Some(1e6), ..Default::default() }]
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

/// The enemy AI on, the player standing still; the player's own aim does
/// not matter (its weapon does no damage).
fn ai() -> Realism {
    Realism { player_movement: 0.0, energy_per_s: 0.0, ..Realism::preset(Preset::Good) }
}

/// The AI off: steady fire, every shot hits (exact defence checks).
fn steady() -> Realism {
    Realism { enemy_ai: false, incoming_hit_rate: 1.0, enemy_fire_share: 1.0, ..ai() }
}

fn scenario(count: u32, distance: f64, moving: bool, duration: f64) -> Scenario {
    Scenario {
        kind: ScenarioKind::Room,
        enemies: vec![Spawn { unit: "Tank".into(), count, eximus: false }],
        distance,
        spread: if count > 1 { 4.0 } else { 0.0 },
        moving,
        duration,
        enemies_attack: Some(true),
        ..Scenario::single("Tank", 1.0)
    }
}

fn sim(r: &Resolved, sc: &Scenario, f: &Foe, realism: Realism, runs: u32) -> SimReport {
    let opts = SimOptions { runs, seed: 9, trace_seconds: 0.0, realism };
    let build: wf_engine::Build = serde_json::from_str(r#"{"weapon": "Test Gun"}"#).unwrap();
    simulate_resolved(r, &build, std::slice::from_ref(f), sc, &opts).unwrap()
}

fn incoming(r: &SimReport) -> &wf_sim::report::IncomingReport {
    r.incoming.as_ref().expect("enemies attack a frame build")
}

// ------------------------------------------------------------ fire

/// enemy.burst_fire: 5-shot bursts at 10/s, 1-2 s pauses, a 20-round
/// magazine and a 2 s reload with cover half the time: far fewer shots
/// than steady fire, and the simulated rate matches the model's.
#[test]
fn gunners_fire_in_bursts_with_pauses() {
    let f = foe("Ranged", &[(Impact, 1.0)], 0.0, rifle());
    let r = sim(&player(vec![], untouchable()), &scenario(1, 15.0, false, 120.0), &f, ai(), 40);
    let i = incoming(&r);
    let model = i.model_shots_10s["Tank"];
    // From the first shot: 5 shots per 0.4 + 1.5 s, with a reload and
    // average cover every 4 bursts: about 21 a 10 s.
    assert!((18.0..=25.0).contains(&model), "{model}");
    let simulated = i.shots_per_enemy_10s.mean;
    assert!((simulated - model).abs() / model < 0.15, "{simulated} vs {model}");
    assert!(i.cover_pauses.median >= 2.0, "{:?}", i.cover_pauses);
    assert!((i.bursts_per_enemy_10s.mean * 5.0 - simulated).abs() < 1.0);
    let steady_rate = sim(&player(vec![], untouchable()), &scenario(1, 15.0, false, 120.0), &f, steady(), 1);
    let s = incoming(&steady_rate).shots_per_enemy_10s.mean;
    assert!(s > 2.0 * simulated, "steady {s} vs bursts {simulated}");
    assert!(r.rules.used.contains(&"enemy.burst_fire") && r.rules.used.contains(&"enemy.cover_after_reload"));
}

/// enemy.heavy_sustained: a heavy empties its magazine in one go and
/// never takes cover.
#[test]
fn heavies_fire_until_empty() {
    let f = foe("Heavy Ranged", &[(Impact, 1.0)], 0.0, rifle());
    let r = sim(&player(vec![], untouchable()), &scenario(1, 12.0, false, 60.0), &f, ai(), 10);
    let i = incoming(&r);
    assert_eq!(i.cover_pauses.p90, 0.0);
    // 20 shots per burst, then a 2 s reload: one burst per 4 s.
    let per_burst = i.shots_per_enemy_10s.mean / i.bursts_per_enemy_10s.mean;
    assert!((per_burst - 20.0).abs() < 1.5, "{per_burst}");
    let g = r.survival.as_ref().unwrap().attackers["Tank"].clone();
    assert_eq!((g.burst, g.aim), (0, Aim::Heavy));
    assert!((expected_shots(&g, 10.0) - 60.0).abs() < 1e-9);
}

/// enemy.aim_graph: a rifle hits more often up close; enemy.player_movement:
/// a moving player is hit less.
#[test]
fn hit_chance_falls_with_range_and_movement() {
    let f = foe("Ranged", &[(Impact, 1.0)], 0.0, rifle());
    let p = player(vec![], untouchable());
    let near = incoming(&sim(&p, &scenario(1, 5.0, false, 60.0), &f, ai(), 40)).hit_share.mean;
    let far = incoming(&sim(&p, &scenario(1, 40.0, false, 60.0), &f, ai(), 40)).hit_share.mean;
    // Rifle 75% at 5 m, 31% at 40 m before the 0.1 scale (aim ramps from 50%
    // over the first 2 s).
    assert!((0.062..=0.088).contains(&near), "{near}");
    assert!((0.022..=0.04).contains(&far), "{far}");
    let moving = Realism { player_movement: 1.0, ..ai() };
    let dodging = incoming(&sim(&p, &scenario(1, 5.0, false, 60.0), &f, moving, 40)).hit_share.mean;
    assert!((dodging / near - 0.5).abs() < 0.12, "{dodging} vs {near}");
    // realism.ai_modifiers: the old knob scales the model.
    let scaled = Realism { incoming_hit_rate: 0.5, ..ai() };
    let half = incoming(&sim(&p, &scenario(1, 5.0, false, 60.0), &f, scaled, 40)).hit_share.mean;
    assert!((half / near - 0.5).abs() < 0.12, "{half} vs {near}");
    // The "high" reading drops the scale.
    let opts = SimOptions { runs: 20, seed: 9, trace_seconds: 0.0, realism: ai() };
    let high: wf_engine::Build =
        serde_json::from_str(r#"{"weapon": "Test Gun", "assume": {"enemy.aim_graph": "high"}}"#).unwrap();
    let r = simulate_resolved(&p, &high, std::slice::from_ref(&f), &scenario(1, 5.0, false, 60.0), &opts).unwrap();
    let full = incoming(&r).hit_share.mean;
    assert!((0.68..=0.8).contains(&full), "{full}");
}

/// enemy_fire_share holds whole bursts.
#[test]
fn fire_share_holds_bursts() {
    let f = foe("Ranged", &[(Impact, 1.0)], 0.0, rifle());
    let p = player(vec![], untouchable());
    let full = incoming(&sim(&p, &scenario(1, 15.0, false, 120.0), &f, ai(), 20)).shots_per_enemy_10s.mean;
    let half_share = Realism { enemy_fire_share: 0.5, ..ai() };
    let half = incoming(&sim(&p, &scenario(1, 15.0, false, 120.0), &f, half_share, 20)).shots_per_enemy_10s.mean;
    assert!(half < 0.75 * full && half > 0.4 * full, "{half} vs {full}");
}

// ------------------------------------------------------------ movement

/// enemy.ai_movement: a melee unit 20 m out runs in and swings; standing
/// still (scenario not moving) it never reaches the player.
#[test]
fn melee_closes_in_and_swings() {
    let f = foe("Melee", &[(Impact, 1.0)], 0.0, None);
    let p = player(vec![], untouchable());
    let r = sim(&p, &scenario(1, 20.0, true, 30.0), &f, ai(), 5);
    let i = incoming(&r);
    // About 3 s to cover 18 m, then a swing a second, 80% landing.
    assert!(i.hits_per_10s.median >= 5.0, "{:?}", i.hits_per_10s);
    let still = sim(&p, &scenario(1, 20.0, false, 30.0), &f, ai(), 5);
    assert_eq!(incoming(&still).hits_per_10s.p90, 0.0);
    // ability.slow_movement: slowed by half it arrives later and swings half as often.
    let slowed = sim(&player(vec![mark(|m| m.slow = 0.5)], untouchable()), &scenario(1, 20.0, true, 30.0), &f, ai(), 5);
    let ratio = incoming(&slowed).hits_per_10s.mean / i.hits_per_10s.mean;
    assert!(ratio < 0.55, "{ratio}");
    assert!(slowed.rules.used.contains(&"ability.slow_movement"));
}

/// Gunners spawned far out walk into their band (rifle 10-20 m) and shoot
/// from there; spawned inside it they stay put.
#[test]
fn gunners_walk_into_their_band() {
    let f = foe("Ranged", &[(Impact, 1.0)], 0.0, rifle());
    let p = player(vec![], untouchable());
    let far = incoming(&sim(&p, &scenario(1, 45.0, true, 60.0), &f, ai(), 5)).shot_distance.median;
    assert!((20.0..=24.0).contains(&far), "{far}");
    let close = incoming(&sim(&p, &scenario(1, 15.0, true, 60.0), &f, ai(), 5)).shot_distance.median;
    assert!((close - 15.0).abs() < 0.5, "{close}");
}

/// ability.pull: a pull onto the player brings a spread-out group into a
/// 4 m pulse that missed them where they stood.
#[test]
fn pulls_bunch_enemies_for_area_damage() {
    let f = foe("Ranged", &[(Impact, 1.0)], 0.0, rifle());
    let pulse = EnemyEffect::Pulse {
        hit: TypedDamage { damage_type: Impact, damage: 100.0 },
        every: 1.0,
        targets: 26,
        radius: 4.0,
        seconds: 1000.0,
        count: None,
        status_chance: 0.0,
        infected_multiplier: 0.0,
        ramp: 0.0,
        cone: 0.0,
        heat_bonus: 0.0,
        chain: 0.0,
        around_marked: 0.0,
    };
    let pull = Pull { to: 3.0, speed: 10.0, reach: 0.0, on_player: true };
    let sc = scenario(6, 15.0, false, 10.0);
    let plain = sim(&player(vec![pulse.clone()], untouchable()), &sc, &f, ai(), 1);
    let pulled = sim(&player(vec![mark(|m| m.pull = Some(pull)), pulse], untouchable()), &sc, &f, ai(), 1);
    assert_eq!(plain.total_damage.median, 0.0);
    // Pulled in by about 1.5 s: 6 enemies x 100 for 8 pulses or so.
    assert!(pulled.total_damage.median >= 6.0 * 100.0 * 7.0, "{}", pulled.total_damage.median);
    let ev = pulled.frame.as_ref().unwrap().enemy_events.get("Test Ability pulls").map(|s| s.median);
    assert_eq!(ev, Some(6.0));
}

/// A pull with a reach drags unmarked enemies near the marked one
/// (Magnetize); Overguard keeps a unit out of it.
#[test]
fn pulls_reach_unmarked_neighbours() {
    let f = foe("Ranged", &[(Impact, 1.0)], 0.0, rifle());
    let pull = Pull { to: 1.0, speed: 4.0, reach: 100.0, on_player: false };
    let one = mark(|m| {
        m.targets = 1;
        m.immobilize = true;
        m.pull = Some(pull);
    });
    let r = sim(&player(vec![one], untouchable()), &scenario(5, 15.0, false, 5.0), &f, ai(), 1);
    // The marked enemy anchors; the other four are dragged to it.
    let ev = r.frame.as_ref().unwrap().enemy_events.get("Test Ability pulls").map(|s| s.median);
    assert_eq!(ev, Some(4.0));
    assert!(r.rules.used.contains(&"ability.pull"));
}

// ------------------------------------------------------------ status on the player

/// Steady fire at 120 a hit, every hit procs (100 health, shields, armor).
fn procs(kind: DamageType) -> SimReport {
    let f = foe("Ranged", &[(kind, 120.0)], 1.0, None);
    sim(&player(vec![], vec![]), &scenario(1, 15.0, false, 30.0), &f, steady(), 1)
}

/// player_status.viral: health damage x2: the first hit on health (90
/// through 25% armor) is 180 and downs the player a hit sooner.
#[test]
fn viral_doubles_health_damage() {
    let plain = foe("Ranged", &[(Impact, 120.0)], 0.0, None);
    let base = sim(&player(vec![], vec![]), &scenario(1, 15.0, false, 30.0), &plain, steady(), 1);
    assert_eq!(base.survival.as_ref().unwrap().hits_taken.median, 4.0);
    let viral = procs(Viral);
    assert_eq!(viral.survival.as_ref().unwrap().hits_taken.median, 3.0);
    assert!(incoming(&viral).procs["Viral"].median >= 2.0);
    assert!(viral.rules.used.contains(&"player_status.viral"));
}

/// player_status.slash: bleed ticks (10% a second) land between hits and
/// show as status damage; player_status.no_effect: Impact procs do nothing.
#[test]
fn slash_bleeds_and_impact_does_nothing() {
    let slash = procs(Slash);
    let i = incoming(&slash);
    assert!(i.status_damage.get("Slash").is_some_and(|d| d.median > 0.0), "{:?}", i.status_damage);
    let impact = procs(Impact);
    let ii = incoming(&impact);
    assert!(ii.procs["Impact"].median >= 3.0);
    assert!(ii.status_damage.values().all(|d| d.p90 == 0.0));
    assert_eq!(impact.survival.as_ref().unwrap().hits_taken.median, 4.0);
    assert!(impact.rules.used.contains(&"player_status.no_effect"));
}

/// player_status.toxin: the poison skips shields and wears health down;
/// player_status.heat_strip / corrosive lower armor.
#[test]
fn toxin_heat_and_corrosive_procs() {
    let toxin = procs(Toxin);
    assert!(incoming(&toxin).status_damage.get("Toxin").is_some_and(|d| d.median > 0.0));
    let heat = procs(Heat);
    assert!(heat.rules.used.contains(&"player_status.heat_strip"));
    assert!(incoming(&heat).status_damage.get("Heat").is_some_and(|d| d.median > 0.0));
    let corr = procs(Corrosive);
    assert!(corr.rules.used.contains(&"player_status.corrosive"));
}

/// player_status.magnetic drains energy; Overguard stops procs.
#[test]
fn magnetic_drains_and_overguard_is_immune() {
    let f = foe("Ranged", &[(Magnetic, 1.0)], 1.0, None);
    let r = sim(&player(vec![], vec![]), &scenario(1, 15.0, false, 10.0), &f, steady(), 1);
    assert!(incoming(&r).energy_drained.median >= 30.0, "{:?}", incoming(&r).energy_drained);
    let og = vec![Defense { overguard: 1e9, seconds: Some(1e6), ..Default::default() }];
    let r = sim(&player(vec![], og), &scenario(1, 15.0, false, 10.0), &f, steady(), 1);
    assert!(incoming(&r).procs.is_empty(), "{:?}", incoming(&r).procs);
}

/// A player whose gun does 10 a shot at 2 shots a second, hit by a weak
/// steady enemy (1 a hit, once a second) whose every hit procs `kind`.
fn shooter_under(kind: DamageType) -> SimReport {
    let f = foe("Ranged", &[(kind, 1.0)], 1.0, None);
    let mut r = player(vec![], vec![]);
    r.weapon = gun(10.0, 2.0, 1e6, 1.0);
    let realism = Realism { accuracy: 0.8, headshot_rate: 0.0, retarget_delay: 0.0, downtime: 0.0, ..steady() };
    sim(&r, &scenario(1, 10.0, false, 30.0), &f, realism, 20)
}

/// player_status.cold: each stack cuts fire rate 10%, up to 4 stacks, so
/// once stacked the gun fires at 60%.
#[test]
fn cold_slows_the_players_fire() {
    let plain = shooter_under(Impact);
    let cold = shooter_under(Cold);
    let (a, b) = (plain.ammo.shots.median, cold.ammo.shots.median);
    assert!(b < 0.75 * a && b > 0.5 * a, "shots {a} vs {b}");
    assert!(cold.rules.used.contains(&"player_status.cold"));
}

/// player_status.puncture: what the player deals is cut to 70% while it
/// lasts; the "literal" reading cuts it to 30%.
#[test]
fn puncture_weakens_the_player() {
    let plain = shooter_under(Impact).total_damage.median;
    let punct = shooter_under(Puncture);
    let ratio = punct.total_damage.median / plain;
    assert!((0.65..0.8).contains(&ratio), "damage ratio {ratio}");
    assert!(punct.rules.used.contains(&"player_status.puncture"));
}

/// player_status.radiation: gun shots hit half as often while it lasts.
#[test]
fn radiation_spoils_the_players_aim() {
    let plain = shooter_under(Impact).accuracy.median;
    let rad = shooter_under(Radiation).accuracy.median;
    assert!(rad < 0.6 * plain && rad > 0.4 * plain, "accuracy {plain} vs {rad}");
}

// ------------------------------------------------------------ M14 frame defences

fn with_stats(f: impl FnOnce(&mut wf_engine::FrameStats)) -> Resolved {
    let mut r = player(vec![], vec![]);
    f(&mut r.frame.as_mut().unwrap().stats);
    r
}

/// frame.adaptation: repeated Impact hits build Impact resistance, so the
/// player lasts more hits than without it.
#[test]
fn adaptation_builds_resistance_to_repeated_hits() {
    let f = foe("Ranged", &[(Impact, 40.0)], 0.0, None);
    let sc = scenario(1, 15.0, false, 60.0);
    let base = sim(&player(vec![], vec![]), &sc, &f, steady(), 1);
    let adapted = with_stats(|s| s.adaptation = Some(wf_engine::Adaptation { per_hit: 0.1, seconds: 20.0, cap: 0.9 }));
    let r = sim(&adapted, &sc, &f, steady(), 1);
    let (a, b) = (base.survival.as_ref().unwrap().hits_taken.median, r.survival.as_ref().unwrap().hits_taken.median);
    assert!(b > a, "hits to go down: {a} without, {b} with");
    assert!(r.rules.used.contains(&"frame.adaptation"));
}

/// frame.catalyzing_shields: every gate lasts the fixed time, so with a long
/// fixed gate fewer hits get through.
#[test]
fn a_fixed_gate_replaces_the_formula() {
    let f = foe("Ranged", &[(Impact, 120.0)], 0.0, None);
    let sc = scenario(1, 15.0, false, 30.0);
    let long = with_stats(|s| s.fixed_gate = Some(2.5));
    let r = sim(&long, &sc, &f, steady(), 1);
    assert!(r.rules.used.contains(&"frame.catalyzing_shields"));
    let base = sim(&player(vec![], vec![]), &sc, &f, steady(), 1);
    let blocked = |x: &SimReport| x.survival.as_ref().unwrap().hits_blocked.median;
    assert!(blocked(&r) > blocked(&base), "{} vs {}", blocked(&r), blocked(&base));
}

/// frame.flat_after: Health Regen per second heals between hits.
#[test]
fn health_regen_heals_between_hits() {
    let f = foe("Ranged", &[(Impact, 40.0)], 0.0, None);
    let sc = scenario(1, 15.0, false, 60.0);
    let base = sim(&player(vec![], vec![]), &sc, &f, steady(), 1);
    let r = sim(&with_stats(|s| s.health_regen = 50.0), &sc, &f, steady(), 1);
    let hits = |x: &SimReport| x.survival.as_ref().unwrap().hits_taken.median;
    assert!(hits(&r) > hits(&base), "{} vs {}", hits(&r), hits(&base));
}
