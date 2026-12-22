//! One fight, played out event by event. Time is in seconds (f64); events
//! at the same time run in the order they were scheduled.

use crate::profile::Profile;
use crate::rng::Rng;
use crate::scaling::Scaled;
use crate::scenario::{Realism, Scenario, ScenarioKind};
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap, VecDeque};
use std::rc::Rc;
use wf_core::{DamageType, Falloff, ReloadStyle, ShotType, TriggerType, Weapon};
use wf_engine::calc::{calculate, defend, tick_count, Layers, ResolvedMod, Timing};
use wf_engine::exalted;
use wf_engine::frame::{EnemyEffect, Mark};
use wf_engine::rules::RulesUsed;
use wf_engine::{Buff, BuffKind};
use wf_engine::{Build, Location, Part, Statuses, Target};

/// Enemies are this wide for shot lines and area reach (`sim.hit_radius`).
pub const HIT_RADIUS: f64 = 0.5;
/// Punch through used per body (`punch_through.bodies`).
pub const PUNCH_PER_BODY: f64 = 0.55;
/// Seconds of firing between downtime breaks.
pub const DOWNTIME_PERIOD: f64 = 8.0;
/// Seconds to transform into Incarnon form (`timing.incarnon`).
pub const INCARNON_TRANSFORM: f64 = 1.0;
/// Speed the player closes in on a melee target at (`melee.reach`).
pub const MELEE_CLOSING_SPEED: f64 = 10.0;
/// Initial Combo regrows at this many points per second (`melee.initial_combo`).
pub const INITIAL_COMBO_REGEN: f64 = 40.0;
/// Seconds to swap between primary and secondary (`switch.time`).
pub const GUN_SWAP: f64 = 0.3;
/// Default distance for melee in a loadout without a rotation (`switch.rotation`).
pub const MELEE_WITHIN: f64 = 10.0;

// ------------------------------------------------------------------ setup

/// One enemy type in the scenario, scaled to its level.
#[derive(Debug, Clone)]
pub struct Template {
    pub scaled: Scaled,
    pub melee: bool,
    pub boss: bool,
    pub count: u32,
    /// How it attacks the player, when it has an attack in the data.
    pub gun: Option<Gun>,
}

/// One enemy type's attack on the player, already level-scaled
/// (`enemy.damage_scaling`, `enemy.fire_timing`, `enemy.melee_timing`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Gun {
    /// The wiki attack used (`Shot Damage`, `Melee Damage`).
    pub attack: String,
    /// The weapon its timing came from.
    pub weapon: Option<String>,
    /// Damage per pellet at the scenario level: non-Toxin and Toxin.
    pub other: f64,
    pub toxin: f64,
    pub pellets: u32,
    /// Seconds between shots (or swings).
    pub interval: f64,
    pub magazine: Option<u32>,
    pub reload: f64,
    pub melee: bool,
    /// Enemy AI (`enemy.aim_graph`, `enemy.burst_fire`): aim curve, shots
    /// per burst (0: until the magazine is empty), spool shots, and status
    /// chance per pellet with the damage share of each type.
    pub aim: Aim,
    pub burst: u32,
    pub spool: Option<f64>,
    pub status_chance: f64,
    pub procs: Vec<(DamageType, f64)>,
}

/// The player's defences at the start, when enemies attack.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlayerDefense {
    pub health: f64,
    pub shield: f64,
    pub armor: f64,
}

/// A mod or arcane whose stacks the fight drives (`mods.sim_triggers`).
#[derive(Debug, Clone)]
pub struct TrackerSpec {
    pub mod_name: String,
    pub trigger: Trigger,
    pub duration: Option<f64>,
    pub max_stacks: u32,
    /// Chance a trigger grants a stack (Arcane Velocity: 0.9).
    pub chance: f64,
    /// All stacks clear after this many Big Critical Hits (Secondary Enervate).
    pub reset_after_big_crits: Option<u32>,
    /// Weapons (indices into `Setup::weapons`) whose hits its stacks act on.
    pub owners: Vec<usize>,
    /// Triggered by any weapon's hits and kills (Warframe arcanes), not only
    /// its owners'.
    pub any_weapon: bool,
    /// When the timer runs out one stack goes and the timer starts again
    /// (`mods.decay_one_stack`); a new stack refreshes the timer.
    pub decay_one: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trigger {
    Kill,
    HeadKill,
    Hit,
    HeadHit,
    Reload,
    /// A hit with at least one critical pellet.
    Crit,
    /// A hit that applied this status at least once.
    Status(DamageType),
    /// A kill by a weapon of this slot: "primary", "secondary" or "melee".
    SlotKill(String),
    /// A gun swap ends (Vigorous Swap).
    Equip,
}

impl Trigger {
    pub fn parse(s: &str) -> Option<Trigger> {
        let s = s.trim().to_ascii_lowercase();
        Some(match s.as_str() {
            "on kill" => Trigger::Kill,
            "on headshot kill" | "on weak point kill" => Trigger::HeadKill,
            "on hit" => Trigger::Hit,
            "on headshot" | "on weak point hit" => Trigger::HeadHit,
            "on reload" | "on reload from empty" => Trigger::Reload,
            "on critical hit" | "on crit" => Trigger::Crit,
            "on melee kill" => Trigger::SlotKill("melee".into()),
            "on primary kill" => Trigger::SlotKill("primary".into()),
            "on secondary kill" => Trigger::SlotKill("secondary".into()),
            "on equip" => Trigger::Equip,
            _ if s.starts_with("on weak point hits") => Trigger::HeadHit,
            _ => {
                // "On Heat Status Effect", "On Heat Proc"
                let rest = s.strip_prefix("on ")?;
                let name = rest.strip_suffix(" status effect").or_else(|| rest.strip_suffix(" proc"))?;
                let dt = DamageType::parse_name(name);
                if matches!(dt, DamageType::Other(_)) {
                    return None;
                }
                Trigger::Status(dt)
            }
        })
    }
}

/// What one hit did, for the triggers that follow it.
#[derive(Debug, Default)]
struct HitOutcome {
    crit: bool,
    big_crits: u32,
    procs: Vec<DamageType>,
}

/// One weapon the player carries: [0] is the build's own.
pub struct SimWeapon {
    /// "main", or the loadout slot it came from.
    pub role: String,
    /// Its slot for kill triggers and swap times: "primary", "secondary",
    /// "melee" (Exalted weapons by what they mod as), or "archgun".
    pub slot: String,
    pub weapon: Weapon,
    pub mods: Vec<ResolvedMod>,
    pub build: Build,
    /// The attack fired (in the starting form).
    pub main_attack: usize,
    /// For Incarnon builds: the normal-form attack used while charging.
    pub normal_attack: Option<usize>,
    /// Attacks that follow a hit (explosions), by parent attack index.
    pub children: BTreeMap<usize, Vec<usize>>,
    /// The weapon ramps like Peacemaker (`exalted.peacemaker`).
    pub peacemaker: bool,
    /// Mods with `When Aiming` effects.
    pub aiming_mods: Vec<String>,
    /// Carried for its passive effects only (an arch-gun): never held.
    pub carried: bool,
    /// Melee range in metres (the export's plus Range mods), 0 for guns
    /// (`melee.range_mods`).
    pub reach: f64,
    /// Metres of `reach` that come from Range mods.
    pub reach_bonus: f64,
    /// Melee: share of damage each further enemy in one strike takes
    /// (`melee.follow_through`); `None` strikes one enemy.
    pub follow_through: Option<f64>,
    /// Melee: half-width of the strike's hitbox (`melee.hitbox`).
    pub sweep_radius: f64,
    /// Melee: base combo duration (5 s, or the weapon's own).
    pub combo_base: f64,
    /// Melee: its heavy attack, when the build does them.
    pub heavy: Option<SimHeavy>,
}

/// A melee weapon's heavy attack (`melee.heavy_attack`).
#[derive(Debug, Clone)]
pub struct SimHeavy {
    /// Index of the heavy attack added to the weapon's attacks.
    pub attack: usize,
    /// The weapon's mods with crit chance marked "x2 for Heavy Attacks"
    /// (and Rivens') counted twice (`melee.heavy_crit_twice`).
    pub mods: Vec<ResolvedMod>,
    /// Some crit chance line counts twice.
    pub crit_twice: bool,
    /// Seconds from the press to the strike (`melee.heavy_wind_up`).
    pub wind_up: f64,
    /// Share of the combo kept (`melee.heavy_efficiency`).
    pub efficiency: f64,
    /// Share of the damage with a forced Slash proc (`melee.heavy_forced_slash`).
    pub slash_share: f64,
    /// Heavy when the combo count is at least this (0: always).
    pub at: u32,
}

impl SimWeapon {
    pub fn melee(&self) -> bool {
        self.slot == "melee"
    }
}

/// One step of the rotation, resolved to a weapon index.
#[derive(Debug, Clone)]
pub struct Turn {
    pub weapon: usize,
    pub within: Option<f64>,
    pub loaded: bool,
}

/// Everything a run needs that does not change between runs.
pub struct Setup {
    /// The build's own weapon first, then the loadout's.
    pub weapons: Vec<SimWeapon>,
    /// Which weapon to hold; empty with one weapon.
    pub rotation: Vec<Turn>,
    /// Combo Duration bonuses from every weapon's mods and arcanes: flat
    /// seconds and percent (`melee.combo_duration_percent`).
    pub combo_bonus: f64,
    pub combo_pct: f64,
    /// The melee weapon's Initial Combo (`melee.initial_combo`).
    pub initial_combo: u32,
    /// The build's own (its `assume`, its frame).
    pub build: Build,
    pub templates: Vec<Template>,
    pub scenario: Scenario,
    pub realism: Realism,
    pub trackers: Vec<TrackerSpec>,
    /// The Warframe, when the build has one with casts.
    pub frame: Option<SimFrame>,
    /// Enemies attack the player, who has these defences.
    pub defense: Option<PlayerDefense>,
    /// A companion fighting alongside.
    pub companion: Option<SimCompanion>,
}

/// Share of the time a companion spends attacking (`companion.attack_rate`).
pub const COMPANION_ATTACK_SHARE: f64 = 0.7;

/// The companion side of a fight: the weapon it attacks with.
pub struct SimCompanion {
    pub name: String,
    pub weapon: Weapon,
    pub attack: usize,
    pub mods: Vec<ResolvedMod>,
    /// Its weapon's build: mods and the player's `assume`.
    pub build: Build,
    /// Precepts the fight acts on.
    pub precepts: Vec<wf_engine::precept::Precept>,
}

/// The Warframe side of a fight: its casts and energy.
pub struct SimFrame {
    pub resolved: wf_engine::ResolvedFrame,
    /// Energy per second from outside the scripts (`realism.energy_income`).
    pub income: f64,
    /// The channelled cast that gives the weapon in use (Peacemaker for
    /// the Regulators): without it on, the player cannot fire.
    pub weapon_channel: Option<usize>,
    /// The cast whose every attack is the weapon in use (Whipclaw).
    pub weapon_cast: Option<usize>,
}

/// Seconds between energy checks while a channel drains.
pub const ENERGY_TICK: f64 = 0.2;
/// A refreshable buff is recast this long before it ends (`frame.recast`).
pub const REFRESH_LEAD: f64 = 1.0;

// ------------------------------------------------------------------ output

#[derive(Debug, Clone, Serialize)]
pub struct TraceLine {
    pub t: f64,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RunResult {
    pub seed: u64,
    pub end_time: f64,
    pub first_shot: Option<f64>,
    pub burst_dps: f64,
    pub sustained_dps: f64,
    pub total_damage: f64,
    pub damage_by_source: BTreeMap<String, f64>,
    pub kills: u32,
    pub kills_per_minute: f64,
    /// Room/single target: when the last enemy died.
    pub clear_time: Option<f64>,
    /// Seconds from spawn to death, per unit name.
    pub time_to_kill: BTreeMap<String, Vec<f64>>,
    pub shots: u32,
    pub misses: u32,
    pub pellets: u64,
    /// Direct pellet damage of the main attack and its pellet count, for
    /// checking against the calculator.
    pub direct_damage: f64,
    pub direct_pellets: u64,
    pub rounds_used: f64,
    pub rounds_picked_up: f64,
    pub reloads: u32,
    pub out_of_ammo_at: Option<f64>,
    pub buff_uptime: BTreeMap<String, f64>,
    /// Time-averaged stack count per driven mod.
    pub buff_stacks: BTreeMap<String, f64>,
    /// Enemies pulled by Bind on death (`bind.pull`).
    pub bind_pulls: u32,
    /// Casts per ability.
    pub casts: BTreeMap<String, u32>,
    /// Times a channel ended because energy ran out.
    pub channel_drops: u32,
    /// What abilities did to enemies: marks, sparks, explosions, beams, pulses.
    pub ability_events: BTreeMap<String, u32>,
    /// Seconds the player could not fire for lack of energy.
    pub energy_wait: f64,
    /// Per-run ability numbers, by plain name (casting time, energy from
    /// regeneration, spores, Covenant, holograms, Magnetize, heat...).
    pub abilities: BTreeMap<String, f64>,
    pub energy_spent: f64,
    /// Damage per whole second of the fight.
    pub timeline: Vec<f64>,
    /// What enemies did to the player, when they attack.
    pub survival: Option<RunSurvival>,
    /// Enemy fire and status effects, for comparing with the game.
    pub incoming: Option<RunIncoming>,
    /// Companion attacks made, and the damage of their hits (their status
    /// ticks count under the status's own source).
    pub companion_attacks: u32,
    pub companion_damage: f64,
    /// Per weapon (by role), when the fight has more than one.
    pub weapons: BTreeMap<String, WeaponUse>,
    pub swaps: u32,
    /// Melee combo: highest count, and the multiplier averaged over time.
    pub combo_peak: u32,
    pub combo_multiplier_avg: f64,
    /// Melee light-attack strikes that connected, and the enemies they hit.
    pub swings: u32,
    pub swing_hits: u32,
    /// Melee heavy attacks made, the sum of their combo multipliers, and
    /// the damage of their hits (status ticks count under the status).
    pub heavies: u32,
    pub heavy_multiplier_sum: f64,
    pub heavy_damage: f64,
    pub trace: Vec<TraceLine>,
    #[serde(skip)]
    pub rules: Vec<&'static str>,
}

/// One weapon's share of a run.
#[derive(Debug, Clone, Default, Serialize)]
pub struct WeaponUse {
    pub damage: f64,
    pub kills: u32,
    pub shots: u32,
    /// Seconds held.
    pub held: f64,
}

/// The player's side of one run.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RunSurvival {
    pub died_at: Option<f64>,
    /// Damage taken by Overguard, shields and health together.
    pub damage_taken: f64,
    pub health_lost: f64,
    pub attacks: u32,
    pub hits: u32,
    /// Hits that did nothing: invulnerable (gate or ability).
    pub blocked: u32,
    /// Ranged hits that missed through evasion.
    pub evaded: u32,
    pub gates: u32,
    /// Hits stopped by a disarm (blinded, held enemies).
    pub disarmed: u32,
    pub lowest_health: f64,
}

// ------------------------------------------------------------------ events

#[derive(Debug)]
enum EvKind {
    Player,
    CastEnd(usize),
    EnergyTick,
    Spawn(u32),
    Land(Landing),
    DotTick(usize),
    HeatTick(usize),
    BlastFuse {
        unit: usize,
        id: u64,
    },
    /// A wave reaches an enemy: cast `cast`'s mark goes on.
    Mark {
        cast: usize,
        unit: usize,
    },
    Pulse {
        cast: usize,
        effect: usize,
        generation: u32,
    },
    Spark {
        from: usize,
        cast: usize,
        amount: f64,
    },
    /// An enemy attacks the player.
    EnemyAttack(usize),
    /// The companion attacks (or reloads, or waits for a target).
    Companion,
    /// A companion precept that buffs the player may go off.
    Precept(usize),
    /// A defensive charge (Null Star particle) may leave.
    Charge {
        cast: usize,
        effect: usize,
        generation: u32,
    },
    /// A field deals its stored damage (Magnetize, every half second).
    Field {
        cast: usize,
        generation: u32,
    },
    /// An infection deals its damage and grows (once a second).
    Infect {
        cast: usize,
        generation: u32,
    },
    /// A swap to this gun ends (On Equip effects start).
    Equip(usize),
    /// Enemy AI and the player's status effects (enemy realism).
    Incoming(AiEv),
    End,
}

#[derive(Debug)]
struct Landing {
    weapon: usize,
    attack: usize,
    unit: usize,
    part: Part,
    falloff: f64,
    /// Share of the hit's damage this unit takes: Follow Through for the
    /// second and later enemies of one melee strike, else 1; a heavy
    /// attack's combo multiplier on top.
    share: f64,
    /// A heavy attack: the combo steps it was made at (its profile sees
    /// these, not the combo it left behind).
    heavy: Option<u32>,
}

struct Ev {
    t: f64,
    seq: u64,
    kind: EvKind,
}

impl PartialEq for Ev {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Ev {}
impl PartialOrd for Ev {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Ev {
    // Reversed: BinaryHeap pops the earliest event first.
    fn cmp(&self, o: &Self) -> Ordering {
        o.t.total_cmp(&self.t).then(o.seq.cmp(&self.seq))
    }
}

// ------------------------------------------------------------------ state

#[derive(Debug, Clone, Default)]
struct HeatGroup {
    /// Raw damage per tick of all stacks together.
    raw: f64,
    end: f64,
    /// The weapon of the latest Heat proc.
    weapon: usize,
}

#[derive(Debug, Clone, Default)]
struct Strip {
    /// While Heat is on: when the ramp (re)started and from which step.
    ramp_start: f64,
    steps_at_start: u32,
    ended: Option<f64>,
    steps_at_end: u32,
    step: f64,
    recovery_step: f64,
}

#[derive(Debug, Clone)]
struct Unit {
    template: usize,
    spawn_t: f64,
    /// When the unit started walking from `pos0` (spawn, or a Bind pull)
    /// towards `dest` (`movement.rs`).
    move_t: f64,
    pos0: (f64, f64),
    dest: (f64, f64),
    speed: f64,
    stop: f64,
    health: f64,
    shield: f64,
    overguard: f64,
    alive: bool,
    dummy: bool,
    death_t: f64,
    death_pos: (f64, f64),
    /// Stacking statuses: expiry times, oldest first.
    timed: BTreeMap<DamageType, VecDeque<f64>>,
    /// Active DoT instances on this unit, per type.
    dots: BTreeMap<DamageType, u32>,
    heat: Option<HeatGroup>,
    strip: Strip,
    /// Armor stripped for good by a companion (Sharpened Claws), 0..1+.
    sundered: f64,
    /// Blast stacks: (id, H).
    blast: Vec<(u64, f64)>,
    /// Ability marks: (cast index, until).
    marks: Vec<(usize, f64)>,
    /// Rounds left in its magazine.
    rounds: u32,
    /// Where it is in its fire / hold cycle (`enemy.fire_share`).
    phase: f64,
    /// Spores on it (0: not infected), from which cast, and whether it is
    /// the infection's first host.
    spores: u32,
    spore_cast: usize,
    spore_host: bool,
    /// Who dealt its last damage, and with which weapon.
    last_src: Src,
    last_weapon: usize,
}

#[derive(Debug, Clone)]
struct Dot {
    weapon: usize,
    host: usize,
    kind: DamageType,
    tick_type: DamageType,
    raw: f64,
    left: u32,
}

#[derive(Debug, Clone, Default)]
struct Tracker {
    /// (gained, expires) per stack; untimed stacks expire at infinity.
    stacks: VecDeque<(f64, f64)>,
    covered_until: f64,
    covered: f64,
    /// Since when untimed stacks have been up.
    active_from: Option<f64>,
    /// Stack-seconds of stacks that are gone.
    stack_time: f64,
    big_crits: u32,
}

impl Tracker {
    /// Drops stacks that ran out by `t`. With `decay` (seconds), stacks go
    /// one at a time and the timer starts again for the rest.
    fn expire(&mut self, t: f64, decay: Option<f64>) {
        while let Some(&(from, until)) = self.stacks.front() {
            if until > t {
                break;
            }
            self.stack_time += until - from;
            self.stacks.pop_front();
            if let (Some(d), false) = (decay, self.stacks.is_empty()) {
                let next = until + d;
                for s in self.stacks.iter_mut() {
                    s.1 = next;
                }
                self.covered += d;
                self.covered_until = next;
            }
        }
    }

    fn drop_oldest(&mut self, t: f64) {
        if let Some((from, until)) = self.stacks.pop_front() {
            self.stack_time += until.min(t) - from;
        }
    }

    fn clear(&mut self, t: f64) {
        while !self.stacks.is_empty() {
            self.drop_oldest(t);
        }
        if let Some(from) = self.active_from.take() {
            self.covered += t - from;
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Player {
    incarnon_form: bool,
    mag: f64,
    reserve: f64,
    charges: f64,
    burst_left: u32,
    spool: u32,
    target: Option<usize>,
    retarget: bool,
    reloading: bool,
    idle: bool,
    out_of_ammo: bool,
    fire_accum: f64,
    first_shot: Option<f64>,
    first_reload: Option<f64>,
    /// Ramping weapons (Peacemaker): shots since the ramp started, and when
    /// continuous fire began and last fired.
    ramp_shots: u32,
    fire_since: f64,
    last_shot: f64,
    /// Melee: the enemy the player last closed in on.
    closed_on: Option<usize>,
}

/// Energy and casts during one run.
#[derive(Debug, Clone, Default)]
struct FrameState {
    energy: f64,
    energy_t: f64,
    /// Per cast: its effect is on until then (infinite for a channel).
    until: Vec<f64>,
    /// Per cast: seconds its effect was on (finished stretches).
    covered: Vec<f64>,
    /// Per channel: when it went on.
    since: Vec<Option<f64>>,
    casting_until: f64,
    casts: Vec<u32>,
    mult: f64,
    mult_until: f64,
    /// Per cast: pulses of an older cast stop when it is recast.
    pulse_gen: Vec<u32>,
    pulses_left: Vec<Option<u32>>,
    /// Per cast: hits its pulses have landed since the cast (Prism's ramp).
    pulse_hits: Vec<u32>,
    /// Per cast: when its beam can fire again, for the player [0] and the
    /// companion [1] (one beam per ally, `ability.gem_companion_beam`).
    beam_ready: Vec<[f64; 2]>,
    /// Per cast, per defensive effect.
    def: Vec<Vec<DefState>>,
    def_gen: Vec<u32>,
    /// Per cast: its infection (Spores), and its growing buffs.
    infect: Vec<InfectState>,
    grow: Vec<Vec<GrowState>>,
    /// Per cast: its field (Magnetize).
    fields: Vec<FieldState>,
}

/// A defensive effect's state since its last cast.
#[derive(Debug, Clone, Default)]
struct DefState {
    until: f64,
    /// Base reduction, as of `dr_t` (kills add, decay takes).
    dr: f64,
    dr_t: f64,
    charges: u32,
    /// Hits it can still stop outright (Mesmer Skin).
    blocks: u32,
}

/// The player's pools and timers during one run.
#[derive(Debug, Clone, Default)]
struct Me {
    on: bool,
    health: f64,
    shield: f64,
    shield_max: f64,
    overshield: f64,
    overguard: f64,
    /// Last time the pools were brought up to date.
    t: f64,
    regen_at: f64,
    gate_until: f64,
    invuln_until: f64,
    /// Shields replenished since the last gate (sets the next gate's length).
    replenished: f64,
    dead: bool,
}

#[derive(Hash, PartialEq, Eq)]
struct Key {
    weapon: usize,
    combo: u32,
    attack: usize,
    template: usize,
    part: Part,
    armor: u64,
    statuses: [u32; 7],
    other: u32,
    stacks: Vec<u32>,
    aiming: bool,
    splash: bool,
    ramp: u32,
    abilities: u64,
    marks: u64,
    strip: u64,
    precepts: u64,
    /// Buffs the fight adds as it goes (growing buffs, holograms, Whipclaw).
    extra: u64,
}

pub struct Run<'a> {
    s: &'a Setup,
    rng: Rng,
    t: f64,
    seq: u64,
    queue: BinaryHeap<Ev>,
    units: Vec<Unit>,
    dots: Vec<Dot>,
    player: Player,
    /// The other weapons' state (the held one's slot is unused).
    stash: Vec<Player>,
    /// The weapon held, and the one whose hit is being worked out.
    cur: usize,
    wi: usize,
    held_since: f64,
    /// Melee combo: count, when it runs out, and the time-weighted
    /// multiplier so far.
    combo: u32,
    combo_until: f64,
    combo_area: f64,
    combo_t: f64,
    /// The Initial Combo floor: its count when heavy attacks last spent it,
    /// and when; it regrows at 40/s up to Initial Combo (`melee.initial_combo`).
    floor_base: f64,
    floor_t: f64,
    /// While a heavy attack's hits land: the combo steps it was made at.
    heavy_steps: Option<u32>,
    trackers: Vec<Tracker>,
    cache: HashMap<Key, Rc<Profile>>,
    rules: RulesUsed,
    out: RunResult,
    trace_until: f64,
    next_blast: u64,
    waves_spawned: u32,
    ended: bool,
    fs: FrameState,
    /// The build with the frame's active buffs and a unit's marks, by
    /// (active casts, vulnerability marks).
    builds: HashMap<BuildKey, Rc<Build>>,
    me: Me,
    /// The companion's rounds left (None until its first attack).
    pet_mag: Option<f64>,
    pet_cache: HashMap<PetKey, Rc<Profile>>,
    /// Per precept: when it can be used next, and (buffs) when it ends.
    precept_ready: Vec<f64>,
    precept_until: Vec<f64>,
    precept_covered: Vec<f64>,
    /// Who the damage being dealt now comes from.
    src: Src,
    /// While a hologram's hit is worked out: its damage share.
    clone_share: Option<(f64, bool)>,
    /// Damage being shared by a curse (it does not spread again).
    spreading: bool,
    /// Whipclaw's combo (casts in a row) and when it was last cast.
    whip_combo: u32,
    whip_last: f64,
    /// Enemy AI and the player's status effects (enemy realism).
    ai: AiState,
    pst: PlayerStatus,
    ab: AbState,
}

/// (weapon, combo steps, active casts, marks, precepts, extra buffs, a weapon hit).
type BuildKey = (usize, u32, u64, u64, u64, u64, bool);

/// What a companion hit's damage depends on.
#[derive(Hash, PartialEq, Eq)]
struct PetKey {
    template: usize,
    armor: u64,
    statuses: [u32; 7],
    other: u32,
    abilities: u64,
    marks: u64,
    strip: u64,
    /// The precept attack's damage multiplier (1 for a normal attack).
    mult: u64,
}

/// Damage source name of Breach Surge-style sparks (sparks make no sparks).
const SPARK: &str = "spark";

mod fields;
mod powers;
use fields::FieldState;
mod realism;
mod survive;
// enemy realism
pub mod enemy_ai;
mod movement;
use enemy_ai::{AiEv, AiState, PlayerStatus};
pub use enemy_ai::{Aim, RunIncoming};
use powers::{GrowState, InfectState, Src};
use realism::AbState;

fn falloff_factor(f: &Option<Falloff>, d: f64) -> f64 {
    match f {
        Some(f) if f.end > f.start && d > f.start => {
            let x = ((d - f.start) / (f.end - f.start)).min(1.0);
            1.0 - f.reduction * x
        }
        _ => 1.0,
    }
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Steps of Heat armor strip to a stripped fraction: 1 − 0.5^(steps/4).
pub fn heat_strip_fraction(steps: u32) -> f64 {
    1.0 - 0.5f64.powf(f64::from(steps.min(4)) / 4.0)
}

/// Gas cloud radius for a number of stacks on the host (`gas.cloud`).
pub fn gas_radius(stacks: u32) -> f64 {
    (3.0 + 0.3 * f64::from(stacks.max(1) - 1)).min(6.0)
}

/// Default duration of a status, before status duration bonuses.
pub fn status_duration(dt: &DamageType) -> f64 {
    match dt {
        DamageType::Puncture => 10.0,
        DamageType::Corrosive | DamageType::Tau => 8.0,
        DamageType::Radiation => 12.0,
        DamageType::Blast => 1.5,
        _ => 6.0,
    }
}

fn stack_cap(dt: &DamageType) -> usize {
    match dt {
        DamageType::Puncture | DamageType::Impact => 5,
        _ => 10,
    }
}

impl<'a> Run<'a> {
    pub fn new(s: &'a Setup, seed: u64, trace_seconds: f64) -> Run<'a> {
        let mut r = Run {
            s,
            rng: Rng::new(seed),
            t: 0.0,
            seq: 0,
            queue: BinaryHeap::new(),
            units: Vec::new(),
            dots: Vec::new(),
            player: Player::default(),
            stash: vec![Player::default(); s.weapons.len()],
            cur: 0,
            wi: 0,
            held_since: 0.0,
            combo: 0,
            combo_until: 0.0,
            combo_area: 0.0,
            combo_t: 0.0,
            floor_base: f64::from(s.initial_combo),
            floor_t: 0.0,
            heavy_steps: None,
            trackers: vec![Tracker::default(); s.trackers.len()],
            cache: HashMap::new(),
            rules: RulesUsed::default(),
            out: RunResult { seed, ..Default::default() },
            trace_until: trace_seconds,
            next_blast: 0,
            waves_spawned: 0,
            ended: false,
            fs: FrameState::default(),
            builds: HashMap::new(),
            me: Me::default(),
            pet_mag: None,
            pet_cache: HashMap::new(),
            precept_ready: vec![0.0; s.companion.as_ref().map_or(0, |c| c.precepts.len())],
            precept_until: vec![0.0; s.companion.as_ref().map_or(0, |c| c.precepts.len())],
            precept_covered: vec![0.0; s.companion.as_ref().map_or(0, |c| c.precepts.len())],
            src: Src::Weapon,
            clone_share: None,
            spreading: false,
            whip_combo: 0,
            whip_last: f64::NEG_INFINITY,
            ai: AiState::default(),
            pst: PlayerStatus::default(),
            ab: AbState::default(),
        };
        if let Some(f) = &s.frame {
            let n = f.resolved.outcomes.len();
            r.fs = FrameState {
                energy: f.resolved.stats.energy_max,
                until: vec![0.0; n],
                covered: vec![0.0; n],
                since: vec![None; n],
                casts: vec![0; n],
                mult: 1.0,
                pulse_gen: vec![0; n],
                pulses_left: vec![None; n],
                pulse_hits: vec![0; n],
                beam_ready: vec![[0.0; 2]; n],
                def: f.resolved.outcomes.iter().map(|o| vec![DefState::default(); o.defense.len()]).collect(),
                def_gen: vec![0; n],
                infect: vec![InfectState::default(); n],
                grow: f.resolved.outcomes.iter().map(|o| vec![GrowState::default(); o.grows.len()]).collect(),
                fields: vec![FieldState::default(); n],
                ..Default::default()
            };
            r.ab_init(n);
        }
        if let Some(d) = &s.defense {
            r.me = Me {
                on: true,
                health: d.health,
                shield: d.shield,
                shield_max: d.shield,
                replenished: d.shield,
                ..Default::default()
            };
            r.out.survival = Some(RunSurvival { lowest_health: d.health, ..Default::default() });
        }
        for (i, w) in s.weapons.iter().enumerate() {
            r.stash[i].incarnon_form = w.normal_attack.is_some();
        }
        r.player.incarnon_form = s.weapons[0].normal_attack.is_some();
        // Peacemaker starts fully ramped (sustained use) unless the build
        // says how many bursts it has fired.
        match s.build.ramp_bursts {
            None => {
                r.player.ramp_shots = exalted::PEACEMAKER_RAMP_BURSTS * exalted::PEACEMAKER_BURST_SHOTS;
                r.player.fire_since = f64::NEG_INFINITY;
                r.player.last_shot = 0.0;
            }
            Some(n) => {
                r.player.ramp_shots = n.saturating_sub(1) * exalted::PEACEMAKER_BURST_SHOTS;
                r.player.fire_since = 0.0;
                r.player.last_shot = f64::NEG_INFINITY;
            }
        }
        r
    }

    fn push(&mut self, t: f64, kind: EvKind) {
        self.seq += 1;
        self.queue.push(Ev { t, seq: self.seq, kind });
    }

    fn trace(&mut self, text: impl FnOnce() -> String) {
        if self.t <= self.trace_until {
            let line = TraceLine { t: (self.t * 1000.0).round() / 1000.0, text: text() };
            self.out.trace.push(line);
        }
    }

    // ------------------------------------------------------------ geometry

    fn pos(&self, u: usize) -> (f64, f64) {
        let un = &self.units[u];
        if !un.alive {
            return un.death_pos;
        }
        movement::along(un.pos0, un.dest, un.speed, self.t - un.move_t)
    }

    fn alive_units(&self) -> Vec<usize> {
        (0..self.units.len()).filter(|&u| self.units[u].alive).collect()
    }

    // ------------------------------------------------------------ status state

    fn count(&mut self, u: usize, dt: &DamageType) -> u32 {
        let t = self.t;
        match self.units[u].timed.get_mut(dt) {
            Some(q) => {
                while q.front().is_some_and(|e| *e <= t) {
                    q.pop_front();
                }
                q.len() as u32
            }
            None => 0,
        }
    }

    fn strip_steps(&self, u: usize) -> u32 {
        let un = &self.units[u];
        let s = &un.strip;
        if un.heat.is_some() {
            let n = ((self.t - s.ramp_start) / s.step).floor().max(0.0) as u32;
            (s.steps_at_start + n).min(4)
        } else if let Some(e) = s.ended {
            let n = ((self.t - e) / s.recovery_step).floor().max(0.0) as u32;
            s.steps_at_end.saturating_sub(n)
        } else {
            0
        }
    }

    fn target_of(&mut self, u: usize, part: Part) -> Target {
        let tpl = &self.s.templates[self.units[u].template];
        let head_mult = tpl.scaled.head_multiplier;
        let faction = tpl.scaled.faction.clone();
        let boss = tpl.boss;
        let base_armor = tpl.scaled.armor;
        let mut st = Statuses {
            viral: self.count(u, &DamageType::Viral),
            magnetic: self.count(u, &DamageType::Magnetic),
            corrosive: self.count(u, &DamageType::Corrosive),
            heat: false,
            cold: self.count(u, &DamageType::Cold),
            puncture: self.count(u, &DamageType::Puncture),
            tau: self.count(u, &DamageType::Tau),
            other_types: 0,
        };
        let others: Vec<DamageType> = self.units[u].timed.keys().cloned().collect();
        for dt in others {
            if !matches!(
                dt,
                DamageType::Viral
                    | DamageType::Magnetic
                    | DamageType::Corrosive
                    | DamageType::Cold
                    | DamageType::Puncture
                    | DamageType::Tau
            ) && self.count(u, &dt) > 0
            {
                st.other_types += 1;
            }
        }
        let un = &self.units[u];
        st.other_types += un.dots.values().filter(|n| **n > 0).count() as u32;
        st.other_types += u32::from(un.heat.is_some()) + u32::from(!un.blast.is_empty());
        let steps = self.strip_steps(u);
        if steps > 0 {
            self.rules.add("heat.armor_ramp");
        }
        Target {
            faction: Some(faction),
            armor: base_armor * (1.0 - heat_strip_fraction(steps)),
            armor_strip: self.units[u].sundered.max(self.mark_armor_reduction(u)),
            statuses: st,
            location: Location {
                part,
                multiplier: if part == Part::Head { head_mult } else { None },
                ..Default::default()
            },
            boss,
            type_modifiers: Default::default(),
            splash: false,
        }
    }

    // ------------------------------------------------------------ mod stacks

    /// Delay before a new DoT's first tick (rule dot.first_tick).
    fn first_tick(&mut self) -> f64 {
        if self.rules.alt(&self.s.build.assume, "dot.first_tick") == Some("on_proc") {
            0.0
        } else {
            1.0
        }
    }

    fn decay_of(&self, i: usize) -> Option<f64> {
        let spec = &self.s.trackers[i];
        if spec.decay_one {
            spec.duration
        } else {
            None
        }
    }

    fn tracker_count(&mut self, i: usize) -> u32 {
        let t = self.t;
        let decay = self.decay_of(i);
        let tr = &mut self.trackers[i];
        tr.expire(t, decay);
        tr.stacks.len() as u32
    }

    /// A trigger from the weapon whose hit is being worked out.
    fn fire_trigger(&mut self, trig: Trigger) {
        self.fire_trigger_by(trig, Some(self.wi));
    }

    /// `by`: the weapon it came from; None for abilities and companions,
    /// which trigger every mod as before weapons were told apart.
    fn fire_trigger_by(&mut self, trig: Trigger, by: Option<usize>) {
        for i in 0..self.s.trackers.len() {
            let spec = &self.s.trackers[i];
            if spec.trigger != trig {
                continue;
            }
            let slot_kill = matches!(trig, Trigger::SlotKill(_));
            if !slot_kill && !spec.any_weapon && by.is_some_and(|w| !spec.owners.contains(&w)) {
                continue;
            }
            if slot_kill {
                self.rules.add("mods.slot_kill");
            }
            if spec.decay_one {
                self.rules.add("mods.decay_one_stack");
            }
            if trig == Trigger::Equip {
                self.rules.add("mods.on_equip");
            }
            self.rules.add("mods.sim_triggers");
            match &trig {
                Trigger::Crit => self.rules.add("arcane.on_crit"),
                Trigger::Status(_) => self.rules.add("arcane.on_status"),
                _ => {}
            }
            if spec.chance < 1.0 && !self.rng.chance(spec.chance) {
                continue;
            }
            let spec = &self.s.trackers[i];
            let refresh_all =
                spec.decay_one || self.rules.alt(&self.s.build.assume, "mods.sim_triggers") == Some("refresh_all");
            let expiry = spec.duration.map(|d| self.t + d).unwrap_or(f64::INFINITY);
            let max = spec.max_stacks.max(1) as usize;
            let t = self.t;
            let decay = self.decay_of(i);
            let tr = &mut self.trackers[i];
            tr.expire(t, decay);
            if tr.stacks.len() >= max {
                tr.drop_oldest(t);
            }
            if refresh_all {
                for s in tr.stacks.iter_mut() {
                    s.1 = expiry;
                }
            }
            tr.stacks.push_back((t, expiry));
            if expiry.is_infinite() {
                tr.active_from.get_or_insert(t);
            } else if t >= tr.covered_until {
                tr.covered += expiry - t;
                tr.covered_until = expiry;
            } else if expiry > tr.covered_until {
                tr.covered += expiry - tr.covered_until;
                tr.covered_until = expiry;
            }
        }
    }

    /// Triggers that follow a hit's crits and procs. Big Critical Hits
    /// count toward resets first (Secondary Enervate), then stacks are added.
    fn after_hit(&mut self, o: &HitOutcome) {
        if o.big_crits > 0 {
            for i in 0..self.s.trackers.len() {
                if let Some(n) = self.s.trackers[i].reset_after_big_crits {
                    self.rules.add("arcane.enervate");
                    let tr = &mut self.trackers[i];
                    tr.big_crits += o.big_crits;
                    if tr.big_crits >= n {
                        tr.big_crits = 0;
                        tr.clear(self.t);
                    }
                }
            }
        }
        if o.crit {
            self.fire_trigger(Trigger::Crit);
        }
        let mut seen: Vec<&DamageType> = Vec::new();
        for dt in &o.procs {
            if !seen.contains(&dt) {
                seen.push(dt);
                self.fire_trigger(Trigger::Status(dt.clone()));
            }
        }
    }

    // ------------------------------------------------------------ profiles

    /// The weapon whose hit is being worked out.
    fn w(&self) -> &'a SimWeapon {
        &self.s.weapons[self.wi]
    }

    /// Weapon `i`'s state: the held one's is `player`.
    fn pl(&mut self, i: usize) -> &mut Player {
        if i == self.cur {
            &mut self.player
        } else {
            &mut self.stash[i]
        }
    }

    fn multi(&self) -> bool {
        self.s.weapons.len() > 1
    }

    /// Combo count now (0 once its timer ran out).
    fn combo_count(&self) -> u32 {
        self.combo_at(self.t)
    }

    /// Combo count at time `t` (not before the last change): the hits'
    /// count until its timer runs out, never below the Initial Combo floor.
    fn combo_at(&self, t: f64) -> u32 {
        let floor = self.combo_floor(t);
        if t < self.combo_until {
            self.combo.max(floor)
        } else {
            floor
        }
    }

    /// The Initial Combo floor at `t` (`melee.initial_combo`).
    fn combo_floor(&self, t: f64) -> u32 {
        let init = self.s.initial_combo;
        if init == 0 {
            return 0;
        }
        let grown = self.floor_base + INITIAL_COMBO_REGEN * (t - self.floor_t).max(0.0);
        (grown.floor() as u32).min(init)
    }

    /// Steps of +1x above 1x the combo multiplier has (`melee.combo`).
    fn combo_steps(count: u32) -> u32 {
        (count / 20).min(11)
    }

    /// Adds the time since the last update to the combo's average.
    /// The count is taken at the interval's start and, if the timer ran
    /// out within it, again from then; the floor's regrowth inside one
    /// interval is left out.
    fn combo_accum(&mut self) {
        let (from, now, until) = (self.combo_t, self.t, self.combo_until);
        if now > from {
            let m = |c: u32| 1.0 + f64::from(Self::combo_steps(c));
            let m0 = m(self.combo_at(from));
            if until > from && until < now {
                self.combo_area += m0 * (until - from) + m(self.combo_at(until)) * (now - until);
            } else {
                self.combo_area += m0 * (now - from);
            }
            self.combo_t = now;
        }
    }

    /// A melee hit: one point (`melee.combo_points`), and the timer restarts.
    fn combo_hit(&mut self) {
        self.combo_accum();
        self.rules.add("melee.combo");
        self.rules.add("melee.combo_points");
        if self.s.combo_bonus != 0.0 {
            self.rules.add("melee.combo_duration_any_slot");
        }
        if self.s.combo_pct != 0.0 {
            self.rules.add("melee.combo_duration_percent");
        }
        if self.s.initial_combo > 0 {
            self.rules.add("melee.initial_combo");
        }
        self.combo = self.combo_count() + 1;
        self.out.combo_peak = self.out.combo_peak.max(self.combo);
        let dur = (self.w().combo_base + self.s.combo_bonus) * (1.0 + self.s.combo_pct);
        self.combo_until = self.t + dur.max(0.1);
    }

    /// A heavy attack strikes now: returns the combo steps it is made at
    /// and spends the combo, keeping the Efficiency share
    /// (`melee.heavy_efficiency`); the Initial Combo floor regrows from
    /// what is kept.
    fn heavy_spend(&mut self, h: &SimHeavy) -> u32 {
        self.combo_accum();
        self.rules.add("melee.heavy_attack");
        self.rules.add("melee.heavy_no_combo");
        let count = self.combo_count();
        self.out.combo_peak = self.out.combo_peak.max(count);
        let kept = (f64::from(count) * h.efficiency).floor();
        if h.efficiency > 0.0 {
            self.rules.add("melee.heavy_efficiency");
        }
        if h.crit_twice {
            self.rules.add("melee.heavy_crit_twice");
        }
        self.combo = kept as u32;
        if self.s.initial_combo > 0 {
            self.rules.add("melee.initial_combo");
            self.floor_base = kept.min(f64::from(self.s.initial_combo));
            self.floor_t = self.t;
        }
        Self::combo_steps(count)
    }

    /// The combo steps the weapon's damage sees: only melee weapons whose
    /// build does not fix the multiplier.
    fn combo_key(&self) -> u32 {
        let w = self.w();
        if w.melee() && w.build.combo_multiplier.is_none() {
            self.heavy_steps.unwrap_or_else(|| Self::combo_steps(self.combo_count()))
        } else {
            0
        }
    }

    fn weapon_use(&mut self, i: usize) -> Option<&mut WeaponUse> {
        if !self.multi() {
            return None;
        }
        let role = self.s.weapons[i].role.clone();
        Some(self.out.weapons.entry(role).or_default())
    }

    /// Peacemaker bursts fired, for its damage ramp (0 for other weapons).
    fn ramp_bursts(&self) -> u32 {
        if self.w().peacemaker && self.wi == self.cur {
            (self.player.ramp_shots / exalted::PEACEMAKER_BURST_SHOTS + 1).min(exalted::PEACEMAKER_RAMP_BURSTS)
        } else {
            0
        }
    }

    fn profile(&mut self, attack: usize, u: usize, part: Part) -> Rc<Profile> {
        self.profile_hit(attack, u, part, false)
    }

    /// `splash`: an AoE reaching a unit the shot did not hit directly.
    fn profile_hit(&mut self, attack: usize, u: usize, part: Part, splash: bool) -> Rc<Profile> {
        let mut target = self.target_of(u, part);
        target.splash = splash;
        let wi = self.wi;
        let owned: Vec<usize> =
            (0..self.s.trackers.len()).filter(|&i| self.s.trackers[i].owners.contains(&wi)).collect();
        let stacks: Vec<u32> = owned.iter().map(|&i| self.tracker_count(i)).collect();
        let st = &target.statuses;
        let key = Key {
            weapon: wi,
            combo: self.combo_key(),
            attack,
            template: self.units[u].template,
            part,
            armor: target.armor.to_bits(),
            statuses: [st.viral, st.magnetic, st.corrosive, st.cold, st.puncture, st.tau, 0],
            other: st.other_types,
            stacks: stacks.clone(),
            aiming: self.s.realism.aiming,
            splash,
            ramp: self.ramp_bursts(),
            abilities: self.cast_mask(u),
            marks: self.vuln_mask(u) | self.hit_bits(u),
            strip: target.armor_strip.to_bits(),
            precepts: self.precept_mask(),
            extra: self.extra_buffs().0,
        };
        if let Some(p) = self.cache.get(&key) {
            return p.clone();
        }
        let mut build = (*self.build_hit(u, true)).clone();
        for (k, &i) in owned.iter().enumerate() {
            build.stacks.insert(self.s.trackers[i].mod_name.clone(), f64::from(stacks[k]));
        }
        let w = self.w();
        for m in &w.aiming_mods {
            build.stacks.insert(m.clone(), if self.s.realism.aiming { 1.0 } else { 0.0 });
        }
        if w.peacemaker {
            build.ramp_bursts = Some(self.ramp_bursts());
        }
        let mods = match &w.heavy {
            Some(h) if h.attack == attack => &h.mods,
            _ => &w.mods,
        };
        let report = calculate(&w.weapon, &w.weapon.attacks[attack], mods, &build, &target);
        for id in &report.rules.used {
            self.rules.add(id);
        }
        let p = Rc::new(Profile::from_report(&report));
        self.cache.insert(key, p.clone());
        p
    }

    fn defend(&mut self, u: usize, dt: &DamageType, amount: f64) -> Layers {
        let target = self.target_of(u, Part::Body);
        let build = self.build_for(u);
        defend(&target, &build, dt, amount)
    }

    /// The build as it stands for hits on `u`: the frame's active buffs and
    /// the vulnerability of the marks on `u`.
    fn build_for(&mut self, u: usize) -> Rc<Build> {
        self.build_hit(u, false)
    }

    /// `build_for`; `weapon` for the player's weapon hits, which get the
    /// marks' weapon-only effects (walls, Toxic Lash on spored enemies,
    /// Whipclaw against held enemies).
    fn build_hit(&mut self, u: usize, weapon: bool) -> Rc<Build> {
        let (extra_key, extra) = self.extra_buffs();
        let combo = self.combo_key();
        let (casts, bits) = if weapon { (self.cast_mask(u), self.hit_bits(u)) } else { (self.active_mask(), 0) };
        let key = (self.wi, combo, casts, self.vuln_mask(u) | bits, self.precept_mask(), extra_key, weapon);
        if let Some(b) = self.builds.get(&key) {
            return b.clone();
        }
        let s = self.s;
        let base = &self.w().build;
        let mut b = match &s.frame {
            Some(f) => {
                let t = self.t;
                let until = &self.fs.until;
                wf_engine::frame::with_frame(base, &f.resolved, |i| {
                    if i < 64 {
                        casts & (1 << i) != 0
                    } else {
                        until[i] > t
                    }
                })
            }
            None => base.clone(),
        };
        if self.w().melee() && base.combo_multiplier.is_none() {
            b.combo_multiplier = Some(1.0 + f64::from(combo));
        }
        if let Some(f) = &s.frame {
            let whip = weapon && self.weapon_cast().is_some();
            for i in 0..f.resolved.outcomes.len().min(realism::MASK_CASTS) {
                if key.3 & (1 << i) == 0 {
                    continue;
                }
                if let Some(m) = self.mark_spec(i) {
                    if whip && m.weapon_cast_immune {
                        self.rules.add("ability.whipclaw_marks");
                        continue;
                    }
                    b.buffs.push(Buff {
                        label: f.resolved.outcomes[i].ability.clone(),
                        kind: BuffKind::Vulnerability { group: None, damage_type: None },
                        value: m.vulnerability,
                    });
                }
            }
        }
        if let Some(c) = &s.companion {
            for (i, p) in c.precepts.iter().enumerate().take(64) {
                if key.4 & (1 << i) != 0 {
                    if let wf_engine::precept::PreceptEffect::PlayerBuff { buff, .. } = &p.effect {
                        b.buffs.push(buff.clone());
                    }
                }
            }
        }
        b.buffs.extend(extra);
        if bits != 0 {
            self.hit_bit_buffs(&mut b, bits, u);
        }
        let b = Rc::new(b);
        self.builds.insert(key, b.clone());
        b
    }

    // ------------------------------------------------------------ damage

    fn record(&mut self, source: &str, dealt: f64) {
        if dealt <= 0.0 {
            return;
        }
        self.out.total_damage += dealt;
        *self.out.damage_by_source.entry(source.to_string()).or_default() += dealt;
        if self.src == Src::Weapon {
            if let Some(u) = self.weapon_use(self.wi) {
                u.damage += dealt;
            }
        }
        let sec = self.t.max(0.0) as usize;
        if self.out.timeline.len() <= sec {
            self.out.timeline.resize(sec + 1, 0.0);
        }
        self.out.timeline[sec] += dealt;
        if self.player.first_reload.is_none() && self.player.first_shot.is_some() {
            self.out.burst_dps += dealt; // holds burst damage until the run ends
        }
    }

    /// Applies one damage instance; returns damage dealt.
    fn apply(&mut self, u: usize, l: &Layers, source: &str) -> f64 {
        let un = &mut self.units[u];
        if !un.alive {
            return 0.0;
        }
        un.last_src = self.src;
        if self.src == Src::Weapon {
            un.last_weapon = self.wi;
        }
        let dealt;
        if un.dummy {
            dealt = l.health;
        } else if un.overguard > 0.0 {
            dealt = l.overguard.min(un.overguard);
            un.overguard = (un.overguard - l.overguard).max(0.0);
        } else if un.shield > 0.0 {
            let before = un.shield;
            let mut health = l.shield_bypass;
            let overflow = l.shield > before && l.shield > 0.0;
            if overflow {
                health += l.health * (l.shield - before) / l.shield;
            }
            un.shield = (before - l.shield).max(0.0);
            let h = health.min(un.health.max(0.0));
            un.health -= health;
            dealt = (before - un.shield) + h;
            if overflow {
                self.rules.add("defense.shield_overflow");
            }
        } else {
            dealt = l.health.min(un.health.max(0.0));
            un.health -= l.health;
        }
        self.record(source, dealt);
        if dealt > 0.0 && source != SPARK {
            self.maybe_spark(u, dealt);
        }
        dealt
    }

    fn check_death(&mut self, u: usize, part: Option<Part>) {
        let un = &self.units[u];
        if !un.alive || un.dummy || un.health > 0.0 {
            return;
        }
        let pos = self.pos(u);
        let un = &mut self.units[u];
        un.alive = false;
        un.death_t = self.t;
        un.death_pos = pos;
        let tpl = un.template;
        let ttk = self.t - un.spawn_t;
        let name = self.s.templates[tpl].scaled.name.clone();
        self.out.kills += 1;
        self.out.time_to_kill.entry(name.clone()).or_default().push(ttk);
        self.trace(|| format!("kill {name} ({ttk:.3} s after spawn)"));
        let (src, lw) = (self.units[u].last_src, self.units[u].last_weapon);
        let killer = (src == Src::Weapon).then_some(lw);
        let slot = match src {
            Src::Weapon => Some(self.s.weapons[lw].slot.clone()),
            // A companion's claws count as melee (Primary Dexterity).
            Src::Companion if self.s.companion.as_ref().is_some_and(|c| c.weapon.magazine.is_none()) => {
                Some("melee".to_string())
            }
            _ => None,
        };
        if let Some(k) = killer {
            if let Some(w) = self.weapon_use(k) {
                w.kills += 1;
            }
        }
        self.fire_trigger_by(Trigger::Kill, killer);
        if let Some(slot) = slot {
            self.fire_trigger_by(Trigger::SlotKill(slot), killer);
        }
        if self.me.on {
            self.defense_kill();
        }
        self.grow_on_kill(u);
        self.infection_death(u);
        if part == Some(Part::Head) {
            self.fire_trigger_by(Trigger::HeadKill, killer);
        }
        // Bind: other enemies within 5 m + 1 m per stack are pulled to the body.
        let t = self.t;
        let bind =
            self.units[u].timed.get(&DamageType::Bind).map(|q| q.iter().filter(|e| **e > t).count()).unwrap_or(0);
        if bind > 0 {
            self.rules.add("bind.pull");
            let r = (5.0 + bind as f64).min(15.0);
            let mut pulled = 0;
            for v in 0..self.units.len() {
                if v == u || !self.units[v].alive {
                    continue;
                }
                let q = self.pos(v);
                if (q.0 - pos.0).hypot(q.1 - pos.1) <= r {
                    let a = self.rng.f64() * std::f64::consts::TAU;
                    let d = self.rng.f64();
                    let un = &mut self.units[v];
                    un.pos0 = (pos.0 + d * a.cos(), pos.1 + d * a.sin());
                    un.dest = movement::toward_player(un.pos0, un.stop);
                    un.move_t = t;
                    pulled += 1;
                }
            }
            if pulled > 0 {
                self.out.bind_pulls += pulled;
                self.trace(|| format!("Bind ({bind} stack(s)) pulls {pulled} enemy(ies) within {r:.0} m"));
            }
        }
        // Marked enemies explode (Molecular Prime).
        self.death_explosion(u);
        // Blast stacks go off on death.
        let blast = std::mem::take(&mut self.units[u].blast);
        if !blast.is_empty() {
            let sum: f64 = blast.iter().map(|(_, h)| *h).sum();
            self.blast_radial(u, sum);
        }
        // Ammo pickup.
        if self.rng.chance(self.s.realism.ammo_pickup_chance) {
            let p = self.profile_any();
            if let (Some(amount), Some(max)) = (p.timing.ammo_pickup, p.timing.ammo_max) {
                self.rules.add("timing.ammo_pickup");
                let before = self.player.reserve;
                self.player.reserve = (self.player.reserve + amount).min(max);
                self.out.rounds_picked_up += self.player.reserve - before;
                if self.player.out_of_ammo && self.player.reserve > 0.0 {
                    self.player.out_of_ammo = false;
                    self.push(self.t, EvKind::Player);
                }
            }
        }
        if self.player.target == Some(u) {
            self.player.retarget = true;
        }
        self.check_clear();
    }

    fn check_clear(&mut self) {
        if self.s.scenario.kind == ScenarioKind::Dummy {
            return;
        }
        let more_waves = self.waves_spawned < self.total_waves();
        if !more_waves && self.units.iter().all(|u| !u.alive) {
            self.out.clear_time = Some(self.t);
            self.ended = true;
        }
    }

    fn total_waves(&self) -> u32 {
        match self.s.scenario.wave_interval {
            Some(_) => self.s.scenario.waves.unwrap_or(1).max(1),
            None => 1,
        }
    }

    fn blast_radial(&mut self, host: usize, sum_h: f64) {
        self.rules.add("blast.radial");
        let center = self.pos(host);
        let amount = f64::from(3.0f32 * sum_h as f32);
        for v in self.alive_units() {
            if v == host || dist(self.pos(v), center) > 5.0 + HIT_RADIUS {
                continue;
            }
            let l = self.defend(v, &DamageType::Blast, amount);
            self.apply(v, &l, "Blast (radial)");
            self.check_death(v, None);
        }
    }

    /// A profile for ammo/timing questions (main attack on any unit).
    fn profile_any(&mut self) -> Rc<Profile> {
        let attack = self.current_attack();
        let u = self.player.target.unwrap_or(0).min(self.units.len().saturating_sub(1));
        self.profile(attack, u, Part::Body)
    }

    /// The attack the weapon being worked out fires now.
    fn current_attack(&self) -> usize {
        let w = self.w();
        let form = if self.wi == self.cur { self.player.incarnon_form } else { self.stash[self.wi].incarnon_form };
        match w.normal_attack {
            Some(n) if !form => n,
            _ => w.main_attack,
        }
    }

    // ------------------------------------------------------------ procs

    fn proc(&mut self, u: usize, dt: &DamageType, p: &Profile, tier: usize, k: f64) {
        if !self.units[u].alive {
            return;
        }
        self.rules.add("status.durations");
        let sd = 1.0 + p.status_duration;
        match dt {
            DamageType::Slash | DamageType::Toxin | DamageType::Electricity | DamageType::Gas => {
                let Some(spec) = p.dot(dt) else { return };
                self.rules.add("status.own_timers");
                if spec.ticks == 0 {
                    return;
                }
                let raw = spec.raw[tier.min(spec.raw.len() - 1)] * k;
                self.start_dot(u, dt, spec.tick_type.clone(), raw, spec.ticks);
            }
            DamageType::Heat => {
                let Some(spec) = p.dot(dt) else { return };
                let raw = spec.raw[tier.min(spec.raw.len() - 1)] * k;
                self.start_heat(u, raw, sd);
            }
            DamageType::Blast => {
                if p.blast_h.is_empty() {
                    return;
                }
                let h = p.blast_h[tier.min(p.blast_h.len() - 1)] * k;
                self.add_blast(u, h, p.blast_cap, sd);
            }
            _ => self.add_timed(u, dt, sd),
        }
    }

    fn start_dot(&mut self, u: usize, dt: &DamageType, tick_type: DamageType, raw: f64, ticks: u32) {
        if *dt == DamageType::Gas {
            self.rules.add("gas.cloud");
            // Up to 10 clouds per host: the oldest gives way.
            let active: Vec<usize> = (0..self.dots.len())
                .filter(|&i| self.dots[i].host == u && self.dots[i].kind == DamageType::Gas && self.dots[i].left > 0)
                .collect();
            if active.len() >= 10 {
                self.dots[active[0]].left = 0;
                *self.units[u].dots.entry(DamageType::Gas).or_default() -= 1;
            }
        }
        self.dots.push(Dot { weapon: self.wi, host: u, kind: dt.clone(), tick_type, raw, left: ticks });
        *self.units[u].dots.entry(dt.clone()).or_default() += 1;
        let id = self.dots.len() - 1;
        let first = self.first_tick();
        self.push(self.t + first, EvKind::DotTick(id));
    }

    fn start_heat(&mut self, u: usize, raw: f64, sd: f64) {
        let t = self.t;
        self.rules.add("heat.combined");
        let dur = 6.0 * sd;
        let steps_now = self.strip_steps(u);
        let un = &mut self.units[u];
        match &mut un.heat {
            Some(h) => {
                self.rules.add("heat.new_stack_next_tick");
                h.raw += raw;
                h.end = h.end.max(t + dur);
                h.weapon = self.wi;
            }
            None => {
                un.heat = Some(HeatGroup { raw, end: t + dur, weapon: self.wi });
                un.strip = Strip {
                    ramp_start: t,
                    steps_at_start: steps_now,
                    ended: None,
                    steps_at_end: 0,
                    step: 0.5 * sd,
                    recovery_step: 1.5 * sd,
                };
                let first = self.first_tick();
                self.push(t + first, EvKind::HeatTick(u));
            }
        }
    }

    fn add_blast(&mut self, u: usize, h: f64, cap: u32, sd: f64) {
        let t = self.t;
        self.rules.add("blast.fuse");
        self.next_blast += 1;
        let id = self.next_blast;
        self.units[u].blast.push((id, h));
        if self.units[u].blast.len() as u32 >= cap {
            let stacks = std::mem::take(&mut self.units[u].blast);
            self.trace(|| format!("Blast cap: {} stacks detonate", stacks.len()));
            for (_, h) in &stacks {
                let e = f64::from((0.3f32 * *h as f32).max(1.0));
                let l = self.defend(u, &DamageType::Blast, e);
                self.apply(u, &l, "Blast");
            }
            let sum: f64 = stacks.iter().map(|(_, h)| *h).sum();
            self.blast_radial(u, sum);
        } else {
            self.push(t + 1.5 * sd, EvKind::BlastFuse { unit: u, id });
        }
    }

    fn add_timed(&mut self, u: usize, dt: &DamageType, sd: f64) {
        let t = self.t;
        self.rules.add("status.stack_caps");
        let mut cap = stack_cap(dt);
        if *dt == DamageType::Cold && self.units[u].overguard > 0.0 {
            self.rules.add("overguard.status");
            cap = 4;
        }
        let dur = status_duration(dt) * sd;
        let q = self.units[u].timed.entry(dt.clone()).or_default();
        while q.front().is_some_and(|e| *e <= t) {
            q.pop_front();
        }
        if q.len() >= cap {
            q.pop_front();
        }
        q.push_back(t + dur);
    }

    // ------------------------------------------------------------ hits

    /// One attack hitting one unit: pellets, crits, damage, procs.
    fn hit(&mut self, u: usize, p: &Profile, k: f64, part: Part, source: &str, main: bool) -> HitOutcome {
        self.hit_share(u, p, k, 1.0, part, source, main)
    }

    /// `hit`, with the unit taking `share` of the damage (melee Follow
    /// Through), on top of falloff.
    #[allow(clippy::too_many_arguments)]
    fn hit_share(
        &mut self,
        u: usize,
        p: &Profile,
        k: f64,
        share: f64,
        part: Part,
        source: &str,
        main: bool,
    ) -> HitOutcome {
        let mut outcome = HitOutcome::default();
        self.rules.add("multishot.distribution");
        // Falloff does not reduce the Condition Overload part of an Adding hit.
        let k = if k < 1.0 { p.falloff_exempt + (1.0 - p.falloff_exempt) * k } else { k };
        let k = k * share;
        self.rules.add("status.over_100");
        let n = self.rng.count(p.multishot);
        self.out.pellets += u64::from(n);
        let mut dealt = 0.0;
        // The hit's own line goes before any kill it causes.
        let mark = self.out.trace.len();
        for _ in 0..n {
            if !self.units[u].alive {
                break;
            }
            let ti = self.rng.pick(&p.crit_weights).unwrap_or(0);
            let tier = p.tier_numbers.get(ti).copied().unwrap_or(0);
            outcome.crit |= tier >= 1;
            if tier >= 2 {
                outcome.big_crits += 1;
            }
            let l = p.tiers[ti].scaled(k);
            let d = self.apply(u, &l, source);
            dealt += d;
            if self.src == Src::Weapon {
                if main && !self.w().melee() {
                    self.field_absorb(u, p.raw_pellet * k);
                }
                self.curse_spread(u, d);
            }
            if main {
                self.out.direct_damage += l.health;
                self.out.direct_pellets += 1;
            }
            let procs = self.rng.count(p.status_chance);
            for _ in 0..procs {
                if let Some(i) = self.rng.pick(&p.type_weights) {
                    let dt = p.types[i].clone();
                    self.proc(u, &dt, p, ti, k);
                    outcome.procs.push(dt);
                }
            }
            if let Some(extra) = p.extra_procs.get(ti).filter(|e| !e.is_empty()) {
                for (dt, tick, n) in extra.clone() {
                    self.start_dot(u, &dt, dt.clone(), tick * k, n);
                    self.stat_add("extra_hit_procs", 1.0);
                    outcome.procs.push(dt);
                }
            }
            for dt in p.forced.clone() {
                // A heavy attack's Slash is forced on its Bleed share only
                // (`melee.heavy_forced_slash`).
                let kf = match (&self.heavy_steps, &dt) {
                    (Some(_), DamageType::Slash) => {
                        self.rules.add("melee.heavy_forced_slash");
                        k * self.w().heavy.as_ref().map_or(1.0, |h| h.slash_share)
                    }
                    _ => k,
                };
                self.proc(u, &dt, p, ti, kf);
                outcome.procs.push(dt);
            }
            self.check_death(u, Some(part));
        }
        let name = self.s.templates[self.units[u].template].scaled.name.clone();
        let before = self.out.trace.len();
        self.trace(|| format!("{source} hits {name} ({part:?}): {n} pellet(s), {dealt:.0} damage"));
        if self.out.trace.len() > before && mark < before {
            let line = self.out.trace.pop().expect("just pushed");
            self.out.trace.insert(mark, line);
        }
        outcome
    }

    fn land(&mut self, l: Landing) {
        self.wi = l.weapon;
        let alive = self.units[l.unit].alive;
        if alive && self.w().melee() && l.heavy.is_none() {
            self.combo_hit();
        }
        if alive {
            self.heavy_steps = l.heavy;
            let p = self.profile(l.attack, l.unit, l.part);
            let main = l.attack == self.current_attack();
            let source = if main { "direct".to_string() } else { p.attack_name.clone() };
            let before = self.out.total_damage;
            let outcome = self.hit_share(l.unit, &p, l.falloff, l.share, l.part, &source, main);
            if l.heavy.is_some() {
                self.out.heavy_damage += self.out.total_damage - before;
            }
            self.heavy_steps = None;
            self.after_hit(&outcome);
            if main {
                self.burst_on_hit(l.unit);
                self.clone_hits(&l);
                self.whip_share(&l);
            }
            self.beam(l.unit, 0);
            self.fire_trigger(Trigger::Hit);
            if l.part == Part::Head {
                self.fire_trigger(Trigger::HeadHit);
            }
            // Normal-form hits charge the Incarnon form.
            let wi = self.wi;
            if self.w().normal_attack.is_some() && !self.pl(wi).incarnon_form {
                if let Some(g) = self.w().weapon.incarnon_charge_gain.as_ref().map(|g| g.value) {
                    let max = self.incarnon_max();
                    let p = self.pl(wi);
                    p.charges = (p.charges + g).min(max);
                }
            }
        }
        // Explosions that follow the hit.
        if let Some(children) = self.w().children.get(&l.attack).cloned() {
            let center = self.pos(l.unit);
            for c in children {
                let probe = self.profile(c, l.unit, Part::Body);
                let radius = probe.timing.range.unwrap_or(0.0);
                let falloff = probe.timing.falloff.clone();
                for v in self.alive_units() {
                    let d = dist(self.pos(v), center);
                    if v != l.unit && d > radius + HIT_RADIUS {
                        continue;
                    }
                    let k = falloff_factor(&falloff, d);
                    if k < 1.0 {
                        self.rules.add("aoe.falloff");
                        self.rules.add("aoe.falloff_status");
                    }
                    // Condition Overload bonuses on explosions reach only the
                    // unit the shot hit directly.
                    let p = self.profile_hit(c, v, Part::Body, v != l.unit);
                    self.rules.add("body.aoe");
                    let name = p.attack_name.clone();
                    let o = self.hit(v, &p, k, Part::Body, &name, false);
                    self.after_hit(&o);
                }
            }
        }
    }

    // ------------------------------------------------------------ companion

    /// The companion's damage on `u`: its own weapon and mods, the enemy's
    /// state, and only the frame effects that act on enemies
    /// (`companion.no_frame_buffs`).
    fn pet_profile(&mut self, u: usize, mult: f64) -> Rc<Profile> {
        let s = self.s;
        let c = s.companion.as_ref().expect("a companion");
        let target = self.target_of(u, Part::Body);
        let st = &target.statuses;
        let key = PetKey {
            template: self.units[u].template,
            armor: target.armor.to_bits(),
            statuses: [st.viral, st.magnetic, st.corrosive, st.cold, st.puncture, st.tau, 0],
            other: st.other_types,
            abilities: self.active_mask(),
            marks: self.vuln_mask(u),
            strip: target.armor_strip.to_bits(),
            mult: mult.to_bits(),
        };
        if let Some(p) = self.pet_cache.get(&key) {
            return p.clone();
        }
        let mut build = c.build.clone();
        let enemy_side = |b: &Buff| matches!(b.kind, BuffKind::Vulnerability { .. });
        let mine = (*self.build_for(u)).clone();
        build.buffs.extend(mine.buffs.into_iter().filter(enemy_side));
        if mult != 1.0 {
            build.buffs.push(Buff { label: "precept attack".into(), kind: BuffKind::Multiplier, value: mult });
        }
        let report = calculate(&c.weapon, &c.weapon.attacks[c.attack], &c.mods, &build, &target);
        for id in &report.rules.used {
            self.rules.add(id);
        }
        let p = Rc::new(Profile::from_report(&report));
        self.pet_cache.insert(key, p.clone());
        p
    }

    /// One companion attack on the enemy nearest the player, then the next.
    fn companion_step(&mut self) {
        let s = self.s;
        let Some(c) = s.companion.as_ref() else { return };
        for id in ["companion.attack_rate", "companion.targets", "companion.not_targeted", "companion.no_frame_buffs"] {
            self.rules.add(id);
        }
        self.rules.add("companion.no_player_triggers");
        let Some(u) = self.nearest_target() else {
            self.push(self.t + 0.5, EvKind::Companion);
            return;
        };
        // An attack precept that is ready makes this attack its special one.
        let special = c.precepts.iter().enumerate().find_map(|(i, p)| match p.effect {
            wf_engine::precept::PreceptEffect::Attack { mult, strip, cooldown } if self.precept_ready[i] <= self.t => {
                Some((i, mult, strip, cooldown))
            }
            _ => None,
        });
        let p = self.pet_profile(u, special.map_or(1.0, |s| s.1));
        let tm = &p.timing;
        let magazine = tm.magazine.filter(|m| *m > 0.0);
        if let Some(m) = magazine {
            let left = *self.pet_mag.get_or_insert(m);
            if left < tm.ammo_cost.max(1.0) {
                self.pet_mag = Some(m);
                let reload = tm.reload_time.unwrap_or(1.0);
                self.trace(|| format!("{} reloads ({reload:.2} s)", c.name));
                self.push(self.t + reload, EvKind::Companion);
                return;
            }
            self.pet_mag = Some(left - tm.ammo_cost.max(1.0));
        }
        let share = if self.rules.alt(&s.build.assume, "companion.attack_rate") == Some("always") {
            1.0
        } else {
            COMPANION_ATTACK_SHARE
        };
        let interval = if tm.fire_rate > 0.0 { 1.0 / tm.fire_rate } else { 1.0 } / share;
        let pellets = self.out.pellets;
        let before = self.out.total_damage;
        let source = format!("companion: {}", c.weapon.name);
        self.src = Src::Companion;
        let o = self.hit(u, &p, 1.0, Part::Body, &source, false);
        self.src = Src::Weapon;
        if let Some((i, _, strip, cooldown)) = special {
            self.rules.add(c.precepts[i].rule);
            self.precept_ready[i] = self.t + cooldown;
            *self.out.ability_events.entry(c.precepts[i].name.clone()).or_default() += 1;
            if self.out.total_damage > before && self.units[u].sundered < strip {
                self.units[u].sundered = strip;
                let name = self.s.templates[self.units[u].template].scaled.name.clone();
                self.trace(|| format!("{} sunders {name}'s armor by {:.0}%", c.precepts[i].name, strip * 100.0));
            }
        }
        self.out.pellets = pellets;
        self.out.companion_damage += self.out.total_damage - before;
        self.out.companion_attacks += 1;
        // The Prismatic Gem reacts to companion attacks too.
        if self.units[u].alive {
            self.beam(u, 1);
        }
        if self.rules.alt(&s.build.assume, "companion.no_player_triggers") == Some("status_triggers") {
            let mut seen: Vec<DamageType> = Vec::new();
            for dt in o.procs {
                if !seen.contains(&dt) {
                    self.fire_trigger_by(Trigger::Status(dt.clone()), None);
                    seen.push(dt);
                }
            }
        }
        self.push(self.t + interval, EvKind::Companion);
    }

    /// Bit i set while companion precept i's buff is on.
    fn precept_mask(&self) -> u64 {
        let mut m = 0u64;
        for (i, &u) in self.precept_until.iter().enumerate().take(64) {
            if u > self.t {
                m |= 1 << i;
            }
        }
        m
    }

    /// A buffing precept goes off when an enemy is there, then waits out
    /// its duration and cooldown (`precept.cats_eye`).
    fn precept_buff(&mut self, i: usize) {
        let s = self.s;
        let Some(c) = s.companion.as_ref() else { return };
        let p = &c.precepts[i];
        let wf_engine::precept::PreceptEffect::PlayerBuff { duration, cooldown, .. } = p.effect else { return };
        if self.nearest_target().is_none() {
            self.push(self.t + 0.5, EvKind::Precept(i));
            return;
        }
        self.rules.add(p.rule);
        self.rules.add("precept.player_only");
        self.precept_until[i] = self.t + duration;
        self.precept_covered[i] += duration;
        *self.out.ability_events.entry(p.name.clone()).or_default() += 1;
        self.trace(|| format!("{} on for {duration:.0} s", p.name));
        self.push(self.t + duration + cooldown, EvKind::Precept(i));
    }

    fn incarnon_max(&self) -> f64 {
        let w = self.w();
        w.weapon.attacks[w.main_attack].incarnon_charges.as_ref().map(|c| c.value).unwrap_or(0.0)
    }

    // ------------------------------------------------------------ the player

    /// The rotation's first step whose conditions hold (`switch.rotation`).
    fn choose_weapon(&self) -> usize {
        let d = self.nearest_target().map(|u| dist(self.pos(u), (0.0, 0.0)));
        for turn in &self.s.rotation {
            if let Some(r) = turn.within {
                if d.is_none_or(|d| d > r) {
                    continue;
                }
            }
            if turn.loaded {
                let p = if turn.weapon == self.cur { &self.player } else { &self.stash[turn.weapon] };
                let w = &self.s.weapons[turn.weapon];
                if w.weapon.magazine.is_some() && p.mag < 1.0 {
                    continue;
                }
            }
            return turn.weapon;
        }
        self.cur
    }

    /// Holsters the held weapon and draws `to` (`switch.time`): 0.3 s
    /// between guns, instant to or from melee.
    fn swap(&mut self, to: usize) {
        let t = self.t;
        self.rules.add("switch.time");
        self.rules.add("switch.own_state");
        let (from_w, to_w) = (&self.s.weapons[self.cur], &self.s.weapons[to]);
        let time = if !from_w.melee() && !to_w.melee() { GUN_SWAP } else { 0.0 };
        let role = from_w.role.clone();
        self.out.weapons.entry(role).or_default().held += t - self.held_since;
        self.held_since = t;
        self.out.swaps += 1;
        let drawn = std::mem::take(&mut self.stash[to]);
        let old = std::mem::replace(&mut self.player, drawn);
        self.stash[self.cur] = old;
        self.cur = to;
        self.wi = to;
        self.player.closed_on = None;
        self.player.target = None;
        let name = to_w.weapon.name.clone();
        self.trace(|| format!("swap to {name} ({time:.1} s)"));
        if !to_w.melee() {
            self.push(t + time, EvKind::Equip(to));
        }
        self.push(t + time, EvKind::Player);
    }

    fn nearest_target(&self) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for u in 0..self.units.len() {
            if !self.units[u].alive {
                continue;
            }
            let d = dist(self.pos(u), (0.0, 0.0));
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((u, d));
            }
        }
        best.map(|(u, _)| u)
    }

    fn player_step(&mut self) {
        let t = self.t;
        self.wi = self.cur;
        let real = self.s.realism.clone();
        if self.player.reloading {
            self.player.reloading = false;
            self.finish_reload();
            self.fire_trigger(Trigger::Reload);
        }
        if self.s.frame.is_some() && self.frame_turn() {
            return;
        }
        if self.holstered() {
            self.stat_add("holstered_seconds", ENERGY_TICK);
            self.push(t + ENERGY_TICK, EvKind::Player);
            return;
        }
        if real.downtime > 0.0 && self.player.fire_accum >= DOWNTIME_PERIOD {
            let pause = DOWNTIME_PERIOD * real.downtime / (1.0 - real.downtime).max(0.05);
            self.player.fire_accum = 0.0;
            self.trace(|| format!("downtime {pause:.2} s"));
            self.push(t + pause, EvKind::Player);
            return;
        }
        // Target.
        let current = self.player.target.filter(|&u| self.units[u].alive);
        let tgt = match current.or_else(|| self.nearest_target()) {
            Some(u) => u,
            None => {
                self.player.idle = true;
                return;
            }
        };
        self.rules.add("sim.targeting");
        if self.player.retarget && current.is_none() && real.retarget_delay > 0.0 {
            self.player.retarget = false;
            self.player.target = Some(tgt);
            self.push(t + real.retarget_delay, EvKind::Player);
            return;
        }
        self.player.retarget = false;
        self.player.target = Some(tgt);

        // Which weapon, and closing in for melee.
        if !self.s.rotation.is_empty() && self.player.burst_left == 0 {
            let want = self.choose_weapon();
            if want != self.cur {
                self.swap(want);
                return;
            }
        }
        if self.multi() && self.w().melee() {
            let d = dist(self.pos(tgt), (0.0, 0.0));
            let reach = self.w().reach;
            if d > reach && self.player.closed_on != Some(tgt) {
                self.rules.add("melee.reach");
                self.player.closed_on = Some(tgt);
                let go = (d - reach) / MELEE_CLOSING_SPEED;
                self.trace(|| format!("close in {go:.2} s"));
                self.push(t + go, EvKind::Player);
                return;
            }
        }

        // Form and ammo.
        if self.w().normal_attack.is_some() {
            self.rules.add("timing.incarnon");
            if self.player.incarnon_form && self.player.charges < 1.0 {
                self.player.incarnon_form = false;
                self.player.burst_left = 0;
                self.trace(|| "Incarnon charges spent; normal form".into());
            } else if !self.player.incarnon_form
                && self.player.charges >= self.incarnon_max()
                && self.incarnon_max() > 0.0
            {
                self.player.incarnon_form = true;
                self.player.burst_left = 0;
                self.trace(|| "transform to Incarnon form".into());
                self.push(t + INCARNON_TRANSFORM, EvKind::Player);
                return;
            }
        }
        let attack = self.current_attack();
        let p = self.profile(attack, tgt, Part::Body);
        let tm = p.timing.clone();
        let mut fr = tm.fire_rate.max(0.01);
        if self.w().peacemaker {
            // Fire rate ramps from 25% over 3.5 s of continuous fire and
            // resets after 2 s without a shot.
            if t - self.player.last_shot > exalted::PEACEMAKER_FIRE_RATE_RESET {
                self.player.fire_since = t;
            }
            fr *= exalted::peacemaker_fire_rate_share(t - self.player.fire_since);
        }
        let cost = if tm.ammo_cost > 0.0 { tm.ammo_cost } else { 1.0 };
        let incarnon_form = self.w().normal_attack.is_some() && self.player.incarnon_form;
        if !incarnon_form && tm.magazine.is_some() && self.player.mag + 1e-9 < cost {
            self.start_reload(&tm, fr);
            return;
        }

        // A weapon whose attacks are casts (Whipclaw) pays energy per attack.
        let weapon_cast = self.weapon_cast();
        if let Some((w, _)) = weapon_cast {
            if !self.pay_weapon_cast(w) {
                self.out.energy_wait += ENERGY_TICK;
                self.push(t + ENERGY_TICK, EvKind::Player);
                return;
            }
        }

        // A heavy attack, when the build does them and the combo is high
        // enough: it strikes after its wind-up, and the combo timer waits.
        if let Some(h) = self.heavy_now() {
            let wind = h.wind_up;
            self.rules.add("melee.heavy_wind_up");
            self.rules.add("melee.heavy_recovery");
            self.rules.add("melee.heavy_first_only");
            if t < self.combo_until {
                self.combo_until += wind;
            }
            self.player.first_shot.get_or_insert(t);
            self.player.last_shot = t;
            let next = wind + 1.0 / fr;
            self.player.fire_accum += next;
            self.trace(|| format!("heavy attack, wind-up {wind:.2} s"));
            self.fire(h.attack, tgt, t + wind, &tm);
            self.push(t + next, EvKind::Player);
            return;
        }

        // Fire.
        let (fire_delay, mut next) = self.intervals(&tm, fr);
        if let (Some((w, _)), Some(f)) = (weapon_cast, &self.s.frame) {
            next = next.max(f.resolved.outcomes[w].cast_time);
        }
        if incarnon_form {
            self.player.charges -= 1.0;
        } else if tm.magazine.is_some() {
            self.player.mag -= cost;
            self.rules.add("timing.ammo_cost");
        }
        self.out.rounds_used += if incarnon_form { 0.0 } else { cost };
        self.player.first_shot.get_or_insert(t);
        self.player.spool += 1;
        self.player.ramp_shots = self.player.ramp_shots.saturating_add(1);
        self.player.last_shot = t;
        self.player.fire_accum += next;
        self.fire(attack, tgt, t + fire_delay, &tm);
        self.push(t + next, EvKind::Player);
    }

    /// (delay until the shot leaves, time until the next decision).
    fn intervals(&mut self, tm: &Timing, fr: f64) -> (f64, f64) {
        let trigger = tm.trigger.clone().unwrap_or(TriggerType::Auto);
        if let Some(c) = tm.charge_time {
            return (c, c + 1.0 / fr);
        }
        match trigger {
            TriggerType::Burst | TriggerType::AutoBurst | TriggerType::MagBurst => {
                self.rules.add("timing.burst");
                let count = if trigger == TriggerType::MagBurst {
                    tm.magazine.unwrap_or(1.0)
                } else {
                    tm.burst_count.unwrap_or(1.0)
                };
                if self.player.burst_left == 0 {
                    self.player.burst_left = count.max(1.0) as u32;
                }
                self.player.burst_left -= 1;
                if self.player.burst_left > 0 {
                    let delay = tm.burst_delay.unwrap_or(1.0 / fr);
                    if self.rules.alt(&self.s.build.assume, "timing.burst_delay_unmodded") == Some("scaled") {
                        (0.0, delay * tm.burst_delay_scale)
                    } else {
                        (0.0, delay)
                    }
                } else {
                    (0.0, 1.0 / fr)
                }
            }
            TriggerType::Semi => (0.0, 1.0 / fr.min(self.s.realism.max_semi_rate)),
            TriggerType::AutoSpool => {
                let n = tm.spool.unwrap_or(0.0);
                let ramp = if n > 0.0 {
                    self.rules.add("timing.spool");
                    0.5 + 0.5 * (f64::from(self.player.spool) / n).min(1.0)
                } else {
                    1.0
                };
                (0.0, 1.0 / (fr * ramp))
            }
            _ => (0.0, 1.0 / fr),
        }
    }

    fn battery(tm: &Timing) -> Option<(f64, f64)> {
        match &tm.reload_style {
            Some(ReloadStyle::Regen { rate: Some(rate), delay }) if *rate > 0.0 => Some((*rate, delay.unwrap_or(0.0))),
            _ => None,
        }
    }

    fn start_reload(&mut self, tm: &Timing, fr: f64) {
        let t = self.t;
        let battery = Self::battery(tm);
        let time = match battery {
            Some((rate, delay)) => {
                self.rules.add("timing.battery");
                let d = (delay / (1.0 + tm.reload_speed_bonus).max(0.01)).max(0.5);
                d + tm.magazine.unwrap_or(1.0) / rate
            }
            None => {
                if self.player.reserve <= 0.0 {
                    self.player.out_of_ammo = true;
                    self.out.out_of_ammo_at.get_or_insert(t);
                    self.trace(|| "out of ammo".into());
                    return;
                }
                self.rules.add("timing.reload");
                tm.reload_time.unwrap_or(1.0)
            }
        };
        let delay = if battery.is_some() || !self.s.realism.manual_reload {
            self.rules.add("timing.reload_delay");
            1.0 / fr
        } else {
            0.0
        };
        self.player.reloading = true;
        self.player.burst_left = 0;
        self.player.spool = 0;
        self.player.first_reload.get_or_insert(t);
        self.out.reloads += 1;
        self.trace(|| format!("reload {:.3} s", delay + time));
        self.push(t + delay + time, EvKind::Player);
    }

    fn finish_reload(&mut self) {
        let p = self.profile_any();
        let tm = &p.timing;
        let cap = tm.magazine.unwrap_or(0.0);
        if Self::battery(tm).is_some() {
            self.player.mag = cap;
            return;
        }
        let take = (cap - self.player.mag).max(0.0).min(self.player.reserve);
        self.player.mag += take;
        self.player.reserve -= take;
    }

    fn fire(&mut self, attack: usize, tgt: usize, t_fire: f64, tm: &Timing) {
        self.out.shots += 1;
        if let Some(u) = self.weapon_use(self.wi) {
            u.shots += 1;
        }
        let saved = self.t;
        self.t = t_fire;
        let tp = self.pos(tgt);
        let d = dist(tp, (0.0, 0.0));
        self.rules.add("realism.accuracy_range");
        self.rules.add("realism.presets");
        if !self.rng.chance(self.s.realism.hit_chance(d)) {
            self.out.misses += 1;
            self.trace(|| "miss".into());
            self.t = saved;
            return;
        }
        let tpl = &self.s.templates[self.units[tgt].template];
        let aoe = self.w().weapon.attacks[attack].shot_type.as_ref().is_some_and(|s| s.value == ShotType::AoE);
        let head = tpl.scaled.head_multiplier.is_some();
        let part = if !aoe && self.marked(tgt, |m| m.growth).is_some() && {
            self.rules.add("realism.growth_hits");
            self.rng.chance(self.s.realism.growth_hit_rate)
        } {
            Part::Growth
        } else if !aoe && head && self.rng.chance(self.s.realism.headshot_rate) {
            Part::Head
        } else {
            Part::Body
        };
        let heavy = self.w().heavy.as_ref().filter(|h| h.attack == attack);
        let heavy_steps = heavy.map(|h| self.heavy_spend(h));
        if let Some(steps) = heavy_steps {
            let m = 1.0 + f64::from(steps);
            self.out.heavies += 1;
            self.out.heavy_multiplier_sum += m;
            self.trace(|| format!("heavy attack lands at {m:.0}x combo"));
        }
        let mut targets = vec![(tgt, part, d, 1.0)];
        // Punch through: bodies on the line behind the target.
        let pierce = (tm.punch_through / PUNCH_PER_BODY + 1e-9).floor() as usize;
        if pierce > 0 && d > 0.0 {
            self.rules.add("punch_through.bodies");
            self.rules.add("sim.hit_radius");
            let dir = (tp.0 / d, tp.1 / d);
            let mut behind: Vec<(usize, f64)> = self
                .alive_units()
                .into_iter()
                .filter(|&v| v != tgt)
                .filter_map(|v| {
                    let p = self.pos(v);
                    let along = p.0 * dir.0 + p.1 * dir.1;
                    let off = (p.0 * dir.1 - p.1 * dir.0).abs();
                    (along > d && off <= HIT_RADIUS).then_some((v, along))
                })
                .collect();
            behind.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (v, along) in behind.into_iter().take(pierce) {
                targets.push((v, Part::Body, along, 1.0));
            }
        }
        // Melee light attacks sweep an arc in front of the player.
        if let Some(ft) = self.sweep_follow_through(attack) {
            let swept = self.sweep(tgt, tp, d, &targets);
            let n0 = targets.len();
            for (i, (v, dd)) in swept.into_iter().enumerate() {
                targets.push((v, Part::Body, dd, ft.powi((n0 + i) as i32)));
            }
            if targets.len() > 1 {
                self.rules.add("melee.follow_through");
                self.rules.add("melee.hit_order");
            }
            if heavy_steps.is_none() {
                self.out.swings += 1;
                self.out.swing_hits += targets.len() as u32;
            }
        }
        // Whipclaw's explosion reaches everyone near its target.
        if let Some((_, r)) = self.weapon_cast().filter(|(_, r)| *r > 0.0) {
            for v in self.alive_units() {
                let q = self.pos(v);
                if v != tgt && dist(q, tp) <= r + HIT_RADIUS {
                    targets.push((v, Part::Body, dist(q, (0.0, 0.0)), 1.0));
                }
            }
        }
        let name = self.s.templates[self.units[tgt].template].scaled.name.clone();
        self.trace(|| format!("fire at {name} ({d:.1} m)"));
        for (u, part, dd, share) in targets {
            let k = falloff_factor(&tm.falloff, dd);
            if k < 1.0 {
                self.rules.add("aoe.falloff");
            }
            let travel = tm.projectile_speed.filter(|v| *v > 0.0).map(|v| dd / v).unwrap_or(0.0);
            let weapon = self.wi;
            let share = share * heavy_steps.map_or(1.0, |c| 1.0 + f64::from(c));
            let heavy = heavy_steps;
            self.push(
                t_fire + travel,
                EvKind::Land(Landing { weapon, attack, unit: u, part, falloff: k, share, heavy }),
            );
        }
        self.t = saved;
    }

    /// The held weapon's heavy attack, if the build does one now.
    fn heavy_now(&self) -> Option<&'a SimHeavy> {
        let w = self.w();
        let h = w.heavy.as_ref()?;
        (w.melee() && self.weapon_cast().is_none() && self.combo_count() >= h.at).then_some(h)
    }

    /// Follow Through when this attack is a melee strike that sweeps
    /// (`melee.follow_through`): melee, not AoE or projectiles, not a cast.
    fn sweep_follow_through(&self, attack: usize) -> Option<f64> {
        let w = self.w();
        if !w.melee() || self.weapon_cast().is_some() {
            return None;
        }
        let shot = w.weapon.attacks.get(attack)?.shot_type.as_ref().map(|s| &s.value);
        if !matches!(shot, None | Some(ShotType::HitScan)) {
            return None;
        }
        w.follow_through
    }

    /// Other enemies one melee strike at `tgt` reaches, nearest first, with
    /// their distance from the player (`melee.hitbox`, `melee.sweep_arc`):
    /// the player stands at Range from the target (or where it is, if
    /// closer) and sweeps Range + Sweep Radius through `melee_arc` degrees
    /// centred on the target.
    fn sweep(&mut self, tgt: usize, tp: (f64, f64), d: f64, taken: &[(usize, Part, f64, f64)]) -> Vec<(usize, f64)> {
        let w = self.w();
        let reach = w.reach;
        let radius = reach + w.sweep_radius + HIT_RADIUS;
        let half = (self.s.realism.melee_arc.clamp(0.0, 360.0) / 2.0).to_radians();
        self.rules.add("melee.hitbox");
        self.rules.add("melee.sweep_arc");
        self.rules.add("sim.hit_radius");
        if w.reach_bonus != 0.0 {
            self.rules.add("melee.range_mods");
        }
        let (dir, stand) = if d > 1e-9 {
            let dir = (tp.0 / d, tp.1 / d);
            let back = (d - reach).max(0.0);
            (dir, (dir.0 * back, dir.1 * back))
        } else {
            ((1.0, 0.0), (0.0, 0.0))
        };
        let mut hit: Vec<(usize, f64, f64)> = self
            .alive_units()
            .into_iter()
            .filter(|&v| v != tgt && !taken.iter().any(|x| x.0 == v))
            .filter_map(|v| {
                let q = self.pos(v);
                let rel = (q.0 - stand.0, q.1 - stand.1);
                let r = dist(rel, (0.0, 0.0));
                if r > radius {
                    return None;
                }
                // Inside the arc, or touching it within the hit radius.
                let along = rel.0 * dir.0 + rel.1 * dir.1;
                let angle = if r > 1e-9 { (along / r).clamp(-1.0, 1.0).acos() } else { 0.0 };
                let edge = if r > 1e-9 { (HIT_RADIUS / r).min(1.0).asin() } else { std::f64::consts::PI };
                (angle <= half + edge).then_some((v, r, dist(q, (0.0, 0.0))))
            })
            .collect();
        hit.sort_by(|a, b| a.1.total_cmp(&b.1));
        hit.into_iter().map(|(v, _, dd)| (v, dd)).collect()
    }

    // ------------------------------------------------------------ waves

    fn spawn(&mut self, wave: u32) {
        let sc = &self.s.scenario;
        let dummy = sc.kind == ScenarioKind::Dummy;
        for (ti, tpl) in self.s.templates.iter().enumerate() {
            let count = if dummy { 1 } else { tpl.count };
            for _ in 0..count {
                let (ox, oy) = if sc.spread > 0.0 {
                    let a = self.rng.f64() * std::f64::consts::TAU;
                    let r = sc.spread * self.rng.f64().sqrt();
                    (r * a.cos(), r * a.sin())
                } else {
                    (0.0, 0.0)
                };
                let moving = sc.moving && !dummy;
                if moving && !self.s.realism.enemy_ai {
                    self.rules.add("enemy.movement");
                }
                let (speed, stop) = match (moving, tpl.melee) {
                    (false, _) => (0.0, 0.0),
                    (true, true) => (6.0, 2.0),
                    (true, false) => (4.0, 12.0),
                };
                self.units.push(Unit {
                    template: ti,
                    spawn_t: self.t,
                    move_t: self.t,
                    pos0: (sc.distance + ox, oy),
                    dest: movement::toward_player((sc.distance + ox, oy), stop),
                    speed,
                    stop,
                    health: if dummy { f64::INFINITY } else { tpl.scaled.health },
                    shield: if dummy { 0.0 } else { tpl.scaled.shield },
                    overguard: if dummy { 0.0 } else { tpl.scaled.overguard },
                    alive: true,
                    dummy,
                    death_t: 0.0,
                    death_pos: (0.0, 0.0),
                    timed: BTreeMap::new(),
                    dots: BTreeMap::new(),
                    sundered: 0.0,
                    heat: None,
                    strip: Strip::default(),
                    blast: Vec::new(),
                    marks: Vec::new(),
                    rounds: tpl.gun.as_ref().and_then(|g| g.magazine).unwrap_or(0),
                    phase: 0.0,
                    spores: 0,
                    spore_cast: 0,
                    spore_host: false,
                    last_src: Src::Weapon,
                    last_weapon: 0,
                });
                self.ai_spawn(self.units.len() - 1);
            }
            if dummy {
                break;
            }
        }
        self.waves_spawned = wave + 1;
        let n = self.units.iter().filter(|u| u.alive).count();
        self.trace(|| format!("wave {} spawns ({n} alive)", wave + 1));
        if let Some(iv) = sc.wave_interval {
            if self.waves_spawned < self.total_waves() {
                self.push(self.t + iv, EvKind::Spawn(wave + 1));
            }
        }
        if self.player.idle {
            self.player.idle = false;
            self.push(self.t, EvKind::Player);
        }
    }

    // ------------------------------------------------------------ ticks

    fn dot_tick(&mut self, id: usize) {
        let d = self.dots[id].clone();
        self.wi = d.weapon;
        if d.left == 0 {
            return;
        }
        let host_alive = self.units[d.host].alive;
        let finish = |r: &mut Run, id: usize| {
            r.dots[id].left = 0;
            if let Some(n) = r.units[d.host].dots.get_mut(&d.kind) {
                *n = n.saturating_sub(1);
            }
        };
        match d.kind {
            DamageType::Gas => {
                self.rules.add("gas.cloud_position");
                let stacks = self.units[d.host].dots.get(&DamageType::Gas).copied().unwrap_or(1);
                let radius = gas_radius(stacks);
                let center = self.pos(d.host);
                for v in self.alive_units() {
                    if dist(self.pos(v), center) <= radius + HIT_RADIUS {
                        let l = self.defend(v, &d.tick_type, d.raw);
                        self.apply(v, &l, "Gas");
                        self.check_death(v, None);
                    }
                }
            }
            DamageType::Electricity => {
                if !host_alive && self.rules.alt(&self.s.build.assume, "electricity.stops_on_death").is_none() {
                    finish(self, id);
                    return;
                }
                self.rules.add("electricity.chain");
                let center = self.pos(d.host);
                for v in self.alive_units() {
                    if dist(self.pos(v), center) <= 3.0 + HIT_RADIUS {
                        let l = self.defend(v, &d.tick_type, d.raw);
                        self.apply(v, &l, "Electricity");
                        self.check_death(v, None);
                    }
                }
            }
            _ => {
                if !host_alive {
                    finish(self, id);
                    return;
                }
                let l = self.defend(d.host, &d.tick_type, d.raw);
                let src = d.kind.to_string();
                self.apply(d.host, &l, &src);
                self.check_death(d.host, None);
            }
        }
        self.dots[id].left -= 1;
        if self.dots[id].left == 0 {
            finish(self, id);
        } else {
            self.push(self.t + 1.0, EvKind::DotTick(id));
        }
    }

    fn heat_tick(&mut self, u: usize) {
        let Some(h) = self.units[u].heat.clone() else {
            return;
        };
        self.wi = h.weapon;
        if !self.units[u].alive {
            self.units[u].heat = None;
            return;
        }
        let l = self.defend(u, &DamageType::Heat, h.raw);
        self.apply(u, &l, "Heat");
        self.check_death(u, None);
        if self.t + 1.0 <= h.end + 1e-9 {
            self.push(self.t + 1.0, EvKind::HeatTick(u));
        } else {
            // Heat ends: armor starts coming back.
            let steps = self.strip_steps(u);
            let un = &mut self.units[u];
            un.heat = None;
            un.strip.ended = Some(self.t);
            un.strip.steps_at_end = steps;
        }
    }

    fn blast_fuse(&mut self, u: usize, id: u64) {
        let Some(i) = self.units[u].blast.iter().position(|(b, _)| *b == id) else {
            return;
        };
        let (_, h) = self.units[u].blast.remove(i);
        self.wi = self.units[u].last_weapon;
        let e = f64::from((0.3f32 * h as f32).max(1.0));
        let l = self.defend(u, &DamageType::Blast, e);
        self.apply(u, &l, "Blast");
        self.check_death(u, None);
    }

    // ------------------------------------------------------------ main loop

    pub fn run(mut self) -> RunResult {
        self.spawn(0);
        for i in 0..self.s.weapons.len() {
            if self.s.weapons[i].carried {
                continue;
            }
            self.wi = i;
            let attack = self.current_attack();
            let p0 = self.profile(attack, 0, Part::Body);
            let charges = self.incarnon_max();
            let tm = &p0.timing;
            let p = self.pl(i);
            p.mag = tm.magazine.unwrap_or(0.0);
            p.reserve = tm.ammo_max.unwrap_or(f64::INFINITY);
            p.charges = charges;
        }
        self.wi = 0;
        self.precast();
        self.push(0.0, EvKind::Player);
        if let Some(c) = &self.s.companion {
            self.push(0.0, EvKind::Companion);
            for (i, p) in c.precepts.iter().enumerate() {
                if matches!(p.effect, wf_engine::precept::PreceptEffect::PlayerBuff { .. }) {
                    self.push(0.0, EvKind::Precept(i));
                }
            }
        }
        self.push(self.s.scenario.duration, EvKind::End);
        if self.s.frame.as_ref().is_some_and(|f| f.resolved.outcomes.iter().any(|o| o.drain.is_some()))
            || self.has_heat_drain()
        {
            self.push(ENERGY_TICK, EvKind::EnergyTick);
        }
        while let Some(ev) = self.queue.pop() {
            if self.ended {
                break;
            }
            self.t = ev.t;
            self.wi = self.cur;
            match ev.kind {
                EvKind::Player => self.player_step(),
                EvKind::Equip(w) => self.fire_trigger_by(Trigger::Equip, Some(w)),
                EvKind::CastEnd(i) => self.cast_end(i),
                EvKind::EnergyTick => self.energy_tick(),
                EvKind::Spawn(w) => self.spawn(w),
                EvKind::Land(l) => self.land(l),
                EvKind::DotTick(id) => self.dot_tick(id),
                EvKind::HeatTick(u) => self.heat_tick(u),
                EvKind::BlastFuse { unit, id } => self.blast_fuse(unit, id),
                EvKind::Mark { cast, unit } => self.put_mark(unit, cast),
                EvKind::Pulse { cast, effect, generation } => self.pulse(cast, effect, generation),
                EvKind::Field { cast, generation } => self.field_tick(cast, generation),
                EvKind::Spark { from, cast, amount } => self.spark(from, cast, amount),
                EvKind::EnemyAttack(u) => self.enemy_attack(u),
                EvKind::Companion => self.companion_step(),
                EvKind::Precept(i) => self.precept_buff(i),
                EvKind::Charge { cast, effect, generation } => self.charge(cast, effect, generation),
                EvKind::Infect { cast, generation } => self.infect_tick(cast, generation),
                EvKind::Incoming(e) => self.ai_event(e),
                EvKind::End => self.ended = true,
            }
        }
        self.finish()
    }

    fn finish(mut self) -> RunResult {
        if self.me.on {
            self.me_update();
        }
        let end = self.t;
        self.ai_finish(end);
        self.combo_accum();
        for i in 0..self.ab.heat.len() {
            if self.fs.until[i] > end {
                self.heat_end(i);
            }
        }
        self.out.abilities = std::mem::take(&mut self.ab.stats);
        self.out.abilities.retain(|_, v| *v != 0.0);
        if self.multi() {
            let role = self.s.weapons[self.cur].role.clone();
            self.out.weapons.entry(role).or_default().held += end - self.held_since;
        }
        let first = |f: fn(&Player) -> Option<f64>| {
            std::iter::once(&self.player).chain(&self.stash).filter_map(f).min_by(|a, b| a.total_cmp(b))
        };
        let (first_shot, first_reload) = (first(|p| p.first_shot), first(|p| p.first_reload));
        let melee = self.s.weapons.iter().any(|w| w.melee() && !w.carried);
        let o = &mut self.out;
        o.end_time = end;
        if melee && end > 0.0 {
            o.combo_multiplier_avg = self.combo_area / end;
        }
        o.first_shot = first_shot;
        let start = first_shot.unwrap_or(0.0);
        let burst_end = first_reload.unwrap_or(end);
        let burst_damage = o.burst_dps;
        o.burst_dps = if burst_end > start { burst_damage / (burst_end - start) } else { 0.0 };
        o.sustained_dps = if end > start { o.total_damage / (end - start) } else { 0.0 };
        o.kills_per_minute = if end > 0.0 { f64::from(o.kills) * 60.0 / end } else { 0.0 };
        for (i, spec) in self.s.trackers.iter().enumerate() {
            let tr = &self.trackers[i];
            let mut covered = tr.covered - (tr.covered_until - end).max(0.0);
            if let Some(from) = tr.active_from {
                covered += end - from;
            }
            let stack_time = tr.stack_time + tr.stacks.iter().map(|(from, until)| until.min(end) - from).sum::<f64>();
            let share = |x: f64| if end > 0.0 { x / end } else { 0.0 };
            o.buff_uptime.insert(spec.mod_name.clone(), share(covered).clamp(0.0, 1.0));
            o.buff_stacks.insert(spec.mod_name.clone(), share(stack_time));
        }
        if let Some(f) = &self.s.frame {
            for (i, oc) in f.resolved.outcomes.iter().enumerate() {
                let fs = &self.fs;
                let mut on = fs.covered[i];
                if let Some(since) = fs.since[i] {
                    on += end - since;
                } else if fs.until[i].is_finite() {
                    on -= (fs.until[i] - end).max(0.0);
                }
                let share = if end > 0.0 { (on / end).clamp(0.0, 1.0) } else { 0.0 };
                if oc.drain.is_some() || oc.placed || !oc.effects.is_empty() || !oc.enemy.is_empty() {
                    o.buff_uptime.insert(oc.ability.clone(), share);
                    o.buff_stacks.insert(oc.ability.clone(), share);
                }
                o.casts.insert(oc.ability.clone(), fs.casts[i]);
            }
        }
        if let Some(c) = &self.s.companion {
            for (i, p) in c.precepts.iter().enumerate() {
                if matches!(p.effect, wf_engine::precept::PreceptEffect::PlayerBuff { .. }) && end > 0.0 {
                    let on = self.precept_covered[i] - (self.precept_until[i] - end).max(0.0);
                    o.buff_uptime.insert(p.name.clone(), (on / end).clamp(0.0, 1.0));
                }
            }
        }
        o.rules = self.rules.ids().collect();
        self.out
    }

    // ------------------------------------------------------------ frame

    /// Bit i set when cast i's buffs are on.
    fn active_mask(&self) -> u64 {
        let mut m = 0u64;
        for (i, &u) in self.fs.until.iter().enumerate().take(64) {
            if u > self.t {
                m |= 1 << i;
            }
        }
        m
    }

    /// Brings energy up to now: income (times an active multiplier) minus
    /// channel drains. A channel that runs dry ends where energy hit zero.
    fn energy_update(&mut self) {
        let s = self.s;
        let Some(f) = s.frame.as_ref() else { return };
        let t = self.t;
        let dt = t - self.fs.energy_t;
        if dt <= 0.0 {
            return;
        }
        let t0 = self.fs.energy_t;
        let mult = if self.fs.mult_until > t0 { self.fs.mult } else { 1.0 };
        let income = f.income * mult;
        let regen = self.regen_between(t0, t);
        let heat = self.heat_drain_between(t0, t);
        self.stat_add("energy_from_orbs", income * dt);
        self.stat_add("energy_from_regen", regen);
        self.stat_add("immolation_heat_drain_energy", heat);
        let drain: f64 = f
            .resolved
            .outcomes
            .iter()
            .enumerate()
            .filter(|(i, _)| self.fs.until[*i] > t0)
            .filter_map(|(_, o)| o.drain)
            .sum::<f64>()
            + heat / dt;
        let income = income + regen / dt;
        let mut e = self.fs.energy + (income - drain) * dt;
        self.out.energy_spent += drain * dt;
        if e < 0.0 {
            let out_at = t0 + self.fs.energy / (drain - income).max(1e-9);
            for i in 0..f.resolved.outcomes.len() {
                let drains = f.resolved.outcomes[i].drain.is_some() || self.ab.heat[i].is_some();
                if drains && self.fs.until[i] > t0 {
                    self.heat_end(i);
                    if let Some(since) = self.fs.since[i].take() {
                        self.fs.covered[i] += out_at - since;
                    }
                    self.fs.until[i] = out_at;
                    self.out.channel_drops += 1;
                    let name = f.resolved.outcomes[i].ability.clone();
                    self.trace(|| format!("{name} ends: out of energy"));
                }
            }
            self.out.energy_spent += e; // drain past zero was not spent
            e = 0.0;
        }
        self.fs.energy = e.min(f.resolved.stats.energy_max);
        self.fs.energy_t = t;
    }

    fn energy_tick(&mut self) {
        self.energy_update();
        if !self.ended {
            self.push(self.t + ENERGY_TICK, EvKind::EnergyTick);
        }
    }

    /// Casts what the rotation says is due. True when the player is busy
    /// (casting, or waiting for energy to bring the weapon back).
    fn frame_turn(&mut self) -> bool {
        let s = self.s;
        let Some(f) = s.frame.as_ref() else { return false };
        let t = self.t;
        self.energy_update();
        let casting = self.fs.casting_until > t + 1e-9;
        if casting && !self.ab.one_handed {
            self.push(self.fs.casting_until, EvKind::Player);
            return true;
        }
        // One cast at a time: during a one-handed cast the player only fires.
        for i in (0..f.resolved.outcomes.len()).filter(|_| !casting) {
            let o = &f.resolved.outcomes[i];
            // A weapon cast goes off with each attack; an infection needs a host.
            if o.weapon_attack.is_some() || !self.cast_has_target(i) {
                continue;
            }
            let mode = f.resolved.casts[i].mode;
            let on = self.fs.until[i] > t;
            let due = match mode {
                wf_engine::CastMode::Channel => !on,
                wf_engine::CastMode::Once => self.fs.casts[i] == 0,
                // A cast that lasts no time is cast once, not again every instant.
                wf_engine::CastMode::KeepUp if o.lasts() <= 0.0 => self.fs.casts[i] == 0,
                wf_engine::CastMode::KeepUp => !on || (o.refreshable && self.fs.until[i] - t < REFRESH_LEAD),
            };
            // Spores again on a live outbreak, at half cost (`ability.spores_recast`).
            let live = !due && self.spores_recast_due(i);
            if (!due && !live) || !self.cast_useful(i) {
                continue;
            }
            let Some(cost) = self.cast_cost(i) else { continue };
            let cost = if live { cost * 0.5 } else { cost };
            if self.fs.energy + 1e-9 >= cost {
                self.fs.energy -= cost;
                self.out.energy_spent += cost;
                self.fs.casts[i] += 1;
                self.fs.casting_until = t + o.cast_time;
                if mode == wf_engine::CastMode::KeepUp {
                    self.rules.add("frame.recast");
                }
                if live {
                    self.rules.add("ability.spores_recast");
                    self.rules.add("ability.spores_recast_timing");
                    self.ab.live_recast[i] = t;
                    self.stat_add("spores_live_recasts", 1.0);
                }
                if o.casting.per_target.is_some() {
                    self.stat_add(&format!("{}_energy", o.ability.to_lowercase().replace(' ', "_")), cost);
                }
                let (name, e) = (o.ability.clone(), self.fs.energy);
                self.trace(|| format!("cast {name} ({e:.0} energy left)"));
                self.push(t + o.cast_time, EvKind::CastEnd(i));
                if self.cast_started(i, o.cast_time) {
                    return false;
                }
                self.push(t + o.cast_time, EvKind::Player);
                return true;
            }
        }
        if let Some(w) = f.weapon_channel.filter(|_| self.cur == 0) {
            if self.fs.until[w] <= t {
                self.out.energy_wait += ENERGY_TICK;
                self.push(t + ENERGY_TICK, EvKind::Player);
                return true;
            }
        }
        false
    }

    /// Defensive and placed casts go up before the fight (`frame.precast`).
    fn precast(&mut self) {
        let s = self.s;
        let Some(f) = s.frame.as_ref() else { return };
        for (i, o) in f.resolved.outcomes.iter().enumerate() {
            let early = (!o.defense.is_empty() && self.me.on) || o.placed;
            if !early || f.resolved.casts[i].mode == wf_engine::CastMode::Channel || self.fs.energy < o.cost {
                continue;
            }
            self.rules.add("frame.precast");
            self.fs.energy -= o.cost;
            self.out.energy_spent += o.cost;
            self.fs.casts[i] += 1;
            let name = o.ability.clone();
            self.trace(|| format!("cast {name} before the fight"));
            self.cast_end(i);
        }
    }

    fn cast_end(&mut self, i: usize) {
        let s = self.s;
        let Some(f) = s.frame.as_ref() else { return };
        self.energy_update();
        let t = self.t;
        let o = &f.resolved.outcomes[i];
        // Channelled, placed, or up until its charges are spent.
        if o.lasts().is_infinite() {
            if self.fs.since[i].is_none() {
                self.fs.since[i] = Some(t);
            }
            self.fs.until[i] = f64::INFINITY;
            if f.weapon_channel == Some(i) && self.s.weapons[0].peacemaker && self.s.build.ramp_bursts.is_none() {
                // A new Peacemaker starts its ramp over.
                let p = self.pl(0);
                p.ramp_shots = 0;
                p.fire_since = t;
                p.last_shot = f64::NEG_INFINITY;
            }
        } else {
            let new_until = t + self.cast_lasts(i);
            self.fs.covered[i] += (new_until - self.fs.until[i].max(t)).max(0.0);
            self.fs.until[i] = new_until;
        }
        self.cast_landed(i);
        if let Some((x, d)) = o.energy_multiplier {
            self.fs.mult = x;
            self.fs.mult_until = t + d;
        }
        if !o.grows.is_empty() {
            self.grow_start(i);
        }
        for (ei, e) in o.enemy.iter().enumerate() {
            self.enemy_effect(i, ei, e);
        }
        if self.me.on {
            for di in 0..o.defense.len() {
                self.defense_on(i, di);
            }
        }
    }

    // ------------------------------------------------------------ abilities on enemies

    fn event(&mut self, what: &str) {
        *self.out.ability_events.entry(what.to_string()).or_default() += 1;
    }

    fn ability_name(&self, i: usize) -> String {
        self.s.frame.as_ref().map(|f| f.resolved.outcomes[i].ability.clone()).unwrap_or_default()
    }

    /// The mark cast `i` puts on enemies, if it has one.
    fn mark_spec(&self, i: usize) -> Option<&'a Mark> {
        let s: &'a Setup = self.s;
        s.frame.as_ref()?.resolved.outcomes.get(i)?.enemy.iter().find_map(|e| match e {
            EnemyEffect::Mark(m) => Some(m),
            _ => None,
        })
    }

    /// The first mark on `u` still on that passes `pick`: (cast, mark).
    fn marked(&self, u: usize, pick: impl Fn(&Mark) -> bool) -> Option<(usize, &'a Mark)> {
        let t = self.t;
        self.units[u]
            .marks
            .iter()
            .filter(|(_, until)| *until > t)
            .find_map(|&(i, _)| self.mark_spec(i).filter(|m| pick(m)).map(|m| (i, m)))
    }

    /// Bits of the casts whose vulnerability marks are on `u`.
    fn vuln_mask(&self, u: usize) -> u64 {
        let t = self.t;
        let mut m = 0u64;
        for &(i, until) in &self.units[u].marks {
            if until > t && i < 64 && self.mark_spec(i).is_some_and(|mk| mk.vulnerability != 0.0) {
                m |= 1 << i;
            }
        }
        m
    }

    /// Status duration abilities get: 1 + the status duration buffs of
    /// active casts (Prismatic Gem).
    fn ability_status_duration(&self) -> f64 {
        let Some(f) = &self.s.frame else { return 1.0 };
        let t = self.t;
        let extra: f64 = f
            .resolved
            .outcomes
            .iter()
            .enumerate()
            .filter(|(i, _)| self.fs.until[*i] > t)
            .flat_map(|(_, o)| o.effects.iter())
            .filter(|e| e.buff.kind == BuffKind::StatusDuration)
            .map(|e| e.buff.value)
            .sum();
        1.0 + extra
    }

    /// A proc from an ability hit of `damage` (`ability.status`): DoTs tick
    /// like a weapon's on the ability's damage.
    fn ability_proc(&mut self, u: usize, dt: &DamageType, damage: f64) {
        if !self.units[u].alive {
            return;
        }
        self.rules.add("ability.status");
        self.rules.add("status.durations");
        let sd = self.ability_status_duration();
        match dt {
            DamageType::Slash | DamageType::Toxin | DamageType::Electricity | DamageType::Gas => {
                let (coef, tick_type) =
                    if *dt == DamageType::Slash { (0.35, DamageType::Cinematic) } else { (0.5, dt.clone()) };
                let first = self.first_tick();
                let ticks = tick_count(1.0, 6.0 * sd, first);
                if ticks > 0 {
                    self.start_dot(u, dt, tick_type, (damage * coef).max(1.0), ticks);
                }
            }
            DamageType::Heat => self.start_heat(u, (damage * 0.5).max(1.0), sd),
            DamageType::Blast => {
                let cap = if self.s.templates[self.units[u].template].boss { 4 } else { 10 };
                self.add_blast(u, damage * 0.5, cap, sd);
            }
            _ => self.add_timed(u, dt, sd),
        }
    }

    /// One ability hit on `u`; procs its type when `proc`. Returns the type
    /// procced, for on-status triggers.
    fn ability_hit(&mut self, u: usize, dt: &DamageType, damage: f64, proc: bool, source: &str) {
        if !self.units[u].alive {
            return;
        }
        let l = self.defend(u, dt, damage);
        let before = self.src;
        if before == Src::Weapon {
            self.src = Src::Ability;
        }
        let dealt = self.apply(u, &l, source);
        self.src = before;
        self.curse_spread(u, dealt);
        if proc {
            self.ability_proc(u, dt, damage);
        }
    }

    fn enemy_effect(&mut self, i: usize, ei: usize, e: &'a EnemyEffect) {
        let t = self.t;
        let name = self.ability_name(i);
        self.rules.add("ability.marks_at_cast");
        match e {
            EnemyEffect::Mark(m) => {
                let mut now = 0;
                for (u, d) in self.mark_targets(m) {
                    let delay = if m.wave_speed > 0.0 { ((d - m.wave_start) / m.wave_speed).max(0.0) } else { 0.0 };
                    if delay <= 0.0 {
                        self.put_mark(u, i);
                        now += 1;
                    } else {
                        self.push(t + delay, EvKind::Mark { cast: i, unit: u });
                    }
                }
                self.trace(|| format!("{name} marks {now} enemy(ies) now"));
            }
            EnemyEffect::Strike { hits, radius, procs, cone } => {
                let mut n = 0;
                for (v, _) in self.in_reach(*radius, *cone) {
                    n += 1;
                    for h in hits {
                        self.ability_hit(v, &h.damage_type, h.damage, *procs, &name);
                    }
                    self.check_death(v, None);
                }
                self.event(&format!("{name} hits"));
                self.trace(|| format!("{name} hits {n} enemy(ies)"));
            }
            EnemyEffect::Pulse { every, count, .. } => {
                self.fs.pulse_gen[i] += 1;
                self.fs.pulses_left[i] = *count;
                self.fs.pulse_hits[i] = 0;
                let generation = self.fs.pulse_gen[i];
                self.push(t + every, EvKind::Pulse { cast: i, effect: ei, generation });
            }
            EnemyEffect::Beam { .. } => self.fs.beam_ready[i] = [t; 2],
            EnemyEffect::Infect(x) => self.infect_cast(i, x),
            // Checked on each weapon hit while the cast is on.
            EnemyEffect::Burst { .. } | EnemyEffect::Clones { .. } => {}
        }
    }

    fn put_mark(&mut self, u: usize, i: usize) {
        let Some(m) = self.mark_spec(i) else { return };
        if !self.units[u].alive {
            return;
        }
        let until = self.t + m.seconds;
        let marks = &mut self.units[u].marks;
        match marks.iter_mut().find(|(c, _)| *c == i) {
            Some(e) => e.1 = e.1.max(until),
            None => marks.push((i, until)),
        }
        if m.armor_reduction > 0.0 {
            self.rules.add("ability.mark_strip_largest");
        }
        if m.armor_strip > 0.0 && self.units[u].sundered < m.armor_strip {
            self.rules.add("ability.armor_strip");
            self.units[u].sundered = m.armor_strip.min(1.0);
        }
        self.field_start(i, u, until);
        if m.immobilize && self.units[u].overguard <= 0.0 {
            let p = self.pos(u);
            let un = &mut self.units[u];
            un.pos0 = p;
            un.move_t = un.move_t.max(until);
        }
        let name = self.ability_name(i);
        self.event(&format!("{name} marks"));
    }

    fn pulse(&mut self, i: usize, ei: usize, generation: u32) {
        let s: &'a Setup = self.s;
        let Some(f) = &s.frame else { return };
        let EnemyEffect::Pulse {
            hit,
            every,
            targets,
            radius,
            status_chance,
            infected_multiplier,
            ramp,
            cone,
            heat_bonus,
            chain,
            around_marked,
            ..
        } = &f.resolved.outcomes[i].enemy[ei]
        else {
            return;
        };
        let rings = *around_marked > 0.0;
        if self.fs.pulse_gen[i] != generation || (!rings && self.fs.until[i] <= self.t) {
            return;
        }
        let name = f.resolved.outcomes[i].ability.clone();
        // (enemy, hits it takes this pulse)
        let mut near: Vec<(usize, u32)> = if rings { self.ring_hits(i, *around_marked) } else { Vec::new() };
        if rings && near.is_empty() && !self.rings_left(i) {
            return;
        }
        if !rings {
            let picked: Vec<usize> =
                self.in_reach(*radius, *cone).into_iter().take(*targets as usize).map(|(v, _)| v).collect();
            let mut chained = Vec::new();
            if *chain > 0.0 {
                // Each enemy hit passes the stream to one more nearby.
                for &v in &picked {
                    let c = self.pos(v);
                    let next = self
                        .alive_units()
                        .into_iter()
                        .filter(|w| !picked.contains(w) && !chained.contains(w))
                        .map(|w| (w, dist(self.pos(w), c)))
                        .filter(|(_, d)| *d <= chain + HIT_RADIUS)
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    if let Some((w, _)) = next {
                        chained.push(w);
                    }
                }
                self.stat_add(&format!("{}_chain_hits", name.to_lowercase().replace(' ', "_")), chained.len() as f64);
            }
            near = picked.into_iter().chain(chained).map(|v| (v, 1)).collect();
        }
        let bonus = if *heat_bonus > 0.0 {
            self.rules.add("ability.inferno");
            1.0 + heat_bonus * self.ab.cast_heat[i]
        } else {
            1.0
        };
        let hit_any = !near.is_empty();
        for (v, times) in near {
            for _ in 0..times {
                if !self.units[v].alive {
                    break;
                }
                let proc = self.rng.chance(*status_chance);
                let k = if *infected_multiplier > 0.0 && self.units[v].spores > 0 {
                    self.rules.add("ability.infected_multiplier");
                    *infected_multiplier
                } else {
                    1.0
                };
                let k = if *ramp > 0.0 {
                    self.rules.add("ability.pulse_ramp");
                    self.fs.pulse_hits[i] += 1;
                    k * (1.0 + ramp * f64::from(self.fs.pulse_hits[i]))
                } else {
                    k
                };
                self.ability_hit(v, &hit.damage_type, hit.damage * k * bonus, proc, &name);
            }
            self.check_death(v, None);
        }
        if hit_any {
            self.event(&format!("{name} pulses"));
            if let Some(n) = &mut self.fs.pulses_left[i] {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    return;
                }
            }
        }
        if rings || self.fs.until[i] > self.t + every {
            self.push(self.t + every, EvKind::Pulse { cast: i, effect: ei, generation });
        }
    }

    /// Prismatic Gem: a weapon hit on `u` sends the beam's hits at it. Each
    /// ally has its own beam: `ally` 0 is the player, 1 the companion.
    fn beam(&mut self, u: usize, ally: usize) {
        let s: &'a Setup = self.s;
        let Some(f) = &s.frame else { return };
        let t = self.t;
        for i in 0..f.resolved.outcomes.len() {
            if self.fs.until[i] <= t || self.fs.beam_ready[i][ally] > t + 1e-9 {
                continue;
            }
            for e in &f.resolved.outcomes[i].enemy {
                let EnemyEffect::Beam { hits, every, procs, .. } = e else { continue };
                self.fs.beam_ready[i][ally] = t + every;
                if ally == 1 {
                    self.rules.add("ability.gem_companion_beam");
                }
                let name = f.resolved.outcomes[i].ability.clone();
                let mut out = HitOutcome::default();
                for h in hits {
                    if !self.units[u].alive {
                        break;
                    }
                    self.ability_hit(u, &h.damage_type, h.damage, *procs, &name);
                    if *procs {
                        out.procs.push(h.damage_type.clone());
                    }
                }
                self.event(&format!("{name} beams"));
                self.after_hit(&out);
                self.check_death(u, None);
            }
        }
    }

    /// Breach Surge: damage to a marked enemy may release a spark.
    fn maybe_spark(&mut self, u: usize, dealt: f64) {
        let Some((i, m)) = self.marked(u, |m| m.sparks.is_some()) else { return };
        let Some(sp) = &m.sparks else { return };
        let un = &self.units[u];
        if un.overguard > 0.0 {
            return;
        }
        let killed = !un.dummy && un.health <= 0.0;
        if !self.rng.chance(if killed { 1.0 } else { sp.chance }) {
            return;
        }
        let amount = (dealt * sp.multiplier).min(sp.cap.unwrap_or(f64::INFINITY)) * sp.crit_multiplier;
        self.push(self.t, EvKind::Spark { from: u, cast: i, amount });
    }

    fn spark(&mut self, from: usize, i: usize, amount: f64) {
        let Some(sp) = self.mark_spec(i).and_then(|m| m.sparks.as_ref()) else { return };
        self.rules.add("ability.spark_chain");
        let center = self.pos(from);
        let near: Vec<usize> = self
            .alive_units()
            .into_iter()
            .filter(|&v| v != from && dist(self.pos(v), center) <= sp.radius + HIT_RADIUS)
            .collect();
        self.event("sparks");
        if near.is_empty() {
            return;
        }
        let v = near[((self.rng.f64() * near.len() as f64) as usize).min(near.len() - 1)];
        let l = self.defend(v, &sp.damage_type, amount);
        let dealt = self.apply(v, &l, SPARK);
        if self.rng.chance(sp.status_chance) {
            self.ability_proc(v, &sp.damage_type, amount);
        }
        self.trace(|| format!("spark hits for {dealt:.0}"));
        self.check_death(v, None);
    }

    /// A marked enemy that dies explodes (Molecular Prime); explosions can
    /// kill and so chain.
    fn death_explosion(&mut self, u: usize) {
        let Some((i, m)) = self.marked(u, |m| m.explosion.is_some()) else { return };
        let Some(x) = &m.explosion else { return };
        self.rules.add("ability.explosion_mods");
        let name = self.ability_name(i);
        self.event(&format!("{name} explosions"));
        let center = self.pos(u);
        for v in self.alive_units() {
            let d = dist(self.pos(v), center);
            if v == u || d > x.radius + HIT_RADIUS {
                continue;
            }
            let k = 1.0 - x.falloff * (d / x.radius).min(1.0);
            let proc = self.rng.chance(x.status_chance);
            self.ability_hit(v, &x.damage_type, x.damage * k, proc, &name);
            self.check_death(v, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heat_strip_steps() {
        let s: Vec<f64> = (0..=4).map(|n| (heat_strip_fraction(n) * 1000.0).round() / 10.0).collect();
        assert_eq!(s, vec![0.0, 15.9, 29.3, 40.5, 50.0]);
        assert_eq!(heat_strip_fraction(9), 0.5);
    }

    #[test]
    fn gas_radius_grows_to_six() {
        assert_eq!(gas_radius(1), 3.0);
        assert!((gas_radius(4) - 3.9).abs() < 1e-9);
        assert_eq!(gas_radius(11), 6.0);
    }

    #[test]
    fn falloff_is_linear() {
        let f = Some(Falloff { start: 10.0, end: 20.0, reduction: 0.6 });
        assert_eq!(falloff_factor(&f, 5.0), 1.0);
        assert!((falloff_factor(&f, 15.0) - 0.7).abs() < 1e-12);
        assert!((falloff_factor(&f, 40.0) - 0.4).abs() < 1e-12);
    }

    /// Primary Dexterity@2821994: when the timer runs out one stack goes and
    /// the timer starts again.
    #[test]
    fn decay_drops_one_stack_at_a_time() {
        let mut tr = Tracker::default();
        for _ in 0..3 {
            tr.stacks.push_back((0.0, 20.0));
        }
        tr.expire(20.0, Some(20.0));
        assert_eq!(tr.stacks.len(), 2);
        assert_eq!(tr.stacks[0].1, 40.0);
        tr.expire(59.0, Some(20.0));
        assert_eq!(tr.stacks.len(), 1);
        tr.expire(60.0, Some(20.0));
        assert!(tr.stacks.is_empty());
    }

    #[test]
    fn triggers_parse() {
        assert_eq!(Trigger::parse("On Kill"), Some(Trigger::Kill));
        assert_eq!(Trigger::parse("On Weak Point hits with Primary Fire"), Some(Trigger::HeadHit));
        assert_eq!(Trigger::parse("On Melee Kill"), Some(Trigger::SlotKill("melee".into())));
        assert_eq!(Trigger::parse("On Equip"), Some(Trigger::Equip));
        assert_eq!(Trigger::parse("On Ability Cast"), None);
    }

    #[test]
    fn events_pop_in_time_then_schedule_order() {
        let mut h = BinaryHeap::new();
        h.push(Ev { t: 2.0, seq: 1, kind: EvKind::End });
        h.push(Ev { t: 1.0, seq: 3, kind: EvKind::End });
        h.push(Ev { t: 1.0, seq: 2, kind: EvKind::End });
        let order: Vec<(f64, u64)> = std::iter::from_fn(|| h.pop().map(|e| (e.t, e.seq))).collect();
        assert_eq!(order, vec![(1.0, 2), (1.0, 3), (2.0, 1)]);
    }
}
