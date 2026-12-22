//! Every worked example from the wiki's damage pages that the hit
//! calculator covers. Each test names its page; the revision is pinned in
//! `rules.rs`.
//!
//! Where an older example leaves out a precise rule the wiki states
//! elsewhere (base crit multiplier rounding, 1/32 rounding, the +1 DoT
//! start), the test checks our precise value exactly and the example's
//! number within a stated tolerance, and says why they differ.

use std::collections::BTreeMap;
use wf_core::modtext::parse_rank;
use wf_core::DamageType::{self, *};
use wf_core::*;
use wf_engine::calc::{calculate, dot_tick, tick_count, HitReport, ResolvedMod};
use wf_engine::{Buff, BuffKind, Build, Location, Part, Statuses, Target};

// ------------------------------------------------------------ helpers

fn s<T>(v: T) -> Sourced<T> {
    Sourced::new(v, SourceKind::Manual)
}

struct W {
    damage: Vec<(DamageType, f64)>,
    cc: f64,
    cm: f64,
    sc: f64,
    ms: f64,
    shot: Option<ShotType>,
    co: Option<CoBonus>,
    slot: WeaponSlot,
}

impl W {
    fn new(damage: &[(DamageType, f64)]) -> Self {
        W {
            damage: damage.to_vec(),
            cc: 0.0,
            cm: 2.0,
            sc: 0.0,
            ms: 1.0,
            shot: None,
            co: None,
            slot: WeaponSlot::Primary,
        }
    }
    fn crit(mut self, cc: f64, cm: f64) -> Self {
        self.cc = cc;
        self.cm = cm;
        self
    }
    fn status(mut self, sc: f64) -> Self {
        self.sc = sc;
        self
    }
    fn multishot(mut self, ms: f64) -> Self {
        self.ms = ms;
        self
    }

    fn build(&self) -> Weapon {
        let attack = Attack {
            name: "Normal Attack".into(),
            index: 0,
            form: AttackForm::Normal,
            parent: None,
            trigger: None,
            shot_type: self.shot.clone().map(s),
            damage: s(self.damage.iter().cloned().collect::<BTreeMap<_, _>>()),
            crit_chance: Some(s(self.cc)),
            crit_multiplier: Some(s(self.cm)),
            status_chance: Some(s(self.sc)),
            fire_rate: Some(s(1.0)),
            multishot: Some(s(self.ms)),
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
            co: self.co.clone().map(s),
            extra: BTreeMap::new(),
        };
        Weapon {
            id: ItemId::new("/Test/Weapon"),
            name: "Test Weapon".into(),
            slot: s(self.slot.clone()),
            mods_as: None,
            class: None,
            trigger: None,
            trigger_modes: vec![],
            magazine: None,
            reload_time: None,
            reload_style: s(ReloadStyle::Normal),
            ammo_max: None,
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
}

/// A mod given by its text, as a Riven would be.
fn m(name: &str, lines: &[&str]) -> ResolvedMod {
    ResolvedMod {
        name: name.into(),
        rank: None,
        stats: parse_rank(&lines.iter().map(|l| l.to_string()).collect::<Vec<_>>()),
    }
}

fn run(w: &W, mods: &[ResolvedMod], build: &Build, target: &Target) -> HitReport {
    let weapon = w.build();
    calculate(&weapon, &weapon.attacks[0], mods, build, target)
}

fn faction(f: &str) -> Target {
    Target { faction: Some(f.into()), ..Default::default() }
}

fn buff(label: &str, kind: BuffKind, value: f64) -> Buff {
    Buff { label: label.into(), kind, value }
}

#[track_caller]
fn exact(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "expected {expected}, got {actual}");
}

#[track_caller]
fn within(actual: f64, expected: f64, rel: f64) {
    let d = (actual - expected).abs() / expected.abs();
    assert!(d <= rel, "expected {expected} within {:.3}%, got {actual} ({:.3}% off)", rel * 100.0, d * 100.0);
}

fn dmg(r: &HitReport, dt: DamageType) -> f64 {
    r.modded.quantized.get(&dt).copied().unwrap_or(0.0)
}

// ------------------------------------------------------------ Damage/Calculation: quantization

/// Damage/Calculation#Quantization: 30/30/40 of 100 deals 103.125, shows 103.
#[test]
fn quantization_example() {
    let w = W::new(&[(Impact, 30.0), (Puncture, 30.0), (Slash, 40.0)]).crit(0.0, 1.5);
    let r = run(&w, &[], &Build::default(), &Target::default());
    exact(dmg(&r, Impact), 31.25);
    exact(dmg(&r, Puncture), 31.25);
    exact(dmg(&r, Slash), 40.625);
    exact(r.expected.per_pellet.health, 103.125);
    assert_eq!(r.tiers[0].health_popup, 103.0);

    // Against Infested, Slash ×1.5: 123.4375, shows 123.
    let r = run(&w, &[], &Build::default(), &faction("Infested"));
    exact(r.expected.per_pellet.health, 123.4375);
    assert_eq!(r.tiers[0].health_popup, 123.0);
}

/// Same example as crits ×1.5: 154.6875 (155) and 185.15625 (185). The
/// example uses ×1.5 exactly; the base multiplier rounds to 1.500366, so
/// raw values differ by 0.02% and the pop-ups match.
#[test]
fn quantization_example_crits() {
    let w = W::new(&[(Impact, 30.0), (Puncture, 30.0), (Slash, 40.0)]).crit(1.0, 1.5);
    let r = run(&w, &[], &Build::default(), &Target::default());
    assert_eq!(r.tiers.len(), 1);
    assert_eq!(r.tiers[0].tier, 1);
    within(r.tiers[0].damage.health, 154.6875, 0.0003);
    assert_eq!(r.tiers[0].health_popup, 155.0);
    let r = run(&w, &[], &Build::default(), &faction("Infested"));
    within(r.tiers[0].damage.health, 185.15625, 0.0003);
    assert_eq!(r.tiers[0].health_popup, 185.0);
}

/// Damage/Calculation: Maim (+120% Slash) on 40 Slash gives 87.5.
#[test]
fn physical_mod_quantizes() {
    let w = W::new(&[(Impact, 30.0), (Puncture, 30.0), (Slash, 40.0)]);
    let r = run(&w, &[m("Maim", &["+120% Slash"])], &Build::default(), &Target::default());
    exact(dmg(&r, Slash), 87.5);
}

fn nagantaka() -> (W, Vec<ResolvedMod>) {
    let w = W::new(&[(Impact, 1.73), (Puncture, 15.57), (Slash, 155.7)]);
    let mods = vec![
        m("Cryo Rounds", &["+90% Cold"]),
        m("Malignant Force", &["+60% Toxin", "+60% Status Chance"]),
        m("Hellfire", &["+90% Heat"]),
        m("Piercing Caliber", &["+120% Puncture"]),
        m("Gas Valence Formation", &["+200% Gas"]),
    ];
    (w, mods)
}

/// Damage/Calculation: the Nagantaka Prime table. Scale 173/32 = 5.40625.
#[test]
fn nagantaka_prime_quantized_build() {
    let (w, mods) = nagantaka();
    let r = run(&w, &mods, &Build::default(), &Target::default());
    exact(dmg(&r, Impact), 0.0);
    exact(dmg(&r, Puncture), 32.4375);
    exact(dmg(&r, Slash), 156.78125);
    exact(dmg(&r, Viral), 259.5);
    exact(dmg(&r, Heat), 156.78125);
    exact(dmg(&r, Gas), 346.0);
    exact(r.expected.per_pellet.health, 951.5);
    assert_eq!(r.tiers[0].health_popup, 952.0);
    assert!(r.modded.elements_formed.contains(&"Viral = Cold + Toxin".to_string()));

    let r = run(&w, &mods, &Build::default(), &faction("Infested"));
    exact(r.expected.per_pellet.health, 1108.28125);
    assert_eq!(r.tiers[0].health_popup, 1108.0);
}

/// Nagantaka Prime crits at ×2.3: 2188.45 and 2549.046875 vs Infested. The
/// example uses ×2.3; the base multiplier rounds to 2.297436, 0.11% lower.
#[test]
fn nagantaka_prime_crit() {
    let (w, mods) = nagantaka();
    let w = w.crit(1.0, 2.3);
    let r = run(&w, &mods, &Build::default(), &Target::default());
    exact(r.tiers[0].damage.health, 951.5 * wf_engine::quant::crit_multiplier(2.3));
    within(r.tiers[0].damage.health, 2188.45, 0.0012);
    let r = run(&w, &mods, &Build::default(), &faction("Infested"));
    within(r.tiers[0].damage.health, 2549.046875, 0.0012);
}

// ------------------------------------------------------------ Calculating Bonuses

/// Calculating Bonuses: Karak (29 = 13/8.7/7.3) with Serration shows 76.85.
#[test]
fn karak_serration() {
    let w = W::new(&[(Impact, 13.0), (Puncture, 8.7), (Slash, 7.3)]);
    let r = run(&w, &[m("Serration", &["+165% Damage"])], &Build::default(), &Target::default());
    within(r.modded.arsenal_total, 29.0 * 2.65, 1e-12);
}

/// Karak with Serration and Hellfire: 29 × 2.65 × 1.9 = 146.015 in the
/// example, which skips rounding. Hellfire's 26.1 Heat rounds to 26.28125,
/// so the engine gives 146.495 (0.33% higher). Bane of Corpus multiplies
/// that by 1.3.
#[test]
fn karak_serration_hellfire_bane() {
    let w = W::new(&[(Impact, 13.0), (Puncture, 8.7), (Slash, 7.3)]);
    let mods = [m("Serration", &["+165% Damage"]), m("Hellfire", &["+90% Heat"])];
    let r = run(&w, &mods, &Build::default(), &Target::default());
    exact(dmg(&r, Heat), 26.28125);
    within(r.modded.arsenal_total, (29.0 + 26.28125) * 2.65, 1e-12);
    within(r.modded.arsenal_total, 146.015, 0.004);

    let mut mods = mods.to_vec();
    mods.push(m("Bane of Corpus", &["x1.3 Damage to Corpus"]));
    let r = run(&w, &mods, &Build::default(), &faction("Corpus"));
    exact(r.modded.faction_bonus, 0.3);
    within(r.modded.total_per_pellet, (29.0 + 26.28125) * 2.65 * 1.3, 1e-12);
    // The arsenal leaves faction out.
    within(r.modded.arsenal_total, (29.0 + 26.28125) * 2.65, 1e-12);
}

// ------------------------------------------------------------ Critical Hit

/// Critical Hit#Average Damage: Paris (30%, ×2.0) averages ×1.3; with Point
/// Strike and Vital Sense ×3.55. The 12-bit multiplier rounding moves both
/// by under 0.05%.
#[test]
fn paris_average_multiplier() {
    let w = W::new(&[(Puncture, 100.0)]).crit(0.3, 2.0);
    let r = run(&w, &[], &Build::default(), &Target::default());
    within(r.expected.per_pellet.health / 100.0, 1.3, 0.0005);
    let mods = [m("Point Strike", &["+150% Critical Chance"]), m("Vital Sense", &["+120% Critical Damage"])];
    let r = run(&w, &mods, &Build::default(), &Target::default());
    within(r.modded.crit_chance, 0.75, 1e-12);
    within(r.modded.crit_multiplier, 4.4, 0.0005);
    within(r.expected.per_pellet.health / 100.0, 3.55, 0.0005);
}

/// Critical Hit#Critical Tiers: Lenz (50%) with Point Strike has 125%: 75%
/// yellow, 25% orange. With Vital Sense the orange multiplier is
/// 1 + 2 × (2.0 × 2.2 − 1) = 7.8.
#[test]
fn lenz_tiers() {
    let w = W::new(&[(Impact, 100.0)]).crit(0.5, 2.0);
    let mods = [m("Point Strike", &["+150% Critical Chance"]), m("Vital Sense", &["+120% Critical Damage"])];
    let r = run(&w, &mods, &Build::default(), &Target::default());
    let tiers: Vec<(u32, f64)> = r.tiers.iter().map(|t| (t.tier, t.probability)).collect();
    assert_eq!(tiers.len(), 2);
    assert_eq!((tiers[0].0, tiers[1].0), (1, 2));
    within(tiers[0].1, 0.75, 1e-12);
    within(tiers[1].1, 0.25, 1e-12);
    within(r.tiers[1].crit_multiplier, 7.8, 0.0005);
}

/// Critical Hit#Critical Headshots: Lanka (×2.0) with Vital Sense, orange
/// headshot on a 3× head: 3 × (1 + 2 × (2 × 4.4 − 1)) = 49.8.
#[test]
fn lanka_orange_headcrit() {
    let w = W::new(&[(Impact, 100.0)]).crit(2.0, 2.0);
    let mut target = faction("Grineer");
    target.location = Location { part: Part::Head, ..Default::default() };
    let r = run(&w, &[m("Vital Sense", &["+120% Critical Damage"])], &Build::default(), &target);
    assert!(r.location.headcrit);
    let t = &r.tiers[0];
    assert_eq!(t.tier, 2);
    within(t.raw_total / r.modded.total_per_pellet, 49.8, 0.0005);
}

/// Enemy Body Parts: Seek (+75%) and Primary Acuity (+350%) on a 3× head:
/// 3 + 1.5 × (3.5 + 0.75) = 9.375; with Deadhead (+30%) and Prowl (+40%)
/// 15.9375; on a non-head 1× weak point 5.25.
#[test]
fn weak_point_and_headshot_bonuses() {
    let w = W::new(&[(Impact, 100.0)]);
    let mut build = Build {
        buffs: vec![
            buff("Primary Acuity", BuffKind::WeakPointDamage, 3.5),
            buff("Seek", BuffKind::WeakPointDamage, 0.75),
        ],
        ..Default::default()
    };
    let mut head = faction("Grineer");
    head.location.part = Part::Head;
    exact(run(&w, &[], &build, &head).location.multiplier, 9.375);

    let wp = Target {
        location: Location { part: Part::WeakPoint, multiplier: Some(1.0), ..Default::default() },
        ..Default::default()
    };
    exact(run(&w, &[], &build, &wp).location.multiplier, 5.25);

    build.buffs.push(buff("Primary Deadhead", BuffKind::HeadshotMultiplier, 0.3));
    build.buffs.push(buff("Prowl", BuffKind::HeadshotMultiplier, 0.4));
    exact(run(&w, &[], &build, &head).location.multiplier, 15.9375);
}

// ------------------------------------------------------------ Status Effect / Tau

/// Status Effect#Damage Distribution: 20/5/10/25/50 gives 18.18%, 4.55%,
/// 9.09%, 22.73%, 45.45%. The engine weights by rounded damage (rule
/// `status.distribution_quantized`), so shares move by up to 1.5 points.
#[test]
fn proc_distribution() {
    let w = W::new(&[(Impact, 20.0), (Puncture, 5.0), (Slash, 10.0), (Heat, 25.0), (Corrosive, 50.0)]).status(1.0);
    let r = run(&w, &[], &Build::default(), &Target::default());
    let share = |dt: DamageType| r.status.odds.iter().find(|o| o.damage_type == dt).unwrap().share;
    for (dt, wiki) in [(Impact, 0.1818), (Puncture, 0.0455), (Slash, 0.0909), (Heat, 0.2273), (Corrosive, 0.4545)] {
        assert!((share(dt.clone()) - wiki).abs() < 0.015, "{dt}: {} vs {wiki}", share(dt.clone()));
    }
    let total: f64 = r.status.odds.iter().map(|o| o.share).sum();
    within(total, 1.0, 1e-12);
    assert!(r.rules.assumed.iter().any(|a| a.id == "status.distribution_quantized"));
}

/// Status Effect#Average Procs: multishot × status chance per pellet.
#[test]
fn average_procs_table() {
    let cases =
        [(1.5, 1.9, 2.85), (1.0, 1.9, 1.9), (0.99, 1.9, 1.881), (0.8, 1.9, 1.52), (1.5, 3.0, 4.5), (0.8, 5.0, 4.0)];
    for (sc, ms, procs) in cases {
        let w = W::new(&[(Impact, 100.0)]).status(sc).multishot(ms);
        let r = run(&w, &[], &Build::default(), &Target::default());
        within(r.status.procs_per_shot, procs, 1e-12);
    }
    // Split Chamber's +90% takes multishot 1 to 1.9.
    let w = W::new(&[(Impact, 100.0)]).status(1.5);
    let r = run(&w, &[m("Split Chamber", &["+90% Multishot"])], &Build::default(), &Target::default());
    within(r.status.procs_per_shot, 2.85, 1e-12);
}

/// Status Effect#Status Vulnerability: 40% with Rifle Aptitude and Hammer
/// Shot is 108%; against 4 Tau stacks 151.2%.
#[test]
fn status_vulnerability() {
    let w = W::new(&[(Impact, 100.0)]).status(0.4);
    let mods = [m("Rifle Aptitude", &["+90% Status Chance"]), m("Hammer Shot", &["+80% Status Chance"])];
    let target = Target { statuses: Statuses { tau: 4, ..Default::default() }, ..Default::default() };
    let r = run(&w, &mods, &Build::default(), &target);
    within(r.modded.status_chance, 1.08, 1e-12);
    within(r.modded.status_chance_on_target, 1.512, 1e-12);
}

/// Tau Damage: 210% status chance becomes 315% at 5 stacks, 420% at 10.
#[test]
fn tau_status_vulnerability() {
    let w = W::new(&[(Impact, 100.0)]).status(2.1);
    for (stacks, sc) in [(5, 3.15), (10, 4.2), (15, 4.2)] {
        let target = Target { statuses: Statuses { tau: stacks, ..Default::default() }, ..Default::default() };
        within(run(&w, &[], &Build::default(), &target).modded.status_chance_on_target, sc, 1e-12);
    }
}

// ------------------------------------------------------------ Damage over Time

/// Damage over Time#DoT Damage Scaling: 100 damage with Bane of Grineer
/// hits for 130; its Slash proc ticks 130 × 0.35 × 1.3 = 59.15. The precise
/// formula starts the tick at 1: max(1, (1 + 130) × 0.35) × 1.3 = 59.605
/// (0.77% higher).
#[test]
fn slash_double_dip() {
    let w = W::new(&[(Slash, 100.0)]).status(1.0);
    let r = run(&w, &[m("Bane of Grineer", &["x1.3 Damage to Grineer"])], &Build::default(), &faction("Grineer"));
    exact(r.expected.per_pellet.health, 130.0);
    let dot = r.status.dots.iter().find(|d| d.damage_type == Slash).unwrap();
    assert_eq!(dot.tick_type, Cinematic);
    let tick = dot.tick_by_tier[0].1;
    within(tick, f64::from(dot_tick(130.0, 0.35, 1.3)), 1e-6);
    within(tick, 59.15, 0.008);
    assert_eq!(dot.ticks, 6);
}

/// Gas Damage example 1: 180 damage, Hornet Strike, Scorch, Pathogen
/// Rounds, Expel Grineer, Pistol Elementalist. Modded base 748.8; tick
/// 0.5 × 748.8 × 1.3 × 1.9 = 924.768 (precise formula: 925.418).
#[test]
fn gas_tick_from_heat_and_toxin() {
    let w = W::new(&[(Impact, 180.0)]).status(1.0);
    let mods = [
        m("Hornet Strike", &["+220% Damage"]),
        m("Scorch", &["+90% Heat"]),
        m("Pathogen Rounds", &["+90% Toxin"]),
        m("Expel Grineer", &["x1.3 Damage to Grineer"]),
        m("Pistol Elementalist", &["+90% Status Damage"]),
    ];
    let r = run(&w, &mods, &Build::default(), &faction("Grineer"));
    let gas = r.status.dots.iter().find(|d| d.damage_type == Gas).unwrap();
    let seed = (180.0 * 3.2 * 1.3 * 1.9) as f32;
    within(gas.tick_by_tier[0].1, f64::from(dot_tick(seed, 0.5, 1.3)), 1e-6);
    within(gas.tick_by_tier[0].1, 924.768, 0.001);
}

/// Gas Damage example 2: Vesper 77 with Hornet Strike, Leaded Gas (+300%
/// Gas), Expel Grineer, Pistol Elementalist: 0.5 × 748.8 × 4 × 1.3 × 1.9
/// = 3699.072 (precise formula: 3701.67).
#[test]
fn gas_tick_with_gas_mod() {
    let w = W::new(&[(Impact, 180.0)]).status(1.0);
    let mods = [
        m("Hornet Strike", &["+220% Damage"]),
        m("Leaded Gas", &["+300% Gas"]),
        m("Expel Grineer", &["x1.3 Damage to Grineer"]),
        m("Pistol Elementalist", &["+90% Status Damage"]),
    ];
    let r = run(&w, &mods, &Build::default(), &faction("Grineer"));
    let gas = r.status.dots.iter().find(|d| d.damage_type == Gas).unwrap();
    let seed = (180.0 * 3.2 * 1.3 * 1.9) as f32;
    within(gas.tick_by_tier[0].1, f64::from(dot_tick(seed, 0.5, 4.0 * 1.3)), 1e-6);
    within(gas.tick_by_tier[0].1, 3699.072, 0.001);
}

/// Damage over Time: 2 ticks/s over 3.4 s from 0 s is 7 ticks; status
/// effects tick 6 times over 6 s, 12 times with +100% Status Duration.
#[test]
fn tick_counts() {
    assert_eq!(tick_count(2.0, 3.4, 0.0), 7);
    assert_eq!(tick_count(1.0, 6.0, 1.0), 6);
    let w = W::new(&[(Heat, 100.0)]).status(1.0);
    let r = run(&w, &[m("Duration", &["+100% Status Duration"])], &Build::default(), &Target::default());
    assert_eq!(r.status.dots[0].ticks, 12);
}

/// Damage/Calculation: Blast stacks expire for max(1, 0.3 H) and detonate
/// for 3 H per stack on other enemies.
#[test]
fn blast_stack() {
    let w = W::new(&[(Blast, 100.0)]).status(1.0);
    let r = run(&w, &[], &Build::default(), &Target::default());
    let b = r.status.blast.as_ref().unwrap();
    within(b.expiry_per_proc, 30.0, 1e-6);
    within(b.detonation_per_stack, 300.0, 1e-6);
    assert_eq!(b.stack_cap, 10);
}

// ------------------------------------------------------------ Extra Hit

/// Extra Hit: Toxic Lash (30%) on 100 damage with Infected Clip (+90%
/// Toxin) hits for 100 × 1.9 × 0.3 = 57. The Toxin rounds to 90.625, so
/// the engine's extra hit is 57.1875 (0.33% higher).
#[test]
fn toxic_lash_extra_hit() {
    let w = W::new(&[(Impact, 100.0)]);
    let build = Build {
        buffs: vec![buff(
            "Toxic Lash",
            BuffKind::ExtraHit { damage_type: Toxin, only: None, forced_proc: false, infected_twice: false },
            0.3,
        )],
        ..Default::default()
    };
    let r = run(&w, &[m("Infected Clip", &["+90% Toxin"])], &build, &Target::default());
    let e = &r.tiers[0].extra_hits[0];
    exact(e.raw, 190.625 * 0.3);
    within(e.raw, 57.0, 0.004);
}

/// Extra Hit: faction counts twice, once in the weapon hit and once more.
#[test]
fn extra_hit_faction_twice() {
    let w = W::new(&[(Impact, 100.0)]);
    let build = Build {
        buffs: vec![buff(
            "Xata's Whisper",
            BuffKind::ExtraHit { damage_type: Void, only: None, forced_proc: false, infected_twice: false },
            0.26,
        )],
        ..Default::default()
    };
    let r = run(&w, &[m("Bane of Corpus", &["x1.3 Damage to Corpus"])], &build, &faction("Corpus"));
    exact(r.tiers[0].extra_hits[0].raw, 100.0 * 1.3 * 0.26 * 1.3);
}

// ------------------------------------------------------------ Damage (elements) and Armor

/// Damage#Modding: an innate Electricity weapon (Prova) with Cold, Toxin,
/// Heat in slots 1-3 gets Viral and Radiation.
#[test]
fn innate_element_combines_last() {
    let w = W::new(&[(Electricity, 100.0)]);
    let mods = [m("Cold", &["+90% Cold"]), m("Toxin", &["+90% Toxin"]), m("Heat", &["+90% Heat"])];
    let r = run(&w, &mods, &Build::default(), &Target::default());
    let types: Vec<DamageType> = r.modded.quantized.keys().cloned().collect();
    assert_eq!(types, vec![Radiation, Viral]);
    assert!(r.rules.used.contains(&"elements.innate_last"));
}

/// Damage/Tau Damage: Rending Strike, Sensate Strike, Heavy Trauma gives Marrow.
#[test]
fn tau_forms_marrow() {
    let w = W::new(&[(Impact, 30.0), (Puncture, 30.0), (Slash, 40.0)]);
    let mods = [
        m("Rending Strike", &["+90% Slash", "+110% Puncture"]),
        m("Sensate Strike", &["+90% Tau Damage"]),
        m("Heavy Trauma", &["+90% Impact"]),
    ];
    let r = run(&w, &mods, &Build::default(), &Target::default());
    assert!(r.modded.quantized.contains_key(&Marrow), "{:?}", r.modded.quantized);
    assert!(!r.modded.quantized.contains_key(&Puncture));
    assert!(!r.modded.quantized.contains_key(&Tau));
}

/// Armor: against armor each damage type deals at least 1, so a Braton
/// does at least 3.
#[test]
fn armor_minimum_one_per_type() {
    let w = W::new(&[(Impact, 7.92), (Puncture, 7.92), (Slash, 8.16)]);
    let target = Target { armor: 1.0e6, ..Default::default() };
    let r = run(&w, &[], &Build::default(), &target);
    exact(r.expected.per_pellet.health, 3.0);
}

/// Damage/Calculation#Armored Enemies plus Viral: 1 − 0.9·sqrt(AR/2700) on
/// health, then Viral; shields ignore armor; Toxin bypasses shields.
#[test]
fn armor_viral_and_shields() {
    let w = W::new(&[(Impact, 100.0), (Toxin, 100.0)]);
    let target = Target {
        armor: 300.0,
        statuses: Statuses { viral: 10, corrosive: 10, magnetic: 2, ..Default::default() },
        ..Default::default()
    };
    let r = run(&w, &[], &Build::default(), &target);
    let dm = 1.0 - 0.9 * (300.0f64 * 0.2 / 2700.0).sqrt();
    exact(r.expected.per_pellet.health, 200.0 * dm * 4.25);
    exact(r.expected.per_pellet.shield, 100.0 * 2.25);
    exact(r.expected.per_pellet.shield_bypass, 100.0 * dm * 4.25);
}

// ------------------------------------------------------------ Bookkeeping

/// Conditional stats need stacks; using them is reported as assumed.
#[test]
fn conditional_stats_need_stacks() {
    let w = W::new(&[(Impact, 100.0)]).multishot(1.0);
    let mods = [m("Galvanized Hell", &["+110% Multishot", "On Kill:\r\n+30% Multishot for 20s. Stacks up to 4x."])];
    let r = run(&w, &mods, &Build::default(), &Target::default());
    within(r.modded.multishot, 2.1, 1e-12);
    assert_eq!(r.inactive.len(), 1);
    let mut build = Build::default();
    build.stacks.insert("Galvanized Hell".into(), 9.0);
    let r = run(&w, &mods, &build, &Target::default());
    within(r.modded.multishot, 2.1 + 1.2, 1e-12); // capped at 4 stacks
    assert!(r.rules.assumed.iter().any(|a| a.id == "mods.conditional"));
}

#[test]
fn every_result_lists_its_rules() {
    let (w, mods) = nagantaka();
    let r = run(&w, &mods, &Build::default(), &faction("Infested"));
    for id in ["quantization.types", "elements.slot_order", "crit.tiers", "defense.type_modifier"] {
        assert!(r.rules.used.contains(&id), "missing {id}");
    }
    for a in &r.rules.assumed {
        assert!(r.rules.used.contains(&a.id));
    }
    // Serializes for the MCP server.
    let json = serde_json::to_value(&r).unwrap();
    assert!(json["rules"]["used"].is_array());
}

// ------------------------------------------------------------ Condition Overload (Mechanic)

const GALVANIZED: &str = "On Kill:\n+40% Direct Damage per Status Type affecting the target for 20s. Stacks up to 2x.";

fn co(behavior: CoBehavior, ratio: f64, direct_target_only: bool) -> Option<CoBonus> {
    Some(CoBonus { behavior, ratio, direct_target_only, note: None })
}

/// Serration (+165%) and one Galvanized Aptitude stack against two status
/// types: +80% Condition Overload bonus.
fn galvanized(w: &W, build: Build, target: Target) -> HitReport {
    let mods = [m("Serration", &["+165% Damage"]), m("Galvanized Aptitude", &[GALVANIZED])];
    let mut build = build;
    build.stacks.insert("Galvanized Aptitude".into(), 1.0);
    run(w, &mods, &build, &target)
}

fn two_statuses() -> Target {
    Target { statuses: Statuses { other_types: 2, ..Default::default() }, ..Default::default() }
}

/// Condition Overload (Mechanic), Math: "Base Weapon Damage × (1 +
/// Serration 1.65) × (1 + 0.4 + 0.4)" for Multiplying attacks; Adding ones
/// put the bonus in the same pool as Serration.
#[test]
fn condition_overload_adding_and_multiplying() {
    let adding = galvanized(&W::new(&[(Impact, 100.0)]), Build::default(), two_statuses());
    exact(adding.modded.condition_overload.bonus, 0.8);
    exact(adding.modded.total_per_pellet, 100.0 * (1.0 + 1.65 + 0.8));
    assert!(adding.rules.used.contains(&"co.default"));
    assert!(adding.rules.used.contains(&"co.adding"));

    let w = W { co: co(CoBehavior::Multiplying, 1.0, false), ..W::new(&[(Impact, 100.0)]) };
    let mult = galvanized(&w, Build::default(), two_statuses());
    exact(mult.modded.total_per_pellet, 100.0 * (1.0 + 1.65) * (1.0 + 0.8));
    assert!(mult.rules.used.contains(&"co.listed"));
    assert!(mult.rules.used.contains(&"co.multiplying"));

    // No statuses on the target: no bonus at all.
    let none = galvanized(&w, Build::default(), Target::default());
    exact(none.modded.total_per_pellet, 265.0);
}

/// "Omits ... Final Damage Multipliers" from the Adding recalculation:
/// an Eclipse-like +100% doubles only the non-CO part. Multiplying attacks
/// multiply everything.
#[test]
fn condition_overload_adding_skips_final_multipliers() {
    let eclipse = Build { buffs: vec![buff("Eclipse", BuffKind::Multiplier, 1.0)], ..Default::default() };
    let adding = galvanized(&W::new(&[(Impact, 100.0)]), eclipse.clone(), two_statuses());
    exact(adding.modded.total_per_pellet, 100.0 * (2.65 * 2.0 + 0.8));
    exact(adding.modded.condition_overload.falloff_exempt, 0.8 / (2.65 * 2.0 + 0.8));
    let w = W { co: co(CoBehavior::Multiplying, 1.0, false), ..W::new(&[(Impact, 100.0)]) };
    let mult = galvanized(&w, eclipse, two_statuses());
    exact(mult.modded.total_per_pellet, 100.0 * 2.65 * 1.8 * 2.0);
    exact(mult.modded.condition_overload.falloff_exempt, 0.0);
}

/// Paris' Charged Shot: "CO-bonus only applies to base (uncharged) damage",
/// 160 of 320 (50%), Adding.
#[test]
fn condition_overload_charged_bow_uses_half() {
    let w = W { co: co(CoBehavior::Adding, 0.5, false), ..W::new(&[(Impact, 320.0)]) };
    let r = galvanized(&w, Build::default(), two_statuses());
    exact(r.modded.total_per_pellet, 320.0 * (2.65 + 0.8 * 0.5));
    assert!(r.rules.used.contains(&"co.ratio"));
}

/// "Radial hit only receives CO bonus on target directly hit"; listed "N/A"
/// attacks and unlisted explosions get nothing.
#[test]
fn condition_overload_on_aoe() {
    let direct_only =
        W { shot: Some(ShotType::AoE), co: co(CoBehavior::Adding, 0.95, true), ..W::new(&[(Blast, 74.0)]) };
    let hit = galvanized(&direct_only, Build::default(), two_statuses());
    exact(hit.modded.total_per_pellet, 74.0 * (2.65 + 0.8 * 0.95));
    let splash = galvanized(&direct_only, Build::default(), Target { splash: true, ..two_statuses() });
    exact(splash.modded.total_per_pellet, 74.0 * 2.65);
    assert!(!splash.modded.condition_overload.applied);
    assert!(splash.notes.iter().any(|n| n.contains("directly")));

    let unlisted = W { shot: Some(ShotType::AoE), ..W::new(&[(Blast, 509.0)]) };
    let r = galvanized(&unlisted, Build::default(), two_statuses());
    exact(r.modded.total_per_pellet, 509.0 * 2.65);
    let listed_none = W { co: co(CoBehavior::None, 0.0, false), ..W::new(&[(Impact, 150.0)]) };
    let r = galvanized(&listed_none, Build::default(), two_statuses());
    exact(r.modded.total_per_pellet, 150.0 * 2.65);
    assert!(r.notes.iter().any(|n| n.contains("does not apply")));
}

/// Condition Overload (the melee mod): +80% Melee Damage per status, Adding
/// for melee attacks; ignored on guns.
#[test]
fn condition_overload_melee_mod() {
    let mods = [m("Condition Overload", &["+80% Melee Damage per Status Type affecting the target"])];
    let melee = W { slot: WeaponSlot::Melee, ..W::new(&[(Slash, 100.0)]) };
    let r = run(&melee, &mods, &Build::default(), &two_statuses());
    exact(r.modded.total_per_pellet, 100.0 * (1.0 + 1.6));
    let gun = run(&W::new(&[(Slash, 100.0)]), &mods, &Build::default(), &two_statuses());
    exact(gun.modded.total_per_pellet, 100.0);
}

/// Status DoTs scale from the hit, Condition Overload bonus included.
/// Ticks are computed in 32-bit floats, so the ratio is 1.8 to within 0.5%.
#[test]
fn condition_overload_feeds_dots() {
    let w = W { co: co(CoBehavior::Multiplying, 1.0, false), ..W::new(&[(Slash, 100.0)]).status(1.0) };
    let base = galvanized(&w, Build::default(), Target::default());
    let with = galvanized(&w, Build::default(), two_statuses());
    within(with.status.dots[0].per_proc / base.status.dots[0].per_proc, 1.8, 0.005);
    assert!(with.rules.used.contains(&"co.dots"));
}

// ------------------------------------------------------------ Peacemaker

/// Peacemaker's worked example: maxed Intensify (+30% Strength), Hornet
/// Strike (+220%), Convulsion (+90% Electricity), 8th burst:
/// 50 × (1 + 150% × 8/20) × (1 + 1.5 × 1.3 + 2.2) × (1 + 0.9) = 782.8.
/// The engine also rounds each damage type to 1/32 of base (Electricity
/// 45 → 45.3125), which the example skips: 785.375, 0.33% above.
#[test]
fn peacemaker_example() {
    let w = W::new(&[(Impact, 25.0), (Puncture, 12.5), (Slash, 12.5)]).crit(0.0, 3.0);
    let mut weapon = w.build();
    weapon.name = "Regulators".into();
    let build = Build { ability_strength: Some(1.3), ramp_bursts: Some(8), ..Default::default() };
    let mods = [m("Hornet Strike", &["+220% Damage"]), m("Convulsion", &["+90% Electricity"])];
    let r = calculate(&weapon, &weapon.attacks[0], &mods, &build, &Target::default());
    exact(r.expected.per_pellet.health, (50.0 / 32.0) * 61.0 * 1.6 * 5.15);
    within(r.expected.per_pellet.health, 782.8, 0.004);
    assert!(r.rules.used.contains(&"exalted.peacemaker"));
    assert!(!r.rules.used.contains(&"damage.ability_strength"), "Regulators do not multiply base by Strength");

    // Fully ramped when the build does not say: ×2.5.
    let full = calculate(
        &weapon,
        &weapon.attacks[0],
        &mods,
        &Build { ability_strength: Some(1.3), ..Default::default() },
        &Target::default(),
    );
    exact(full.expected.per_pellet.health / r.expected.per_pellet.health, 2.5 / 1.6);
}

/// Razorwing: Dex Pixia's base × Ability Strength, so Hornet Strike
/// multiplies with it (wiki-stated, not the generic assumption).
#[test]
fn razorwing_multiplies_base() {
    let w = W::new(&[(Impact, 16.0), (Puncture, 16.0), (Slash, 128.0)]).crit(0.0, 2.0);
    let mut weapon = w.build();
    weapon.name = "Dex Pixia".into();
    let mods = [m("Hornet Strike", &["+220% Damage"])];
    let b1 = calculate(&weapon, &weapon.attacks[0], &mods, &Build::default(), &Target::default());
    let b2 = calculate(
        &weapon,
        &weapon.attacks[0],
        &mods,
        &Build { ability_strength: Some(2.0), ..Default::default() },
        &Target::default(),
    );
    exact(b2.expected.per_pellet.health, 2.0 * b1.expected.per_pellet.health);
    assert!(b2.rules.used.contains(&"exalted.razorwing"));
}
