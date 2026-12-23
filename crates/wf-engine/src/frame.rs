//! A Warframe in a build: its mods, arcanes, shards and Helminth swap, and
//! the ability stats they add up to.
//!
//! ```json
//! "frame": { "warframe": "Mesa",
//!            "mods": ["Umbral Intensify", "Intensify", "Primed Flow", "Streamline"],
//!            "shards": ["+10% Ability Strength"],
//!            "helminth": {"replaces": "Shatter Shield", "ability": "Roar"},
//!            "casts": ["Roar", "Shooting Gallery", {"ability": "Peacemaker", "mode": "channel"}] }
//! ```

use crate::build::BuildMod;
use crate::calc::ResolvedMod;
use crate::rules::RulesUsed;
use serde::{Deserialize, Serialize};
use wf_core::modtext::parse_rank;
use wf_core::{Ability, DamageType, Mod, Stat, Warframe};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameBuild {
    pub warframe: String,
    #[serde(default)]
    pub mods: Vec<BuildMod>,
    /// Warframe arcanes. Only their constant stats count here; triggered
    /// effects need the simulator.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arcanes: Vec<BuildMod>,
    /// Archon shards and other flat bonuses, in the game's wording
    /// ("+10% Ability Strength"). Read by the mod text parser.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shards: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub helminth: Option<HelminthSwap>,
    /// Abilities the player casts in the fight, in priority order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub casts: Vec<CastPlan>,
    /// Gauss's battery level the player keeps (0 to 1) for abilities that
    /// scale with it; absent: `GAUSS_BATTERY` (`realism.gauss_battery`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery: Option<f64>,
}

/// The battery level Gauss keeps when the build sets none: an estimate of
/// real play between sprints and casts (`realism.gauss_battery`).
pub const GAUSS_BATTERY: f64 = 0.75;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HelminthSwap {
    /// The frame's own ability the subsumed one takes the place of.
    pub replaces: String,
    pub ability: String,
}

/// `"Roar"` or `{"ability": "Peacemaker", "mode": "channel"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "CastPlanIn")]
pub struct CastPlan {
    pub ability: String,
    pub mode: CastMode,
    /// Which form of the ability (Reservoirs: "Haste", "Shock", "Vitality").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CastPlanIn {
    Name(String),
    Full {
        ability: String,
        #[serde(default)]
        mode: Option<CastMode>,
        #[serde(default)]
        variant: Option<String>,
    },
}

impl From<CastPlanIn> for CastPlan {
    fn from(c: CastPlanIn) -> Self {
        match c {
            CastPlanIn::Name(ability) => CastPlan { ability, mode: CastMode::default(), variant: None },
            CastPlanIn::Full { ability, mode, variant } => {
                CastPlan { ability, mode: mode.unwrap_or_default(), variant }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastMode {
    /// Cast at the start and again whenever the effect runs out.
    #[default]
    KeepUp,
    /// Cast once at the start.
    Once,
    /// Toggle on and keep it on while energy lasts (Peacemaker, Razorwing).
    Channel,
}

/// Ability stats and pools after mods, as the arsenal shows them (1.0 =
/// 100%).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FrameStats {
    pub strength: f64,
    pub duration: f64,
    pub range: f64,
    pub efficiency: f64,
    pub casting_speed: f64,
    pub energy_max: f64,
    pub health: f64,
    pub shield: f64,
    pub armor: f64,
    /// Health, shields (rank 30) and armor before mods.
    pub base_health: f64,
    pub base_shield: f64,
    pub base_armor: f64,
    /// Gauss's battery level, 0 to 1 (`realism.gauss_battery`).
    pub battery: f64,
    /// Energy per second from the build's mods (Energy Siphon, Energy
    /// Nexus); Warframes have no other passive regeneration (`frame.energy_regen`).
    pub energy_regen: f64,
    /// Where each bonus came from: (source, stat, value).
    pub sources: Vec<(String, String, f64)>,
    /// Ability Strength that counts for one ability slot only (index 0-3):
    /// Precision Intensify's "+90% Ability Strength for your 4th Ability".
    #[serde(default)]
    pub slot_strength: [f64; 4],
    /// Health per second (Azure Archon Shard), flat.
    #[serde(default)]
    pub health_regen: f64,
    /// A shield gate of fixed length, whatever was replenished (Catalyzing Shields).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_gate: Option<f64>,
    /// Adaptation: resistance gained per hit to its damage type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adaptation: Option<Adaptation>,
    /// Mods and arcanes that act on orb pickups.
    #[serde(default, skip_serializing_if = "OrbMods::is_none")]
    pub orbs: OrbMods,
}

/// What orb pickups do beyond their own value (`orb.mods`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct OrbMods {
    /// Equilibrium@2821745: a health orb gives this share of its value as
    /// energy, an energy orb as health (rounded down).
    #[serde(default)]
    pub equilibrium: f64,
    /// Arcane Energize@2787392: on an energy orb, `chance` of `energy` more,
    /// then `cooldown` seconds before it can again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energize: Option<Energize>,
    /// Health Conversion@2832663: each health orb adds `armor`, up to
    /// `stacks`; health damage takes a stack `seconds` later.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health_conversion: Option<HealthConversion>,
}

impl OrbMods {
    pub fn is_none(&self) -> bool {
        *self == OrbMods::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Energize {
    pub chance: f64,
    pub energy: f64,
    pub cooldown: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HealthConversion {
    pub armor: f64,
    pub stacks: u32,
    pub seconds: f64,
}

/// Reads the orb effects from mod and arcane text at their rank.
pub fn orb_mods(texts: &[(String, String)], rules: &mut RulesUsed) -> OrbMods {
    let mut o = OrbMods::default();
    for (name, raw) in texts {
        let t = raw.replace(['\r', '\n'], " ");
        let lower = t.to_ascii_lowercase();
        if lower.contains("health pickups give") {
            o.equilibrium += number_after(&t, "pickups give +").unwrap_or(0.0) / 100.0;
            rules.add("orb.equilibrium");
        } else if lower.contains("on energy pickup") && lower.contains("replenish") {
            o.energize = Some(Energize {
                chance: number_before(&t, "% chance").unwrap_or(0.0) / 100.0,
                energy: number_after(&t, "replenish ").unwrap_or(0.0),
                cooldown: number_before(&t, "s cooldown").unwrap_or(0.0),
            });
            rules.add("orb.energize");
        } else if lower.contains("health orbs grant") {
            o.health_conversion = Some(HealthConversion {
                armor: number_after(&t, "orbs grant ").unwrap_or(0.0),
                stacks: number_after(&t, "up to ").unwrap_or(1.0) as u32,
                seconds: number_after(&t, "stack after ").unwrap_or(3.0),
            });
            rules.add("orb.health_conversion");
        } else {
            continue;
        }
        let _ = name;
    }
    o
}

fn number_before(text: &str, key: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    let head = &text[..lower.find(key)?];
    let start = head.rfind(|c: char| !(c.is_ascii_digit() || c == '.')).map(|i| i + 1).unwrap_or(0);
    head[start..].parse().ok()
}

/// Adaptation@2833907: each hit adds `per_hit` resistance to the hit's
/// largest damage type, up to `cap`; every hit of that type refreshes its
/// `seconds`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Adaptation {
    pub per_hit: f64,
    pub seconds: f64,
    pub cap: f64,
}

impl FrameStats {
    /// The stats an ability in slot `i` (0-3) is cast with: slot-only
    /// Ability Strength added (`frame.slot_strength`).
    pub fn for_slot(&self, i: usize) -> FrameStats {
        let extra = self.slot_strength.get(i).copied().unwrap_or(0.0);
        if extra == 0.0 {
            return self.clone();
        }
        FrameStats { strength: self.strength + extra, ..self.clone() }
    }

    /// Energy an ability costs to cast (Ability Efficiency page: between
    /// 25% and 175% of the base cost).
    pub fn cost(&self, base: f64) -> f64 {
        base * (2.0 - self.efficiency).clamp(0.25, 1.75)
    }

    /// Energy per second a channelled ability drains (Ability Efficiency
    /// page: base × max((2 − efficiency) / duration, 25%)).
    pub fn drain(&self, base: f64) -> f64 {
        base * ((2.0 - self.efficiency) / self.duration.max(1e-9)).max(0.25)
    }
}

/// One of the frame's four slots after a Helminth swap.
#[derive(Debug, Clone, Serialize)]
pub struct SlotAbility {
    pub ability: Ability,
    /// Subsumed through the Helminth (uses the Helminth values).
    pub helminth: bool,
    /// The form cast (a cast plan's `variant`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedFrame {
    pub warframe: Warframe,
    pub abilities: Vec<SlotAbility>,
    pub stats: FrameStats,
    pub casts: Vec<CastPlan>,
    /// What each planned cast does, in `casts` order.
    pub outcomes: Vec<CastOutcome>,
    pub notes: Vec<String>,
    /// Mod and arcane lines with conditions the fight drives on weapons
    /// (Vigorous Swap's "On Equip").
    #[serde(skip)]
    pub weapon_lines: Vec<ResolvedMod>,
}

impl ResolvedFrame {
    pub fn slot(&self, name: &str) -> Option<&SlotAbility> {
        self.abilities.iter().find(|s| s.ability.name.eq_ignore_ascii_case(name))
    }
}

/// Umbral Set (wiki, Umbral Set@2813624): with 2 or 3 equipped, Intensify
/// gains 25% / 75%, Vitality and Fiber 30% / 80%.
pub fn umbral_bonus(mod_name: &str, equipped: usize) -> f64 {
    let intensify = mod_name.eq_ignore_ascii_case("Umbral Intensify");
    match (equipped, intensify) {
        (0 | 1, _) => 1.0,
        (2, true) => 1.25,
        (2, false) => 1.3,
        (_, true) => 1.75,
        (_, false) => 1.8,
    }
}

/// Health, shield and energy a Warframe gains by rank 30 (wiki, Warframes:
/// +100 Health, +100 Shields, +50 Energy; frames with other rank-up
/// bonuses are listed there as exceptions).
pub const RANK30_HEALTH: f64 = 100.0;
pub const RANK30_SHIELD: f64 = 100.0;
pub const RANK30_ENERGY: f64 = 50.0;

/// What casting an ability does, as its script says: costs after the
/// frame's stats, and the buffs it gives.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CastOutcome {
    pub ability: String,
    pub helminth: bool,
    /// Energy to cast, after Efficiency.
    pub cost: f64,
    /// Energy per second while on, after Efficiency and Duration
    /// (channelled abilities).
    pub drain: Option<f64>,
    /// Seconds the player cannot fire, after Casting Speed.
    pub cast_time: f64,
    pub effects: Vec<TimedBuff>,
    /// Recasting while active refreshes it; otherwise it cannot be recast
    /// until it ends.
    pub refreshable: bool,
    /// The Exalted weapon a channelled ability gives.
    pub exalted_weapon: Option<String>,
    /// Multiplies energy income while active (Nourish).
    pub energy_multiplier: Option<(f64, f64)>,
    /// Stays until the fight ends without draining energy (an object the
    /// player keeps using, like a Reservoir: `frame.placed`).
    pub placed: bool,
    /// What the cast does to enemies.
    pub enemy: Vec<EnemyEffect>,
    /// What the cast does for the player's survival.
    pub defense: Vec<Defense>,
    /// Buffs that grow with what happens in the fight (Vex Armor, Covenant).
    pub grows: Vec<Grow>,
    /// Each attack of `exalted_weapon` is one cast of this ability: it costs
    /// `cost` energy and takes `cast_time` (Whipclaw). The value is the
    /// radius it hits around its target (0: the target only).
    pub weapon_attack: Option<f64>,
    /// How the cast plays out beyond its effects (one-handed, heat, sacrifice, wall).
    pub casting: Casting,
    pub rules: Vec<&'static str>,
    pub notes: Vec<String>,
}

/// How a cast plays out in the fight beyond what it gives (ability realism).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Casting {
    /// A one-handed action: the player keeps firing while casting
    /// (`frame.one_handed`).
    #[serde(default)]
    pub one_handed: bool,
    /// Changes the heat of a heat-building defense (Immolation): its heat
    /// rate, and a share of the heat taken at once.
    #[serde(default)]
    pub heat: Option<HeatChange>,
    /// Lasts `base` + `per_shield` x the shields (and overshields) it
    /// sacrifices at the cast, at most `max` s; shields drop to 0 (Penance).
    #[serde(default)]
    pub sacrifice: Option<Sacrifice>,
    /// A wall placed `distance` m in front of the player (towards the
    /// nearest enemy), `width` m wide: the cast's weapon buffs apply only to
    /// non-melee hits on enemies seen through it (Electric Shield).
    #[serde(default)]
    pub wall: Option<Wall>,
    /// While on, the player cannot fire guns (melee still works): Spectral
    /// Scream holsters Chroma's weapons.
    #[serde(default)]
    pub holsters: bool,
    /// Costs `energy` (after Efficiency) per enemy its strike or mark
    /// reaches, for at most `cap` enemies, instead of a fixed cost (Inferno).
    #[serde(default)]
    pub per_target: Option<PerTarget>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerTarget {
    pub energy: f64,
    pub cap: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeatChange {
    /// Added to the heat rate (fraction of the bar per second).
    #[serde(default)]
    pub rate: f64,
    /// Share of the current heat removed at the cast.
    #[serde(default)]
    pub take: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sacrifice {
    pub base: f64,
    pub per_shield: f64,
    pub max: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wall {
    pub width: f64,
    pub distance: f64,
}

/// Damage of one type from an ability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypedDamage {
    #[serde(rename = "type")]
    pub damage_type: DamageType,
    pub damage: f64,
}

/// What a cast does to enemies. Distances are from the player.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EnemyEffect {
    /// A mark on every enemy within `radius` when the cast lands (or when
    /// a wave reaches it), lasting `seconds`.
    Mark(Mark),
    /// Damage once, at the cast, to every enemy within `radius`.
    Strike {
        hits: Vec<TypedDamage>,
        radius: f64,
        /// Each hit procs its own type (100% status for that type).
        #[serde(default)]
        procs: bool,
        /// Only enemies inside a cone this many degrees wide, aimed at the
        /// nearest enemy (0: all around; `ability.cone`).
        #[serde(default)]
        cone: f64,
    },
    /// Damage every `every` seconds to the `targets` nearest enemies within
    /// `radius`, for `seconds` or `count` pulses (Shock Mote, Null Star).
    Pulse {
        hit: TypedDamage,
        every: f64,
        targets: u32,
        radius: f64,
        seconds: f64,
        #[serde(default)]
        count: Option<u32>,
        /// Chance of a proc of the hit's type.
        #[serde(default)]
        status_chance: f64,
        /// Damage times this on infected enemies (Miasma on Spores; 0 = 1).
        #[serde(default)]
        infected_multiplier: f64,
        /// Each hit adds this to the damage of every later hit (Prism's
        /// +25%; the bonus counts the hit itself).
        #[serde(default)]
        ramp: f64,
        /// Only enemies inside a cone this many degrees wide, aimed at the
        /// nearest enemy (0: all around; `ability.cone`).
        #[serde(default)]
        cone: f64,
        /// Damage times 1 + this x the heat of a heat-building defense at the
        /// cast (Inferno's rings: up to +100% at full Immolation heat).
        #[serde(default)]
        heat_bonus: f64,
        /// Each enemy hit also sends the hit on to one other enemy within
        /// this many metres of it (Spectral Scream's 10 m stream).
        #[serde(default)]
        chain: f64,
        /// The damage comes from every enemy carrying this cast's mark, to
        /// every enemy within this many metres of it, itself included
        /// (Inferno's rings of fire); `targets` and `radius` are then unused.
        #[serde(default)]
        around_marked: f64,
    },
    /// While on (`seconds`), each weapon hit sends hits at the enemy the
    /// weapon hit, at most once per `every` seconds (Prismatic Gem).
    Beam {
        hits: Vec<TypedDamage>,
        every: f64,
        seconds: f64,
        #[serde(default)]
        procs: bool,
    },
    /// An infection on the nearest enemy in `range` that spreads when its
    /// hosts die (Spores, `ability.infection`).
    Infect(Infect),
    /// While on, weapon hits on an infected enemy spread its infection as a
    /// death would (Toxic Lash bursting Spores).
    Burst { seconds: f64 },
    /// Holograms that copy the player's weapon hits (Hall of Mirrors): each
    /// of `count` deals `share` of the hit, with crit and status chance
    /// cut by the same share while it is under 1. Melee weapons use
    /// `melee_count` and `melee_share` when given.
    Clones {
        count: u32,
        share: f64,
        #[serde(default)]
        melee_count: Option<u32>,
        #[serde(default)]
        melee_share: Option<f64>,
        seconds: f64,
        /// Crit and status chance stay whole whatever the share (Celestial
        /// Twin uses the player's mods at a damage multiplier).
        #[serde(default)]
        keep_chances: bool,
        /// An AI ally rather than a copy: it repeats only the share of hits a
        /// summon spends attacking (`companion.attack_rate`).
        #[serde(default)]
        summon: bool,
    },
}

/// Spores: every spore deals the current damage per second to its host;
/// the damage grows each second by `growth` per infected enemy (up to
/// `growth_cap` enemies) and decays when no enemy is infected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Infect {
    #[serde(rename = "type")]
    pub damage_type: DamageType,
    /// Damage per second per spore at the start.
    pub dps: f64,
    #[serde(default)]
    pub growth: f64,
    #[serde(default)]
    pub growth_cap: u32,
    /// Chance per spore per tick of a proc of `type`.
    #[serde(default)]
    pub status_chance: f64,
    /// Spores on the first host.
    pub spores: u32,
    /// How far from the player the first host can be.
    pub range: f64,
    /// A dying host gives one spore to every enemy within this radius.
    pub spread_radius: f64,
    /// Most spores an enemy carries from spreading.
    pub spread_max: u32,
    /// Share of the damage lost at once when no enemy is infected.
    #[serde(default)]
    pub reset_decay: f64,
    /// Share of the damage lost every `decay_every` s after that, down to `dps`.
    #[serde(default)]
    pub decay: f64,
    #[serde(default = "half")]
    pub decay_every: f64,
}

fn half() -> f64 {
    0.5
}

/// A buff that grows with what happens to the player (`ability.grow`):
/// `base` plus so much per point of health or shields lost, per kill and
/// per point of damage absorbed, up to `cap`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grow {
    /// The weapon buff that grows (value ignored); absent with `armor`.
    #[serde(default)]
    pub buff: Option<crate::build::Buff>,
    /// Grows the Warframe's armor by this share of its base armor (Scorn).
    #[serde(default)]
    pub armor: bool,
    /// Grows the Warframe's armor by the value in armor points (Defy).
    #[serde(default)]
    pub armor_points: bool,
    #[serde(default)]
    pub base: f64,
    #[serde(default)]
    pub per_health_lost: f64,
    #[serde(default)]
    pub per_shield_lost: f64,
    #[serde(default)]
    pub per_kill: f64,
    /// Which of the player's weapon kills count: "ranged", "melee" or "any".
    #[serde(default)]
    pub kills: Option<String>,
    /// Per point of damage stopped by the cast's invulnerability (Covenant).
    #[serde(default)]
    pub per_absorbed: f64,
    pub cap: f64,
    /// Head and weak point hits get this many times the value, up to
    /// `weak_point_cap` (Covenant).
    #[serde(default)]
    pub weak_point_multiplier: f64,
    #[serde(default)]
    pub weak_point_cap: f64,
    /// Seconds it gathers before it acts (Covenant's invulnerability).
    #[serde(default)]
    pub collect: f64,
    /// Seconds it acts after gathering.
    pub seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub seconds: f64,
    pub radius: f64,
    /// An expanding wave: starts this far out and grows at `wave_speed`
    /// m/s (Molecular Prime); 0 marks everyone in range at once.
    #[serde(default)]
    pub wave_start: f64,
    #[serde(default)]
    pub wave_speed: f64,
    /// Damage vulnerability while marked (1.0 = +100%, damage ×2).
    #[serde(default)]
    pub vulnerability: f64,
    /// Explodes when it dies while marked.
    #[serde(default)]
    pub explosion: Option<Explosion>,
    /// Spreads its infection if it dies while marked, whatever kills it
    /// (Miasma and Spores).
    #[serde(default)]
    pub spread_on_death: bool,
    /// Strips this share of its armor for good (Fire Blast; 1.0 = all).
    #[serde(default)]
    pub armor_strip: f64,
    /// Releases sparks when damaged while marked (Breach Surge).
    #[serde(default)]
    pub sparks: Option<Sparks>,
    /// Hits on its growth set crit chance (Crystallize).
    #[serde(default)]
    pub growth: bool,
    /// Cannot move while marked (not while it has Overguard).
    #[serde(default)]
    pub immobilize: bool,
    /// Cannot attack the player while marked (blinded, held: `ability.disarm`).
    #[serde(default)]
    pub disarm: bool,
    /// Acts this much slower while marked (0.5 = attacks half as often).
    #[serde(default)]
    pub slow: f64,
    /// Marks at most this many enemies, nearest first (0: every one in range).
    #[serde(default)]
    pub targets: u32,
    /// Only enemies inside a cone this many degrees wide, aimed at the
    /// nearest enemy (0: all around).
    #[serde(default)]
    pub cone: f64,
    /// Only enemies inside a strip this many metres wide running from the
    /// player toward the nearest enemy, out to `radius`; it widens to twice
    /// this at the far end (Condemn 2.5; 0: no strip; `ability.line_wave`).
    #[serde(default)]
    pub line_width: f64,
    /// Kept up by casting again while it lasts whenever an enemy in reach
    /// isn't held by it yet (Ensnare, Condemn; `ability.recast_unaffected`).
    #[serde(default)]
    pub recast_unaffected: bool,
    /// Cast again while it lasts when a new wave walks in: at least half
    /// the enemies in reach are without it (Molecular Prime,
    /// `ability.recast_wave`).
    #[serde(default)]
    pub recast_wave: bool,
    /// Not put on enemies at the cast: it holds every enemy inside its
    /// radius while the cast is on, the radius growing from `wave_start` at
    /// `wave_speed` m/s up to `radius` (Gloom; `ability.aura`).
    #[serde(default)]
    pub aura: bool,
    /// Energy per second for each enemy inside the aura, after Efficiency
    /// and Duration, for at most `drain_cap` enemies (Gloom 0.75, 10).
    #[serde(default)]
    pub drain_per_enemy: f64,
    #[serde(default)]
    pub drain_cap: u32,
    /// Takes this share of the enemy's current shields, or of its armor
    /// once it has none, and gives the player the total as shields (the
    /// excess as overshields) 0.5 s after the cast ends (Pillage;
    /// `ability.pillage`).
    #[serde(default)]
    pub pillage: f64,
    /// Armor removed while marked, a share (Terrify; adds to other strips).
    #[serde(default)]
    pub armor_reduction: f64,
    /// Damage the player deals to one enemy of this cast's marked group
    /// reaches every other one at this share (Collective Curse).
    #[serde(default)]
    pub curse: f64,
    /// A field around the marked enemy that stores weapon damage and deals
    /// it to enemies inside (Magnetize).
    #[serde(default)]
    pub field: Option<Box<Field>>,
    /// Hits of a weapon cast (Whipclaw) on it deal this many times the
    /// damage (Ensnare 2.0; 0 = no change).
    #[serde(default)]
    pub weapon_cast_multiplier: f64,
    /// A weapon cast's hit on one enemy of this cast's group reaches every
    /// other one at this share, crits and procs rolled anew (Strangledome 0.5).
    #[serde(default)]
    pub weapon_cast_share: f64,
    /// Its vulnerability does not apply to weapon-cast hits (Strangledome
    /// and Whipclaw).
    #[serde(default)]
    pub weapon_cast_immune: bool,
    /// Each second, the mark spreads to unmarked enemies within this many
    /// metres of a marked one, with a fresh duration (Inferno's rings).
    #[serde(default)]
    pub spread: f64,
    /// Pulls enemies together (Ensnare, Magnetize, Strangledome: `ability.pull`).
    #[serde(default)]
    pub pull: Option<Pull>,
}

/// A pull: enemies marked by the cast, and unmarked ones within `reach` of
/// the anchor, move at `speed` m/s until within `to` m of it. The anchor is
/// the marked enemy nearest the player, or the player with `on_player`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pull {
    pub to: f64,
    pub speed: f64,
    #[serde(default)]
    pub reach: f64,
    #[serde(default)]
    pub on_player: bool,
}

/// Magnetize's field (`ability.magnetize_field`): it stores `absorb` of the
/// damage of every player bullet that hits an enemy inside it (before
/// crits and type bonuses) and deals the stored total per second, in
/// half-second ticks, to every enemy inside, less towards its edge (down to
/// `edge` of it). If the marked enemy dies, the field explodes when it ends:
/// the explosion's damage plus the stored total for every enemy each tick hit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub radius: f64,
    pub absorb: f64,
    #[serde(rename = "type")]
    pub damage_type: DamageType,
    /// Share of the damage at the field's edge (0.5: half).
    #[serde(default = "one")]
    pub edge: f64,
    #[serde(default)]
    pub explosion: Option<Explosion>,
}

/// What a cast does for the player's survival (`ability.defense`).
/// Damage reductions are fractions (0.8 = 80% less damage).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defense {
    /// How long it lasts; absent: as long as the cast's other effects
    /// (all fight when placed or channelled).
    #[serde(default)]
    pub seconds: Option<f64>,
    /// Damage reduction at the cast, to shields and health.
    #[serde(default)]
    pub damage_reduction: f64,
    /// Charges (Null Star particles), each adding `per_charge` reduction.
    #[serde(default)]
    pub charges: u32,
    #[serde(default)]
    pub per_charge: f64,
    /// One charge leaves every `charge_every` s while an enemy is within
    /// `radius` (0: charges never leave).
    #[serde(default)]
    pub charge_every: f64,
    #[serde(default)]
    pub radius: f64,
    /// Reduction gained per kill (Preserving Shell).
    #[serde(default)]
    pub per_kill: f64,
    /// Reduction lost per second, down to `floor`.
    #[serde(default)]
    pub decay: f64,
    #[serde(default)]
    pub floor: f64,
    /// Most reduction this effect gives.
    #[serde(default)]
    pub cap: Option<f64>,
    /// Only against ranged attacks (Shatter Shield).
    #[serde(default)]
    pub ranged_only: bool,
    /// Granted once at the cast.
    #[serde(default)]
    pub overguard: f64,
    #[serde(default)]
    pub overshield: f64,
    /// Seconds of invulnerability from the cast.
    #[serde(default)]
    pub invulnerable: f64,
    /// Health restored per second while on.
    #[serde(default)]
    pub heal_per_s: f64,
    /// Flat bonuses while on.
    #[serde(default)]
    pub health_bonus: f64,
    #[serde(default)]
    pub armor_bonus: f64,
    /// Heals this share of the damage the player's weapons and abilities
    /// deal (Gloom; `ability.lifesteal`).
    #[serde(default)]
    pub lifesteal: f64,
    /// Share of enemy shots that miss while on (Razorwing's 50%); ranged
    /// attacks only (`defense.evasion`).
    #[serde(default)]
    pub evasion: f64,
    /// Enemy hits it stops outright, one charge each (Mesmer Skin); each
    /// stopped hit gives `block_invulnerable` s of invulnerability.
    #[serde(default)]
    pub blocks: u32,
    #[serde(default)]
    pub block_invulnerable: f64,
    /// Heat-building reduction (Immolation): heat rises from 0 at
    /// `heat_rate` of the bar per second, and the reduction goes linearly
    /// from `damage_reduction` (no heat) to this (full heat).
    #[serde(default)]
    pub heat_reduction: f64,
    #[serde(default)]
    pub heat_rate: f64,
    /// At full heat, energy drain grows by this per second, every second.
    #[serde(default)]
    pub heat_drain: f64,
}

impl Defense {
    /// The reduction it gives with `charges` left and a current base.
    pub fn reduction(&self, base: f64, charges: u32) -> f64 {
        let dr = base + self.per_charge * f64::from(charges);
        dr.clamp(0.0, self.cap.unwrap_or(1.0).min(1.0))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Explosion {
    #[serde(rename = "type")]
    pub damage_type: DamageType,
    pub damage: f64,
    pub radius: f64,
    /// Linear falloff at the edge (0.6 = 60% less at `radius`).
    #[serde(default)]
    pub falloff: f64,
    #[serde(default)]
    pub status_chance: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sparks {
    /// Chance per damage instance; a kill always releases one.
    pub chance: f64,
    /// Spark damage = damage dealt × multiplier (× crit multiplier).
    pub multiplier: f64,
    #[serde(rename = "type")]
    pub damage_type: DamageType,
    /// Damage multiplier of the spark's guaranteed crit (1 = no crit).
    #[serde(default = "one")]
    pub crit_multiplier: f64,
    /// Most damage one spark deals before the crit.
    #[serde(default)]
    pub cap: Option<f64>,
    /// A spark seeks another enemy this close to the marked one.
    pub radius: f64,
    #[serde(default)]
    pub status_chance: f64,
}

fn one() -> f64 {
    1.0
}

impl EnemyEffect {
    /// How long the effect lasts (0 for a one-time strike).
    pub fn lasts(&self) -> f64 {
        match self {
            EnemyEffect::Mark(m) => m.seconds,
            EnemyEffect::Strike { .. } => 0.0,
            EnemyEffect::Pulse { seconds, .. }
            | EnemyEffect::Beam { seconds, .. }
            | EnemyEffect::Burst { seconds }
            | EnemyEffect::Clones { seconds, .. } => *seconds,
            // On until no enemy is infected (the fight ends it then).
            EnemyEffect::Infect(_) => f64::INFINITY,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TimedBuff {
    pub buff: crate::build::Buff,
    /// Seconds; infinite while a channelled ability is on.
    pub duration: f64,
}

impl CastOutcome {
    /// How long the cast's effects last (the longest buff); a defense with
    /// no `seconds` lasts until its charges are spent.
    pub fn lasts(&self) -> f64 {
        if self.drain.is_some() || self.placed {
            return f64::INFINITY;
        }
        let buffs = self.effects.iter().map(|e| e.duration);
        let defense = self.defense.iter().map(|d| d.seconds.unwrap_or(f64::INFINITY));
        let grows = self.grows.iter().map(|g| g.collect + g.seconds);
        buffs.chain(self.enemy.iter().map(EnemyEffect::lasts)).chain(defense).chain(grows).fold(0.0, f64::max)
    }
}

/// The number right after `key` in `text` ("for 20s" -> 20), case ignored.
fn number_after(text: &str, key: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    let rest = &text[lower.find(key)? + key.len()..];
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

pub fn resolve_frame(
    cat: &dyn crate::resolve::Catalog,
    fb: &FrameBuild,
    rules: &mut RulesUsed,
) -> Result<ResolvedFrame, String> {
    let mut notes = Vec::new();
    let mut frames = cat.warframes(&fb.warframe);
    if frames.is_empty() {
        return Err(format!("no Warframe named {:?}", fb.warframe));
    }
    let warframe = frames.remove(0);

    // Abilities: the frame's four, one replaced through the Helminth.
    let mut abilities = Vec::new();
    for r in &warframe.abilities {
        let replaced = fb.helminth.as_ref().is_some_and(|h| h.replaces.eq_ignore_ascii_case(&r.name));
        let (name, helminth) = match (&fb.helminth, replaced) {
            (Some(h), true) => (h.ability.clone(), true),
            _ => (r.name.clone(), false),
        };
        let ability = cat
            .ability(&name)
            .ok_or_else(|| format!("no ability data for {name:?} (run `thicc sync` to import ability numbers)"))?;
        if helminth && !ability.subsumable {
            return Err(format!("{name} is not a Helminth ability"));
        }
        abilities.push(SlotAbility { ability, helminth, variant: None });
    }
    if let Some(h) = &fb.helminth {
        if !abilities.iter().any(|s| s.helminth) {
            return Err(format!("{} has no ability named {:?} to replace", warframe.name, h.replaces));
        }
        rules.add("frame.helminth_values");
    }
    for c in &fb.casts {
        if !abilities.iter().any(|s| s.ability.name.eq_ignore_ascii_case(&c.ability)) {
            return Err(format!("{} has no ability {:?} to cast", warframe.name, c.ability));
        }
    }

    // Stat lines: mods (with set bonuses), arcanes, shards.
    let mut lines: Vec<(String, ResolvedMod, f64)> = Vec::new();
    let resolve_named = |name: &str, rank: Option<u32>, arcane: bool| -> Result<(ResolvedMod, Mod, String), String> {
        let mut found: Vec<Mod> = cat
            .mods(name)
            .into_iter()
            .filter(|m| {
                if arcane {
                    m.arcane.as_deref().is_some_and(|a| a.eq_ignore_ascii_case("warframe"))
                } else {
                    m.arcane.is_none()
                        && (matches!(m.mod_type.as_deref(), Some("WARFRAME" | "AURA"))
                            || m.compat_name.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&warframe.name)))
                }
            })
            .collect();
        // The regular mod over Flawed, Beginner, Kahl and unreleased
        // ("Expert", no description) variants.
        found.sort_by_key(|m| {
            let id = m.id.as_str();
            (
                m.is_flawed || id.contains("Beginner") || id.contains("Kahl"),
                id.contains("Expert") || m.description.is_none(),
            )
        });
        let m = found
            .into_iter()
            .next()
            .ok_or_else(|| format!("no Warframe {} named {name:?}", if arcane { "arcane" } else { "mod" }))?;
        let max = m.ranks.len().saturating_sub(1) as u32;
        let r = rank.unwrap_or(max).min(max);
        let raw = m.ranks.get(r as usize).map(|x| x.raw.clone()).unwrap_or_default();
        Ok((ResolvedMod { name: m.name.clone(), rank: Some(r), stats: parse_rank(&raw) }, m, raw.join(" ")))
    };
    let mut texts: Vec<(String, String)> = Vec::new();
    let mut set_ids: Vec<Option<String>> = Vec::new();
    for bm in &fb.mods {
        match bm {
            BuildMod::Named { name, rank } => {
                let (rm, m, raw) = resolve_named(name, *rank, false)?;
                texts.push((rm.name.clone(), raw));
                set_ids.push(m.set.as_ref().map(|s| s.id.to_string()));
                lines.push((rm.name.clone(), rm, 1.0));
            }
            BuildMod::Custom { custom } => {
                set_ids.push(None);
                lines.push((
                    custom.name.clone(),
                    ResolvedMod { name: custom.name.clone(), rank: None, stats: parse_rank(&custom.lines) },
                    1.0,
                ));
            }
        }
    }
    if fb.mods.len() > 10 {
        return Err(format!("a Warframe takes 10 mods (8, aura, exilus); the build lists {}", fb.mods.len()));
    }
    // Umbral set bonus.
    for i in 0..lines.len() {
        if let Some(id) = &set_ids[i] {
            if id.contains("/Umbra/") {
                let n = set_ids.iter().filter(|s| s.as_deref() == Some(id.as_str())).count();
                lines[i].2 = umbral_bonus(&lines[i].0, n);
                if n > 1 {
                    rules.add("frame.umbral_set");
                }
            }
        }
    }
    if fb.arcanes.len() > 2 {
        return Err(format!("a Warframe takes two arcanes; the build lists {}", fb.arcanes.len()));
    }
    for a in &fb.arcanes {
        match a {
            BuildMod::Named { name, rank } => {
                let (rm, _, raw) = resolve_named(name, *rank, true)?;
                texts.push((rm.name.clone(), raw));
                lines.push((rm.name.clone(), rm, 1.0));
            }
            BuildMod::Custom { custom } => {
                lines.push((
                    custom.name.clone(),
                    ResolvedMod { name: custom.name.clone(), rank: None, stats: parse_rank(&custom.lines) },
                    1.0,
                ));
            }
        }
    }
    if !fb.shards.is_empty() {
        lines.push((
            "Shards".into(),
            ResolvedMod { name: "Shards".into(), rank: None, stats: parse_rank(&fb.shards) },
            1.0,
        ));
    }

    let (mut strength, mut duration, mut range, mut efficiency, mut casting) = (1.0, 1.0, 1.0, 1.0, 0.0);
    let (mut energy_b, mut health_b, mut shield_b, mut armor_b) = (0.0, 0.0, 0.0, 0.0);
    // Flat bonuses (Archon Shards) go on after every percentage (`frame.flat_after`).
    let (mut energy_f, mut health_f, mut shield_f, mut armor_f) = (0.0, 0.0, 0.0, 0.0);
    let mut shield_x = 1.0;
    let mut slot_strength = [0.0; 4];
    let (mut health_regen, mut fixed_gate, mut adaptation) = (0.0, None, None);
    let mut regen = 0.0;
    let mut sources = Vec::new();
    let weapon_lines: Vec<ResolvedMod> = lines
        .iter()
        .filter_map(|(_, rm, _)| {
            let stats: Vec<_> = rm
                .stats
                .iter()
                .filter(|s| s.condition.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("On Equip")))
                .cloned()
                .collect();
            (!stats.is_empty()).then(|| ResolvedMod { name: rm.name.clone(), rank: rm.rank, stats })
        })
        .collect();
    for (name, rm, mult) in &lines {
        if rm.stats.is_empty() {
            notes.push(format!("{name}: no stat the engine reads"));
        }
        if name.eq_ignore_ascii_case("Catalyzing Shields") {
            // Catalyzing Shields@2823144: the gate is 0.33/0.67/1.0/1.33 s at ranks 0-3.
            let r = rm.rank.unwrap_or(3).min(3) as usize;
            fixed_gate = Some([1.0 / 3.0, 2.0 / 3.0, 1.0, 4.0 / 3.0][r]);
            rules.add("frame.catalyzing_shields");
        }
        for s in &rm.stats {
            if let Stat::Unparsed(t) = &s.stat {
                if t.to_ascii_lowercase().starts_with("resistance to that damage type") {
                    adaptation = Some(Adaptation {
                        per_hit: s.value * mult,
                        seconds: number_after(t, "for ").unwrap_or(20.0),
                        cap: number_after(t, "up to ").map(|c| c / 100.0).unwrap_or(0.9),
                    });
                    rules.add("frame.adaptation");
                    continue;
                }
            }
            // A squad aura counts for the player too (Aura@2830230).
            let squad = s.condition.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("Squad"));
            if s.condition.is_some() && !squad {
                notes.push(format!("{name}: conditional \"{}\" not counted in frame stats", s.raw));
                continue;
            }
            if squad {
                rules.add("frame.squad_aura");
            }
            let v = s.value * mult;
            let flat = !s.percent;
            // "x0.20 Max Shield Capacity" multiplies the final value.
            let times = s.raw.trim_start().starts_with('x');
            if s.stat == Stat::AbilityStrength
                && s.qualifier.as_deref().is_some_and(|q| q.to_ascii_lowercase().contains("4th ability"))
            {
                slot_strength[3] += v;
                rules.add("frame.slot_strength");
                sources.push((name.clone(), "ability_strength (4th ability)".into(), v));
                continue;
            }
            let slot = match &s.stat {
                Stat::Shield if times => {
                    shield_x *= 1.0 + v;
                    sources.push((name.clone(), "shield (x)".into(), 1.0 + v));
                    continue;
                }
                Stat::Health if flat => &mut health_f,
                Stat::Shield if flat => &mut shield_f,
                Stat::Armor if flat => &mut armor_f,
                Stat::Energy if flat && !s.raw.contains("Energy Regen") => &mut energy_f,
                Stat::HealthRegen => &mut health_regen,
                Stat::AbilityStrength => &mut strength,
                Stat::AbilityDuration => &mut duration,
                Stat::AbilityRange => &mut range,
                Stat::AbilityEfficiency => &mut efficiency,
                Stat::CastingSpeed => &mut casting,
                // Mods read before the parser knew "Energy Regen" stored it as Energy.
                Stat::Energy if s.raw.contains("Energy Regen") => &mut regen,
                Stat::EnergyRegen => &mut regen,
                Stat::Energy => &mut energy_b,
                Stat::Health => &mut health_b,
                Stat::Shield => &mut shield_b,
                Stat::Armor => &mut armor_b,
                Stat::Unparsed(t) => {
                    notes.push(format!("{name}: \"{t}\" not understood"));
                    continue;
                }
                _ => continue,
            };
            *slot += v;
            sources.push((name.clone(), format!("{:?}", s.stat).to_ascii_lowercase(), v));
        }
    }
    rules.add("frame.rank30_stats");
    let base = |x: f64| x;
    let energy0 = base(warframe.energy.value) + RANK30_ENERGY;
    let health0 = warframe.health.value + RANK30_HEALTH;
    let shield0 = warframe.shield.value + RANK30_SHIELD;
    let stats = FrameStats {
        strength,
        duration,
        range,
        efficiency,
        casting_speed: casting,
        energy_max: energy0 * (1.0 + energy_b) + energy_f,
        health: health0 * (1.0 + health_b) + health_f,
        shield: shield0 * (1.0 + shield_b) * shield_x + shield_f,
        armor: warframe.armor.value * (1.0 + armor_b) + armor_f,
        base_health: health0,
        base_shield: shield0,
        base_armor: warframe.armor.value,
        battery: fb.battery.unwrap_or(GAUSS_BATTERY).clamp(0.0, 1.0),
        energy_regen: regen,
        sources,
        slot_strength,
        health_regen,
        fixed_gate,
        adaptation,
        orbs: orb_mods(&texts, rules),
    };
    if energy_f + health_f + shield_f + armor_f != 0.0 {
        rules.add("frame.flat_after");
    }
    rules.add("frame.cost_drain");
    let mut rf = ResolvedFrame {
        warframe,
        abilities,
        stats,
        casts: fb.casts.clone(),
        outcomes: Vec::new(),
        notes,
        weapon_lines,
    };
    for c in &fb.casts {
        let i =
            rf.abilities.iter().position(|s| s.ability.name.eq_ignore_ascii_case(&c.ability)).expect("checked above");
        let mut slot = rf.abilities[i].clone();
        slot.variant = c.variant.clone();
        let o = cat.cast(&slot, &rf.stats.for_slot(i))?;
        if c.mode == CastMode::Channel && o.drain.is_none() {
            return Err(format!("{} is not a channelled ability; cast it with mode keep_up or once", o.ability));
        }
        // A weapon cast (Whipclaw) is cast by each attack, whatever the mode.
        if c.mode == CastMode::KeepUp && o.lasts() <= 0.0 && o.weapon_attack.is_none() {
            return Err(format!("{} leaves no lasting effect to keep up; cast it with mode once", o.ability));
        }
        for r in &o.rules {
            rules.add(r);
        }
        rf.notes.extend(o.notes.iter().map(|n| format!("{}: {n}", o.ability)));
        rf.outcomes.push(o);
    }
    Ok(rf)
}

/// The build with the frame applied: Ability Strength from the frame's
/// mods (unless the build sets it) and the buffs of the casts `active`
/// says are on.
pub fn with_frame(
    build: &crate::build::Build,
    rf: &ResolvedFrame,
    active: impl Fn(usize) -> bool,
) -> crate::build::Build {
    let mut b = build.clone();
    if b.ability_strength.is_none() {
        b.ability_strength = Some(rf.stats.strength);
    }
    for (i, o) in rf.outcomes.iter().enumerate() {
        if active(i) {
            b.buffs.extend(o.effects.iter().map(|e| e.buff.clone()));
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(eff: f64, dur: f64) -> FrameStats {
        FrameStats {
            strength: 1.0,
            duration: dur,
            range: 1.0,
            efficiency: eff,
            casting_speed: 0.0,
            energy_max: 150.0,
            health: 0.0,
            shield: 0.0,
            armor: 0.0,
            base_health: 0.0,
            base_shield: 0.0,
            base_armor: 0.0,
            battery: GAUSS_BATTERY,
            energy_regen: 0.0,
            sources: vec![],
            slot_strength: [0.0; 4],
            health_regen: 0.0,
            fixed_gate: None,
            adaptation: None,
            orbs: Default::default(),
        }
    }

    #[test]
    fn cost_and_drain_follow_the_efficiency_page() {
        // Cost floor: 25% of base.
        assert_eq!(stats(1.9, 1.0).cost(100.0), 25.0);
        assert_eq!(stats(1.3, 1.0).cost(100.0), 70.0);
        assert_eq!(stats(-0.5, 1.0).cost(100.0), 175.0);
        // Peacemaker, 15/s: 130% efficiency, 150% duration -> 15 × 0.7/1.5 = 7.
        assert!((stats(1.3, 1.5).drain(15.0) - 7.0).abs() < 1e-9);
        // Drain floor: 25%.
        assert_eq!(stats(1.75, 1.0).drain(16.0), 4.0);
    }

    #[test]
    fn umbral_set_scales() {
        assert_eq!(umbral_bonus("Umbral Intensify", 3), 1.75);
        assert_eq!(umbral_bonus("Umbral Fiber", 2), 1.3);
        assert_eq!(umbral_bonus("Umbral Intensify", 1), 1.0);
    }
}
