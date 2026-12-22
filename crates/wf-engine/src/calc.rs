//! The hit calculator: one attack, one build, one target, following the
//! spec's damage order:
//!
//! 1. base damage × ability strength
//! 2. additive base damage bonuses
//! 3. physical / Tau / elemental mods in slot order, innate elements last
//! 4. multishot
//! 5. crit tiers as a distribution
//! 6. faction bonuses (and again on DoT)
//! 7. separate multipliers (weapon-side multipliers, vulnerability, extra hits)
//! 8. body part / headshot multipliers
//! 9. armor after strips, shields, Overguard, faction type modifiers
//! 10. Viral and other status amplifiers

use crate::build::{BuffKind, Build};
use crate::condition::{self, Condition};
use crate::elements::{self, Contribution};
use crate::quant;
use crate::rules::{RulesReport, RulesUsed};
use crate::target::{Part, Target};
use crate::{exalted, resolve};
use serde::Serialize;
use std::collections::BTreeMap;
use wf_core::{
    total_damage, Attack, CoBehavior, DamageMap, DamageType, Falloff, ReloadStyle, ShotType, Sourced, Stat, StatMod,
    TriggerType, Weapon, WeaponSlot,
};

/// A mod after resolving its name and rank: its stats at that rank.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMod {
    pub name: String,
    pub rank: Option<u32>,
    pub stats: Vec<StatMod>,
}

/// One stat that changed the result, for the breakdown.
#[derive(Debug, Clone, Serialize)]
pub struct Applied {
    pub source: String,
    pub stat: String,
    /// The value used, after stacks.
    pub value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
}

/// Bonuses summed from mods and buffs.
#[derive(Debug, Default)]
struct Totals {
    base_damage: f64,
    /// Condition Overload-type bonuses ("+X% per Status Type"), summed after
    /// stacks and the target's status count.
    co: f64,
    physical: BTreeMap<DamageType, f64>,
    physical_order: Vec<DamageType>,
    /// Element bonuses (fractions) in hierarchy order.
    elements: Vec<(DamageType, f64)>,
    /// Per-element bonus totals, for DoT scaling.
    element_bonus: BTreeMap<DamageType, f64>,
    faction: f64,
    multishot: f64,
    crit_chance: f64,
    crit_chance_flat: f64,
    crit_damage: f64,
    crit_damage_flat: f64,
    status_chance: f64,
    status_chance_flat: f64,
    status_damage: f64,
    status_duration: f64,
    headshot: f64,
    weak_point: f64,
    weak_point_crit: f64,
    /// Flat crit chance on head and weak point hits (Covenant).
    weak_point_crit_flat: f64,
    /// Crit chance is at least this (Charm); 0 when none.
    crit_chance_floor: f64,
    /// Multiplies final crit and status chances (holograms); starts at 1.
    chance_multiplier: f64,
    /// Multiplies the crit multiplier (Electric Shield); starts at 1.
    crit_damage_multiplier: f64,
    weapon_multipliers: Vec<(String, f64)>,
    vulnerabilities: Vec<Vulnerability>,
    /// (label, type, share, forced proc).
    extra_hits: Vec<(String, DamageType, f64, bool)>,
    tier_up: f64,
    fire_rate: f64,
    reload_speed: f64,
    magazine: f64,
    ammo_max: f64,
    punch_through: f64,
    applied: Vec<Applied>,
    inactive: Vec<String>,
    unused: Vec<String>,
}

#[derive(Debug, Clone)]
struct Vulnerability {
    group: Option<String>,
    damage_type: Option<DamageType>,
    value: f64,
}

struct Ctx<'a> {
    attack: &'a Attack,
    weapon: &'a Weapon,
    build: &'a Build,
    target: &'a Target,
    aoe: bool,
    rules: RulesUsed,
}

impl Ctx<'_> {
    fn stacks_for(&self, mod_name: &str) -> f64 {
        self.build.stacks.iter().find(|(k, _)| k.eq_ignore_ascii_case(mod_name)).map(|(_, v)| *v).unwrap_or(0.0)
    }

    /// How many times a stat counts: 1 when always on, else from stacks.
    fn factor(&mut self, mod_name: &str, cond: &Condition) -> f64 {
        if cond.combo_scaled {
            self.rules.add("crit.chance");
            return (self.build.combo_multiplier.unwrap_or(1.0) - 1.0).max(0.0);
        }
        let mut k = if cond.is_always_on() {
            1.0
        } else {
            self.rules.add("mods.conditional");
            // Stacks that only end on a reset (Secondary Enervate) have no cap.
            let cap = if cond.reset_after_big_crits.is_some() {
                f64::INFINITY
            } else {
                f64::from(cond.max_stacks.unwrap_or(1))
            };
            self.stacks_for(mod_name).clamp(0.0, cap)
        };
        if cond.per_status_type {
            self.rules.add("mods.per_status_type");
            k *= f64::from(self.target.statuses.distinct_types());
        }
        k
    }
}

/// Mods the Condition Overload (Mechanic) page lists as its sources.
const CO_LISTED: [&str; 4] = ["Condition Overload", "Galvanized Aptitude", "Galvanized Shot", "Galvanized Savvy"];

/// The name the simulator gives a melee weapon's heavy attack; lines worded
/// "on Heavy Attack" count only for it (`melee.heavy_only_lines`).
pub const HEAVY_ATTACK: &str = "Heavy Attack";

fn collect(ctx: &mut Ctx, mods: &[ResolvedMod]) -> Totals {
    let mut t = Totals { chance_multiplier: 1.0, crit_damage_multiplier: 1.0, ..Totals::default() };
    for m in mods {
        // A mod with several element stats places its last-listed one first.
        let elements = m.stats.iter().filter(|s| matches!(s.stat, Stat::Element(_))).count();
        let listed = elements > 1 && ctx.rules.alt(&ctx.build.assume, "elements.multi_stat_mod").is_some();
        let stats: Vec<_> = if listed { m.stats.iter().collect() } else { m.stats.iter().rev().collect() };
        for s in stats {
            let cond = condition::parse(s);
            if let Some(kind) = &cond.applies_to {
                if !resolve::weapon_is(ctx.weapon, kind) {
                    t.inactive.push(format!("{}: {} (only {kind} weapons)", m.name, s.raw));
                    continue;
                }
            }
            if cond.heavy_only {
                ctx.rules.add("melee.heavy_only_lines");
                if ctx.attack.name != HEAVY_ATTACK {
                    t.inactive.push(format!("{}: {} (heavy attacks only)", m.name, s.raw));
                    continue;
                }
            }
            let k = ctx.factor(&m.name, &cond);
            if k == 0.0 {
                t.inactive.push(format!("{}: {}", m.name, s.raw));
                continue;
            }
            let v = s.value * k;
            let co_stat = cond.per_status_type
                && match s.stat {
                    Stat::DirectDamage | Stat::Damage => true,
                    Stat::MeleeDamage => matches!(*ctx.weapon.slot, WeaponSlot::Melee | WeaponSlot::Companion),
                    _ => false,
                };
            if co_stat {
                ctx.rules.add("co.sources_additive");
                if !CO_LISTED.iter().any(|n| n.eq_ignore_ascii_case(&m.name)) {
                    ctx.rules.add("co.wording");
                }
                t.co += v;
                t.applied.push(Applied {
                    source: m.name.clone(),
                    stat: s.raw.clone(),
                    value: v,
                    condition: Some(cond),
                });
                continue;
            }
            let applied = if cond.absolute && s.stat == Stat::CritChance {
                ctx.rules.add("crit.absolute_bonus");
                t.crit_chance_flat += v;
                true
            } else {
                apply_stat(ctx, &mut t, &s.stat, v, &m.name)
            };
            if applied {
                t.applied.push(Applied {
                    source: m.name.clone(),
                    stat: s.raw.clone(),
                    value: v,
                    condition: (!cond.is_always_on()).then_some(cond),
                });
            } else {
                t.unused.push(format!("{}: {}", m.name, s.raw));
            }
        }
    }
    let from_mods = t.elements.len();
    for b in &ctx.build.buffs {
        let v = b.value;
        let label = b.label.clone();
        match &b.kind {
            BuffKind::BaseDamage => {
                ctx.rules.add("damage.base_bonus");
                t.base_damage += v
            }
            BuffKind::Multishot => t.multishot += v,
            BuffKind::CritChance => t.crit_chance += v,
            BuffKind::CritChanceFlat => t.crit_chance_flat += v,
            BuffKind::CritDamage => t.crit_damage += v,
            BuffKind::CritDamageFlat => t.crit_damage_flat += v,
            BuffKind::StatusChance => t.status_chance += v,
            BuffKind::StatusChanceFlat => t.status_chance_flat += v,
            BuffKind::StatusDamage => t.status_damage += v,
            BuffKind::StatusDuration => t.status_duration += v,
            BuffKind::Element { damage_type } => {
                ctx.rules.add("elements.buffs_after_mods");
                add_element(ctx, &mut t, damage_type, v);
            }
            BuffKind::Faction => {
                ctx.rules.add("faction.multiplier");
                t.faction += v
            }
            BuffKind::Multiplier => {
                ctx.rules.add("multiplier.weapon");
                t.weapon_multipliers.push((label.clone(), v))
            }
            BuffKind::Vulnerability { group, damage_type } => {
                ctx.rules.add("vulnerability.multiplicative");
                t.vulnerabilities.push(Vulnerability {
                    group: group.clone(),
                    damage_type: damage_type.clone(),
                    value: v,
                })
            }
            BuffKind::ExtraHit { damage_type, only, forced_proc, .. } => {
                let melee = matches!(*ctx.weapon.slot, WeaponSlot::Melee);
                match only.as_deref() {
                    Some("melee") if !melee => continue,
                    Some("gun") if melee => continue,
                    _ => {}
                }
                ctx.rules.add("extra_hit.formula");
                t.extra_hits.push((label.clone(), damage_type.clone(), v, *forced_proc))
            }
            BuffKind::HeadshotMultiplier => t.headshot += v,
            BuffKind::WeakPointDamage => t.weak_point += v,
            BuffKind::CritTierUp => {
                ctx.rules.add("crit.tier_up");
                t.tier_up += v
            }
            BuffKind::FireRate => {
                ctx.rules.add("timing.fire_rate");
                t.fire_rate += v
            }
            BuffKind::ReloadSpeed => {
                ctx.rules.add("timing.reload");
                t.reload_speed += v
            }
            BuffKind::WeakPointCritChanceFlat => t.weak_point_crit_flat += v,
            BuffKind::CritChanceFloor => t.crit_chance_floor = t.crit_chance_floor.max(v),
            BuffKind::ChanceMultiplier => t.chance_multiplier *= v,
            BuffKind::CritDamageMultiplier => t.crit_damage_multiplier *= 1.0 + v,
            BuffKind::AttackSpeed | BuffKind::GunFireRate | BuffKind::MeleeCritChanceFlat => {
                let melee = *ctx.weapon.slot == WeaponSlot::Melee;
                match (&b.kind, melee) {
                    (BuffKind::AttackSpeed, true) => {
                        ctx.rules.add("melee.attack_speed");
                        t.fire_rate += v
                    }
                    (BuffKind::GunFireRate, false) => {
                        ctx.rules.add("timing.fire_rate");
                        t.fire_rate += v
                    }
                    (BuffKind::MeleeCritChanceFlat, true) => t.crit_chance_flat += v,
                    // Not for this weapon: leave it out of the applied list.
                    _ => continue,
                }
            }
        }
        t.applied.push(Applied { source: label, stat: format!("{:?}", b.kind), value: v, condition: None });
    }
    let from_buffs = t.elements.len() - from_mods;
    if from_buffs > 0 && ctx.rules.alt(&ctx.build.assume, "elements.buffs_after_mods") == Some("before_mods") {
        t.elements.rotate_right(from_buffs);
    }
    t
}

fn add_element(ctx: &mut Ctx, t: &mut Totals, dt: &DamageType, v: f64) {
    if dt.is_physical() {
        ctx.rules.add("physical.scaling");
        *t.physical.entry(dt.clone()).or_default() += v;
        if !t.physical_order.contains(dt) {
            t.physical_order.push(dt.clone());
        }
    } else {
        ctx.rules.add("elements.scaling");
        t.elements.push((dt.clone(), v));
        *t.element_bonus.entry(dt.clone()).or_default() += v;
    }
}

/// Adds one stat to the totals. Returns false when the hit calculator
/// does not use the stat.
fn apply_stat(ctx: &mut Ctx, t: &mut Totals, stat: &Stat, v: f64, _source: &str) -> bool {
    match stat {
        Stat::Damage => {
            ctx.rules.add("damage.base_bonus");
            t.base_damage += v
        }
        Stat::DirectDamage => {
            ctx.rules.add("damage.direct_damage");
            if ctx.aoe {
                return false;
            }
            t.base_damage += v
        }
        Stat::MeleeDamage => {
            // Beast claws are companion weapons: Maul's Melee Damage is theirs.
            if !matches!(*ctx.weapon.slot, WeaponSlot::Melee | WeaponSlot::Companion) {
                return false;
            }
            ctx.rules.add("damage.base_bonus");
            t.base_damage += v
        }
        Stat::Element(dt) => add_element(ctx, t, dt, v),
        Stat::FactionDamage(f) => {
            if !ctx.target.faction_bonus_applies(f) {
                return false;
            }
            ctx.rules.add("faction.multiplier");
            t.faction += v
        }
        Stat::Multishot => t.multishot += v,
        Stat::CritChance => t.crit_chance += v,
        Stat::CritDamage => t.crit_damage += v,
        Stat::StatusChance => t.status_chance += v,
        Stat::StatusDamage => t.status_damage += v,
        Stat::StatusDuration => t.status_duration += v,
        Stat::HeadshotMultiplier | Stat::HeadshotDamage => t.headshot += v,
        Stat::WeakPointDamage => t.weak_point += v,
        Stat::WeakPointCritChance => t.weak_point_crit += v,
        Stat::FireRate if *ctx.weapon.slot != WeaponSlot::Melee => {
            ctx.rules.add("timing.fire_rate");
            t.fire_rate += v
        }
        Stat::AttackSpeed if *ctx.weapon.slot == WeaponSlot::Melee => {
            ctx.rules.add("melee.attack_speed");
            t.fire_rate += v
        }
        Stat::ReloadSpeed => {
            ctx.rules.add("timing.reload");
            t.reload_speed += v
        }
        Stat::MagazineCapacity => t.magazine += v,
        Stat::AmmoMax => t.ammo_max += v,
        Stat::PunchThrough => t.punch_through += v,
        _ => return false,
    }
    true
}

// ---------------------------------------------------------------- report

#[derive(Debug, Clone, Serialize)]
pub struct HitReport {
    pub weapon: String,
    pub attack: String,
    pub modded: ModdedStats,
    pub location: LocationReport,
    /// One entry per possible crit tier.
    pub tiers: Vec<TierHit>,
    pub expected: Expected,
    pub status: StatusReport,
    /// Stats that changed the result.
    pub applied: Vec<Applied>,
    /// Conditional stats with no stacks given.
    pub inactive: Vec<String>,
    /// Stats the hit calculator does not use (fire rate, reload, ...).
    pub unused: Vec<String>,
    pub notes: Vec<String>,
    pub rules: RulesReport,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModdedStats {
    /// Base damage after ability strength, before bonuses: the rounding scale is this / 32.
    pub base_damage: f64,
    /// Damage per type after combining and rounding, before base damage bonuses.
    pub quantized: DamageMap,
    pub base_damage_bonus: f64,
    pub faction_bonus: f64,
    /// Per pellet, before crits and target: quantized × (1 + base damage) × (1 + faction) × weapon multipliers.
    pub damage_per_pellet: DamageMap,
    pub total_per_pellet: f64,
    /// What the arsenal shows: average non-crit damage per shot, no faction.
    pub arsenal_total: f64,
    pub multishot: f64,
    pub crit_chance: f64,
    pub crit_multiplier: f64,
    /// Base critical multiplier after the 12-bit rounding.
    pub crit_multiplier_base: f64,
    pub status_chance: f64,
    /// Status chance after the target's Tau stacks.
    pub status_chance_on_target: f64,
    pub status_damage: f64,
    pub status_duration: f64,
    pub elements_formed: Vec<String>,
    pub timing: Timing,
    pub condition_overload: CoReport,
}

/// How Condition Overload-type bonuses applied to this attack.
#[derive(Debug, Clone, Serialize)]
pub struct CoReport {
    /// Sum of the bonuses (after stacks and the target's status count).
    pub bonus: f64,
    pub behavior: CoBehavior,
    /// The damage the bonus is based on, relative to the attack's base.
    pub ratio: f64,
    /// Whether the bonus counted for this hit.
    pub applied: bool,
    /// (1 + base damage bonus) × weapon multipliers, with the bonus applied
    /// the attack's way. Faction applies on top.
    pub damage_factor: f64,
    /// Share of `damage_factor` that range falloff does not reduce (the
    /// bonus part of an Adding attack).
    pub falloff_exempt: f64,
}

/// Wiki, Condition Overload (Mechanic): Adding attacks recompute the damage
/// bonus pool with the CO bonus in it, leaving out final multipliers and
/// falloff; Multiplying attacks take it as a separate (1 + bonus) factor.
fn condition_overload(ctx: &mut Ctx, t: &Totals, weapon_mult: f64, notes: &mut Vec<String>) -> CoReport {
    let spec = ctx.attack.co_bonus();
    let plain = (1.0 + t.base_damage) * weapon_mult;
    let mut r = CoReport {
        bonus: t.co,
        behavior: spec.behavior,
        ratio: spec.ratio,
        applied: false,
        damage_factor: plain,
        falloff_exempt: 0.0,
    };
    if t.co == 0.0 {
        return r;
    }
    if ctx.attack.co.is_some() {
        ctx.rules.add("co.listed");
    } else {
        ctx.rules.add("co.default");
    }
    if spec.behavior == CoBehavior::None {
        notes.push(format!(
            "Condition Overload-type bonus (+{:.0}%) does not apply to {}.",
            t.co * 100.0,
            ctx.attack.name
        ));
        return r;
    }
    if spec.direct_target_only {
        ctx.rules.add("co.direct_target");
        if ctx.target.splash {
            notes.push("Condition Overload-type bonus applies only to the enemy the shot hit directly.".into());
            return r;
        }
    }
    if spec.ratio != 1.0 {
        ctx.rules.add("co.ratio");
        ctx.rules.add("co.variants");
    }
    ctx.rules.add("co.dots");
    let co = t.co * spec.ratio;
    r.applied = true;
    match spec.behavior {
        CoBehavior::Adding => {
            ctx.rules.add("co.adding");
            r.damage_factor = plain + co;
            r.falloff_exempt = co / r.damage_factor;
        }
        CoBehavior::Multiplying => {
            ctx.rules.add("co.multiplying");
            r.damage_factor = plain * (1.0 + co);
        }
        CoBehavior::None => unreachable!(),
    }
    r
}

/// Modded fire timing and ammo for the attack (`timing.*` rules).
#[derive(Debug, Clone, Default, Serialize)]
pub struct Timing {
    pub trigger: Option<TriggerType>,
    /// Shots per second (ticks per second for held beams).
    pub fire_rate: f64,
    pub charge_time: Option<f64>,
    pub burst_count: Option<f64>,
    pub burst_delay: Option<f64>,
    /// 1 / (1 + fire rate bonus): what a fire rate bonus does to a delay.
    pub burst_delay_scale: f64,
    /// Rounds per magazine.
    pub magazine: Option<f64>,
    /// Seconds for a full reload (Normal/Holster/ByRound).
    pub reload_time: Option<f64>,
    pub reload_style: Option<ReloadStyle>,
    pub ammo_max: Option<f64>,
    pub ammo_pickup: Option<f64>,
    pub ammo_cost: f64,
    /// Metres of material a shot passes through.
    pub punch_through: f64,
    pub projectile_speed: Option<f64>,
    /// Range, or radius for AoE attacks.
    pub range: Option<f64>,
    pub falloff: Option<Falloff>,
    /// Shots to reach full fire rate on spool-up weapons.
    pub spool: Option<f64>,
    pub fire_rate_bonus: f64,
    pub reload_speed_bonus: f64,
}

fn timing(ctx: &mut Ctx, t: &Totals) -> Timing {
    let a = ctx.attack;
    let w = ctx.weapon;
    let v = |o: &Option<Sourced<f64>>| o.as_ref().map(|x| x.value);
    ctx.rules.add("timing.fire_rate");
    let charge_time = v(&a.charge_time).filter(|c| *c > 0.0).map(|c| {
        ctx.rules.add("timing.charge");
        // Charge time cannot exceed 10× base.
        (c / (1.0 + t.fire_rate).max(0.1)).min(c * 10.0)
    });
    // A magazine of 0 means none (Exalted weapons fire on energy).
    let magazine = v(&w.magazine).filter(|m| *m > 0.0).map(|m| {
        let raw = m * (1.0 + t.magazine);
        let r = if ctx.rules.alt(&ctx.build.assume, "timing.magazine_rounding") == Some("floor") {
            raw.floor()
        } else {
            raw.round()
        };
        r.max(1.0)
    });
    let reload_time = v(&w.reload_time).map(|r| {
        ctx.rules.add("timing.reload");
        r / (1.0 + t.reload_speed).max(0.01)
    });
    Timing {
        trigger: a.trigger.as_ref().map(|x| x.value.clone()).or_else(|| w.trigger.as_ref().map(|x| x.value.clone())),
        fire_rate: v(&a.fire_rate).unwrap_or(1.0) * (1.0 + t.fire_rate).max(0.05),
        charge_time,
        burst_count: a.burst.as_ref().map(|b| b.value.count),
        burst_delay: a.burst.as_ref().and_then(|b| b.value.delay),
        burst_delay_scale: 1.0 / (1.0 + t.fire_rate).max(0.05),
        magazine,
        reload_time,
        reload_style: Some(w.reload_style.value.clone()),
        ammo_max: v(&w.ammo_max).filter(|m| *m > 0.0).map(|m| m * (1.0 + t.ammo_max)),
        ammo_pickup: v(&w.ammo_pickup),
        ammo_cost: v(&a.ammo_cost).unwrap_or(1.0),
        punch_through: v(&a.punch_through).unwrap_or(0.0) + t.punch_through,
        projectile_speed: v(&a.projectile_speed),
        range: v(&a.range),
        falloff: a.falloff.as_ref().map(|f| f.value.clone()),
        spool: v(&w.spool),
        fire_rate_bonus: t.fire_rate,
        reload_speed_bonus: t.reload_speed,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LocationReport {
    pub part: Part,
    pub multiplier: f64,
    pub headcrit: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Layers {
    /// Damage to health (Toxin included when it bypasses shields).
    pub health: f64,
    /// Damage to shields (no Toxin).
    pub shield: f64,
    /// Toxin damage that bypasses shields to health while shields are up.
    pub shield_bypass: f64,
    pub overguard: f64,
}

impl Layers {
    pub fn add(&mut self, o: &Layers, k: f64) {
        self.health += o.health * k;
        self.shield += o.shield * k;
        self.shield_bypass += o.shield_bypass * k;
        self.overguard += o.overguard * k;
    }

    pub fn scaled(&self, k: f64) -> Layers {
        let mut l = Layers::default();
        l.add(self, k);
        l
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TierHit {
    pub tier: u32,
    pub probability: f64,
    /// Crit multiplier for this tier (headcrit included).
    pub crit_multiplier: f64,
    /// Per type, after crit, weapon multipliers and body part, before the target.
    pub raw: DamageMap,
    pub raw_total: f64,
    /// What one pellet does to each layer.
    pub damage: Layers,
    /// The health damage the game shows and deducts.
    pub health_popup: f64,
    pub extra_hits: Vec<ExtraHit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExtraHit {
    pub label: String,
    pub damage_type: DamageType,
    pub raw: f64,
    pub damage: Layers,
    /// A forced proc of its type: the raw tick (before the target's
    /// defenses) and the tick count (`extra_hit.forced_proc`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proc_tick: Option<(f64, u32)>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Expected {
    /// Average over crit tiers, one pellet, direct damage plus extra hits.
    pub per_pellet: Layers,
    /// Per shot: per pellet × multishot.
    pub per_shot: Layers,
    /// Average DoT and Blast health damage caused per shot (all ticks).
    pub status_damage_per_shot: f64,
    /// Health damage per shot, direct plus status.
    pub total_health_per_shot: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct StatusReport {
    /// Average procs per pellet (rolled plus forced).
    pub procs_per_pellet: f64,
    pub procs_per_shot: f64,
    pub odds: Vec<ProcOdds>,
    pub forced: Vec<String>,
    pub dots: Vec<DotReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blast: Option<BlastReport>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcOdds {
    pub damage_type: DamageType,
    /// Share of rolled procs that are this type.
    pub share: f64,
    pub per_pellet: f64,
    pub per_shot: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DotReport {
    pub damage_type: DamageType,
    /// Damage type the ticks deal (Slash bleeds as Cinematic).
    pub tick_type: DamageType,
    pub ticks: u32,
    pub duration: f64,
    /// Tick damage per crit tier, as (tier, raw tick, health damage).
    pub tick_by_tier: Vec<(u32, f64, f64)>,
    /// Average health damage of one proc over all its ticks.
    pub per_proc: f64,
    pub per_shot: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BlastReport {
    /// Stored damage H per crit tier.
    pub stored_by_tier: Vec<(u32, f64)>,
    /// Average health damage when one stack expires: max(1, 0.3 H).
    pub expiry_per_proc: f64,
    /// Detonation damage to other enemies per stack: 3 H, averaged.
    pub detonation_per_stack: f64,
    pub stack_cap: u32,
    pub per_shot: f64,
}

// ---------------------------------------------------------------- calculation

/// Calculates one attack of `weapon` with `mods` (resolved, slot order)
/// and the build's buffs against `target`.
pub fn calculate(weapon: &Weapon, attack: &Attack, mods: &[ResolvedMod], build: &Build, target: &Target) -> HitReport {
    let aoe = attack.shot_type.as_ref().is_some_and(|s| s.value == ShotType::AoE);
    let mut ctx = Ctx { attack, weapon, build, target, aoe, rules: RulesUsed::default() };
    let mut notes = Vec::new();
    let mut t = collect(&mut ctx, mods);
    let timing = timing(&mut ctx, &t);
    if weapon.magazine.as_ref().is_some_and(|m| m.value <= 0.0) {
        notes.push(format!(
            "{} has no magazine in the data: it fires without reloading (Warframe energy drain is not modelled).",
            weapon.name
        ));
    }

    // 1. Base damage and Ability Strength, as the weapon's ability says.
    let strength = build.ability_strength.unwrap_or(1.0);
    let base_scale = match exalted::scaling(weapon) {
        exalted::StrengthScaling::BaseMultiplier { rule } => {
            if build.ability_strength.is_some() {
                ctx.rules.add(rule);
            }
            strength
        }
        exalted::StrengthScaling::Peacemaker => {
            ctx.rules.add("exalted.peacemaker");
            let pool = exalted::PEACEMAKER_STRENGTH_POOL * strength;
            t.base_damage += pool;
            t.applied.push(Applied {
                source: "Peacemaker".into(),
                stat: format!("+{:.0}% damage (1.5 × Ability Strength)", pool * 100.0),
                value: pool,
                condition: None,
            });
            let bursts = build.ramp_bursts.unwrap_or(exalted::PEACEMAKER_RAMP_BURSTS);
            let ramp = exalted::peacemaker_ramp(bursts);
            t.weapon_multipliers.push(("Peacemaker ramp".into(), ramp - 1.0));
            notes.push(format!(
                "Peacemaker ramp ×{ramp:.3} after {bursts} burst(s){}; fire rate shown at full ramp (it starts at 25% and reaches full after 3.5 s of firing).",
                if build.ramp_bursts.is_none() { " (sustained use: fully ramped)" } else { "" }
            ));
            1.0
        }
    };
    let base: DamageMap = ctx.attack.damage.iter().map(|(k, v)| (k.clone(), v * base_scale)).collect();
    let b = total_damage(&base);

    // 3. Physical, Tau and elements, then rounding to 1/32 of base.
    let mut physical: BTreeMap<DamageType, f64> = BTreeMap::new();
    for (dt, v) in &base {
        if dt.is_physical() {
            physical.insert(dt.clone(), v * (1.0 + t.physical.get(dt).copied().unwrap_or(0.0)));
        }
    }
    for dt in t.physical.keys() {
        if !base.contains_key(dt) {
            notes.push(format!("{dt} bonus has no effect: the attack deals no {dt}."));
        }
    }
    let contributions: Vec<Contribution> = t
        .elements
        .iter()
        .map(|(dt, v)| Contribution { damage_type: dt.clone(), amount: b * v, innate: false })
        .collect();
    let tau_last = (t.elements.iter().any(|(d, _)| *d == DamageType::Tau) || base.contains_key(&DamageType::Tau))
        && ctx.rules.alt(&ctx.build.assume, "tau.which_physical") == Some("last");
    let order: Vec<DamageType> =
        if tau_last { t.physical_order.iter().rev().cloned().collect() } else { t.physical_order.clone() };
    let combined = elements::combine(&base, &contributions, &physical, &order);
    ctx.rules.add("quantization.types");
    if !t.elements.is_empty() {
        ctx.rules.add("elements.slot_order");
        ctx.rules.add("quantization.combined");
    }
    if base.keys().any(|k| k.is_primary_element()) && !t.elements.is_empty() {
        ctx.rules.add("elements.innate_last");
        if base.keys().filter(|k| k.is_primary_element()).count() > 1 {
            ctx.rules.add("elements.innate_two");
        }
    }
    if base.keys().any(|k| k.is_secondary_element()) && !t.elements.is_empty() {
        ctx.rules.add("elements.innate_secondary");
    }
    if combined.formed.iter().any(|f| f.contains("Tau")) || t.elements.iter().any(|(d, _)| *d == DamageType::Tau) {
        ctx.rules.add("tau.combination");
        ctx.rules.add("tau.which_physical");
    }
    let quantized: DamageMap = combined
        .damage
        .iter()
        .map(|(dt, v)| (dt.clone(), quant::damage_type(*v, b)))
        .filter(|(_, v)| *v != 0.0)
        .collect();
    let unrounded: DamageMap =
        combined.damage.iter().filter(|(_, v)| **v != 0.0).map(|(d, v)| (d.clone(), *v)).collect();

    // 2, 6, 7. Base damage bonus, faction and weapon-side multipliers apply
    // to the rounded values.
    ctx.rules.add("quantization.multipliers_after");
    if t.faction != 0.0 {
        ctx.rules.add("faction.multiplier");
    }
    let weapon_mult: f64 = t.weapon_multipliers.iter().map(|(_, v)| 1.0 + v).product();
    let co = condition_overload(&mut ctx, &t, weapon_mult, &mut notes);
    let pre_crit = co.damage_factor * (1.0 + t.faction);
    let per_pellet: DamageMap = quantized.iter().map(|(k, v)| (k.clone(), v * pre_crit)).collect();
    let total_per_pellet = total_damage(&per_pellet);

    // 4. Multishot.
    ctx.rules.add("multishot.distribution");
    let multishot = attack.multishot.as_ref().map(|m| m.value).unwrap_or(1.0) * (1.0 + t.multishot);
    let arsenal_total = total_damage(&quantized) * (1.0 + t.base_damage) * multishot;

    // 8. Where the hit lands.
    let mut part = target.location.part;
    if aoe && part != Part::Body {
        ctx.rules.add("body.aoe");
        notes.push("AoE damage cannot hit weak points; treated as a body hit.".into());
        part = Part::Body;
    }
    let part_mult = if matches!(part, Part::Body | Part::Growth) { 1.0 } else { target.part_multiplier() };
    if part == Part::Head && target.location.multiplier.is_none() {
        ctx.rules.add("body.default_head");
    }
    let extra_hs = attack.extra_headshot_damage.as_ref().map(|v| v.value).unwrap_or(0.0);
    let body = match part {
        Part::Body | Part::Growth => 1.0,
        Part::Head => {
            ctx.rules.add("body.weak_point");
            ctx.rules.add("body.headshot_bonus");
            (part_mult + 1.5 * t.weak_point) * (1.0 + t.headshot + extra_hs)
        }
        Part::WeakPoint => {
            ctx.rules.add("body.weak_point");
            part_mult + t.weak_point
        }
    };
    let headcrit = part == Part::Head && target.is_headcrit();
    let headcrit_factor = if headcrit { target.location.headcrit_multiplier.unwrap_or(2.0) } else { 1.0 };

    // 5. Crits.
    ctx.rules.add("crit.chance");
    ctx.rules.add("crit.damage");
    ctx.rules.add("crit.base_quantization");
    let cc_base = attack.crit_chance.as_ref().map(|v| v.value).unwrap_or(0.0);
    let weak_point_crit = if matches!(part, Part::Head | Part::WeakPoint) { t.weak_point_crit } else { 0.0 };
    let weak_point_flat = if matches!(part, Part::Head | Part::WeakPoint) { t.weak_point_crit_flat } else { 0.0 };
    let mut crit_chance = (cc_base * (1.0 + t.crit_chance + weak_point_crit) + t.crit_chance_flat + weak_point_flat)
        * t.chance_multiplier;
    if t.crit_chance_floor > crit_chance {
        ctx.rules.add("precept.charm");
        crit_chance = t.crit_chance_floor;
    }
    let mut crit_flat = t.crit_damage_flat;
    if !aoe {
        if target.statuses.puncture > 0 {
            ctx.rules.add("status.puncture");
            crit_chance += target.statuses.puncture_crit_chance();
        }
        if target.statuses.cold > 0 {
            ctx.rules.add("status.cold");
            crit_flat += target.statuses.cold_crit_damage();
        }
    }
    let cm_base = quant::crit_multiplier(attack.crit_multiplier.as_ref().map(|v| v.value).unwrap_or(1.0));
    let mut crit_multiplier = (cm_base * (1.0 + t.crit_damage) + crit_flat) * t.crit_damage_multiplier;
    if part == Part::Growth {
        // Crystallize: crit chance is set to 300%, ignoring every other
        // modifier; hitscan hits also get twice the critical damage.
        ctx.rules.add("ability.crystallize");
        crit_chance = 3.0;
        if attack.shot_type.as_ref().is_some_and(|s| s.value == ShotType::HitScan) {
            crit_multiplier *= 2.0;
        }
    }
    ctx.rules.add("crit.tiers");
    ctx.rules.add("crit.tier_multiplier");
    if headcrit {
        ctx.rules.add("crit.headcrit");
    }
    let tiers = crit_tiers(crit_chance, t.tier_up, target.location.crit_promotion);

    // Status chance.
    ctx.rules.add("status.chance");
    let sc_base = attack.status_chance.as_ref().map(|v| v.value).unwrap_or(0.0);
    let status_chance = (sc_base * (1.0 + t.status_chance) + t.status_chance_flat) * t.chance_multiplier;
    if target.statuses.tau > 0 {
        ctx.rules.add("status.tau");
    }
    let status_chance_on_target = status_chance * target.statuses.tau_multiplier();

    // Defenses used for every damage instance.
    let defense = Defense::new(target, &t.vulnerabilities, &ctx.build.assume, &mut ctx.rules);

    let mut tier_hits = Vec::new();
    let mut expected = Expected::default();
    for &(tier, p) in &tiers {
        let m = 1.0 + f64::from(tier) * (headcrit_factor * crit_multiplier - 1.0);
        let raw: DamageMap = per_pellet.iter().map(|(k, v)| (k.clone(), v * m * body)).collect();
        let raw_total = total_damage(&raw);
        let mut layers = Layers::default();
        for (dt, v) in &raw {
            layers.add(&defense.apply(dt, *v), 1.0);
        }
        // Extra hits: the weapon hit × share × faction once more.
        let extra_hits: Vec<ExtraHit> = t
            .extra_hits
            .iter()
            .map(|(label, dt, share, forced)| {
                let r = raw_total * share * (1.0 + t.faction);
                // Its forced proc ticks on the extra hit: half of it for the
                // DoT types, with the type's mods and faction once more
                // (Toxic Lash@2833607: 200 x 0.3 x 1.3 = 78, ticking 39).
                let proc_tick = forced.then(|| {
                    ctx.rules.add("extra_hit.forced_proc");
                    let bonus = t.element_bonus.get(dt).copied().unwrap_or(0.0);
                    let tick = r * 0.5 * (1.0 + bonus) * (1.0 + t.faction) * (1.0 + t.status_damage);
                    let first =
                        if ctx.rules.alt(&ctx.build.assume, "dot.first_tick") == Some("on_proc") { 0.0 } else { 1.0 };
                    (tick, tick_count(1.0, 6.0 * (1.0 + t.status_duration), first))
                });
                ExtraHit {
                    label: label.clone(),
                    damage_type: dt.clone(),
                    raw: r,
                    damage: defense.apply(dt, r),
                    proc_tick,
                }
            })
            .collect();
        let mut with_extra = layers.clone();
        for e in &extra_hits {
            with_extra.add(&e.damage, 1.0);
        }
        expected.per_pellet.add(&with_extra, p);
        tier_hits.push(TierHit {
            tier,
            probability: p,
            crit_multiplier: m,
            raw,
            raw_total,
            health_popup: quant::popup(layers.health),
            damage: layers,
            extra_hits,
        });
    }
    ctx.rules.add("damage.popup_rounding");
    expected.per_shot.add(&expected.per_pellet, multishot);

    // Status procs, DoT and Blast.
    let status = status_report(
        &mut ctx,
        &StatusInputs {
            quantized: &quantized,
            unrounded: &unrounded,
            status_chance: status_chance_on_target,
            multishot,
            seed_base: b * pre_crit * body,
            status_damage: t.status_damage,
            status_duration: t.status_duration,
            faction: t.faction,
            element_bonus: &t.element_bonus,
            tiers: &tiers,
            tier_multiplier: &|tier| 1.0 + f64::from(tier) * (headcrit_factor * crit_multiplier - 1.0),
            defense: &defense,
        },
    );
    expected.status_damage_per_shot =
        status.dots.iter().map(|d| d.per_shot).sum::<f64>() + status.blast.as_ref().map(|b| b.per_shot).unwrap_or(0.0);
    expected.total_health_per_shot = expected.per_shot.health + expected.status_damage_per_shot;

    HitReport {
        weapon: weapon.name.clone(),
        attack: attack.name.clone(),
        modded: ModdedStats {
            base_damage: b,
            quantized,
            base_damage_bonus: t.base_damage,
            faction_bonus: t.faction,
            damage_per_pellet: per_pellet,
            total_per_pellet,
            arsenal_total,
            multishot,
            crit_chance,
            crit_multiplier,
            crit_multiplier_base: cm_base,
            status_chance,
            status_chance_on_target,
            status_damage: t.status_damage,
            status_duration: t.status_duration,
            elements_formed: combined.formed,
            timing,
            condition_overload: co,
        },
        location: LocationReport { part, multiplier: body, headcrit },
        tiers: tier_hits,
        expected,
        status,
        applied: t.applied,
        inactive: t.inactive,
        unused: t.unused,
        notes,
        rules: ctx.rules.report(&ctx.build.assume),
    }
}

/// Crit tier distribution: (tier, probability).
pub fn crit_tiers(crit_chance: f64, tier_up: f64, promotion: u32) -> Vec<(u32, f64)> {
    let mut base: Vec<(u32, f64)> = if crit_chance <= 0.0 {
        vec![(0, 1.0)]
    } else {
        let floor = crit_chance.floor();
        let frac = crit_chance - floor;
        vec![(floor as u32, 1.0 - frac), (floor as u32 + 1, frac)]
    };
    if tier_up > 0.0 {
        let p = tier_up.clamp(0.0, 1.0);
        base = base
            .into_iter()
            .flat_map(|(k, q)| if k == 0 { vec![(0, q)] } else { vec![(k, q * (1.0 - p)), (k + 1, q * p)] })
            .collect();
    }
    let mut merged: BTreeMap<u32, f64> = BTreeMap::new();
    for (k, q) in base {
        if q > 0.0 {
            *merged.entry(k + promotion).or_default() += q;
        }
    }
    merged.into_iter().collect()
}

/// Target-side handling of one damage instance.
struct Defense<'a> {
    target: &'a Target,
    vulnerabilities: &'a [Vulnerability],
    armor_multiplier: f64,
    armored: bool,
    /// Faction type modifiers apply to shields and Overguard.
    shield_type_mod: bool,
    viral: f64,
    magnetic: f64,
}

impl<'a> Defense<'a> {
    fn new(
        target: &'a Target,
        vulnerabilities: &'a [Vulnerability],
        assume: &BTreeMap<String, String>,
        rules: &mut RulesUsed,
    ) -> Self {
        rules.add("defense.type_modifier");
        rules.add("defense.shields");
        let mut additive = false;
        if target.armor > 0.0 {
            rules.add("defense.armor");
            rules.add("defense.armor_min_one");
            if target.armor_strip > 0.0 || target.statuses.corrosive > 0 || target.statuses.heat {
                additive = rules.alt(assume, "defense.armor_strip") == Some("additive");
            }
            if target.statuses.corrosive > 0 {
                rules.add("status.corrosive");
            }
            if target.statuses.heat {
                rules.add("status.heat");
            }
        }
        let shield_type_mod =
            !(target.faction.is_some() && rules.alt(assume, "defense.shield_modifier") == Some("health_only"));
        rules.add("defense.overguard");
        if target.statuses.viral > 0 {
            rules.add("status.viral");
        }
        if target.statuses.magnetic > 0 {
            rules.add("status.magnetic");
        }
        Defense {
            target,
            vulnerabilities,
            armor_multiplier: target.armor_multiplier_with(additive),
            armored: target.net_armor_with(additive) > 0.0,
            shield_type_mod,
            viral: target.statuses.viral_multiplier(),
            magnetic: target.statuses.magnetic_multiplier(),
        }
    }

    fn vulnerability(&self, dt: &DamageType) -> f64 {
        let mut groups: BTreeMap<&str, f64> = BTreeMap::new();
        let mut product = 1.0;
        for v in self.vulnerabilities {
            if v.damage_type.as_ref().is_some_and(|d| d != dt) {
                continue;
            }
            match &v.group {
                Some(g) => *groups.entry(g.as_str()).or_default() += v.value,
                None => product *= 1.0 + v.value,
            }
        }
        product * groups.values().map(|s| 1.0 + s).product::<f64>()
    }

    fn apply(&self, dt: &DamageType, amount: f64) -> Layers {
        let cinematic = *dt == DamageType::Cinematic;
        let type_mod = if cinematic { 1.0 } else { self.target.type_modifier(dt) };
        let v = amount * self.vulnerability(dt) * type_mod;
        let ignores_armor = cinematic || *dt == DamageType::True;
        let mut health = if self.armored && !ignores_armor {
            let reduced = v * self.armor_multiplier;
            if v > 0.0 {
                reduced.max(1.0)
            } else {
                reduced
            }
        } else {
            v
        };
        health *= self.viral;
        let toxin = *dt == DamageType::Toxin;
        let sv = if self.shield_type_mod || type_mod == 0.0 { v } else { v / type_mod };
        Layers {
            health,
            shield: if toxin { 0.0 } else { sv * self.magnetic },
            shield_bypass: if toxin { health } else { 0.0 },
            overguard: sv * self.magnetic,
        }
    }
}

/// Damage one instance deals to each layer of `target`, with the build's
/// vulnerability buffs: the same defense step the calculator uses. The
/// simulator calls it for DoT ticks and area damage at the time they land.
pub fn defend(target: &Target, build: &Build, damage_type: &DamageType, amount: f64) -> Layers {
    let vulns: Vec<Vulnerability> = build
        .buffs
        .iter()
        .filter_map(|b| match &b.kind {
            BuffKind::Vulnerability { group, damage_type } => {
                Some(Vulnerability { group: group.clone(), damage_type: damage_type.clone(), value: b.value })
            }
            _ => None,
        })
        .collect();
    let mut rules = RulesUsed::default();
    Defense::new(target, &vulns, &build.assume, &mut rules).apply(damage_type, amount)
}

struct StatusInputs<'a> {
    quantized: &'a DamageMap,
    /// The same damage before 1/32 rounding.
    unrounded: &'a DamageMap,
    status_chance: f64,
    multishot: f64,
    /// Modded base damage × base bonus × faction × weapon multipliers × body part.
    seed_base: f64,
    status_damage: f64,
    status_duration: f64,
    faction: f64,
    element_bonus: &'a BTreeMap<DamageType, f64>,
    tiers: &'a [(u32, f64)],
    tier_multiplier: &'a dyn Fn(u32) -> f64,
    defense: &'a Defense<'a>,
}

fn has_status(dt: &DamageType) -> bool {
    !matches!(dt, DamageType::True | DamageType::Cinematic | DamageType::Other(_))
}

fn status_report(ctx: &mut Ctx, s: &StatusInputs) -> StatusReport {
    let mut r = StatusReport::default();
    ctx.rules.add("status.distribution");
    let source = if ctx.rules.alt(&ctx.build.assume, "status.distribution_quantized") == Some("unrounded") {
        s.unrounded
    } else {
        s.quantized
    };
    let weights: Vec<(&DamageType, f64)> =
        source.iter().filter(|(k, v)| has_status(k) && **v > 0.0).map(|(k, v)| (k, *v)).collect();
    let total: f64 = weights.iter().map(|(_, v)| v).sum();
    let mut per_type: BTreeMap<DamageType, f64> = BTreeMap::new();
    if total > 0.0 {
        for (dt, w) in &weights {
            let share = w / total;
            per_type.insert((*dt).clone(), s.status_chance * share);
            r.odds.push(ProcOdds {
                damage_type: (*dt).clone(),
                share,
                per_pellet: s.status_chance * share,
                per_shot: s.status_chance * share * s.multishot,
            });
        }
    }
    for f in &ctx.attack.forced_procs {
        ctx.rules.add("status.forced");
        r.forced.push(f.clone());
        let dt = DamageType::parse_name(f);
        if has_status(&dt) {
            *per_type.entry(dt).or_default() += 1.0;
        }
    }
    r.procs_per_pellet = per_type.values().sum();
    r.procs_per_shot = r.procs_per_pellet * s.multishot;

    let seed = |tier: u32| s.seed_base * (s.tier_multiplier)(tier) * (1.0 + s.status_damage);
    let duration = 6.0 * (1.0 + s.status_duration);
    // Status DoTs tick once per second, first tick after 1 s (or on proc).
    let first = if per_type.keys().any(|d| {
        matches!(
            d,
            DamageType::Slash | DamageType::Heat | DamageType::Electricity | DamageType::Toxin | DamageType::Gas
        )
    }) && ctx.rules.alt(&ctx.build.assume, "dot.first_tick") == Some("on_proc")
    {
        0.0
    } else {
        1.0
    };
    let ticks = tick_count(1.0, duration, first);
    for (dt, procs) in &per_type {
        let (coef, tick_type, bonus) = match dt {
            DamageType::Slash => (0.35f32, DamageType::Cinematic, 0.0),
            DamageType::Heat | DamageType::Electricity | DamageType::Toxin | DamageType::Gas => {
                (0.5f32, dt.clone(), s.element_bonus.get(dt).copied().unwrap_or(0.0))
            }
            _ => continue,
        };
        ctx.rules.add("dot.tick");
        ctx.rules.add("dot.seed");
        ctx.rules.add("dot.ticks");
        if s.faction != 0.0 {
            ctx.rules.add("faction.dot_twice");
        }
        if bonus != 0.0 {
            ctx.rules.add("dot.element_bonus");
        }
        if *dt == DamageType::Slash {
            ctx.rules.add("dot.slash_cinematic");
        }
        if !s.defense.vulnerabilities.is_empty() {
            ctx.rules.add("vulnerability.dot");
        }
        let m = (1.0 + bonus as f32) * (1.0 + s.faction as f32);
        let mut by_tier = Vec::new();
        let mut per_tick = 0.0;
        for &(tier, p) in s.tiers {
            let tick = f64::from(dot_tick(seed(tier) as f32, coef, m));
            let health = s.defense.apply(&tick_type, tick).health;
            per_tick += p * health;
            by_tier.push((tier, tick, health));
        }
        let per_proc = per_tick * f64::from(ticks);
        r.dots.push(DotReport {
            damage_type: dt.clone(),
            tick_type,
            ticks,
            duration,
            tick_by_tier: by_tier,
            per_proc,
            per_shot: per_proc * procs * s.multishot,
        });
    }
    if let Some(procs) = per_type.get(&DamageType::Blast) {
        ctx.rules.add("blast.stacks");
        let mut stored = Vec::new();
        let (mut expiry, mut det) = (0.0, 0.0);
        for &(tier, p) in s.tiers {
            let h = seed(tier) as f32;
            stored.push((tier, f64::from(h)));
            let e = f64::from((0.3f32 * h).max(1.0));
            expiry += p * s.defense.apply(&DamageType::Blast, e).health;
            det += p * f64::from(3.0f32 * h);
        }
        r.blast = Some(BlastReport {
            stored_by_tier: stored,
            expiry_per_proc: expiry,
            detonation_per_stack: det,
            stack_cap: if ctx.target.boss { 4 } else { 10 },
            per_shot: expiry * procs * s.multishot,
        });
    }
    r
}

/// Ticks a DoT deals: floor(rate × (duration − delay)) + 1 (`dot.ticks`).
pub fn tick_count(rate: f64, duration: f64, delay: f64) -> u32 {
    if duration < delay {
        return 0;
    }
    (rate * (duration - delay)).floor() as u32 + 1
}

/// One DoT tick in binary32: max(1, (1 + seed) × C) × M.
pub fn dot_tick(seed: f32, coefficient: f32, m: f32) -> f32 {
    ((1.0 + seed) * coefficient).max(1.0) * m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_split_on_fraction() {
        assert_eq!(crit_tiers(0.0, 0.0, 0), vec![(0, 1.0)]);
        let t = crit_tiers(1.25, 0.0, 0);
        assert_eq!(t, vec![(1, 0.75), (2, 0.25)]);
        assert_eq!(crit_tiers(2.0, 0.0, 0), vec![(2, 1.0)]);
        // A tier-up chance only raises crits.
        let t = crit_tiers(0.5, 0.3, 0);
        assert_eq!(t.len(), 3);
        assert!((t[2].1 - 0.15).abs() < 1e-12);
        assert_eq!(crit_tiers(0.0, 0.0, 1), vec![(1, 1.0)]);
    }
}
