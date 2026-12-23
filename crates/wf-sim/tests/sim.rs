//! Combat simulator tests: weapon timing against the wiki's DPS formulas,
//! status timers, area effects, determinism, a statistical check against
//! the hit calculator, and real Grineer data from the importer fixtures.

use std::collections::BTreeMap;
use std::path::PathBuf;
use wf_core::modtext::parse_rank;
use wf_core::DamageType::{self, *};
use wf_core::*;
use wf_engine::build::{Buff, BuffKind};
use wf_engine::calc::{calculate, ResolvedMod};
use wf_engine::{Build, Catalog, Resolved, Target};
use wf_import::export::{self, NEEDED};
use wf_import::wiki;
use wf_sim::*;

// ------------------------------------------------------------ helpers

fn s<T>(v: T) -> Sourced<T> {
    Sourced::new(v, SourceKind::Manual)
}

#[derive(Clone)]
struct W {
    damage: Vec<(DamageType, f64)>,
    trigger: TriggerType,
    fire_rate: f64,
    magazine: f64,
    reload: f64,
    reload_style: ReloadStyle,
    cc: f64,
    sc: f64,
    charge: Option<f64>,
    burst: Option<Burst>,
    forced: Vec<String>,
}

impl W {
    fn auto(damage: f64) -> W {
        W {
            damage: vec![(Impact, damage)],
            trigger: TriggerType::Auto,
            fire_rate: 10.0,
            magazine: 20.0,
            reload: 2.0,
            reload_style: ReloadStyle::Normal,
            cc: 0.0,
            sc: 0.0,
            charge: None,
            burst: None,
            forced: vec![],
        }
    }

    fn weapon(&self) -> Weapon {
        let attack = Attack {
            name: "Normal Attack".into(),
            index: 0,
            form: AttackForm::Normal,
            parent: None,
            trigger: Some(s(self.trigger.clone())),
            shot_type: Some(s(ShotType::HitScan)),
            damage: s(self.damage.iter().cloned().collect::<BTreeMap<_, _>>()),
            crit_chance: Some(s(self.cc)),
            crit_multiplier: Some(s(2.0)),
            status_chance: Some(s(self.sc)),
            fire_rate: Some(s(self.fire_rate)),
            multishot: Some(s(1.0)),
            ammo_cost: None,
            burst: self.burst.clone().map(s),
            charge_time: self.charge.map(s),
            falloff: None,
            punch_through: None,
            projectile_speed: None,
            range: None,
            forced_procs: self.forced.clone(),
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
            trigger: Some(s(self.trigger.clone())),
            trigger_modes: vec![],
            magazine: Some(s(self.magazine)),
            reload_time: Some(s(self.reload)),
            reload_style: s(self.reload_style.clone()),
            ammo_max: Some(s(100_000.0)),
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

    fn resolved(&self, mods: &[(&str, &[&str])]) -> Resolved {
        Resolved {
            weapon: self.weapon(),
            attack_index: 0,
            mods: mods
                .iter()
                .map(|(n, lines)| ResolvedMod {
                    name: n.to_string(),
                    rank: None,
                    stats: parse_rank(&lines.iter().map(|l| l.to_string()).collect::<Vec<_>>()),
                })
                .collect(),
            mod_count: mods.len(),
            arcane_on: vec![],
            frame: None,
            frame_rules: vec![],
            notes: vec![],
            companion: None,
            loadout: vec![],
        }
    }
}

/// Faction of the test enemies: none of the damage table's modifiers.
const NEUTRAL: &str = "Test";

/// A test enemy of a neutral faction.
fn enemy(name: &str, health: f64, armor: f64) -> Foe {
    Foe::from(Enemy {
        id: ItemId::new(format!("/Test/{name}")),
        name: name.into(),
        faction: NEUTRAL.into(),
        kind: Some("Ranged".into()),
        base_level: s(1.0),
        health: s(health),
        eximus_health: None,
        shield: None,
        armor: (armor > 0.0).then(|| s(armor)),
        overguard: None,
        affinity: None,
        body_multipliers: vec![BodyMultiplier { part: "Head".into(), multiplier: 3.0 }],
        attacks: vec![],
        weapons: vec![],
        extra: BTreeMap::new(),
    })
}

/// Perfect aim, body shots only, no downtime.
fn steady(manual_reload: bool) -> Realism {
    Realism {
        accuracy: 1.0,
        headshot_rate: 0.0,
        retarget_delay: 0.0,
        downtime: 0.0,
        max_semi_rate: 100.0,
        manual_reload,
        ammo_pickup_chance: 0.0,
        aiming: false,
        energy_per_s: 0.0,
        growth_hit_rate: 0.0,
        incoming_hit_rate: 1.0,
        enemy_fire_share: 1.0,
        enemy_ai: false,
        player_movement: 0.0,
        melee_arc: 180.0,
        // No orbs: these fights check other things.
        orb_pickup: 0.0,
        orb_delay: 3.0,
    }
}

fn opts(runs: u32, realism: Realism) -> SimOptions {
    SimOptions { runs, seed: 42, trace_seconds: 0.0, realism }
}

fn build() -> Build {
    serde_json::from_str(r#"{"weapon": "Test Weapon"}"#).unwrap()
}

fn dummy(duration: f64) -> Scenario {
    Scenario::dummy("Dummy", 1.0, duration)
}

fn run(w: &W, sc: &Scenario, units: &[Foe], realism: Realism, runs: u32) -> SimReport {
    simulate_resolved(&w.resolved(&[]), &build(), units, sc, &opts(runs, realism)).unwrap()
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1e-9)
}

// ------------------------------------------------------------ timing

/// Damage/Calculation: burst DPS = average shot × effective fire rate;
/// sustained = burst × shots / (EFR × reload + shots).
#[test]
fn auto_burst_and_sustained_match_the_wiki_formulas() {
    let w = W::auto(100.0);
    // 20 rounds at 10/s, 2 s reload: a 4 s cycle; 40 s is ten cycles.
    let r = run(&w, &dummy(40.0), &[enemy("Dummy", 1.0, 0.0)], steady(true), 1);
    assert!(close(r.burst_dps.median, 100.0 * 10.0, 1e-9), "{:?}", r.burst_dps);
    let sustained = 1000.0 * 20.0 / (10.0 * 2.0 + 20.0);
    assert!(close(r.sustained_dps.median, sustained, 0.005), "{} vs {sustained}", r.sustained_dps.median);
    assert_eq!(r.ammo.reloads.median, 10.0);
}

/// Reload: an empty magazine waits 1 / fire rate before reloading unless
/// the player reloads by hand.
#[test]
fn reload_delay_when_firing_dry() {
    let w = W::auto(100.0);
    let r = run(&w, &dummy(41.0), &[enemy("Dummy", 1.0, 0.0)], steady(false), 1);
    // Cycle: 2 s firing + 0.1 s delay + 2 s reload = 4.1 s, ten cycles.
    let sustained = 100.0 * 20.0 / 4.1;
    assert!(close(r.sustained_dps.median, sustained, 0.005), "{} vs {sustained}", r.sustained_dps.median);
}

/// Fire Rate: EFR(charge) = 1 / (charge time + 1 / fire rate).
#[test]
fn charge_effective_fire_rate() {
    let w = W { trigger: TriggerType::Charge, fire_rate: 2.0, charge: Some(0.5), magazine: 5.0, ..W::auto(100.0) };
    let r = run(&w, &dummy(30.0), &[enemy("Dummy", 1.0, 0.0)], steady(true), 1);
    assert!(close(r.burst_dps.median, 100.0 * 1.0, 1e-9), "{:?}", r.burst_dps);
}

/// Fire rate mods shorten the charge: charge time / (1 + bonus).
#[test]
fn fire_rate_mod_shortens_charge() {
    let w = W { trigger: TriggerType::Charge, fire_rate: 2.0, charge: Some(0.5), magazine: 5.0, ..W::auto(100.0) };
    let res = w.resolved(&[("Speed Trigger", &["+100% Fire Rate"])]);
    let r =
        simulate_resolved(&res, &build(), &[enemy("Dummy", 1.0, 0.0)], &dummy(30.0), &opts(1, steady(true))).unwrap();
    // Charge 0.25 s, fire rate 4: EFR = 1 / (0.25 + 0.25) = 2.
    assert!(close(r.burst_dps.median, 200.0, 1e-9), "{:?}", r.burst_dps);
}

/// Damage/Calculation: EFR(burst) = count / (1/FR + (count − 1) × delay).
#[test]
fn burst_effective_fire_rate() {
    let w = W {
        trigger: TriggerType::Burst,
        fire_rate: 2.0,
        burst: Some(Burst { count: 3.0, delay: Some(0.05) }),
        magazine: 30.0,
        ..W::auto(100.0)
    };
    let r = run(&w, &dummy(30.0), &[enemy("Dummy", 1.0, 0.0)], steady(true), 1);
    let efr = 3.0 / (0.5 + 2.0 * 0.05);
    assert!(close(r.burst_dps.median, 100.0 * efr, 1e-9), "{:?}", r.burst_dps);
}

/// Reload: battery weapons recharge after delay / (1 + reload speed), then
/// at their rate; the reload delay always applies.
#[test]
fn battery_recharge() {
    let w = W { reload_style: ReloadStyle::Regen { rate: Some(10.0), delay: Some(1.0) }, ..W::auto(100.0) };
    let r = run(&w, &dummy(51.0), &[enemy("Dummy", 1.0, 0.0)], steady(true), 1);
    // 2 s firing + 0.1 s delay + 1 s + 20/10 s recharge = 5.1 s per cycle.
    let sustained = 100.0 * 20.0 / 5.1;
    assert!(close(r.sustained_dps.median, sustained, 0.005), "{} vs {sustained}", r.sustained_dps.median);
}

// ------------------------------------------------------------ statuses

fn one_shot(forced: &str, shots: f64, fire_rate: f64) -> W {
    W { forced: vec![forced.into()], magazine: shots, reload: 1000.0, fire_rate, ..W::auto(100.0) }
}

/// Slash: 6 ticks, first after 1 s, each the calculator's tick.
#[test]
fn slash_proc_ticks_six_times() {
    let w = one_shot("Slash", 1.0, 1.0);
    let r = run(&w, &dummy(20.0), &[enemy("Dummy", 1.0, 0.0)], steady(true), 1);
    let target = Target { faction: Some(NEUTRAL.into()), ..Default::default() };
    let calc = calculate(&w.weapon(), &w.weapon().attacks[0], &[], &build(), &target);
    let per_proc = calc.status.dots[0].per_proc;
    assert!(close(r.damage_by_source["Slash"].median, per_proc, 1e-9), "{:?} vs {per_proc}", r.damage_by_source);
    assert_eq!(r.timeline.iter().skip(1).take(6).filter(|d| **d > 0.0).count(), 6);
}

/// Heat: stacks share one tick and a new proc refreshes the whole group,
/// so a second proc 2.5 s in gives 2 single ticks and 6 double ticks.
#[test]
fn heat_stacks_combine_and_refresh() {
    let w = one_shot("Heat", 2.0, 0.4);
    let r = run(&w, &dummy(20.0), &[enemy("Dummy", 1.0, 0.0)], steady(true), 1);
    let target = Target { faction: Some(NEUTRAL.into()), ..Default::default() };
    let calc = calculate(&w.weapon(), &w.weapon().attacks[0], &[], &build(), &target);
    let tick = calc.status.dots[0].tick_by_tier[0].1;
    let heat = r.damage_by_source["Heat"].median;
    assert!(close(heat, 14.0 * tick, 1e-9), "{heat} vs {}", 14.0 * tick);
}

/// Blast: ten stacks detonate at once, each for max(1, 0.3H).
#[test]
fn blast_detonates_at_ten_stacks() {
    let w = one_shot("Blast", 10.0, 20.0);
    let r = run(&w, &dummy(5.0), &[enemy("Dummy", 1.0, 0.0)], steady(true), 1);
    let target = Target { faction: Some(NEUTRAL.into()), ..Default::default() };
    let calc = calculate(&w.weapon(), &w.weapon().attacks[0], &[], &build(), &target);
    let blast = calc.status.blast.unwrap();
    let total = 10.0 * blast.expiry_per_proc;
    assert!(close(r.damage_by_source["Blast"].median, total, 1e-6), "{:?} vs {total}", r.damage_by_source);
}

fn pair_room() -> Scenario {
    Scenario {
        kind: ScenarioKind::Room,
        enemies: vec![Spawn { unit: "Tank".into(), count: 2, eximus: false }],
        spread: 0.0,
        moving: false,
        enemies_attack: None,
        duration: 10.0,
        ..Scenario::single("Tank", 1.0)
    }
}

/// Gas clouds tick on every enemy within 3 m; Electricity chains 3 m.
#[test]
fn gas_and_electricity_reach_neighbours() {
    for (dt, name) in [("Gas", "Gas"), ("Electricity", "Electricity")] {
        let w = one_shot(dt, 1.0, 1.0);
        let r = run(&w, &pair_room(), &[enemy("Tank", 1e9, 0.0)], steady(true), 1);
        let target = Target { faction: Some(NEUTRAL.into()), ..Default::default() };
        let calc = calculate(&w.weapon(), &w.weapon().attacks[0], &[], &build(), &target);
        let per_proc = calc.status.dots[0].per_proc;
        // Two enemies on the same spot: both take every tick.
        assert!(close(r.damage_by_source[name].median, 2.0 * per_proc, 1e-9), "{dt}: {:?}", r.damage_by_source);
    }
}

/// Killing an enemy with Blast stacks detonates them on its neighbours.
#[test]
fn blast_goes_off_on_death() {
    let w = W { forced: vec!["Blast".into()], magazine: 100.0, ..W::auto(100.0) };
    let sc = Scenario { duration: 5.0, ..pair_room() };
    let r = run(&w, &sc, &[enemy("Tank", 250.0, 0.0)], steady(true), 1);
    assert!(r.damage_by_source.contains_key("Blast (radial)"), "{:?}", r.damage_by_source);
    assert_eq!(r.kills.median, 2.0);
    assert!(r.clear_time.is_some());
}

/// Corrosive stacks strip armor in the fight: shot k meets k stacks
/// (26% + 6% per further stack, max 80%), so later shots deal more.
#[test]
fn corrosive_stacks_strip_armor_shot_by_shot() {
    let base = W { magazine: 1000.0, ..W::auto(100.0) };
    let corr = W { forced: vec!["Corrosive".into()], ..base.clone() };
    let units = [enemy("Plate", 1e9, 1000.0)];
    let plain = run(&base, &dummy(3.0), &units, steady(true), 1);
    let stripped = run(&corr, &dummy(3.0), &units, steady(true), 1);
    let mult = |a: f64| 1.0 - 0.9 * (a / 2700.0).sqrt();
    let strip = |k: u32| {
        if k == 0 {
            0.0
        } else {
            0.26 + 0.06 * f64::from(k.min(10) - 1)
        }
    };
    let want: f64 = (0..30).map(|k| 100.0 * mult(1000.0 * (1.0 - strip(k)))).sum();
    assert!(close(plain.total_damage.median, 30.0 * 100.0 * mult(1000.0), 1e-9));
    assert!(close(stripped.total_damage.median, want, 1e-9), "{} vs {want}", stripped.total_damage.median);
}

/// Heat strips armor in 0.5 s steps of 0.5^¼ to 50%: one shot a second
/// with a forced Heat proc meets 0%, then 29.3% (two steps), then 50%.
#[test]
fn heat_armor_strip_ramps() {
    let w = W { forced: vec!["Heat".into()], fire_rate: 1.0, magazine: 10.0, reload: 1000.0, ..W::auto(100.0) };
    let r = run(&w, &dummy(9.5), &[enemy("Plate", 1e9, 1000.0)], steady(true), 1);
    let mult = |a: f64| 1.0 - 0.9 * (a / 2700.0).sqrt();
    let two_steps = 1.0 - 0.5f64.powf(0.5);
    let want = 100.0 * (mult(1000.0) + mult(1000.0 * (1.0 - two_steps)) + 8.0 * mult(500.0));
    assert!(close(r.damage_by_source["direct"].median, want, 1e-9), "{:?} vs {want}", r.damage_by_source);
    assert!(r.rules.used.contains(&"heat.armor_ramp"));
}

// ------------------------------------------------------------ Condition Overload

/// Always on: +100% per status type on the target.
const PER_STATUS: &str = "+100% Direct Damage per Status Type affecting the target";

fn with_mods(weapon: Weapon, mods: &[(&str, &[&str])]) -> Resolved {
    let mut r = W::auto(1.0).resolved(mods);
    r.weapon = weapon;
    r
}

/// A hitscan shot that forces Slash, and a 5 m explosion on the hit that
/// also forces Slash. Two shots a second apart at two enemies on one spot.
fn exploding(direct_target_only: bool) -> Weapon {
    let base = W { forced: vec!["Slash".into()], magazine: 2.0, reload: 1000.0, fire_rate: 1.0, ..W::auto(100.0) };
    let mut weapon = base.weapon();
    let mut aoe = weapon.attacks[0].clone();
    aoe.name = "Explosion".into();
    aoe.index = 1;
    aoe.parent = Some(0);
    aoe.shot_type = Some(s(ShotType::AoE));
    aoe.range = Some(s(5.0));
    aoe.co = Some(s(CoBonus { behavior: CoBehavior::Adding, ratio: 1.0, direct_target_only, note: None }));
    weapon.attacks.push(aoe);
    weapon
}

/// Condition Overload (Mechanic): "Radial hit only receives CO bonus on
/// target directly hit". Shot 1: the hit target has Slash when the
/// explosion lands (200 / 100); shot 2: both have it (200 / 200, or
/// 200 / 100 when only the direct target counts).
#[test]
fn explosion_bonus_only_on_the_direct_target() {
    let units = [enemy("Tank", 1e9, 0.0)];
    let sc = Scenario { duration: 3.0, ..pair_room() };
    let run_with = |direct_only: bool| {
        let res = with_mods(exploding(direct_only), &[("Galvanized Test", &[PER_STATUS])]);
        simulate_resolved(&res, &build(), &units, &sc, &opts(1, steady(true))).unwrap()
    };
    let direct_only = run_with(true);
    let everyone = run_with(false);
    assert!(close(direct_only.damage_by_source["Explosion"].median, 600.0, 1e-9), "{:?}", direct_only.damage_by_source);
    assert!(close(everyone.damage_by_source["Explosion"].median, 700.0, 1e-9), "{:?}", everyone.damage_by_source);
    // The direct hits: 100 with no status, then 200.
    assert!(close(direct_only.damage_by_source["direct"].median, 300.0, 1e-9));
    assert!(direct_only.rules.used.contains(&"co.direct_target"));
}

/// Adding attacks leave range falloff out of the Condition Overload part;
/// Multiplying ones scale all of it. At 15 m with 50% falloff, shot 2 has
/// one status: Adding 100 × (0.5 + 1), Multiplying 100 × 0.5 × 2.
#[test]
fn falloff_spares_the_adding_bonus() {
    let run_with = |behavior: CoBehavior| {
        let base = W { forced: vec!["Slash".into()], magazine: 2.0, reload: 1000.0, fire_rate: 1.0, ..W::auto(100.0) };
        let mut weapon = base.weapon();
        weapon.attacks[0].falloff = Some(s(Falloff { start: 5.0, end: 15.0, reduction: 0.5 }));
        weapon.attacks[0].co = Some(s(CoBonus { behavior, ratio: 1.0, direct_target_only: false, note: None }));
        let res = with_mods(weapon, &[("Galvanized Test", &[PER_STATUS])]);
        simulate_resolved(&res, &build(), &[enemy("Dummy", 1.0, 0.0)], &dummy(1.5), &opts(1, steady(true))).unwrap()
    };
    let adding = run_with(CoBehavior::Adding);
    assert!(close(adding.damage_by_source["direct"].median, 50.0 + 150.0, 1e-9), "{:?}", adding.damage_by_source);
    let mult = run_with(CoBehavior::Multiplying);
    assert!(close(mult.damage_by_source["direct"].median, 50.0 + 100.0, 1e-9), "{:?}", mult.damage_by_source);
}

// ------------------------------------------------------------ runs

#[test]
fn same_seed_same_result() {
    let w = W { cc: 0.5, sc: 0.5, damage: vec![(Slash, 50.0), (Heat, 50.0)], ..W::auto(100.0) };
    let units = [enemy("Dummy", 1.0, 300.0)];
    let a = run(&w, &dummy(10.0), &units, Realism::default(), 20);
    let b = run(&w, &dummy(10.0), &units, Realism::default(), 20);
    assert_eq!(serde_json::to_string(&a).unwrap(), serde_json::to_string(&b).unwrap());
    let mut o = opts(20, Realism::default());
    o.seed = 1000;
    let c = simulate_resolved(&w.resolved(&[]), &build(), &units, &dummy(10.0), &o).unwrap();
    assert_ne!(a.total_damage.median, c.total_damage.median);
    assert!(a.total_damage.p10 < a.total_damage.p90);
}

/// Over many pellets, rolled crits average to the calculator's expected
/// damage per pellet.
#[test]
fn rolled_crits_average_to_the_calculator() {
    let w = W { cc: 1.35, magazine: 1000.0, ..W::auto(100.0) };
    let units = [enemy("Dummy", 1.0, 0.0)];
    let r = run(&w, &dummy(20.0), &units, steady(true), 50);
    let target = Target { faction: Some(NEUTRAL.into()), ..Default::default() };
    let calc = calculate(&w.weapon(), &w.weapon().attacks[0], &[], &build(), &target);
    let want = calc.expected.per_pellet.health;
    assert!(r.check.pellets > 9000);
    assert!(close(r.check.simulated_mean, want, 0.01), "{} vs {want}", r.check.simulated_mean);
}

/// On Kill stacks are earned in the fight and show as buff uptime.
#[test]
fn on_kill_stacks_are_driven_by_kills() {
    let w = W { magazine: 1000.0, ..W::auto(100.0) };
    let res = w.resolved(&[("Killer Mod", &["On Kill:\n+100% Damage for 5s. Stacks up to 2x."])]);
    let sc = Scenario {
        kind: ScenarioKind::Room,
        enemies: vec![Spawn { unit: "Grunt".into(), count: 10, eximus: false }],
        spread: 2.0,
        moving: false,
        enemies_attack: None,
        duration: 30.0,
        ..Scenario::single("Grunt", 1.0)
    };
    let r = simulate_resolved(&res, &build(), &[enemy("Grunt", 300.0, 0.0)], &sc, &opts(5, steady(true))).unwrap();
    assert!(r.buff_uptime["Killer Mod"].median > 0.0);
    assert!(r.rules.used.contains(&"mods.sim_triggers"));
    assert_eq!(r.kills.median, 10.0);
}

// ------------------------------------------------------------ real data

struct Fixtures {
    weapons: Vec<Weapon>,
    mods: Vec<Mod>,
    enemies: Vec<Enemy>,
}

impl Catalog for Fixtures {
    fn weapons(&self, name: &str) -> Vec<Weapon> {
        self.weapons.iter().filter(|w| w.name.eq_ignore_ascii_case(name)).cloned().collect()
    }
    fn mods(&self, name: &str) -> Vec<Mod> {
        self.mods.iter().filter(|m| m.name.eq_ignore_ascii_case(name)).cloned().collect()
    }
}

impl EnemyCatalog for Fixtures {
    fn enemies(&self, name: &str) -> Vec<Enemy> {
        self.enemies.iter().filter(|e| e.name.eq_ignore_ascii_case(name)).cloned().collect()
    }
}

fn fixtures() -> Fixtures {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../wf-import/tests/fixtures");
    let docs = |f: &str| (format!("{f}!00_fixture"), std::fs::read(dir.join(f)).unwrap());
    let ex = export::ExportBundle::from_documents(&NEEDED.iter().map(|f| (f.to_string(), docs(f))).collect()).unwrap();
    let wiki_file = |p: &str| dir.join("wiki").join(wf_import::wiki::fixture_file(p));
    let wk = wiki::WikiBundle::from_documents(
        &wiki::all_pages()
            .iter()
            .map(|p| (p.to_string(), ("1000".to_string(), std::fs::read_to_string(wiki_file(p)).unwrap())))
            .collect(),
    )
    .unwrap();
    let m = wf_import::merge_all(&ex, &wk);
    Fixtures { weapons: m.weapons, mods: m.mods, enemies: m.enemies }
}

#[test]
fn braton_clears_a_grineer_room() {
    let f = fixtures();
    let b: Build = serde_json::from_str(
        r#"{"weapon": "Braton", "mods": [{"mod": "Serration"}, {"mod": "Point Strike"},
            {"custom": {"name": "Kill Streak", "lines": ["On Kill:\n+40% Damage for 12s. Stacks up to 2x."]}}]}"#,
    )
    .unwrap();
    let sc: Scenario = serde_json::from_str(
        r#"{"kind": "room", "level": 20, "duration": 120,
            "enemies": [{"unit": "Lancer", "count": 4}, {"unit": "Butcher", "count": 3}, {"unit": "Heavy Gunner"}]}"#,
    )
    .unwrap();
    let mut o = SimOptions { runs: 40, trace_seconds: 2.0, ..Default::default() };
    o.realism = Realism::preset(Preset::Good);
    let r = simulate(&f, &f, &b, &sc, &o).unwrap();
    assert_eq!(r.enemies.len(), 3);
    assert_eq!(r.cleared_share, 1.0, "{:?}", r.notes);
    assert_eq!(r.kills.median, 8.0);
    assert!(r.time_to_kill.contains_key("Heavy Gunner"));
    assert!(r.clear_time.unwrap().p10 <= r.clear_time.unwrap().p90);
    assert!(r.rules.used.contains(&"enemy.scaling_curves"));
    assert!(r.rules.assumed.iter().any(|a| a.id == "realism.presets"));
    assert!(!r.trace.is_empty() && r.trace.iter().all(|l| l.t <= 2.0));
    // The On Kill mod is driven by kills, not fixed stacks.
    assert!(r.buff_uptime["Kill Streak"].median > 0.0);
}

#[test]
fn heavy_gunner_scaled_to_level() {
    let f = fixtures();
    let hg = f.enemies("Heavy Gunner").remove(0);
    let mut rules = wf_engine::rules::RulesUsed::default();
    let lvl = wf_sim::scaling::scale(&hg, 108.0, false, false, &mut rules);
    // q = 100: upper curves only.
    let want_health = 300.0 * (1.0 + 10.7332 * 100f64.powf(0.72));
    assert!(close(lvl.health, want_health, 1e-5), "{} vs {want_health}", lvl.health);
    assert_eq!(lvl.armor, 2700.0, "armor is capped");
    let sp = wf_sim::scaling::scale(&hg, 108.0, false, true, &mut rules);
    assert!(close(sp.health, lvl.health * 2.5, 1e-12));
    assert_eq!(sp.armor, lvl.armor);
    let low = wf_sim::scaling::scale(&hg, 8.0, false, false, &mut rules);
    assert_eq!((low.health, low.armor), (300.0, 500.0));
}

#[test]
fn akarius_explosion_hits_the_group() {
    let f = fixtures();
    let b: Build = serde_json::from_str(r#"{"weapon": "Akarius"}"#).unwrap();
    let sc: Scenario = serde_json::from_str(
        r#"{"kind": "room", "level": 10, "duration": 30, "spread": 2, "moving": false,
            "enemies": [{"unit": "Lancer", "count": 5}]}"#,
    )
    .unwrap();
    let o = SimOptions { runs: 10, realism: Realism::preset(Preset::Perfect), ..Default::default() };
    let r = simulate(&f, &f, &b, &sc, &o).unwrap();
    assert!(r.damage_by_source.contains_key("Rocket Detonation"), "{:?}", r.damage_by_source.keys());
    // One rocket damages more than its target: fewer shots than kills.
    assert!(r.ammo.shots.median < r.kills.median, "{:?} shots for {:?} kills", r.ammo.shots, r.kills);
}

#[test]
fn furis_incarnon_spends_and_recharges() {
    let f = fixtures();
    let b: Build = serde_json::from_str(r#"{"weapon": "Furis", "incarnon": true}"#).unwrap();
    let sc = Scenario::dummy("Heavy Gunner", 30.0, 120.0);
    let o =
        SimOptions { runs: 1, trace_seconds: 120.0, realism: Realism::preset(Preset::Perfect), ..Default::default() };
    let r = simulate(&f, &f, &b, &sc, &o).unwrap();
    let text: Vec<&str> = r.trace.iter().map(|l| l.text.as_str()).collect();
    assert!(text.iter().any(|t| t.contains("normal form")), "Incarnon form never ran out");
    assert!(text.iter().any(|t| t.contains("transform to Incarnon")), "never transformed back");
    assert!(r.rules.used.contains(&"timing.incarnon"));
}

#[test]
fn missing_enemy_is_an_error() {
    let f = fixtures();
    let b: Build = serde_json::from_str(r#"{"weapon": "Braton"}"#).unwrap();
    let sc = Scenario::single("Nobody", 10.0);
    let e = simulate(&f, &f, &b, &sc, &SimOptions::default()).unwrap_err();
    assert!(e.contains("Nobody"));
}

/// Braton's "Incarnon Form AoE" has no parent in the wiki data; the
/// simulator links it to "Incarnon Form" by name, so it goes off where
/// Incarnon shots land, and says so.
#[test]
fn braton_incarnon_explosion_is_linked() {
    let f = fixtures();
    let b: Build = serde_json::from_str(r#"{"weapon": "Braton", "incarnon": true}"#).unwrap();
    let sc: Scenario = serde_json::from_str(
        r#"{"kind": "room", "level": 10, "duration": 20, "spread": 1, "moving": false,
            "enemies": [{"unit": "Lancer", "count": 4}]}"#,
    )
    .unwrap();
    let o = SimOptions { runs: 5, realism: Realism::preset(Preset::Perfect), ..Default::default() };
    let r = simulate(&f, &f, &b, &sc, &o).unwrap();
    assert!(r.damage_by_source["Incarnon Form AoE"].median > 0.0, "{:?}", r.damage_by_source.keys());
    assert!(r.rules.used.contains(&"sim.aoe_parent_inferred"));
    assert!(r.notes.iter().any(|n| n.contains("\"Incarnon Form AoE\" follows \"Incarnon Form\"")), "{:?}", r.notes);
}

// ------------------------------------------------------------ arcanes, Peacemaker, Bind

fn on_secondary(mut r: Resolved) -> Resolved {
    r.weapon.slot = s(WeaponSlot::Secondary);
    r
}

fn sim_with(res: &Resolved, b: &Build, sc: &Scenario, units: &[Foe]) -> SimReport {
    simulate_resolved(res, b, units, sc, &opts(5, steady(true))).unwrap()
}

/// Arcane Velocity: every hit crits, so +120% fire rate is up almost all
/// the time and the weapon fires about 2.2× as fast.
#[test]
fn arcane_velocity_on_crit() {
    let w = W { cc: 1.0, magazine: 1e6, fire_rate: 2.0, ..W::auto(100.0) };
    let target = [enemy("Dummy", 1.0, 0.0)];
    let plain = sim_with(&on_secondary(w.resolved(&[])), &build(), &dummy(30.0), &target);
    let velocity = [("Arcane Velocity", &["On Critical Hit:\r\n90% chance for +120% Fire Rate to Pistols for 9s"][..])];
    let fast = sim_with(&on_secondary(w.resolved(&velocity)), &build(), &dummy(30.0), &target);
    let ratio = fast.burst_dps.median / plain.burst_dps.median;
    assert!(ratio > 2.1 && ratio < 2.21, "{ratio}");
    assert!(fast.rules.used.contains(&"arcane.on_crit"));
    // "to Pistols": no effect on a primary.
    let primary = sim_with(&w.resolved(&velocity), &build(), &dummy(30.0), &target);
    assert!(close(primary.burst_dps.median, plain.burst_dps.median, 1e-9));
}

/// Secondary Enervate: +10% absolute crit chance per hit, all stacks lost
/// after N Big Critical Hits. Resetting sooner keeps the average lower.
#[test]
fn secondary_enervate_builds_and_resets() {
    let w = W { magazine: 1e6, ..W::auto(100.0) };
    let target = [enemy("Dummy", 1.0, 0.0)];
    let enervate = |n: u32| {
        let line = format!("On Hit: Increase Critical Chance by 10%. Resets after {n} Big Critical Hit.");
        let res = w.resolved(&[("Secondary Enervate", &[line.as_str()][..])]);
        sim_with(&res, &build(), &dummy(60.0), &target).burst_dps.median
    };
    let plain = sim_with(&w.resolved(&[]), &build(), &dummy(60.0), &target).burst_dps.median;
    let (one, six) = (enervate(1), enervate(6));
    assert!(plain < one && one < six, "{plain} {one} {six}");
    // With crits ×2, the average multiplier stays well under the ×3 of
    // permanent red crits.
    assert!(six < 2.5 * plain, "{six} vs {plain}");
}

/// Cascadia Flare: a forced Heat proc on every hit stacks +12% damage up
/// to 40 stacks (+480%): direct damage climbs toward ×5.8.
#[test]
fn cascadia_flare_stacks_on_heat() {
    let w = W { forced: vec!["Heat".into()], magazine: 1e6, fire_rate: 10.0, ..W::auto(100.0) };
    let target = [enemy("Dummy", 1.0, 0.0)];
    let flare =
        [("Cascadia Flare", &["On <DT_FIRE_COLOR>Heat Status Effect:\r\n+12% Damage for 10s. Stacks up to 480%."][..])];
    let r = sim_with(&w.resolved(&flare), &build(), &dummy(20.0), &target);
    let plain = sim_with(&w.resolved(&[]), &build(), &dummy(20.0), &target);
    let ratio = r.damage_by_source["direct"].median / plain.damage_by_source["direct"].median;
    // 40 stacks after 4 s of a 20 s fight.
    assert!(ratio > 5.0 && ratio < 5.8, "{ratio}");
    assert!(r.rules.used.contains(&"arcane.on_status"));
}

/// Peacemaker from a fresh cast: damage ramps over 20 bursts and fire rate
/// from 25% over 3.5 s; sustained use starts fully ramped.
#[test]
fn peacemaker_ramps_from_a_fresh_cast() {
    let w = W { magazine: 1e6, fire_rate: 10.0, ..W::auto(50.0) };
    let mut res = w.resolved(&[]);
    res.weapon.name = "Regulators".into();
    let target = [enemy("Dummy", 1.0, 0.0)];
    let warm = sim_with(&res, &build(), &dummy(2.0), &target);
    let cold = sim_with(&res, &Build { ramp_bursts: Some(1), ..build() }, &dummy(2.0), &target);
    // Warm: 2 s at full rate ×2.5 damage. Cold: at most ~0.6 of the shots,
    // each well under ×2.5.
    assert!(warm.damage_by_source["direct"].median > 4.0 * cold.damage_by_source["direct"].median);
    assert!(warm.rules.used.contains(&"exalted.peacemaker"));
}

/// Bind: killing an enemy with Bind status pulls the others within
/// 5 m + 1 m per stack to its body.
#[test]
fn bind_pulls_on_death() {
    let sc = Scenario {
        kind: ScenarioKind::Room,
        enemies: vec![Spawn { unit: "Tank".into(), count: 4, eximus: false }],
        spread: 5.0,
        moving: false,
        enemies_attack: None,
        duration: 5.0,
        ..Scenario::single("Tank", 1.0)
    };
    let units = [enemy("Tank", 50.0, 0.0)];
    let bind = W { forced: vec!["Bind".into()], magazine: 1e6, fire_rate: 1.0, ..W::auto(100.0) };
    let r = sim_with(&bind.resolved(&[]), &build(), &sc, &units);
    assert!(r.bind_pulls.as_ref().is_some_and(|p| p.p90 >= 1.0), "{:?}", r.bind_pulls);
    assert!(r.rules.used.contains(&"bind.pull"));
    let plain = W { magazine: 1e6, fire_rate: 1.0, ..W::auto(100.0) };
    assert!(sim_with(&plain.resolved(&[]), &build(), &sc, &units).bind_pulls.is_none());
}

// ------------------------------------------------------------ abilities on enemies

use wf_engine::frame::{
    CastMode, CastOutcome, CastPlan, Defense, EnemyEffect, Explosion, Field, FrameStats, Grow, Infect, Mark,
    ResolvedFrame, Sparks, TimedBuff, TypedDamage,
};

/// A Warframe whose one cast (free, instant) does `enemy` to enemies.
fn with_cast(w: &W, enemy: Vec<EnemyEffect>) -> Resolved {
    with_casts(w, enemy, vec![])
}

/// The same, with defensive effects; 100 health, shields and armor.
fn with_casts(w: &W, enemy: Vec<EnemyEffect>, defense: Vec<Defense>) -> Resolved {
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
    };
    let outcome = CastOutcome {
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
        enemy,
        defense,
        grows: vec![],
        weapon_attack: None,
        casting: Default::default(),
        rules: vec![],
        notes: vec![],
    };
    let mut r = w.resolved(&[]);
    r.frame = Some(ResolvedFrame {
        warframe,
        abilities: vec![],
        stats,
        casts: vec![CastPlan { ability: "Test Ability".into(), mode: CastMode::KeepUp, variant: None }],
        outcomes: vec![outcome],
        notes: vec![],
        weapon_lines: vec![],
    });
    r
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

fn run_r(r: &Resolved, sc: &Scenario, units: &[Foe], realism: Realism) -> SimReport {
    simulate_resolved(r, &build(), units, sc, &opts(1, realism)).unwrap()
}

fn events(r: &SimReport, k: &str) -> f64 {
    r.frame.as_ref().and_then(|f| f.enemy_events.get(k)).map(|s| s.median).unwrap_or(0.0)
}

/// Molecular Prime: +100% vulnerability doubles every hit on a marked enemy.
#[test]
fn vulnerability_mark_doubles_damage() {
    let w = W::auto(100.0);
    let units = [enemy("Dummy", 1e12, 0.0)];
    let plain = run_r(&w.resolved(&[]), &dummy(10.0), &units, steady(true));
    let primed = run_r(&with_cast(&w, vec![mark(|m| m.vulnerability = 1.0)]), &dummy(10.0), &units, steady(true));
    assert!(close(primed.total_damage.median, 2.0 * plain.total_damage.median, 1e-9));
}

/// A marked enemy that dies explodes; the explosion kills the next one,
/// which explodes in turn (with no one left to hit).
#[test]
fn death_explosions_chain() {
    let w = W { magazine: 100.0, ..W::auto(100.0) };
    let x = Explosion { damage_type: Blast, damage: 1e6, radius: 10.0, falloff: 0.6, status_chance: 0.0 };
    let r = with_cast(&w, vec![mark(|m| m.explosion = Some(x))]);
    let sc = Scenario { duration: 5.0, ..pair_room() };
    let rep = run_r(&r, &sc, &[enemy("Tank", 250.0, 0.0)], steady(true));
    assert_eq!(rep.kills.median, 2.0);
    assert_eq!(events(&rep, "Test Ability explosions"), 2.0);
    // The second tank died to the explosion: 3 shots for the first, none for it.
    assert_eq!(rep.ammo.shots.median, 3.0, "{:?}", rep.damage_by_source);
}

/// Breach Surge: with a 100% spark chance, every hit on one tank sends
/// damage × multiplier to the other, and sparks make no sparks.
#[test]
fn sparks_carry_damage_dealt_times_the_multiplier() {
    let w = W::auto(100.0);
    let sp = Sparks {
        chance: 1.0,
        multiplier: 2.0,
        damage_type: Radiation,
        crit_multiplier: 1.5,
        cap: Some(250.0),
        radius: 10.0,
        status_chance: 0.0,
    };
    let r = with_cast(&w, vec![mark(|m| m.sparks = Some(sp))]);
    let rep = run_r(&r, &pair_room(), &[enemy("Tank", 1e12, 0.0)], steady(true));
    let direct = rep.damage_by_source["direct"].median;
    // 100 × 2 = 200 (under the 250 cap), then the 1.5x crit: 3x the hit.
    assert!(close(rep.damage_by_source["spark"].median, 3.0 * direct, 0.01), "{:?}", rep.damage_by_source);
}

/// Crystallize: hits on the growth crit at 300%, and hitscan doubles the
/// crit multiplier (2x -> 4x): tier 3 = 1 + 3 × (4 - 1) = 10x damage.
#[test]
fn growth_hits_crit_at_three_hundred_percent() {
    let w = W::auto(100.0);
    let units = [enemy("Dummy", 1e12, 0.0)];
    let real = Realism { growth_hit_rate: 1.0, ..steady(true) };
    let plain = run_r(&w.resolved(&[]), &dummy(10.0), &units, real.clone());
    let grown = run_r(&with_cast(&w, vec![mark(|m| m.growth = true)]), &dummy(10.0), &units, real);
    // Within the calculator's binary32 rounding of damage per pellet.
    let ratio = grown.total_damage.median / plain.total_damage.median;
    assert!(close(ratio, 10.0, 1e-3), "{ratio}");
}

/// A pulse with a particle count stops after that many attacks.
#[test]
fn pulses_stop_at_their_count() {
    let w = W::auto(0.0);
    let pulse = EnemyEffect::Pulse {
        hit: TypedDamage { damage_type: Impact, damage: 100.0 },
        every: 1.0,
        targets: 1,
        radius: 1000.0,
        seconds: 100.0,
        count: Some(3),
        status_chance: 0.0,
        infected_multiplier: 0.0,
        ramp: 0.0,
        cone: 0.0,
        heat_bonus: 0.0,
        chain: 0.0,
        around_marked: 0.0,
    };
    let rep = run_r(&with_cast(&w, vec![pulse]), &dummy(10.0), &[enemy("Dummy", 1e12, 0.0)], steady(true));
    assert_eq!(rep.damage_by_source["Test Ability"].median, 300.0);
    assert_eq!(events(&rep, "Test Ability pulses"), 3.0);
}

/// Prismatic Gem: a beam at most every 0.4 s while the weapon hits, each
/// hit with its proc.
#[test]
fn beams_follow_weapon_hits_at_most_every_interval() {
    let w = W { magazine: 1000.0, ..W::auto(1.0) };
    let beam = EnemyEffect::Beam {
        hits: vec![TypedDamage { damage_type: Cold, damage: 100.0 }],
        every: 0.4,
        seconds: 1000.0,
        procs: true,
    };
    let rep = run_r(&with_cast(&w, vec![beam]), &dummy(9.95), &[enemy("Dummy", 1e12, 0.0)], steady(true));
    // Shots every 0.1 s from t = 0 to 9.9: beams at 0, 0.4, ..., 9.6.
    assert_eq!(events(&rep, "Test Ability beams"), 25.0);
    assert_eq!(rep.damage_by_source["Test Ability"].median, 2500.0);
}

/// ability.gem_companion_beam: the companion's attacks get their own beam
/// (one per ally), on top of the player's 25.
#[test]
fn companion_attacks_fire_their_own_gem_beam() {
    let w = W { magazine: 1000.0, ..W::auto(1.0) };
    let beam = EnemyEffect::Beam {
        hits: vec![TypedDamage { damage_type: Cold, damage: 100.0 }],
        every: 0.4,
        seconds: 1000.0,
        procs: true,
    };
    let mut r = with_cast(&w, vec![beam]);
    r.companion = with_pet(&W::auto(0.0), &[]).companion;
    let rep = run_r(&r, &dummy(9.95), &[enemy("Dummy", 1e12, 0.0)], steady(true));
    // Companion attacks at 0, 1.43, ..., 8.57 s; the first lands before the
    // gem is placed (a cast takes hold at its end), so 6 more beams.
    assert_eq!(events(&rep, "Test Ability beams"), 31.0);
    assert!(rep.rules.used.contains(&"ability.gem_companion_beam"));
}

// ------------------------------------------------------------ enemies attack

/// A tank that cannot die and hits for `damage` once a second.
fn attacker(damage: &[(DamageType, f64)]) -> Foe {
    let mut f = enemy("Tank", 1e12, 0.0);
    f.enemy.attacks = vec![EnemyAttack {
        name: "Shot Damage".into(),
        damage: damage.iter().cloned().collect(),
        status_chance: None,
        burst_count: None,
        multishot: None,
    }];
    f
}

fn under_fire(defense: Vec<Defense>, enemy_effects: Vec<EnemyEffect>, damage: &[(DamageType, f64)]) -> SimReport {
    let w = W::auto(100.0);
    let r = with_casts(&w, enemy_effects, defense);
    let sc = Scenario { duration: 30.0, ..Scenario::single("Tank", 1.0) };
    run_r(&r, &sc, &[attacker(damage)], steady(true))
}

/// 100 health, 100 shields, 100 armor (25%) against 120 a hit, level 1:
/// shields take 60, then 40 and gate (nothing leaks), then health takes
/// 120 × 0.75 = 90, then the last 10.
#[test]
fn hits_go_through_shields_gate_then_armored_health() {
    let r = under_fire(vec![], vec![], &[(Impact, 120.0)]);
    let s = r.survival.as_ref().expect("enemies attack a frame build");
    assert_eq!(s.survival_chance, 0.0);
    assert_eq!((s.hits_taken.median, s.shield_gates.median), (4.0, 1.0));
    assert!(close(s.damage_taken.median, 200.0, 1e-9), "{}", s.damage_taken.median);
    assert!(close(s.health_lost.median, 100.0, 1e-9));
    // First shot 1-2 s in, three more a second apart.
    let t = s.time_to_death.unwrap().median;
    assert!((4.0..=5.0).contains(&t), "{t}");
    assert!(close(s.ehp, 100.0 / 0.75 + 200.0, 1e-9));
    assert!(r.rules.used.contains(&"player.shield_gate"));
}

/// Toxin skips shields; a 50% reduction and 25% armor leave 37.5 of 100.
#[test]
fn toxin_skips_shields_and_reductions_multiply() {
    let dr = Defense { damage_reduction: 0.5, seconds: Some(1000.0), ..Default::default() };
    let r = under_fire(vec![dr], vec![], &[(Toxin, 100.0)]);
    let s = r.survival.as_ref().unwrap();
    assert_eq!((s.hits_taken.median, s.shield_gates.median), (3.0, 0.0));
    assert!(close(s.damage_taken.median, 100.0, 1e-9));
}

/// Evasion (Razorwing): that share of ranged shots miss. Full evasion
/// keeps the player alive; half needs about twice the shots to kill.
#[test]
fn evasion_makes_shots_miss() {
    let full = Defense { evasion: 1.0, seconds: Some(1000.0), ..Default::default() };
    let r = under_fire(vec![full], vec![], &[(Impact, 120.0)]);
    let s = r.survival.as_ref().unwrap();
    assert_eq!((s.survival_chance, s.hits_taken.median), (1.0, 0.0));
    assert!(s.hits_evaded.median >= 25.0, "{}", s.hits_evaded.median);
    assert!(r.rules.used.contains(&"defense.evasion"));
    let half = Defense { evasion: 0.5, seconds: Some(1000.0), ..Default::default() };
    let r = under_fire(vec![half], vec![], &[(Impact, 120.0)]);
    let s = r.survival.as_ref().unwrap();
    assert_eq!(s.hits_taken.median, 4.0);
    assert!((2.0..=6.0).contains(&s.hits_evaded.median), "{}", s.hits_evaded.median);
    let t = s.time_to_death.unwrap().median;
    assert!((6.0..=11.0).contains(&t), "{t}");
}

/// Overguard and invulnerability from a cast come first.
#[test]
fn overguard_soaks_and_invulnerability_blocks() {
    let iron = Defense { overguard: 1000.0, invulnerable: 3.0, seconds: Some(1000.0), ..Default::default() };
    let r = under_fire(vec![iron], vec![], &[(Impact, 120.0)]);
    let s = r.survival.as_ref().unwrap();
    // 1-2 hits land in the first 3 s and are blocked; then 1000 Overguard
    // takes 9 hits (the 9th breaks it, the excess lost), then 4 as before.
    assert!(s.hits_blocked.median >= 1.0 && s.hits_blocked.median <= 2.0);
    assert!(close(s.damage_taken.median, 1000.0 + 200.0, 1e-9), "{}", s.damage_taken.median);
}

/// Blinded or held enemies (disarm) do not attack while marked.
#[test]
fn disarmed_enemies_hold_fire() {
    let r = under_fire(vec![], vec![mark(|m| m.disarm = true)], &[(Impact, 120.0)]);
    let s = r.survival.as_ref().unwrap();
    assert_eq!((s.survival_chance, s.hits_taken.median), (1.0, 0.0));
    assert!(s.disarmed.median >= 1.0);
}

/// A slow of 0.5 halves the enemy's rate of attack.
#[test]
fn slowed_enemies_attack_half_as_often() {
    let plain = under_fire(vec![], vec![], &[(Impact, 1.0)]);
    let slowed = under_fire(vec![], vec![mark(|m| m.slow = 0.5)], &[(Impact, 1.0)]);
    let (a, b) = (plain.survival.unwrap().enemy_attacks.median, slowed.survival.unwrap().enemy_attacks.median);
    assert!((a / b - 2.0).abs() < 0.15, "{a} vs {b}");
}

/// Null Star: one particle leaves a second while an enemy is in range,
/// and the reduction falls with them.
#[test]
fn charges_leave_and_reduction_falls() {
    let ns =
        Defense { charges: 3, per_charge: 0.3, cap: Some(0.9), charge_every: 1.0, radius: 100.0, ..Default::default() };
    let r = under_fire(vec![ns], vec![], &[(Toxin, 100.0)]);
    let s = r.survival.as_ref().unwrap();
    // Toxin 100 × 0.75 armor: 75 a hit once the particles are gone; with
    // them the first hits take 10-40%, so the player lasts a hit longer.
    let plain = under_fire(vec![], vec![], &[(Toxin, 100.0)]);
    assert_eq!(plain.survival.unwrap().hits_taken.median, 2.0);
    // frame.recast_charges: down to half, the cast is recast and the
    // particles refill, so the player lasts longer still.
    assert!(s.hits_taken.median > 3.0, "{:?}", s.hits_taken);
    assert!(r.rules.used.contains(&"frame.recast_charges"));
}

/// Without a frame, or with enemies_attack off, nobody shoots.
#[test]
fn no_frame_no_fire() {
    let w = W::auto(100.0);
    let sc = Scenario { duration: 5.0, ..Scenario::single("Tank", 1.0) };
    let r = run_r(&w.resolved(&[]), &sc, &[attacker(&[(Impact, 120.0)])], steady(true));
    assert!(r.survival.is_none());
    let off = Scenario { enemies_attack: Some(false), ..sc };
    let r = run_r(&with_casts(&w, vec![], vec![]), &off, &[attacker(&[(Impact, 120.0)])], steady(true));
    assert!(r.survival.is_none());
}

// ------------------------------------------------------------ companions

/// A beast with 100 Impact claws at one attack a second.
fn with_pet(player: &W, precepts: &[(&str, &str)]) -> Resolved {
    let mut claws = W { magazine: 0.0, fire_rate: 1.0, ..W::auto(100.0) }.weapon();
    claws.name = "Test Claws".into();
    claws.magazine = None;
    let mut r = player.resolved(&[]);
    r.companion = Some(wf_engine::ResolvedCompanion {
        companion: Companion {
            id: ItemId::new("/Test/Pet"),
            name: "Test Pet".into(),
            kind: CompanionKind::Kavat,
            health: None,
            shield: None,
            armor: None,
            energy: None,
            polarities: vec![],
            compat_tags: vec![],
            claws: Some("Test Claws".into()),
            extra: BTreeMap::new(),
        },
        weapon: claws,
        attack_index: 0,
        mods: vec![],
        precepts: precepts.iter().map(|(n, t)| (n.to_string(), vec![t.to_string()])).collect(),
        build: serde_json::from_str(r#"{"weapon": "Test Claws"}"#).unwrap(),
    });
    r
}

/// With the companion always on its target (`companion.retarget` "instant"):
/// these tests are about other rules; tests/companions.rs covers the way there.
fn pet_run(r: &Resolved, b: &Build, sc: &Scenario, units: &[Foe]) -> SimReport {
    let mut b = b.clone();
    b.assume.entry("companion.retarget".into()).or_insert_with(|| "instant".into());
    simulate_resolved(r, &b, units, sc, &opts(1, steady(false))).unwrap()
}

/// companion.attack_rate: 70% of the claws' rate, or all of it with the
/// `always` reading; its hits are reported apart from the player's.
#[test]
fn companion_attacks_at_its_share_of_the_rate() {
    let player = W::auto(0.0);
    let r = with_pet(&player, &[]);
    let units = [enemy("Dummy", 1e12, 0.0)];
    let rep = pet_run(&r, &build(), &dummy(10.0), &units);
    let c = rep.companion.as_ref().unwrap();
    // Attacks at 0, 1.43, ... 8.57 s: 7 of them, 100 each.
    assert_eq!(c.attacks.median, 7.0);
    assert!(close(c.damage.median, 700.0, 1e-9), "{}", c.damage.median);
    assert!(rep.rules.assumed.iter().any(|a| a.id == "companion.attack_rate"));
    let mut b = build();
    b.assume.insert("companion.attack_rate".into(), "always".into());
    let rep = pet_run(&r, &b, &dummy(10.0), &units);
    assert_eq!(rep.companion.unwrap().attacks.median, 10.0);
}

/// precept.sharpened_claws: the special attack hits for 3x and strips the
/// enemy's armor for good, so the player's shots hit harder too.
#[test]
fn sharpened_claws_sunders_armor_for_the_player() {
    let player = W::auto(100.0);
    let units = [enemy("Dummy", 1e12, 300.0)];
    let plain = pet_run(&with_pet(&player, &[]), &build(), &dummy(5.0), &units);
    let claws = pet_run(
        &with_pet(
            &player,
            &[("Sharpened Claws", "A vicious attack dealing 300% damage that sunders armor by 120% and rends flesh.")],
        ),
        &build(),
        &dummy(5.0),
        &units,
    );
    let direct = |r: &SimReport| r.damage_by_source["direct"].median;
    // 30 shots of 100: armor 300 leaves 70 a shot; stripped, the full 100.
    assert!(close(direct(&plain), 30.0 * 70.0, 1e-6), "{}", direct(&plain));
    assert!(close(direct(&claws), 30.0 * 100.0, 1e-6), "{}", direct(&claws));
    assert!(claws.rules.used.contains(&"precept.sharpened_claws"));
}

/// precept.cats_eye: +60 points of crit chance for 10 s, then 20 s of
/// cooldown, so a third of a 30 s fight.
#[test]
fn cats_eye_buffs_the_player_a_third_of_the_time() {
    let player = W { cc: 0.0, ..W::auto(100.0) };
    let r = with_pet(
        &player,
        &[(
            "Cat's Eye",
            "Adarza Kavat grants 60% increased critical chance for 10s to allies within 25m every <LOWER_IS_BETTER>20s.",
        )],
    );
    let rep = pet_run(&r, &build(), &dummy(30.0), &[enemy("Dummy", 1e12, 0.0)]);
    assert!(close(rep.buff_uptime["Cat's Eye"].median, 1.0 / 3.0, 1e-6), "{:?}", rep.buff_uptime);
    assert!(rep.rules.used.contains(&"precept.cats_eye"));
}

// ------------------------------------------------------------ M9 mechanics

/// The test frame with its one cast changed by `f`.
fn with_outcome(w: &W, f: impl FnOnce(&mut CastOutcome)) -> Resolved {
    let mut r = with_casts(w, vec![], vec![]);
    f(&mut r.frame.as_mut().unwrap().outcomes[0]);
    r
}

fn spores(dps: f64) -> EnemyEffect {
    EnemyEffect::Infect(Infect {
        damage_type: Corrosive,
        dps,
        growth: 0.0,
        growth_cap: 7,
        status_chance: 0.0,
        spores: 3,
        range: 1000.0,
        spread_radius: 100.0,
        spread_max: 3,
        reset_decay: 0.2,
        decay: 0.1,
        decay_every: 0.5,
    })
}

fn room(count: u32, duration: f64) -> Scenario {
    Scenario { enemies: vec![Spawn { unit: "Tank".into(), count, eximus: false }], duration, ..pair_room() }
}

fn source(r: &SimReport, k: &str) -> f64 {
    r.damage_by_source.get(k).map(|s| s.median).unwrap_or(0.0)
}

/// Spores: the first host spreads however it dies; hosts that got their
/// spores by spreading and die to the spores themselves do not
/// (Spores@2821548). Three enemies: one spread, all dead by 2 s.
#[test]
fn spores_spread_from_the_first_host_only() {
    let w = W::auto(1e-6);
    let r = with_cast(&w, vec![spores(1e6)]);
    let rep = run_r(&r, &room(3, 10.0), &[enemy("Tank", 1000.0, 0.0)], steady(true));
    assert_eq!(rep.kills.median, 3.0);
    assert_eq!(events(&rep, "Test Ability spreads"), 1.0);
    assert!(rep.clear_time.unwrap().median <= 2.0 + 1e-9);
    assert!(rep.rules.used.contains(&"ability.infection"));
}

/// Toxic Lash: while it is on, weapon hits on an infected enemy spread
/// its spores; without it nothing spreads from living hosts.
#[test]
fn toxic_lash_hits_burst_spores() {
    let w = W::auto(1.0);
    let units = [enemy("Tank", 1e12, 0.0)];
    // Shots that land on a spore are left out here (`ability.spore_shots` never).
    let mut b = build();
    b.assume.insert("ability.spore_shots".into(), "never".into());
    let plain = simulate_resolved(&with_cast(&w, vec![spores(1.0)]), &b, &units, &room(3, 3.0), &opts(1, steady(true)))
        .unwrap();
    assert_eq!(events(&plain, "Test Ability spreads"), 0.0);
    let lash = with_cast(&w, vec![spores(1.0), EnemyEffect::Burst { seconds: 1000.0 }]);
    let rep = run_r(&lash, &room(3, 3.0), &units, steady(true));
    assert!(events(&rep, "Test Ability spreads") >= 1.0);
    assert!(rep.rules.used.contains(&"ability.burst_spreads"));
}

/// Miasma: x4 on infected enemies; three pulses of 100 deal 1200.
#[test]
fn miasma_quadruples_on_spored_enemies() {
    let w = W::auto(1e-9);
    let pulse = EnemyEffect::Pulse {
        hit: TypedDamage { damage_type: Viral, damage: 100.0 },
        every: 1.0,
        targets: 10,
        radius: 1000.0,
        seconds: 3.5,
        count: Some(3),
        status_chance: 0.0,
        infected_multiplier: 4.0,
        ramp: 0.0,
        cone: 0.0,
        heat_bonus: 0.0,
        chain: 0.0,
        around_marked: 0.0,
    };
    let r = with_cast(&w, vec![spores(1e-9), pulse]);
    let rep = run_r(&r, &dummy(10.0), &[enemy("Dummy", 1e12, 0.0)], steady(true));
    let d = source(&rep, "Test Ability");
    assert!(close(d, 1200.0, 1e-6), "{:?}", rep.damage_by_source);
    assert!(rep.rules.used.contains(&"ability.infected_multiplier"));
}

/// Prism: each hit adds 25% to every later one, its own included: four
/// hits of 100 deal 125 + 150 + 175 + 200.
#[test]
fn prism_hits_ramp() {
    let w = W::auto(1e-9);
    let pulse = EnemyEffect::Pulse {
        hit: TypedDamage { damage_type: Radiation, damage: 100.0 },
        every: 0.5,
        targets: 1,
        radius: 1000.0,
        seconds: 2.25,
        count: Some(4),
        status_chance: 0.0,
        infected_multiplier: 0.0,
        ramp: 0.25,
        cone: 0.0,
        heat_bonus: 0.0,
        chain: 0.0,
        around_marked: 0.0,
    };
    // The fight ends before the cast does (no recast).
    let rep = run_r(&with_cast(&w, vec![pulse]), &dummy(2.2), &[enemy("Dummy", 1e12, 0.0)], steady(true));
    assert!(close(source(&rep, "Test Ability"), 650.0, 1e-6), "{:?}", rep.damage_by_source);
    assert!(rep.rules.used.contains(&"ability.pulse_ramp"));
}

/// Hall of Mirrors: two holograms at 40% each add 80% to every hit.
#[test]
fn holograms_add_their_share() {
    let w = W::auto(100.0);
    let units = [enemy("Dummy", 1e12, 0.0)];
    let plain = run_r(&w.resolved(&[]), &dummy(10.0), &units, steady(true));
    let clones = EnemyEffect::Clones {
        count: 2,
        share: 0.4,
        melee_count: Some(4),
        melee_share: Some(0.2),
        seconds: 1e6,
        keep_chances: false,
        summon: false,
    };
    let rep = run_r(&with_cast(&w, vec![clones]), &dummy(10.0), &units, steady(true));
    assert!(close(rep.total_damage.median, 1.8 * plain.total_damage.median, 1e-6));
    assert!(rep.rules.used.contains(&"ability.hologram_hits"));
}

fn grow(f: impl FnOnce(&mut Grow)) -> Grow {
    let mut g = Grow {
        buff: None,
        armor: false,
        armor_points: false,
        base: 0.0,
        per_health_lost: 0.0,
        per_shield_lost: 0.0,
        per_kill: 0.0,
        kills: None,
        per_absorbed: 0.0,
        cap: 10.0,
        weak_point_multiplier: 0.0,
        weak_point_cap: 0.0,
        collect: 0.0,
        seconds: 1e6,
    };
    f(&mut g);
    g
}

fn buff(kind: BuffKind) -> Option<Buff> {
    Some(Buff { label: "Test Ability".into(), kind, value: 0.0 })
}

/// Vex Armor's Fury: base damage grows with the health the player loses.
#[test]
fn fury_grows_with_health_lost() {
    let w = W::auto(100.0);
    let sc = Scenario { duration: 30.0, ..Scenario::single("Tank", 1.0) };
    let units = [attacker(&[(Impact, 120.0)])];
    let plain = run_r(&with_casts(&w, vec![], vec![]), &sc, &units, steady(true));
    let fury = with_outcome(&w, |o| {
        o.grows = vec![grow(|g| {
            g.buff = buff(BuffKind::BaseDamage);
            g.per_health_lost = 0.02;
            g.cap = 2.75;
        })]
    });
    let rep = run_r(&fury, &sc, &units, steady(true));
    // Same time alive (Fury adds no armor); the hits on health raise damage.
    let (a, b) = (plain.total_damage.median, rep.total_damage.median);
    assert!(b > 1.2 * a, "{a} vs {b}");
    assert!(rep.rules.used.contains(&"ability.grow"));
}

/// Covenant: invulnerable for 6 s while the damage it stops gathers
/// (5 hits of 120 = 600 → 5% + 0.1% per point, capped at 50%); then flat
/// crit chance lifts damage by up to half.
#[test]
fn covenant_gathers_while_invulnerable() {
    let w = W::auto(100.0);
    let sc = Scenario { duration: 12.0, ..Scenario::single("Tank", 1.0) };
    let units = [attacker(&[(Impact, 120.0)])];
    let cov = |base: f64, per: f64| {
        with_outcome(&w, |o| {
            o.defense = vec![Defense { invulnerable: 6.0, seconds: Some(6.0), ..Default::default() }];
            o.grows = vec![grow(|g| {
                g.buff = buff(BuffKind::CritChanceFlat);
                g.base = base;
                g.per_absorbed = per;
                g.cap = 0.5;
                g.collect = 6.0;
                g.seconds = 12.0;
            })]
        })
    };
    let rep = run_r(&cov(0.05, 0.001), &sc, &units, steady(true));
    let s = rep.survival.as_ref().unwrap();
    assert!(s.hits_blocked.median >= 4.0, "{}", s.hits_blocked.median);
    assert!(rep.rules.used.contains(&"ability.grow_absorbed"));
    // The same fight with nothing gathered: 50% crit chance at x2 lifts
    // the shots after 6 s by half (14 of the 61 shots here).
    let plain = run_r(&cov(0.0, 0.0), &sc, &units, steady(true));
    let (a, b) = (plain.total_damage.median, rep.total_damage.median);
    assert!(b > 1.05 * a && b < 1.2 * a, "{a} vs {b}");
}

/// Whipclaw: each attack is a cast, and its combo multiplies damage by up
/// to 12 when the casts come within 5 s of each other.
#[test]
fn whipclaw_combo_multiplies() {
    let w = W { magazine: 1e6, ..W::auto(100.0) };
    let units = [enemy("Dummy", 1e12, 0.0)];
    let rich = Realism { energy_per_s: 1e6, ..steady(true) };
    let plain = run_r(&with_casts(&w, vec![], vec![]), &dummy(10.0), &units, rich.clone());
    let whip = with_outcome(&w, |o| {
        o.cost = 25.0;
        o.exalted_weapon = Some("Test Weapon".into());
        o.weapon_attack = Some(5.0);
    });
    let rep = run_r(&whip, &dummy(10.0), &units, rich);
    let k = rep.total_damage.median / plain.total_damage.median;
    // Combo 1, 2, ..., 12, then 12 for the rest of 100 attacks.
    assert!((11.0..12.0).contains(&k), "{k}");
    assert!(rep.rules.used.contains(&"ability.whipclaw_combo"));
}

/// Mesmer Skin: each charge stops one hit outright. Free, it is cast
/// again as the last charge goes and nothing gets through; one cast of
/// three charges holds off three hits.
#[test]
fn block_charges_stop_hits() {
    let w = W::auto(100.0);
    let sc = Scenario { duration: 30.0, ..Scenario::single("Tank", 1.0) };
    let units = [attacker(&[(Impact, 120.0)])];
    let skin = |cost: f64| {
        with_outcome(&w, |o| {
            o.cost = cost;
            o.defense = vec![Defense { blocks: 3, block_invulnerable: 0.5, ..Default::default() }];
        })
    };
    let r = run_r(&skin(0.0), &sc, &units, steady(true));
    let s = r.survival.as_ref().unwrap();
    assert_eq!((s.survival_chance, s.health_lost.median), (1.0, 0.0));
    assert!(s.hits_blocked.median >= 20.0, "{}", s.hits_blocked.median);
    assert!(r.rules.used.contains(&"ability.block_charges"));
    let plain = under_fire(vec![], vec![], &[(Impact, 120.0)]).survival.unwrap();
    let once = run_r(&skin(100.0), &sc, &units, steady(true));
    let s = once.survival.as_ref().unwrap();
    assert_eq!(s.hits_blocked.median, 3.0);
    let (tp, ts) = (plain.time_to_death.unwrap().median, s.time_to_death.unwrap().median);
    assert!(close(ts, tp + 3.0, 1e-9), "{tp} vs {ts}");
}

/// Fire Blast: a full armor strip leaves an armored enemy as soft as an
/// unarmored one.
#[test]
fn armor_strip_removes_armor() {
    let w = W::auto(100.0);
    let bare = run_r(&w.resolved(&[]), &dummy(10.0), &[enemy("Dummy", 1e12, 0.0)], steady(true));
    let blast = with_cast(&w, vec![mark(|m| m.armor_strip = 1.0)]);
    let rep = run_r(&blast, &dummy(10.0), &[enemy("Dummy", 1e12, 500.0)], steady(true));
    assert!(close(rep.total_damage.median, bare.total_damage.median, 1e-6));
    assert!(rep.rules.used.contains(&"ability.armor_strip"));
}

// ------------------------------------------------------------ loadouts (M10)

/// A loadout weapon from a test weapon: its slot, name and mods.
fn carried(
    role: &str,
    w: &W,
    slot: WeaponSlot,
    name: &str,
    mods: &[(&str, &[&str])],
) -> wf_engine::resolve::ResolvedWeapon {
    let mut r = w.resolved(mods);
    r.weapon.slot = s(slot.clone());
    r.weapon.name = name.into();
    if slot == WeaponSlot::Melee {
        r.weapon.magazine = None;
        r.weapon.reload_time = None;
        r.weapon.ammo_max = None;
    }
    let build: Build = serde_json::from_str(&format!(r#"{{"weapon": "{name}"}}"#)).unwrap();
    wf_engine::resolve::ResolvedWeapon {
        role: role.into(),
        weapon: r.weapon,
        attack_index: 0,
        mod_count: r.mods.len(),
        mods: r.mods,
        build,
    }
}

fn rotated(json: &str) -> Build {
    serde_json::from_str(&format!(r#"{{"weapon": "Test Weapon", "rotation": {json}}}"#)).unwrap()
}

fn melee_w(damage: f64, rate: f64) -> W {
    W { fire_rate: rate, magazine: 0.0, ..W::auto(damage) }
}

/// Holster@2797787: about 0.3 s between primary and secondary. Each gun
/// keeps its own magazine: 20 shots from each, then back to the primary.
#[test]
fn gun_swaps_cost_time_and_keep_magazines() {
    let a = W { reload: 10.0, ..W::auto(100.0) };
    let mut res = a.resolved(&[]);
    res.loadout.push(carried("secondary", &a, WeaponSlot::Secondary, "Side Arm", &[]));
    let b =
        rotated(r#"[{"weapon": "main", "loaded": true}, {"weapon": "secondary", "loaded": true}, {"weapon": "main"}]"#);
    let r = sim_with(&res, &b, &dummy(5.0), &[enemy("Dummy", 1.0, 0.0)]);
    let w = r.weapons.as_ref().expect("per-weapon report");
    assert_eq!(w.by_weapon["main"].shots.median, 20.0);
    assert_eq!(w.by_weapon["secondary"].shots.median, 20.0);
    assert_eq!(w.swaps.median, 2.0);
    // Main 0-2 s; the secondary is held from its swap at 2 s, fires
    // 2.3-4.3 s, and is swapped back at 4.3 s.
    assert!(close(w.by_weapon["secondary"].held.median, 2.3 / 5.0, 1e-6), "{:?}", w.by_weapon["secondary"].held);
    assert!(r.rules.used.contains(&"switch.time"));
}

/// Primary Dexterity on the gun gains stacks from melee kills only; an On
/// Kill mod on the gun gains nothing from them. Its +7.5 s combo duration
/// counts from the gun (and twice from a second copy on an arch-gun).
#[test]
fn melee_kills_feed_dexterity_not_gun_kill_mods() {
    let gun = W::auto(1.0);
    let dex: &[&str] =
        &["On Melee Kill:\r\n+60% Damage for 20s. Stacks up to 6x.\r\n+7.5s Combo Duration", "+7.5s Combo Duration"];
    let mut res = gun.resolved(&[
        ("Primary Dexterity", dex),
        ("Kill Mod", &["On Kill:\r\n+30% Multishot for 20s. Stacks up to 4x."]),
    ]);
    res.loadout.push(carried("melee", &melee_w(1e6, 2.0), WeaponSlot::Melee, "Blade", &[]));
    res.loadout.push(carried("archgun", &gun, WeaponSlot::ArchGun, "Big Gun", &[("Primary Dexterity", dex)]));
    let b = rotated(r#"[{"weapon": "melee"}]"#);
    let r = sim_with(&res, &b, &room(5, 20.0), &[enemy("Tank", 10.0, 0.0)]);
    assert_eq!(r.kills.median, 5.0);
    assert!(r.buff_uptime["Primary Dexterity"].median > 0.0);
    assert_eq!(r.buff_uptime["Kill Mod"].median, 0.0);
    assert!(r.notes.iter().any(|n| n.contains("+15.0 s")), "{:?}", r.notes);
    assert!(r.rules.used.contains(&"mods.slot_kill"));
    assert_eq!(r.weapons.as_ref().unwrap().by_weapon["melee"].kills.median, 5.0);
}

/// Melee Combo@2834845: every melee hit adds to the count; 5 hits a second
/// for 20 s reach 100, and the multiplier climbs 1x per 20 hits.
#[test]
fn combo_counts_melee_hits() {
    let mut res = melee_w(1.0, 5.0).resolved(&[]);
    res.weapon.slot = s(WeaponSlot::Melee);
    res.weapon.magazine = None;
    let r = sim_with(&res, &build(), &dummy(20.0), &[enemy("Dummy", 1.0, 0.0)]);
    let c = r.combo.as_ref().expect("combo report");
    assert!((99.0..=101.0).contains(&c.peak.median), "{:?}", c.peak);
    // Steps of 4 s each from 1x to 5x, then 6x for the last instant.
    assert!(c.multiplier_avg.median > 2.5 && c.multiplier_avg.median < 3.5, "{:?}", c.multiplier_avg);
    assert!(r.rules.used.contains(&"melee.combo"));
}

/// Amalgam Furax Body Count@2831726 on the melee: +45% fire rate for the
/// secondary in the loadout.
#[test]
fn furax_fire_rate_reaches_the_secondary() {
    let gun = W { magazine: 1e6, ..W::auto(1.0) };
    let furax: &[&str] = &["+15s Combo Duration\r\n+45% Fire Rate for Secondary Weapons"];
    let shots = |mods: &[(&str, &[&str])]| {
        let mut res = melee_w(1.0, 1.0).resolved(&[]);
        res.weapon.slot = s(WeaponSlot::Melee);
        res.weapon.magazine = None;
        res.mods = mods
            .iter()
            .map(|(n, l)| ResolvedMod {
                name: n.to_string(),
                rank: None,
                stats: parse_rank(&l.iter().map(|x| x.to_string()).collect::<Vec<_>>()),
            })
            .collect();
        res.mod_count = res.mods.len();
        res.loadout.push(carried("secondary", &gun, WeaponSlot::Secondary, "Side Arm", &[]));
        let b = rotated(r#"[{"weapon": "secondary"}]"#);
        let r = sim_with(&res, &b, &dummy(10.0), &[enemy("Dummy", 1.0, 0.0)]);
        r.weapons.unwrap().by_weapon["secondary"].shots.median
    };
    let (plain, fast) = (shots(&[]), shots(&[("Amalgam Furax Body Count", furax)]));
    assert!(close(fast / plain, 1.45, 0.02), "{plain} -> {fast}");
}

// ------------------------------------------------------------ melee sweep (M10b)

/// A melee test weapon, one swing a second, with its Range and (when
/// given) Follow Through in the wiki's fields.
fn sweeper(damage: f64, follow_through: Option<f64>, range: f64, mods: &[(&str, &[&str])]) -> Resolved {
    let mut res = melee_w(damage, 1.0).resolved(mods);
    res.weapon.slot = s(WeaponSlot::Melee);
    res.weapon.magazine = None;
    res.weapon.reload_time = None;
    res.weapon.ammo_max = None;
    res.weapon.extra.insert("export.range".into(), serde_json::json!(range));
    if let Some(ft) = follow_through {
        res.weapon.extra.insert("wiki.FollowThrough".into(), serde_json::json!(ft));
    }
    res
}

/// Melee@2836826, Follow Through: "Skana ... 0.6 ... three targets ...
/// 1 + 0.6 + 0.36 = 1.96". Three enemies on one spot take 1.96× the damage
/// one does (5 swings, 15 combo points: the multiplier stays 1x).
#[test]
fn follow_through_matches_wiki_skana_example() {
    let res = sweeper(100.0, Some(0.6), 2.5, &[]);
    let foe = [enemy("Tank", 1e9, 0.0)];
    let one = sim_with(&res, &build(), &room(1, 4.5), &foe);
    let three = sim_with(&res, &build(), &room(3, 4.5), &foe);
    let ratio = three.total_damage.median / one.total_damage.median;
    assert!(close(ratio, 1.96, 1e-9), "ratio {ratio}");
    assert_eq!(three.enemies_per_swing.as_ref().unwrap().median, 3.0);
    assert_eq!(one.enemies_per_swing.as_ref().unwrap().median, 1.0);
    for id in ["melee.follow_through", "melee.hitbox", "melee.sweep_arc", "melee.hit_order"] {
        assert!(three.rules.used.contains(&id), "{id}");
    }
}

/// Range mods add flat metres (Melee@2836826), so a longer blade reaches
/// more of a spread-out group; a wider arc reaches more too.
#[test]
fn reach_mods_and_arc_widen_the_sweep() {
    let foe = [enemy("Tank", 1e9, 0.0)];
    let sc = Scenario { spread: 3.0, ..room(12, 10.0) };
    let short = sweeper(100.0, Some(0.8), 1.5, &[]);
    let long = sweeper(100.0, Some(0.8), 1.5, &[("Long Reach", &["+3 Range"])]);
    let a = sim_with(&short, &build(), &sc, &foe);
    let b = sim_with(&long, &build(), &sc, &foe);
    // Means: the median per-run average moves in whole steps with 12 enemies.
    let (ea, eb) = (a.enemies_per_swing.unwrap().mean, b.enemies_per_swing.unwrap().mean);
    assert!(eb > ea, "with +3 m {eb} vs {ea}");
    assert!(b.rules.used.contains(&"melee.range_mods"));
    assert!(!a.rules.used.contains(&"melee.range_mods"));
    // Surrounded: enemies all around the player, so the arc decides.
    let around = Scenario { distance: 0.0, spread: 4.0, ..room(12, 10.0) };
    let arc = |deg: f64| {
        let real = Realism { melee_arc: deg, ..steady(true) };
        simulate_resolved(&long, &build(), &foe, &around, &opts(5, real)).unwrap().enemies_per_swing.unwrap().mean
    };
    let (narrow, wide) = (arc(60.0), arc(360.0));
    assert!(wide > narrow, "360° {wide} vs 60° {narrow}");
}

/// Slams (AoE) and weapons without Follow Through data strike one enemy.
#[test]
fn slams_and_unknown_follow_through_do_not_sweep() {
    let foe = [enemy("Tank", 1e9, 0.0)];
    let mut slam = sweeper(100.0, Some(0.6), 2.5, &[]);
    slam.weapon.attacks[0].shot_type = Some(s(ShotType::AoE));
    let unknown = sweeper(100.0, None, 2.5, &[]);
    for res in [&slam, &unknown] {
        let r = sim_with(res, &build(), &room(3, 4.5), &foe);
        assert!(r.enemies_per_swing.is_none());
        assert!(!r.rules.used.contains(&"melee.follow_through"));
    }
}

/// A melee test weapon with a heavy attack: 5× its light damage, 0.5 s
/// wind-up, of the given weapon type.
fn heavy_weapon(damage: f64, class: &str, follow_through: Option<f64>, mods: &[(&str, &[&str])]) -> Resolved {
    let mut res = sweeper(damage, follow_through, 2.5, mods);
    res.weapon.extra.insert("export.heavyAttackDamage".into(), serde_json::json!(damage * 5.0));
    res.weapon.extra.insert("export.windUp".into(), serde_json::json!(0.5));
    res.weapon.class = Some(s(class.to_string()));
    res
}

fn heavy_at(at: u32) -> Build {
    serde_json::from_str(&format!(r#"{{"weapon": "Test Weapon", "heavy_at": {at}}}"#)).unwrap()
}

/// Melee@2836826, Heavy Attack: damage × Heavy Attack Multiplier × combo
/// multiplier; "Increasing melee attack speed does not reduce the wind-up
/// time; rather, it reduces the interval between Heavy Attacks"; heavy
/// hits add no combo. Heavy every attack from 0 combo: 500 a hit at 1x.
/// Presses every wind-up + one light swing.
#[test]
fn heavy_attacks_wind_up_and_multiply() {
    let foe = [enemy("Tank", 1e9, 0.0)];
    let count = |mods: &[(&str, &[&str])]| {
        let r = sim_with(&heavy_weapon(100.0, "Hammer", None, mods), &heavy_at(0), &room(1, 10.0), &foe);
        let h = r.heavy.clone().expect("heavy report");
        assert!(
            close(r.total_damage.median, h.count.median * 500.0, 1e-9),
            "{} vs {}",
            r.total_damage.median,
            h.count.median
        );
        assert_eq!(h.multiplier_avg.median, 1.0);
        assert!(close(h.damage_share.median, 1.0, 1e-9));
        assert!(r.combo.as_ref().is_none_or(|c| c.peak.median == 0.0), "heavy hits add no combo");
        for id in ["melee.heavy_attack", "melee.heavy_wind_up", "melee.heavy_no_combo", "melee.heavy_recovery"] {
            assert!(r.rules.used.contains(&id), "{id}");
        }
        h.count.median
    };
    // Strikes at 0.5, 2.0, ... 9.5: interval 0.5 + 1 s.
    assert_eq!(count(&[]), 7.0);
    // Attack speed shortens the swing after it, not the wind-up: 0.5 + 0.5.
    assert_eq!(count(&[("Fury", &["+100% Attack Speed"])]), 10.0);
    // Wind Up Speed halves the wind-up: 0.25 + 1 s.
    assert_eq!(count(&[("Amalgam", &["+100% Heavy Attack Wind Up Speed"])]), 8.0);
}

/// Melee Combo@2834845: a heavy attack consumes the combo; Heavy Attack
/// Efficiency keeps that share. Ten enemies on one spot (Follow Through 1):
/// 10 points a swing, heavy at 40 (3x).
#[test]
fn heavy_attacks_spend_combo_and_efficiency_keeps_some() {
    let foe = [enemy("Tank", 1e9, 0.0)];
    let run = |mods: &[(&str, &[&str])]| {
        let res = heavy_weapon(100.0, "Hammer", Some(1.0), mods);
        sim_with(&res, &heavy_at(40), &room(10, 30.0), &foe)
    };
    let plain = run(&[]);
    let kept = run(&[("Reflex Coil", &["+50% Heavy Attack Efficiency"])]);
    let (hp, hk) = (plain.heavy.unwrap(), kept.heavy.unwrap());
    assert_eq!(hp.multiplier_avg.median, 3.0);
    assert_eq!(hk.multiplier_avg.median, 3.0);
    assert!(hk.count.median > hp.count.median, "{} vs {}", hk.count.median, hp.count.median);
    assert!(kept.rules.used.contains(&"melee.heavy_efficiency"));
    // Light swings still count: they hit 10 at a time.
    assert_eq!(plain.enemies_per_swing.unwrap().median, 10.0);
}

/// Melee Combo@2834845, Initial Combo: a minimum combo, spent by heavy
/// attacks and regrown at 40 points a second. +120: the first heavy at 7x,
/// then 1.5 s of regrowth (60 points, 4x) before each of the other six.
#[test]
fn initial_combo_floor_regrows_after_heavy_attacks() {
    let foe = [enemy("Tank", 1e9, 0.0)];
    let res = heavy_weapon(100.0, "Hammer", None, &[("Corrupt", &["+120 Initial Combo"])]);
    let r = sim_with(&res, &heavy_at(0), &room(1, 10.0), &foe);
    let h = r.heavy.unwrap();
    assert_eq!(h.count.median, 7.0);
    assert!(close(h.multiplier_avg.median, 31.0 / 7.0, 1e-9), "{}", h.multiplier_avg.median);
    assert!(close(r.total_damage.median, 500.0 * 31.0, 1e-9), "{}", r.total_damage.median);
    assert!(r.rules.used.contains(&"melee.initial_combo"));
}

/// Melee@2836826: True Steel's crit chance counts twice on heavy attacks
/// (25% × (1 + 2 × 150%) = 100%: every heavy crits for 2×), and a Nikana's
/// heavy attack forces Slash while a Hammer's does not.
#[test]
fn heavy_attacks_double_true_steel_and_force_slash() {
    let foe = [enemy("Tank", 1e9, 0.0)];
    let mut res =
        heavy_weapon(100.0, "Hammer", None, &[("True Steel", &["+150% Critical Chance (x2 for Heavy Attacks)"])]);
    let att = &mut res.weapon.attacks[0];
    att.crit_chance = Some(s(0.25));
    let r = sim_with(&res, &heavy_at(0), &room(1, 10.0), &foe);
    // 1e-3: the 2x crit multiplier's 12-bit rounding (`crit.base_quantization`).
    assert!(close(r.total_damage.median, 7.0 * 1000.0, 1e-3), "{}", r.total_damage.median);
    assert!(r.rules.used.contains(&"melee.heavy_crit_twice"));
    assert_eq!(source(&r, "Slash"), 0.0);
    let nikana = sim_with(&heavy_weapon(100.0, "Nikana", None, &[]), &heavy_at(0), &room(1, 10.0), &foe);
    assert!(source(&nikana, "Slash") > 0.0, "{:?} {:?}", nikana.damage_by_source, nikana.rules.used);
    assert!(nikana.rules.used.contains(&"melee.heavy_forced_slash"));
}

/// Without `heavy_at` nothing changes: light attacks only.
#[test]
fn no_heavy_attacks_unless_asked() {
    let foe = [enemy("Tank", 1e9, 0.0)];
    let r = sim_with(&heavy_weapon(100.0, "Nikana", None, &[]), &build(), &room(1, 10.0), &foe);
    assert!(r.heavy.is_none());
    assert!(!r.rules.used.contains(&"melee.heavy_attack"));
}

/// Killing Blow's "+X% Melee Damage on Heavy Attack" counts for heavy
/// attacks only (`melee.heavy_only_lines`).
#[test]
fn heavy_only_lines_skip_light_attacks() {
    let foe = [enemy("Tank", 1e9, 0.0)];
    let kb: &[(&str, &[&str])] = &[("Killing Blow", &["+100% Melee Damage on Heavy Attack"])];
    let light =
        |m: &[(&str, &[&str])]| sim_with(&heavy_weapon(100.0, "Hammer", None, m), &build(), &room(1, 10.0), &foe);
    assert_eq!(light(kb).total_damage.median, light(&[]).total_damage.median);
    let heavy = sim_with(&heavy_weapon(100.0, "Hammer", None, kb), &heavy_at(0), &room(1, 10.0), &foe);
    assert!(close(heavy.total_damage.median, 7.0 * 1000.0, 1e-9), "{}", heavy.total_damage.median);
    assert!(heavy.rules.used.contains(&"melee.heavy_only_lines"));
}

// ------------------------------------------------------------ M11 marks

/// Terrify: a full temporary armor reduction leaves an armored enemy as
/// soft as an unarmored one while it lasts, and no longer.
#[test]
fn armor_reduction_lasts_only_while_marked() {
    let w = W::auto(100.0);
    let bare = run_r(&w.resolved(&[]), &dummy(10.0), &[enemy("Dummy", 1e12, 0.0)], steady(true));
    let armored = run_r(&w.resolved(&[]), &dummy(10.0), &[enemy("Dummy", 1e12, 500.0)], steady(true));
    let terrify = with_cast(&w, vec![mark(|m| m.armor_reduction = 1.0)]);
    let rep = run_r(&terrify, &dummy(10.0), &[enemy("Dummy", 1e12, 500.0)], steady(true));
    assert!(close(rep.total_damage.median, bare.total_damage.median, 1e-6));
    assert!(rep.rules.used.contains(&"ability.mark_strip_largest"));
    // A mark that runs out after 2 s (and is not recast) helps only then.
    let mut short = with_cast(
        &w,
        vec![mark(|m| {
            m.armor_reduction = 1.0;
            m.seconds = 2.0;
        })],
    );
    short.frame.as_mut().unwrap().casts[0].mode = CastMode::Once;
    let rep = run_r(&short, &dummy(10.0), &[enemy("Dummy", 1e12, 500.0)], steady(true));
    let (lo, hi) = (armored.total_damage.median, bare.total_damage.median);
    let got = rep.total_damage.median;
    assert!(got > lo + 0.1 * (hi - lo) && got < lo + 0.4 * (hi - lo), "{lo} < {got} < {hi}");
}

/// Collective Curse: every weapon hit on one cursed enemy reaches the
/// other at the curse's share, ignoring its armor.
#[test]
fn curse_shares_weapon_damage() {
    let w = W { magazine: 1000.0, ..W::auto(100.0) };
    let cursed = with_cast(&w, vec![mark(|m| m.curse = 0.5)]);
    let rep = run_r(&cursed, &pair_room(), &[enemy("Tank", 1e12, 300.0)], steady(true));
    let direct = source(&rep, "direct");
    let shared = source(&rep, "Test Ability");
    // Half of what the hit took through 300 armor; the other's armor does
    // not reduce it again.
    assert!(close(shared, 0.5 * direct, 1e-9), "shared {shared} vs direct {direct}");
    let unarmored = run_r(&cursed, &pair_room(), &[enemy("Tank", 1e12, 0.0)], steady(true));
    assert!(close(source(&unarmored, "Test Ability"), 0.5 * source(&unarmored, "direct"), 1e-9));
    assert!(rep.rules.used.contains(&"ability.collective_curse"));
}

/// A mark with a target count picks the nearest enemies only; one aimed
/// at a cone leaves out enemies off to the side.
#[test]
fn marks_pick_targets_nearest_first_and_inside_the_cone() {
    let w = W { magazine: 1000.0, ..W::auto(100.0) };
    // Curse one enemy only: there is no one to share with.
    let one = with_cast(
        &w,
        vec![mark(|m| {
            m.curse = 0.5;
            m.targets = 1;
        })],
    );
    let rep = run_r(&one, &pair_room(), &[enemy("Tank", 1e12, 0.0)], steady(true));
    assert_eq!(source(&rep, "Test Ability"), 0.0);
    // Two enemies 1 m apart at 25 m sit 2.3 degrees apart: a 1 degree cone
    // holds only the nearer one; a 10 degree cone holds both.
    let room = Scenario { spread: 1.0, ..pair_room() };
    let narrow = with_cast(
        &w,
        vec![mark(|m| {
            m.curse = 0.5;
            m.cone = 1.0;
        })],
    );
    let wide = with_cast(
        &w,
        vec![mark(|m| {
            m.curse = 0.5;
            m.cone = 10.0;
        })],
    );
    let n = run_r(&narrow, &room, &[enemy("Tank", 1e12, 0.0)], steady(true));
    let v = run_r(&wide, &room, &[enemy("Tank", 1e12, 0.0)], steady(true));
    assert!(source(&v, "Test Ability") > 0.0);
    assert!(source(&n, "Test Ability") < source(&v, "Test Ability"));
}

/// Magnetize: one 100-damage bullet stores 25; the field then deals the
/// stored 25 per second in half-second ticks to the enemy it holds.
#[test]
fn field_stores_bullet_damage_and_deals_it_per_second() {
    let w = one_shot("Impact", 1.0, 1.0);
    let field = Field { radius: 4.0, absorb: 0.25, damage_type: Magnetic, edge: 0.5, explosion: None };
    let r = with_cast(
        &w,
        vec![mark(|m| {
            m.targets = 1;
            m.field = Some(Box::new(field));
        })],
    );
    let rep = run_r(&r, &dummy(10.0), &[enemy("Dummy", 1e12, 0.0)], steady(true));
    let ticks = source(&rep, "Test Ability") / 12.5;
    assert!((19.0..=20.0).contains(&ticks), "{ticks} ticks of 12.5");
    assert!(rep.rules.used.contains(&"ability.magnetize_field"));
}

/// If the held enemy dies, the field explodes when it ends.
#[test]
fn field_explodes_when_its_enemy_died() {
    let w = one_shot("Impact", 1.0, 1.0);
    let x = Explosion { damage_type: Blast, damage: 300.0, radius: 15.0, falloff: 0.5, status_chance: 0.0 };
    let field = Field { radius: 4.0, absorb: 0.25, damage_type: Magnetic, edge: 0.5, explosion: Some(x) };
    let r = with_cast(
        &w,
        vec![mark(|m| {
            m.targets = 1;
            m.seconds = 3.0;
            m.field = Some(Box::new(field));
        })],
    );
    // The second enemy stands 8 m away: outside the field, inside the blast.
    let sc = Scenario { duration: 5.0, spread: 8.0, ..pair_room() };
    let rep = run_r(&r, &sc, &[enemy("Tank", 50.0, 0.0)], steady(true));
    assert_eq!(events(&rep, "Test Ability explodes"), 1.0);
    // 300 Blast, half at the edge: enough to kill the 50-health Tank.
    assert_eq!(source(&rep, "Test Ability"), 50.0, "{:?}", rep.damage_by_source);
}

/// Celestial Twin: a summon at 1x repeats only the share of hits a summon
/// spends attacking (70%); with keep_chances its crits stay whole.
#[test]
fn summon_clones_attack_part_of_the_time() {
    let w = W { magazine: 1000.0, cc: 0.5, ..W::auto(100.0) };
    let units = [enemy("Dummy", 1e12, 0.0)];
    let plain = run_r(&w.resolved(&[]), &dummy(30.0), &units, steady(true));
    let twin = EnemyEffect::Clones {
        count: 1,
        share: 1.0,
        melee_count: None,
        melee_share: None,
        seconds: 1e6,
        keep_chances: true,
        summon: true,
    };
    let rep = run_r(&with_cast(&w, vec![twin]), &dummy(30.0), &units, steady(true));
    let ratio = source(&rep, "Test Ability") / plain.total_damage.median;
    assert!((0.65..0.75).contains(&ratio), "twin did {ratio} of the player's damage");
    assert!(rep.rules.used.contains(&"companion.attack_rate"));
}

/// Redline's buffs: gun fire rate speeds up a gun, melee attack speed does not.
#[test]
fn gun_fire_rate_and_attack_speed_buffs_pick_their_weapons() {
    let w = W { magazine: 1e6, ..W::auto(100.0) };
    let units = [enemy("Dummy", 1e12, 0.0)];
    let plain = run_r(&w.resolved(&[]), &dummy(10.0), &units, steady(true));
    let with_buff = |kind: BuffKind| {
        let mut r = with_cast(&w, vec![]);
        let o = &mut r.frame.as_mut().unwrap().outcomes[0];
        o.effects.push(TimedBuff { buff: Buff { label: "Test Ability".into(), kind, value: 1.0 }, duration: 1e6 });
        run_r(&r, &dummy(10.0), &units, steady(true)).total_damage.median
    };
    assert!(close(with_buff(BuffKind::GunFireRate), 2.0 * plain.total_damage.median, 0.02));
    assert!(close(with_buff(BuffKind::AttackSpeed), plain.total_damage.median, 1e-9));
}

/// mods.heavy_triggers: "On Heavy Attack Hit" and "On Heavy Attack Kill"
/// (Dispatch Overdrive, Exodia Brave) fire only on heavy attacks.
#[test]
fn heavy_attack_triggers_fire_on_heavies_only() {
    let mods: &[(&str, &[&str])] = &[
        ("Heavy Hit Mod", &["On Heavy Attack Hit:\r\n+30% Damage for 10s."]),
        ("Heavy Kill Mod", &["On Heavy Attack Kill:\r\n+30% Attack Speed for 10s."]),
    ];
    let foe = [enemy("Tank", 400.0, 0.0)];
    let heavy = sim_with(&heavy_weapon(100.0, "Hammer", None, mods), &heavy_at(0), &room(3, 10.0), &foe);
    assert!(heavy.buff_uptime["Heavy Hit Mod"].median > 0.0);
    assert!(heavy.buff_uptime["Heavy Kill Mod"].median > 0.0);
    assert!(heavy.rules.used.contains(&"mods.heavy_triggers"));
    let light = sim_with(&heavy_weapon(100.0, "Hammer", None, mods), &build(), &room(3, 10.0), &foe);
    assert_eq!(light.buff_uptime["Heavy Hit Mod"].median, 0.0);
    assert_eq!(light.buff_uptime["Heavy Kill Mod"].median, 0.0);
}

// ------------------------------------------------------------ M14: Gloom and Pillage

fn ab(r: &SimReport, k: &str) -> f64 {
    r.frame.as_ref().and_then(|f| f.abilities.get(k)).map(|s| s.median).unwrap_or(0.0)
}

/// ability.lifesteal (Gloom): weapon damage heals the player, who lasts
/// longer under the same fire.
#[test]
fn lifesteal_heals_from_weapon_damage() {
    let plain = under_fire(vec![], vec![], &[(Impact, 120.0)]);
    let steal = Defense { lifesteal: 1.0, seconds: Some(1000.0), ..Default::default() };
    let r = under_fire(vec![steal], vec![], &[(Impact, 120.0)]);
    assert!(r.rules.used.contains(&"ability.lifesteal"));
    assert!(ab(&r, "lifesteal_healed") > 0.0);
    let hits = |x: &SimReport| x.survival.as_ref().unwrap().hits_taken.median;
    assert!(hits(&r) > hits(&plain), "{} vs {}", hits(&r), hits(&plain));
}

/// ability.aura (Gloom): an aura slows enemies inside it while the channel
/// is on and drains energy per enemy inside.
#[test]
fn auras_slow_and_drain_per_enemy() {
    let w = W::auto(100.0);
    let aura = mark(|m| {
        m.aura = true;
        m.slow = 0.5;
        m.drain_per_enemy = 1.0;
        m.drain_cap = 10;
    });
    let mut r = with_casts(&w, vec![aura], vec![]);
    let f = r.frame.as_mut().unwrap();
    f.outcomes[0].drain = Some(0.0);
    f.casts[0].mode = CastMode::Channel;
    f.stats.energy_regen = 5.0;
    let sc = Scenario { duration: 30.0, ..Scenario::single("Tank", 1.0) };
    let run = run_r(&r, &sc, &[attacker(&[(Impact, 1.0)])], steady(true));
    let plain = under_fire(vec![], vec![], &[(Impact, 1.0)]);
    let (a, b) = (plain.survival.unwrap().enemy_attacks.median, run.survival.as_ref().unwrap().enemy_attacks.median);
    assert!((a / b - 2.0).abs() < 0.15, "{a} vs {b}");
    assert!(run.rules.used.contains(&"ability.aura"));
    // One enemy inside: 1 energy a second for the 30 s.
    let spent = run.frame.as_ref().unwrap().energy_spent.median;
    assert!((25.0..=31.0).contains(&spent), "{spent}");
}

/// ability.pillage: each cast takes a quarter of the enemy's armor until it
/// is gone, and the player gets it back as shields and overshields.
#[test]
fn pillage_takes_armor_and_returns_shields() {
    let w = W::auto(100.0);
    let pillage = mark(|m| {
        m.seconds = 2.0;
        m.pillage = 0.25;
    });
    let r = with_casts(&w, vec![pillage], vec![]);
    let mut foe = attacker(&[(Impact, 1.0)]);
    foe.enemy.armor = Some(s(100.0));
    let sc = Scenario { duration: 30.0, ..Scenario::single("Tank", 1.0) };
    let run = run_r(&r, &sc, &[foe], steady(true));
    assert!(run.rules.used.contains(&"ability.pillage"));
    assert!(run.rules.used.contains(&"ability.pillage_stack"));
    // 100 base armor is raised to the 200 floor (`enemy.armor_cap`); four
    // casts take all of it, later ones nothing.
    assert!(close(ab(&run, "pillage_taken"), 200.0, 1e-6), "{}", ab(&run, "pillage_taken"));
    assert!(ab(&run, "pillage_shields") > 0.0);
}

/// orb.drops, orb.values, realism.orb_pickup: Eximus kills drop an energy
/// orb and two health orbs; Equilibrium turns each into the other pool and
/// Health Conversion stacks armor. No orbs in a Simulacrum scenario.
#[test]
fn eximus_kills_drop_orbs_the_mods_convert() {
    let w = W::auto(100.0);
    let mut r = with_casts(&w, vec![], vec![]);
    let f = r.frame.as_mut().unwrap();
    f.stats.orbs = wf_engine::frame::OrbMods {
        equilibrium: 1.1,
        energize: None,
        health_conversion: Some(wf_engine::frame::HealthConversion { armor: 450.0, stacks: 3, seconds: 3.0 }),
    };
    let mut foe = attacker(&[(Impact, 1.0)]);
    foe.enemy.health = s(50.0);
    let sc = |eximus: bool, orbs: bool| Scenario {
        enemies: vec![Spawn { unit: "Tank".into(), count: 4, eximus }],
        duration: 30.0,
        orbs,
        ..Scenario::single("Tank", 1.0)
    };
    let realism = Realism { orb_pickup: 1.0, orb_delay: 0.5, ..steady(true) };
    let rep = run_r(&r, &sc(true, true), std::slice::from_ref(&foe), realism.clone());
    assert_eq!(rep.kills.median, 4.0);
    // The fight ends with the last kill, before its orbs are reached.
    assert_eq!((ab(&rep, "energy_orbs"), ab(&rep, "health_orbs")), (3.0, 6.0));
    assert_eq!(ab(&rep, "health_conversion_stacks"), 6.0);
    assert!(rep.rules.used.contains(&"orb.drops") && rep.rules.used.contains(&"orb.values"));
    assert!(rep.rules.used.contains(&"realism.orb_pickup"));
    // Regular units: an energy orb now and then, never a health orb.
    let plain = run_r(&r, &sc(false, true), std::slice::from_ref(&foe), realism.clone());
    assert_eq!(ab(&plain, "health_orbs"), 0.0);
    assert!(ab(&plain, "energy_orbs") <= 2.0);
    // The Simulacrum has none.
    let sim = run_r(&r, &sc(true, false), std::slice::from_ref(&foe), realism);
    assert_eq!((ab(&sim, "energy_orbs"), ab(&sim, "health_orbs")), (0.0, 0.0));
    assert!(!sim.rules.used.contains(&"orb.drops"));
}

/// status.cold_slow: a weapon that procs Cold on every hit slows the
/// enemy's fire (50% and more), so it attacks less often.
#[test]
fn cold_procs_slow_enemy_fire() {
    let plain = under_fire(vec![], vec![], &[(Impact, 1.0)]);
    let cold = W { damage: vec![(Cold, 1.0)], sc: 1.0, ..W::auto(1.0) };
    let r = with_casts(&cold, vec![], vec![]);
    let sc = Scenario { duration: 30.0, ..Scenario::single("Tank", 1.0) };
    let chilled = run_r(&r, &sc, &[attacker(&[(Impact, 1.0)])], steady(true));
    let (a, b) =
        (plain.survival.unwrap().enemy_attacks.median, chilled.survival.as_ref().unwrap().enemy_attacks.median);
    assert!(b < a * 0.6, "{b} vs {a}");
    assert!(chilled.rules.used.contains(&"status.cold_slow"));
}
