//! Enemy AI (enemy realism): how enemies fire at the player (bursts,
//! pauses, reloads, cover after a reload, time to acquire and aim, hit
//! chance by range and player movement), the status effects their hits
//! put on the player, and the per-run numbers to compare with the game.
//!
//! Every number here is a rule in the `// enemy realism` block of
//! `wf_engine::rules`. With `realism.enemy_ai` off, the old steady fire in
//! `survive.rs` runs instead (used to check defences exactly).

use super::*;
use wf_engine::defense::HitMods;

/// Shots per burst when the data lists no BurstCount (`enemy.burst_fire`).
pub const DEFAULT_BURST: u32 = 5;
/// Seconds between bursts, uniform (`enemy.burst_fire`).
pub const BURST_PAUSE: (f64, f64) = (1.0, 2.0);
/// Chance and length of cover after a reload (`enemy.cover_after_reload`).
pub const COVER_CHANCE: f64 = 0.5;
pub const COVER_TIME: (f64, f64) = (2.0, 4.0);
/// First attack after spawning, uniform (`enemy.acquire`).
pub const ACQUIRE: (f64, f64) = (1.0, 1.5);
/// Aim starts at this share of the curve and is full after AIM_RAMP s.
pub const AIM_START: f64 = 0.5;
pub const AIM_RAMP: f64 = 2.0;
/// The aim curves' scale (`enemy.aim_graph`): players report that most enemy
/// shots miss, so the curve shapes (from the wiki's description) are scaled
/// down; the "high" reading keeps them at full size.
pub const AIM_SCALE: f64 = 0.1;
/// Hit chance lost per unit of player movement (`enemy.player_movement`).
pub const MOVE_PENALTY: f64 = 0.5;
/// Melee swings within reach that land (`enemy.melee_hits`).
pub const MELEE_HIT: f64 = 0.8;
/// Player damage-over-time procs (`player_status.dot_ticks`).
pub const DOT_TICKS: u32 = 6;

/// Which aim curve an enemy weapon follows (`enemy.aim_graph`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Aim {
    #[default]
    Rifle,
    Heavy,
    Pistol,
    Shotgun,
    Sniper,
    Melee,
}

impl Aim {
    /// From the enemy weapon's class and slot and the enemy's type.
    pub fn of(weapon: Option<&Weapon>, kind: &str, melee: bool) -> Aim {
        if melee {
            return Aim::Melee;
        }
        if kind.contains("heavy") {
            return Aim::Heavy;
        }
        let class = weapon.and_then(|w| w.class.as_ref()).map(|c| c.value.to_ascii_lowercase()).unwrap_or_default();
        let secondary = weapon.is_some_and(|w| w.slot.value == wf_core::WeaponSlot::Secondary);
        if class.contains("sniper") || kind.contains("sniper") {
            Aim::Sniper
        } else if class.contains("shotgun") {
            Aim::Shotgun
        } else if class.contains("pistol") || secondary {
            Aim::Pistol
        } else {
            Aim::Rifle
        }
    }

    /// Hit chance of one shot (pellet) at `d` metres, before aim time,
    /// movement and the realism scale.
    pub fn hit_chance(self, d: f64) -> f64 {
        let pts: &[(f64, f64)] = match self {
            Aim::Rifle => &[(0.0, 0.8), (10.0, 0.7), (25.0, 0.45), (50.0, 0.25)],
            Aim::Heavy => &[(0.0, 0.7), (10.0, 0.6), (25.0, 0.4), (50.0, 0.2)],
            Aim::Pistol => &[(0.0, 0.9), (8.0, 0.75), (20.0, 0.4), (40.0, 0.15)],
            Aim::Shotgun => &[(0.0, 0.9), (5.0, 0.7), (12.0, 0.35), (25.0, 0.1)],
            Aim::Sniper => &[(0.0, 0.3), (10.0, 0.5), (30.0, 0.8), (60.0, 0.6)],
            Aim::Melee => return MELEE_HIT,
        };
        lerp_points(pts, d)
    }

    /// The range band a gunner walks into and holds (`enemy.ai_movement`).
    pub fn band(self) -> (f64, f64) {
        match self {
            Aim::Rifle => (10.0, 20.0),
            Aim::Heavy => (8.0, 15.0),
            Aim::Pistol => (6.0, 15.0),
            Aim::Shotgun => (4.0, 10.0),
            Aim::Sniper => (25.0, 40.0),
            Aim::Melee => (0.0, 2.0),
        }
    }
}

/// The most any slow holds an enemy back; frozen enemies (10 Cold stacks)
/// are held to this rather than stopped (`status.cold_slow`).
pub const MAX_SLOW: f64 = 0.95;

/// Cold on an enemy (Status Effect@2836471): 50% at one stack, +5% per
/// further stack, 90% at nine; frozen at ten.
pub fn cold_slow(stacks: u32) -> f64 {
    match stacks {
        0 => 0.0,
        1..=9 => 0.5 + 0.05 * f64::from(stacks - 1),
        _ => MAX_SLOW,
    }
}

fn lerp_points(pts: &[(f64, f64)], x: f64) -> f64 {
    let (first, last) = (pts[0], pts[pts.len() - 1]);
    if x <= first.0 {
        return first.1;
    }
    for w in pts.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if x <= x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        }
    }
    last.1
}

/// Shots a gun fires in `seconds` under the AI model from its first shot,
/// with average pauses, no cover and full fire share: what
/// `incoming.shots_per_enemy_10s` should come to for one enemy in the open.
pub fn expected_shots(g: &Gun, seconds: f64) -> f64 {
    if g.melee {
        return (seconds / g.interval.max(1e-6)).floor() + 1.0;
    }
    let mag = g.magazine.unwrap_or(u32::MAX).max(1);
    let burst = if g.burst == 0 { mag } else { g.burst.min(mag) };
    let pause = (BURST_PAUSE.0 + BURST_PAUSE.1) / 2.0;
    let cover = if g.aim == Aim::Heavy { 0.0 } else { COVER_CHANCE * (COVER_TIME.0 + COVER_TIME.1) / 2.0 };
    let (mut t, mut n, mut left, mut in_burst, mut spool) = (0.0, 0.0, mag, burst, 0u32);
    while t <= seconds + 1e-9 {
        n += 1.0;
        left -= 1;
        in_burst -= 1;
        spool += 1;
        if left == 0 {
            t += g.reload.max(g.interval) + cover;
            left = mag;
            in_burst = burst;
            spool = 0;
        } else if in_burst == 0 {
            t += g.interval + pause;
            in_burst = burst.min(left);
        } else {
            t += shot_gap(g, spool);
        }
    }
    n
}

/// Seconds to the next shot inside a burst, with spool-up (`timing.spool`).
fn shot_gap(g: &Gun, spool: u32) -> f64 {
    match g.spool {
        Some(n) if n > 0.0 => g.interval / (0.5 + 0.5 * (f64::from(spool) / n).min(1.0)),
        _ => g.interval,
    }
}

/// Events of the enemy AI and the player's status effects.
#[derive(Debug)]
pub enum AiEv {
    /// Enemies pick their courses (every `movement::STEP` s).
    Move,
    /// A damage-over-time proc on the player ticks.
    Dot { kind: usize, generation: u32 },
    /// Magnetic drains energy.
    Drain { generation: u32 },
}

/// Per enemy.
#[derive(Debug, Clone, Default)]
pub struct UnitAi {
    /// Shots left in the current burst (0: the next shot starts one).
    pub burst_left: u32,
    /// When it first fired (aim ramps from then).
    pub first_shot: Option<f64>,
    /// In cover (no fire, no movement) until then.
    pub cover_until: f64,
    pub spool: u32,
    /// The cast whose pull it is under (counts each pull once).
    pub pulled: Option<usize>,
}

/// The AI's state during one run.
#[derive(Debug, Clone, Default)]
pub struct AiState {
    pub units: Vec<UnitAi>,
    /// A movement tick is queued.
    pub ticking: bool,
    pub out: RunIncoming,
}

/// Player damage-over-time kinds, by index.
pub const DOT_KINDS: [DamageType; 4] = [DamageType::Slash, DamageType::Toxin, DamageType::Heat, DamageType::Gas];

#[derive(Debug, Clone, Copy, Default)]
struct PDot {
    per_tick: f64,
    left: u32,
}

/// Status effects on the player (one stack per type, `player_status.procs`).
#[derive(Debug, Clone, Default)]
pub struct PlayerStatus {
    dots: [Option<PDot>; 4],
    dot_gen: [u32; 4],
    corrosive_until: f64,
    viral_until: f64,
    magnetic_until: f64,
    drain_gen: u32,
    /// Heat armor strip: the ramp started then (shifted back for steps
    /// already taken) and the proc ends then.
    heat_start: f64,
    heat_end: f64,
    /// Puncture (`player_status.puncture`) and Radiation
    /// (`player_status.radiation`) end then; Cold stacks
    /// (`player_status.cold`) each end on their own.
    puncture_until: f64,
    puncture_keep: f64,
    radiation_until: f64,
    cold_until: [f64; 4],
}

/// Heat's armor strip by step (`player_status.heat_strip`).
const HEAT_STRIP: [f64; 5] = [0.0, 0.159, 0.293, 0.405, 0.5];

impl PlayerStatus {
    fn heat_steps(&self, t: f64) -> usize {
        if self.heat_end <= 0.0 {
            return 0;
        }
        let ramp = |until: f64| (((until - self.heat_start) / 0.5).floor().max(0.0) as usize).min(4);
        if t < self.heat_end {
            ramp(t)
        } else {
            ramp(self.heat_end).saturating_sub(((t - self.heat_end) / 1.5).floor().max(0.0) as usize)
        }
    }

    /// Share of armor kept: Heat and Corrosive add (`player_status.strips_add`).
    pub fn armor_keep(&self, t: f64) -> f64 {
        let heat = HEAT_STRIP[self.heat_steps(t)];
        let corr = if t < self.corrosive_until { 0.26 } else { 0.0 };
        (1.0 - heat - corr).max(0.0)
    }

    /// Share of the player's damage kept under Puncture.
    pub fn damage_keep(&self, t: f64) -> f64 {
        if t < self.puncture_until {
            self.puncture_keep
        } else {
            1.0
        }
    }

    /// Share of fire rate and attack speed kept under Cold stacks.
    pub fn speed_keep(&self, t: f64) -> f64 {
        1.0 - 0.1 * self.cold_until.iter().filter(|u| t < **u).count() as f64
    }

    /// Share of gun hit chance kept under Radiation.
    pub fn accuracy_keep(&self, t: f64) -> f64 {
        if t < self.radiation_until {
            0.5
        } else {
            1.0
        }
    }

    pub fn mods(&self, t: f64) -> HitMods {
        HitMods {
            shield: if t < self.magnetic_until { 2.0 } else { 1.0 },
            health: if t < self.viral_until { 2.0 } else { 1.0 },
            skip_armor: false,
        }
    }

    pub fn magnetic_until(&self) -> f64 {
        self.magnetic_until
    }
}

/// What enemies did to the player in one run (`incoming` in the report).
#[derive(Debug, Clone, Default, Serialize)]
pub struct RunIncoming {
    /// Shots and swings enemies made (a multi-pellet shot counts once).
    pub shots: u32,
    pub pellets: u32,
    /// Seconds enemies with an attack were alive, summed over enemies.
    pub enemy_seconds: f64,
    /// Seconds the player was under fire (to the end, or to being downed).
    pub seconds: f64,
    /// Pellets that reached the player (blocked ones included), and the
    /// damage those that landed did to Overguard, shields and health.
    pub hits: u32,
    pub hits_landed: u32,
    pub hit_damage: f64,
    pub bursts: u32,
    pub reloads: u32,
    pub cover_pauses: u32,
    /// Bursts skipped through `enemy_fire_share`.
    pub held_bursts: u32,
    /// Sum of the shooter's distance over shots (mean = sum / shots).
    pub shot_distance: f64,
    pub downed_at: Option<f64>,
    /// Status procs on the player, and their damage, by type.
    pub procs: BTreeMap<String, u32>,
    pub status_damage: BTreeMap<String, f64>,
    /// Energy Magnetic procs drained.
    pub energy_drained: f64,
}

impl<'a> Run<'a> {
    pub(super) fn ai_on(&self) -> bool {
        self.s.realism.enemy_ai
    }

    /// A unit spawned: its AI state, first attack and first movement tick.
    pub(super) fn ai_spawn(&mut self, u: usize) {
        while self.ai.units.len() <= u {
            self.ai.units.push(UnitAi::default());
        }
        let tpl = &self.s.templates[self.units[u].template];
        let dummy = self.units[u].dummy;
        if self.ai_on() && !dummy {
            let (lo, hi) = tpl.gun.as_ref().map(|g| g.aim.band()).unwrap_or(Aim::Rifle.band());
            let un = &mut self.units[u];
            let d0 = (un.pos0.0 * un.pos0.0 + un.pos0.1 * un.pos0.1).sqrt();
            un.stop = d0.clamp(lo, hi);
            un.dest = movement::toward_player(un.pos0, un.stop);
            if !self.ai.ticking {
                self.ai.ticking = true;
                self.push(self.t, EvKind::Incoming(AiEv::Move));
            }
        }
        if !self.me.on || dummy {
            return;
        }
        let Some(g) = tpl.gun.as_ref() else { return };
        let first = if self.ai_on() {
            self.t + ACQUIRE.0 + self.rng.f64() * (ACQUIRE.1 - ACQUIRE.0)
        } else {
            self.units[u].phase = self.rng.f64() * survive::FIRE_CYCLE;
            self.t + 1.0 + self.rng.f64() * g.interval
        };
        self.push(first, EvKind::EnemyAttack(u));
    }

    pub(super) fn ai_event(&mut self, e: AiEv) {
        match e {
            AiEv::Move => self.move_tick(),
            AiEv::Dot { kind, generation } => self.player_dot(kind, generation),
            AiEv::Drain { generation } => self.magnetic_drain(generation),
        }
    }

    /// Chance a shot from `u` hits now (`enemy.aim_graph`, `enemy.acquire`,
    /// `enemy.player_movement`, `realism.ai_modifiers`).
    fn ai_hit_chance(&mut self, u: usize, g: &Gun) -> f64 {
        let r = &self.s.realism;
        if g.melee {
            self.rules.add("enemy.melee_hits");
            return (MELEE_HIT * r.incoming_hit_rate).clamp(0.0, 1.0);
        }
        self.rules.add("enemy.aim_graph");
        self.rules.add("enemy.acquire");
        self.rules.add("enemy.player_movement");
        let d = dist(self.pos(u), (0.0, 0.0));
        let since = self.ai.units[u].first_shot.map(|f| self.t - f).unwrap_or(0.0);
        let ramp = AIM_START + (1.0 - AIM_START) * (since / AIM_RAMP).clamp(0.0, 1.0);
        let moving = 1.0 - MOVE_PENALTY * r.player_movement.clamp(0.0, 1.0);
        let scale =
            if self.rules.alt(&self.s.build.assume, "enemy.aim_graph") == Some("high") { 1.0 } else { AIM_SCALE };
        (g.aim.hit_chance(d) * scale * ramp * moving * r.incoming_hit_rate).clamp(0.0, 1.0)
    }

    /// Enemy `u` attacks under the AI model (after the disarm check).
    pub(super) fn ai_attack(&mut self, u: usize) {
        let s: &'a Setup = self.s;
        let Some(g) = s.templates[self.units[u].template].gun.as_ref() else { return };
        let t = self.t;
        self.rules.add("realism.ai_modifiers");
        if self.ai.units[u].cover_until > t {
            let at = self.ai.units[u].cover_until;
            self.push(at, EvKind::EnemyAttack(u));
            return;
        }
        let stretch = 1.0 / (1.0 - self.slow_of(u));
        if g.melee {
            self.rules.add("enemy.melee_timing");
            if dist(self.pos(u), (0.0, 0.0)) > survive::MELEE_REACH {
                self.push(t + 0.25, EvKind::EnemyAttack(u));
                return;
            }
            let p = self.ai_hit_chance(u, g);
            self.ai.out.shots += 1;
            if self.land_attack(u, g, p) {
                return;
            }
            self.push(t + g.interval * stretch, EvKind::EnemyAttack(u));
            return;
        }
        self.rules.add("enemy.weapon_stats");
        self.rules.add(if g.burst == 0 { "enemy.heavy_sustained" } else { "enemy.burst_fire" });
        let mag = g.magazine.unwrap_or(0);
        if self.ai.units[u].burst_left == 0 {
            // A new burst: it may be held (line of sight, `enemy_fire_share`).
            let share = s.realism.enemy_fire_share.clamp(0.0, 1.0);
            if share < 1.0 && !self.rng.chance(share) {
                self.ai.out.held_bursts += 1;
                let len = f64::from(g.burst.max(1)) * g.interval + self.pause();
                self.push(t + len * stretch, EvKind::EnemyAttack(u));
                return;
            }
            let rounds = if mag > 0 { self.units[u].rounds.max(1) } else { u32::MAX };
            let n = if g.burst == 0 { rounds } else { g.burst.min(rounds) };
            self.ai.units[u].burst_left = n.max(1);
            self.ai.out.bursts += 1;
        }
        let p = self.ai_hit_chance(u, g);
        if self.ai.units[u].first_shot.is_none() {
            self.ai.units[u].first_shot = Some(t);
        }
        self.ai.out.shots += 1;
        self.ai.out.shot_distance += dist(self.pos(u), (0.0, 0.0));
        if self.land_attack(u, g, p) {
            return;
        }
        let ai = &mut self.ai.units[u];
        ai.burst_left -= 1;
        ai.spool += 1;
        let spool = ai.spool;
        let mut next = t;
        let mut reload = false;
        if mag > 0 {
            let un = &mut self.units[u];
            un.rounds = un.rounds.saturating_sub(1);
            if un.rounds == 0 {
                un.rounds = mag;
                reload = true;
            }
        }
        if reload {
            let ai = &mut self.ai.units[u];
            ai.burst_left = 0;
            ai.spool = 0;
            self.ai.out.reloads += 1;
            next += g.reload.max(g.interval) * stretch;
            if g.aim != Aim::Heavy {
                self.rules.add("enemy.cover_after_reload");
                if self.rng.chance(COVER_CHANCE) {
                    let len = COVER_TIME.0 + self.rng.f64() * (COVER_TIME.1 - COVER_TIME.0);
                    self.ai.units[u].cover_until = next + len;
                    self.ai.out.cover_pauses += 1;
                    next += len;
                }
            }
        } else if self.ai.units[u].burst_left == 0 {
            next += (g.interval + self.pause()) * stretch;
            if g.spool.is_some() && g.burst > 0 {
                self.ai.units[u].spool = 0;
            }
        } else {
            next += shot_gap(g, spool) * stretch;
        }
        self.push(next, EvKind::EnemyAttack(u));
    }

    fn pause(&mut self) -> f64 {
        BURST_PAUSE.0 + self.rng.f64() * (BURST_PAUSE.1 - BURST_PAUSE.0)
    }

    /// The slow on `u` now (none with Overguard): the strongest ability slow
    /// and Cold's, combined (`ability.slow_stack`).
    pub(super) fn slow_of(&mut self, u: usize) -> f64 {
        if self.units[u].overguard > 0.0 {
            return 0.0;
        }
        let t = self.t;
        let ability = self.units[u]
            .marks
            .iter()
            .filter(|(_, until)| *until > t)
            .filter_map(|(i, _)| self.mark_spec(*i).map(|m| m.slow))
            .fold(0.0, f64::max)
            .max(self.aura_slow(u))
            .clamp(0.0, 1.0);
        if ability > 0.0 {
            self.rules.add("ability.slow");
        }
        let cold = cold_slow(self.count(u, &DamageType::Cold));
        if cold > 0.0 {
            self.rules.add("status.cold_slow");
        }
        if ability > 0.0 && cold > 0.0 {
            self.rules.add("ability.slow_stack");
        }
        (1.0 - (1.0 - ability) * (1.0 - cold)).clamp(0.0, MAX_SLOW)
    }

    // ------------------------------------------------------------ status on the player

    /// A landed pellet of `g` may proc on the player (`player_status.procs`).
    pub(super) fn maybe_proc(&mut self, g: &Gun) {
        if g.status_chance <= 0.0 || g.procs.is_empty() {
            return;
        }
        self.rules.add("player_status.procs");
        if self.me.overguard > 0.0 || !self.rng.chance(g.status_chance.min(1.0)) {
            return;
        }
        let weights: Vec<f64> = g.procs.iter().map(|(_, d)| *d).collect();
        let Some(k) = self.rng.pick(&weights) else { return };
        let kind = g.procs[k].0.clone();
        self.player_proc(&kind, g.other + g.toxin);
    }

    /// A proc of `kind` from a hit of `base` damage (level-scaled).
    pub(super) fn player_proc(&mut self, kind: &DamageType, base: f64) {
        let t = self.t;
        *self.ai.out.procs.entry(kind.to_string()).or_default() += 1;
        let name = kind.to_string();
        self.trace(|| format!("{name} proc on the player"));
        let ps = &mut self.pst;
        match kind {
            DamageType::Slash | DamageType::Toxin | DamageType::Heat | DamageType::Gas => {
                let (i, share, rule) = match kind {
                    DamageType::Slash => (0, 0.1, "player_status.slash"),
                    DamageType::Toxin => (1, 0.5, "player_status.toxin"),
                    DamageType::Heat => (2, 0.5, "player_status.heat_dot"),
                    _ => (3, 0.5, "player_status.gas"),
                };
                self.rules.add(rule);
                self.rules.add("player_status.dot_ticks");
                if i == 0 {
                    self.rules.add("player_status.slash_shields");
                }
                if i == 2 {
                    self.rules.add("player_status.heat_strip");
                    // A new proc keeps the strip reached and ramps on from it.
                    ps.heat_start = t - 0.5 * ps.heat_steps(t) as f64;
                    ps.heat_end = t + 6.0;
                }
                ps.dots[i] = Some(PDot { per_tick: base * share, left: DOT_TICKS });
                ps.dot_gen[i] += 1;
                let generation = ps.dot_gen[i];
                self.push(t + 1.0, EvKind::Incoming(AiEv::Dot { kind: i, generation }));
            }
            DamageType::Corrosive => {
                self.rules.add("player_status.corrosive");
                self.rules.add("player_status.strips_add");
                ps.corrosive_until = t + 8.0;
            }
            DamageType::Viral => {
                self.rules.add("player_status.viral");
                ps.viral_until = t + 6.0;
            }
            DamageType::Magnetic => {
                self.rules.add("player_status.magnetic");
                ps.magnetic_until = t + 3.0;
                ps.drain_gen += 1;
                let generation = ps.drain_gen;
                self.me_update();
                self.me.regen_at = self.me.regen_at.max(t + 3.0);
                self.magnetic_drain(generation);
            }
            DamageType::Puncture => {
                self.rules.add("player_status.puncture");
                let literal = self.rules.alt(&self.s.build.assume, "player_status.puncture") == Some("literal");
                let ps = &mut self.pst;
                ps.puncture_until = t + 10.0;
                ps.puncture_keep = if literal { 0.3 } else { 0.7 };
            }
            DamageType::Cold => {
                self.rules.add("player_status.cold");
                let ps = &mut self.pst;
                // A new stack takes a free slot, else replaces the one ending soonest.
                let i = (0..4).min_by(|&a, &b| ps.cold_until[a].total_cmp(&ps.cold_until[b])).unwrap_or(0);
                ps.cold_until[i] = t + 6.0;
            }
            DamageType::Radiation => {
                self.rules.add("player_status.radiation");
                self.pst.radiation_until = t + 4.0;
            }
            DamageType::Impact | DamageType::Electricity => self.rules.add("player_status.no_effect"),
            _ => self.rules.add("player_status.not_simulated"),
        }
    }

    fn player_dot(&mut self, i: usize, generation: u32) {
        if self.ended || self.me.dead || self.pst.dot_gen[i] != generation {
            return;
        }
        let Some(mut d) = self.pst.dots[i] else { return };
        let kind = &DOT_KINDS[i];
        let (other, toxin) = if i == 1 { (0.0, d.per_tick) } else { (d.per_tick, 0.0) };
        let dealt = self.hit_player(other, toxin, false, true, i == 0, &[(kind.clone(), 1.0)]);
        *self.ai.out.status_damage.entry(kind.to_string()).or_default() += dealt.unwrap_or(0.0);
        d.left -= 1;
        self.pst.dots[i] = (d.left > 0).then_some(d);
        if d.left > 0 && !self.me.dead {
            self.push(self.t + 1.0, EvKind::Incoming(AiEv::Dot { kind: i, generation }));
        }
    }

    fn magnetic_drain(&mut self, generation: u32) {
        if self.pst.drain_gen != generation || self.t >= self.pst.magnetic_until - 1e-9 {
            return;
        }
        if self.s.frame.is_some() {
            self.energy_update();
            let take = self.fs.energy.min(30.0);
            self.fs.energy -= take;
            self.ai.out.energy_drained += take;
        }
        self.push(self.t + 1.0, EvKind::Incoming(AiEv::Drain { generation }));
    }

    /// End of run: enemy-seconds and the incoming numbers into the result.
    pub(super) fn ai_finish(&mut self, end: f64) {
        if !self.me.on {
            return;
        }
        let stop = self.out.survival.as_ref().and_then(|s| s.died_at).unwrap_or(end);
        let mut secs = 0.0;
        for un in &self.units {
            if un.dummy || self.s.templates[un.template].gun.is_none() {
                continue;
            }
            let until = if un.alive { stop } else { un.death_t.min(stop) };
            secs += (until - un.spawn_t).max(0.0);
        }
        let mut o = std::mem::take(&mut self.ai.out);
        o.enemy_seconds = secs;
        o.seconds = stop;
        o.downed_at = self.out.survival.as_ref().and_then(|s| s.died_at);
        self.out.incoming = Some(o);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// status.cold_slow: 50% at one stack, +5% a stack, 90% at nine, frozen
    /// (held to the 95% cap) at ten.
    #[test]
    fn cold_slows_by_stacks() {
        assert_eq!(cold_slow(0), 0.0);
        assert!((cold_slow(1) - 0.5).abs() < 1e-12);
        assert!((cold_slow(5) - 0.7).abs() < 1e-12);
        assert!((cold_slow(9) - 0.9).abs() < 1e-12);
        assert_eq!(cold_slow(10), MAX_SLOW);
    }

    #[test]
    fn aim_curves_interpolate() {
        assert_eq!(Aim::Rifle.hit_chance(0.0), 0.8);
        assert!((Aim::Rifle.hit_chance(17.5) - 0.575).abs() < 1e-12);
        assert_eq!(Aim::Rifle.hit_chance(80.0), 0.25);
        // Snipers are worse up close than at range.
        assert!(Aim::Sniper.hit_chance(5.0) < Aim::Sniper.hit_chance(30.0));
        assert!(Aim::Pistol.hit_chance(5.0) > Aim::Pistol.hit_chance(30.0));
    }

    #[test]
    fn expected_shots_count_bursts_and_reloads() {
        // 5-shot bursts at 20/s with 1.5 s average pauses: about 3 bursts
        // (15 shots, 0.2 s each) per 5.25 s.
        let g = Gun { interval: 0.05, magazine: Some(60), reload: 2.4, burst: 5, ..Default::default() };
        let n = expected_shots(&g, 10.0);
        assert!((26.0..=32.0).contains(&n), "{n}");
        // A heavy fires its whole magazine, then reloads.
        let h =
            Gun { interval: 0.08, magazine: Some(90), reload: 4.2, burst: 0, aim: Aim::Heavy, ..Default::default() };
        assert_eq!(expected_shots(&h, 5.0), 63.0);
    }

    #[test]
    fn heat_strip_ramps_then_recovers() {
        let ps = PlayerStatus { heat_start: 0.0, heat_end: 6.0, ..Default::default() };
        assert_eq!(ps.armor_keep(0.0), 1.0);
        assert!((ps.armor_keep(0.6) - (1.0 - 0.159)).abs() < 1e-12);
        assert!((ps.armor_keep(3.0) - 0.5).abs() < 1e-12);
        // 6 s to come back: one step every 1.5 s after the proc ends.
        assert!((ps.armor_keep(7.6) - (1.0 - 0.405)).abs() < 1e-12);
        assert_eq!(ps.armor_keep(12.1), 1.0);
    }
}
