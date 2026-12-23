//! Companions in a fight: the way to a target, enemies shooting them, going
//! down and reviving, Mischief's decoy, Assault Mode, strikes, specters
//! and holds. Synthetic weapons and enemies, steady realism.

use std::collections::BTreeMap;
use wf_core::DamageType::{self, *};
use wf_core::*;
use wf_engine::build::{Buff, BuffKind};
use wf_engine::frame::Defense;
use wf_engine::{
    Build, CastMode, CastOutcome, CastPlan, FrameStats, Resolved, ResolvedCompanion, ResolvedFrame, Target,
};
use wf_sim::*;

fn s<T>(v: T) -> Sourced<T> {
    Sourced::new(v, SourceKind::Manual)
}

/// A weapon of `damage` Impact at `fire_rate`; `magazine` None for claws.
fn weapon(name: &str, damage: f64, fire_rate: f64, magazine: Option<f64>, slot: WeaponSlot) -> Weapon {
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
        fire_rate: Some(s(fire_rate)),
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
        id: ItemId::new(format!("/Test/{name}")),
        name: name.into(),
        slot: s(slot),
        mods_as: None,
        class: None,
        trigger: Some(s(TriggerType::Auto)),
        trigger_modes: vec![],
        magazine: magazine.map(s),
        reload_time: Some(s(1.0)),
        reload_style: s(ReloadStyle::Normal),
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

/// A player who never fires (0 damage).
fn player() -> Resolved {
    Resolved {
        weapon: weapon("Test Weapon", 0.0, 1.0, Some(1e6), WeaponSlot::Primary),
        attack_index: 0,
        mods: vec![],
        mod_count: 0,
        arcane_on: vec![],
        frame: None,
        frame_rules: vec![],
        notes: vec![],
        companion: None,
        loadout: vec![],
    }
}

/// A Warframe (100 health, shields, armor) whose one cast gives `defense`.
fn with_frame(mut r: Resolved, defense: Vec<Defense>) -> Resolved {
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
        enemy: vec![],
        defense,
        grows: vec![],
        weapon_attack: None,
        rules: vec![],
        notes: vec![],
    };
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

/// A player that cannot be killed: a huge Overguard for the whole fight.
fn unkillable() -> Resolved {
    with_frame(player(), vec![Defense { overguard: 1e12, seconds: Some(1e6), ..Default::default() }])
}

/// A companion of `kind` with `health`/`shield` (armor 0) and `w`, and
/// companion mods (name, text).
fn with_pet(mut r: Resolved, kind: CompanionKind, w: Weapon, health: f64, mods: &[(&str, &str)]) -> Resolved {
    let name = w.name.clone();
    r.companion = Some(ResolvedCompanion {
        companion: Companion {
            id: ItemId::new("/Test/Pet"),
            name: "Test Pet".into(),
            kind,
            health: Some(Sourced::new(health, SourceKind::PublicExport)),
            shield: Some(Sourced::new(0.0, SourceKind::PublicExport)),
            armor: Some(Sourced::new(0.0, SourceKind::PublicExport)),
            energy: None,
            polarities: vec![],
            compat_tags: vec![],
            claws: None,
            extra: BTreeMap::new(),
        },
        weapon: w,
        attack_index: 0,
        mods: vec![],
        precepts: mods.iter().map(|(n, t)| (n.to_string(), vec![t.to_string()])).collect(),
        build: serde_json::from_str(&format!(r#"{{"weapon": "{name}"}}"#)).unwrap(),
    });
    r
}

fn claws() -> Weapon {
    weapon("Test Claws", 100.0, 1.0, None, WeaponSlot::Companion)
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

/// A tank that cannot die and shoots `damage` Impact once a second.
fn attacker(damage: f64) -> Foe {
    let mut f = enemy("Tank", 1e12);
    f.enemy.attacks = vec![EnemyAttack {
        name: "Shot Damage".into(),
        damage: [(Impact, damage)].into_iter().collect(),
        status_chance: None,
        burst_count: None,
        multishot: None,
    }];
    f
}

fn steady() -> Realism {
    Realism {
        accuracy: 1.0,
        headshot_rate: 0.0,
        retarget_delay: 0.0,
        downtime: 0.0,
        max_semi_rate: 100.0,
        manual_reload: false,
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

fn build(assume: &[(&str, &str)]) -> Build {
    let mut b: Build = serde_json::from_str(r#"{"weapon": "Test Weapon"}"#).unwrap();
    for (k, v) in assume {
        b.assume.insert(k.to_string(), v.to_string());
    }
    b
}

fn sim(r: &Resolved, b: &Build, sc: &Scenario, units: &[Foe], runs: u32) -> SimReport {
    simulate_resolved(r, b, units, sc, &SimOptions { runs, seed: 7, trace_seconds: 0.0, realism: steady() }).unwrap()
}

fn pet(r: &SimReport) -> &wf_sim::report::CompanionReport {
    r.companion.as_ref().expect("a companion report")
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1e-9)
}

/// companion.retarget: a beast takes 0.5 s to pick the dummy 15 m away and
/// runs to 2.5 m at 10 m/s, so its first bite lands at 1.75 s; then one
/// every 1/0.7 s (companion.attack_rate): 6 in 10 s.
#[test]
fn a_beast_runs_to_its_target_before_it_attacks() {
    let r = with_pet(player(), CompanionKind::Kavat, claws(), 300.0, &[]);
    let sc = Scenario::dummy("Dummy", 1.0, 10.0);
    let rep = sim(&r, &build(&[]), &sc, &[enemy("Dummy", 1e12)], 1);
    let c = pet(&rep);
    assert_eq!((c.attacks.median, c.retargets.median), (6.0, 1.0));
    assert!(close(c.attacks_per_10s.median, 6.0, 1e-9));
    assert!(close(c.damage.median, 600.0, 1e-9), "{}", c.damage.median);
    assert!(rep.rules.assumed.iter().any(|a| a.id == "companion.retarget"));
    // "instant": attacks from 0 s, 7 in 10 s.
    let rep = sim(&r, &build(&[("companion.retarget", "instant")]), &sc, &[enemy("Dummy", 1e12)], 1);
    assert_eq!(pet(&rep).attacks.median, 7.0);
}

/// companion.aggro + companion.immortal: enemies shoot the companion a
/// fifth of the time; 150 a hit drops a 100-health pet at once; it is out
/// for 60 s, attacks nothing meanwhile, and revives.
#[test]
fn enemies_shoot_the_companion_and_it_goes_down_and_revives() {
    let r = with_pet(unkillable(), CompanionKind::Kavat, claws(), 100.0, &[]);
    let sc = Scenario { duration: 120.0, ..Scenario::single("Tank", 1.0) };
    let rep = sim(&r, &build(&[]), &sc, &[attacker(150.0)], 20);
    let c = pet(&rep);
    assert!(c.hits_taken.median >= 1.0, "{:?}", c.hits_taken);
    assert!(c.downs.median >= 1.0);
    assert!(c.time_downed.median >= 50.0, "{:?}", c.time_downed);
    assert!(rep.rules.used.contains(&"companion.immortal"));
    assert!(rep.rules.assumed.iter().any(|a| a.id == "companion.aggro"));
    let safe = sim(&r, &build(&[("companion.aggro", "never")]), &sc, &[attacker(150.0)], 20);
    let s = pet(&safe);
    assert_eq!((s.hits_taken.median, s.downs.median), (0.0, 0.0));
    assert!(s.attacks.median > c.attacks.median + 20.0, "{} vs {}", s.attacks.median, c.attacks.median);
}

/// companion.recovery_mods: Primed Regen's 35 s off the 60.
#[test]
fn primed_regen_shortens_the_time_down() {
    let regen = [("Primed Regen", "Sentinel recovery time reduced by 35s. Revives with 10s of invulnerability.")];
    let sc = Scenario { duration: 120.0, ..Scenario::single("Tank", 1.0) };
    let plain = sim(
        &with_pet(unkillable(), CompanionKind::Kavat, claws(), 100.0, &[]),
        &build(&[]),
        &sc,
        &[attacker(150.0)],
        20,
    );
    let fast = sim(
        &with_pet(unkillable(), CompanionKind::Kavat, claws(), 100.0, &regen),
        &build(&[]),
        &sc,
        &[attacker(150.0)],
        20,
    );
    let (p, f) = (pet(&plain), pet(&fast));
    assert!(f.downed_share.median < p.downed_share.median, "{} vs {}", f.downed_share.median, p.downed_share.median);
    assert!(fast.rules.used.contains(&"companion.recovery_mods"));
}

/// precept.mischief + companion.decoy_aggro: the decoy takes hits and the
/// Smeeta is not hit while it is out.
#[test]
fn mischief_decoy_draws_fire() {
    let mischief = [(
        "Mischief",
        "Smeeta Kavat becomes invisible for 9s every 7s while a decoy kavat draws fire. Decoy has a 15% chance to \
         evade damage and blinds nearby enemies on death.",
    )];
    let r = with_pet(unkillable(), CompanionKind::Kavat, claws(), 1e9, &mischief);
    let sc = Scenario { duration: 60.0, ..Scenario::single("Tank", 1.0) };
    let rep = sim(&r, &build(&[]), &sc, &[attacker(1.0)], 20);
    let c = pet(&rep);
    assert!(c.decoy_hits.median >= 5.0, "{:?}", c.decoy_hits);
    // The decoy is out 9 s of every 16: the Smeeta takes fewer hits than 20% of 60.
    assert!(c.hits_taken.median < 12.0 * 0.8, "{:?}", c.hits_taken);
    assert!(c.precepts["Mischief"].median >= 3.0);
    assert!(rep.rules.used.contains(&"precept.mischief"));
}

/// companion.weapon_precept: a sentinel's gun fires only with Assault Mode,
/// and only at enemies within its 30 m.
#[test]
fn a_sentinel_needs_assault_mode_and_range() {
    let gun = weapon("Test Sentinel Gun", 10.0, 2.0, Some(100.0), WeaponSlot::Companion);
    let assault = [("Assault Mode", "Sentinel will attack the first visible enemy within 30m.")];
    let sc = Scenario::dummy("Dummy", 1.0, 10.0);
    let units = [enemy("Dummy", 1e12)];
    let none = sim(&with_pet(player(), CompanionKind::Sentinel, gun.clone(), 500.0, &[]), &build(&[]), &sc, &units, 1);
    assert_eq!(pet(&none).attacks.median, 0.0);
    assert!(none.notes.iter().any(|n| n.contains("no Assault Mode")), "{:?}", none.notes);
    let on =
        sim(&with_pet(player(), CompanionKind::Sentinel, gun.clone(), 500.0, &assault), &build(&[]), &sc, &units, 1);
    assert!(pet(&on).attacks.median > 5.0);
    let far = Scenario { distance: 40.0, ..sc };
    let out = sim(&with_pet(player(), CompanionKind::Sentinel, gun, 500.0, &assault), &build(&[]), &far, &units, 1);
    assert_eq!(pet(&out).attacks.median, 0.0);
}

/// precept.viral_quills: 6 quills of 60 Viral every 4 s (0, 4, 8 s in 10).
#[test]
fn viral_quills_fire_six_every_four_seconds() {
    let quills = [(
        "Viral Quills",
        "Launches 6 quills at enemies within 20m, each dealing 60 <DT_VIRAL_COLOR>Viral Damage with 40% Status \
         Chance. If the target is affected by a Viral Status, a Spore is added. 4s cooldown.",
    )];
    let r = with_pet(player(), CompanionKind::Vulpaphyla, claws(), 500.0, &quills);
    let rep = sim(&r, &build(&[]), &Scenario::dummy("Dummy", 1.0, 10.0), &[enemy("Dummy", 1e12)], 50);
    let c = pet(&rep);
    assert_eq!(c.precepts["Viral Quills"].median, 3.0);
    // 18 quills of 60 at 24% x2.2 crits (mean x1.288) on a neutral enemy;
    // their own Viral procs (2.2%) and the claws' hits raise later ones a little.
    let mean = 18.0 * 60.0 * (1.0 + 0.24 * 1.2);
    let got = c.precept_damage.mean;
    assert!(got >= mean * 0.95 && got <= mean * 1.25, "{got} vs {mean}");
    assert!(rep.rules.used.contains(&"precept.viral_quills"));
}

/// precept.diversified_denial: 3 specters at 85% replace the hound's
/// attacks: the first bite (before they come) is 100, the next six 255.
#[test]
fn specters_attack_in_the_hounds_place() {
    let denial = [(
        "Diversified Denial",
        "Fabricate 3 Specters that fight for 30s. Each deals 85% of the Hound's damage and cannot use Abilities.",
    )];
    let r = with_pet(player(), CompanionKind::Hound, claws(), 500.0, &denial);
    let b = build(&[("companion.retarget", "instant")]);
    let rep = sim(&r, &b, &Scenario::dummy("Dummy", 1.0, 10.0), &[enemy("Dummy", 1e12)], 1);
    assert!(close(pet(&rep).damage.median, 100.0 + 6.0 * 255.0, 1e-9), "{}", pet(&rep).damage.median);
}

/// precept.repo_audit + precept.unstated: disarmed enemies stop attacking.
#[test]
fn repo_audit_disarms_the_shooters() {
    let repo = [("Repo Audit", "Emits a magnetic pulse that disarms enemies within 30m.")];
    let r = with_pet(with_frame(player(), vec![]), CompanionKind::Hound, claws(), 1e9, &repo);
    let sc = Scenario { duration: 20.0, ..Scenario::single("Tank", 1.0) };
    let rep = sim(&r, &build(&[("companion.aggro", "never")]), &sc, &[attacker(1.0)], 1);
    let sv = rep.survival.as_ref().unwrap();
    assert!(sv.hits_taken.median <= 1.0, "{:?}", sv.hits_taken);
    assert!(pet(&rep).attacks_stopped.median >= 15.0, "{:?}", pet(&rep).attacks_stopped);
}

/// precept.charm: the critical chance outcome sets crit chance to at least
/// 200% (CritChanceFloor), whatever it was.
#[test]
fn charm_floor_sets_crit_chance_to_two_hundred_percent() {
    let w = weapon("Test Weapon", 100.0, 1.0, Some(10.0), WeaponSlot::Primary);
    let mut b = build(&[]);
    b.buffs.push(Buff { label: "Charm".into(), kind: BuffKind::CritChanceFloor, value: 2.0 });
    let r = wf_engine::calculate(&w, &w.attacks[0], &[], &b, &Target::default());
    assert!(close(r.modded.crit_chance, 2.0, 1e-9), "{}", r.modded.crit_chance);
}

/// companion.body + companion.link_mods: Link Vitality adds 125% of the
/// Warframe's 100 health; enemies need two 150 hits now, not one.
#[test]
fn link_vitality_counts_the_warframes_health() {
    let link = [("Link Vitality", "Increase Health by +125% of Warframe's Max Health")];
    let sc = Scenario { duration: 120.0, ..Scenario::single("Tank", 1.0) };
    let rep = sim(
        &with_pet(unkillable(), CompanionKind::Kavat, claws(), 100.0, &link),
        &build(&[]),
        &sc,
        &[attacker(150.0)],
        20,
    );
    let c = pet(&rep);
    assert!(c.hits_taken.median >= 2.0 * c.downs.median, "{:?} {:?}", c.hits_taken, c.downs);
    assert!(rep.rules.used.contains(&"companion.link_mods"));
    let _ = DamageType::Impact;
}
