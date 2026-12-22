//! The companion in a fight: its attacks and target switching, its
//! precepts, and its body (enemies shoot it, it goes down and revives).
//! Rules: companion.*, precept.* in `wf_engine::rules`.

use super::*;
use wf_core::{SourceKind, Sourced, Stat};
use wf_engine::defense::{self, Pools, OVERSHIELD_CAP, RECHARGE_DELAY, RECHARGE_DELAY_GATED};
use wf_engine::pet::Body;
use wf_engine::precept::{ModUse, Precept, PreceptEffect, Strike};

/// Share of enemy attacks aimed at the companion while it is up (`companion.aggro`).
pub const COMPANION_AGGRO: f64 = 0.2;
/// Share of enemy attacks Mischief's decoy draws (`companion.decoy_aggro`).
pub const DECOY_AGGRO: f64 = 0.5;
/// Seconds to pick a new target, and how fast and how close a beast
/// gets to it (`companion.retarget`).
pub const RETARGET: f64 = 0.5;
pub const PET_SPEED: f64 = MELEE_CLOSING_SPEED;
pub const PET_REACH: f64 = 2.5;
/// A hound's specters need an enemy this close (Diversified Denial article).
const SPECTER_REACH: f64 = 40.0;

/// The companion side of a fight: the weapon it attacks with, its body and
/// its precepts.
pub struct SimCompanion {
    pub name: String,
    pub weapon: Weapon,
    pub attack: usize,
    pub mods: Vec<ResolvedMod>,
    /// Its weapon's build: mods and the player's `assume`.
    pub build: Build,
    /// Precepts the fight acts on.
    pub precepts: Vec<Precept>,
    pub body: Body,
    /// Claws and hound weapons: it runs to its target and its hits count
    /// as melee.
    pub melee: bool,
    /// Its weapon attacks at all (a sentinel needs Assault Mode).
    pub attacks: bool,
    /// Enemies its weapon can pick: within this distance of the player.
    pub range: Option<f64>,
}

/// What one run's companion did and what was done to it.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RunCompanion {
    /// Weapon attacks made (specters' and precept hits not counted).
    pub attacks: u32,
    /// Damage of all its hits, precepts included (status ticks count
    /// under their status).
    pub damage: f64,
    pub precept_damage: f64,
    /// Enemies whose last damage was the companion's.
    pub kills: u32,
    /// Status procs its hits applied.
    pub procs: u32,
    /// Uses per precept.
    pub precepts: BTreeMap<String, u32>,
    /// Times it switched to a new target.
    pub retargets: u32,
    /// Enemy hits that landed on it, and their damage.
    pub hits_taken: u32,
    pub damage_taken: f64,
    /// Times incapacitated, and seconds spent so.
    pub downs: u32,
    pub time_downed: f64,
    /// Enemy hits Mischief's decoy took.
    pub decoy_hits: u32,
    /// Enemy attacks stopped by a precept's stun, blind or disarm.
    pub attacks_stopped: u32,
}

/// Where an enemy attack goes (`companion.aggro`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    Player,
    Pet,
    Decoy,
    /// A precept stops it (stun, blind, disarm).
    Held,
}

#[derive(Debug)]
pub enum PetEv {
    Revive,
    DecoyEnd(u32),
    /// Hit `left` of precept `precept`'s strike, last on `at`.
    Strike {
        precept: usize,
        left: u32,
        at: Option<usize>,
    },
    Heal {
        left: u32,
        amount: f64,
    },
    Shield(f64),
}

/// What a companion hit's damage depends on.
#[derive(Hash, PartialEq, Eq)]
pub(super) struct PetKey {
    template: usize,
    armor: u64,
    statuses: [u32; 7],
    other: u32,
    abilities: u64,
    marks: u64,
    strip: u64,
    /// The precept attack's damage multiplier (1 for a normal attack).
    mult: u64,
    /// The precept whose strike this is (u32::MAX: the weapon).
    precept: u32,
    /// Fear Sense marks on the enemy.
    fear: u32,
}

#[derive(Debug, Clone, Default)]
struct Decoy {
    health: f64,
    shield: f64,
}

/// The companion's state during one run.
#[derive(Default)]
pub(super) struct PetState {
    /// Rounds left (None until its first attack).
    pub mag: Option<f64>,
    pub cache: HashMap<PetKey, Rc<Profile>>,
    /// Per precept: when it can be used next, and (buffs) when it ends.
    pub ready: Vec<f64>,
    pub until: Vec<f64>,
    pub covered: Vec<f64>,
    target: Option<usize>,
    pos: (f64, f64),
    on: bool,
    health: f64,
    shield: f64,
    overshield: f64,
    t: f64,
    regen_at: f64,
    gate_until: f64,
    invuln_until: f64,
    replenished: f64,
    down: bool,
    down_since: f64,
    revive_at: f64,
    busy_until: f64,
    decoy: Option<Decoy>,
    decoy_gen: u32,
    specters_until: f64,
    /// Per unit: Fear Sense mark expiries.
    fear: HashMap<usize, Vec<f64>>,
    /// Per unit: held (stunned, blinded, disarmed) until.
    held: HashMap<usize, f64>,
    /// A weapon attack event is queued.
    queued: bool,
}

impl PetState {
    pub fn new(s: &Setup) -> PetState {
        let Some(c) = &s.companion else { return PetState::default() };
        let n = c.precepts.len();
        PetState {
            ready: vec![0.0; n],
            until: vec![0.0; n],
            covered: vec![0.0; n],
            on: true,
            health: c.body.health,
            shield: c.body.shield,
            replenished: c.body.shield,
            ..PetState::default()
        }
    }
}

impl<'a> Run<'a> {
    fn pet(&self) -> &'a SimCompanion {
        let s: &'a Setup = self.s;
        s.companion.as_ref().expect("a companion")
    }

    fn pet_out(&mut self) -> &mut RunCompanion {
        self.out.companion.get_or_insert_with(RunCompanion::default)
    }

    /// The first events: the weapon, and every precept that acts on its own.
    pub(super) fn pet_start(&mut self) {
        let Some(c) = &self.s.companion else { return };
        self.out.companion = Some(RunCompanion::default());
        if !c.attacks {
            self.rules.add("companion.weapon_precept");
        }
        self.pet.queued = true;
        self.push(0.0, EvKind::Companion);
        for (i, p) in c.precepts.iter().enumerate() {
            let acts = !matches!(
                p.effect,
                PreceptEffect::Attack { .. } | PreceptEffect::StripOnHit { .. } | PreceptEffect::WeaponAttack { .. }
            );
            if acts {
                self.push(0.0, EvKind::Precept(i));
            }
        }
    }

    /// The buff precept `i` gives the player while it is on.
    pub(super) fn pet_buff(&self, i: usize) -> Option<Buff> {
        let p = &self.s.companion.as_ref()?.precepts.get(i)?;
        match &p.effect {
            PreceptEffect::PlayerBuff { buff, .. } => Some(buff.clone()),
            PreceptEffect::Charm { .. } => Some(Buff {
                label: "Charm".into(),
                kind: BuffKind::CritChanceFloor,
                value: wf_engine::precept::CHARM_CRIT_FLOOR,
            }),
            _ => None,
        }
    }

    /// Bit i set while companion precept i's buff is on.
    pub(super) fn precept_mask(&self) -> u64 {
        let mut m = 0u64;
        for (i, &u) in self.pet.until.iter().enumerate().take(64) {
            if u > self.t {
                m |= 1 << i;
            }
        }
        m
    }

    /// Buff uptimes and time downed, when the run ends at `end`.
    pub(super) fn pet_finish(&mut self, end: f64) {
        let Some(c) = &self.s.companion else { return };
        if end > 0.0 {
            for (i, p) in c.precepts.iter().enumerate() {
                if matches!(p.effect, PreceptEffect::PlayerBuff { .. } | PreceptEffect::Charm { .. }) {
                    let on = self.pet.covered[i] - (self.pet.until[i] - end).max(0.0);
                    o_insert(&mut self.out.buff_uptime, &p.name, (on / end).clamp(0.0, 1.0));
                }
            }
        }
        if self.pet.down {
            let since = self.pet.down_since;
            self.pet_out().time_downed += (end - since).max(0.0);
        }
    }

    /// A kill whose last damage was the companion's.
    pub(super) fn pet_kill(&mut self) {
        if self.s.companion.is_some() {
            self.pet_out().kills += 1;
        }
    }

    // ------------------------------------------------------------ attacks

    /// Fear Sense marks on `u` now.
    fn fear_on(&self, u: usize) -> u32 {
        self.pet.fear.get(&u).map_or(0, |v| v.iter().filter(|&&e| e > self.t).count() as u32)
    }

    fn fear_bonus(&self) -> f64 {
        self.pet()
            .precepts
            .iter()
            .find_map(|p| match p.effect {
                PreceptEffect::Mark { bonus, .. } => Some(bonus),
                _ => None,
            })
            .unwrap_or(0.0)
    }

    fn pet_key(&mut self, u: usize, mult: f64, precept: u32, fear: u32) -> (PetKey, Target) {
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
            precept,
            fear,
        };
        (key, target)
    }

    /// The player's effects on enemies that reach the companion's hits
    /// (`companion.no_frame_buffs`).
    fn enemy_side_buffs(&mut self, u: usize) -> Vec<Buff> {
        let mine = (*self.build_for(u)).clone();
        mine.buffs.into_iter().filter(|b| matches!(b.kind, BuffKind::Vulnerability { .. })).collect()
    }

    /// The companion's weapon hit on `u`: its own weapon and mods, the
    /// enemy's state, and only the frame effects that act on enemies.
    fn pet_profile(&mut self, u: usize, mult: f64) -> Rc<Profile> {
        let fear = self.fear_on(u);
        let (key, target) = self.pet_key(u, mult, u32::MAX, fear);
        if let Some(p) = self.pet.cache.get(&key) {
            return p.clone();
        }
        let c = self.pet();
        let mut build = c.build.clone();
        build.buffs.extend(self.enemy_side_buffs(u));
        if mult != 1.0 {
            build.buffs.push(Buff { label: "precept attack".into(), kind: BuffKind::Multiplier, value: mult - 1.0 });
        }
        if fear > 0 {
            self.rules.add("precept.fear_sense");
            let v = self.fear_bonus() * f64::from(fear);
            build.buffs.push(Buff { label: "Fear Sense".into(), kind: BuffKind::Multiplier, value: v });
        }
        let report = calculate(&c.weapon, &c.weapon.attacks[c.attack], &c.mods, &build, &target);
        for id in &report.rules.used {
            self.rules.add(id);
        }
        let p = Rc::new(Profile::from_report(&report));
        self.pet.cache.insert(key, p.clone());
        p
    }

    /// Precept `i`'s strike on `u`: its own damage, with the companion
    /// weapon's mods it takes (`ModUse`).
    fn strike_profile(&mut self, i: usize, u: usize) -> Rc<Profile> {
        let (key, target) = self.pet_key(u, 1.0, i as u32, 0);
        if let Some(p) = self.pet.cache.get(&key) {
            return p.clone();
        }
        let c = self.pet();
        let PreceptEffect::Strike(st) = &c.precepts[i].effect else { unreachable!("a strike") };
        let wiki = |v: f64| Sourced::new(v, SourceKind::Wiki);
        let mut w = c.weapon.clone();
        let mut a = w.attacks[c.attack].clone();
        a.damage = Sourced::new([(st.damage_type.clone(), st.damage)].into_iter().collect(), SourceKind::Wiki);
        a.crit_chance = Some(wiki(st.crit_chance));
        a.crit_multiplier = Some(wiki(st.crit_multiplier));
        a.status_chance = Some(wiki(st.status_chance));
        a.multishot = Some(wiki(1.0));
        a.forced_procs = st.forced.iter().map(|d| format!("{d:?}")).collect();
        a.falloff = None;
        a.burst = None;
        a.charge_time = None;
        a.punch_through = None;
        a.incarnon_charges = None;
        a.extra_headshot_damage = None;
        a.explosion_delay = None;
        a.co = None;
        w.attacks = vec![a];
        let damage =
            |s: &Stat| matches!(s, Stat::Damage | Stat::MeleeDamage | Stat::Multishot | Stat::FactionDamage(_));
        let mods: Vec<ResolvedMod> = match st.mods {
            ModUse::All => c.mods.clone(),
            ModUse::None => vec![],
            ModUse::NoDamage | ModUse::DamageOnly => c
                .mods
                .iter()
                .map(|m| {
                    let keep = |s: &&wf_core::StatMod| damage(&s.stat) == (st.mods == ModUse::DamageOnly);
                    ResolvedMod { stats: m.stats.iter().filter(keep).cloned().collect(), ..m.clone() }
                })
                .collect(),
        };
        let mut build = c.build.clone();
        if matches!(st.mods, ModUse::None | ModUse::DamageOnly) {
            build.buffs.clear();
        }
        build.buffs.extend(self.enemy_side_buffs(u));
        let report = calculate(&w, &w.attacks[0], &mods, &build, &target);
        for id in &report.rules.used {
            self.rules.add(id);
        }
        let p = Rc::new(Profile::from_report(&report));
        self.pet.cache.insert(key, p.clone());
        p
    }

    /// The enemy nearest the player that the companion can pick.
    fn pet_pick(&self, range: Option<f64>) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for u in self.alive_units() {
            let d = dist(self.pos(u), (0.0, 0.0));
            if range.is_some_and(|r| d > r + HIT_RADIUS) {
                continue;
            }
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((u, d));
            }
        }
        best.map(|(u, _)| u)
    }

    /// One companion attack on its target, then the next (or the way to a
    /// new target first).
    pub(super) fn companion_step(&mut self) {
        let s = self.s;
        let Some(c) = s.companion.as_ref() else { return };
        self.pet.queued = false;
        for id in ["companion.attack_rate", "companion.targets", "companion.no_frame_buffs"] {
            self.rules.add(id);
        }
        self.rules.add("companion.no_player_triggers");
        if self.pet.down || !c.attacks {
            return;
        }
        let t = self.t;
        if t < self.pet.busy_until {
            self.pet_queue(self.pet.busy_until);
            return;
        }
        let keep = self.pet.target.filter(|&u| {
            self.units[u].alive && c.range.is_none_or(|r| dist(self.pos(u), (0.0, 0.0)) <= r + HIT_RADIUS)
        });
        let u = match keep {
            Some(u) => u,
            None => {
                let Some(u) = self.pet_pick(c.range) else {
                    self.pet_queue(t + 0.5);
                    return;
                };
                self.pet.target = Some(u);
                self.pet_out().retargets += 1;
                if self.rules.alt(&s.build.assume, "companion.retarget") != Some("instant") {
                    self.rules.add("companion.retarget");
                    let mut delay = RETARGET;
                    let to = self.pos(u);
                    if c.melee {
                        let d = dist(self.pet.pos, to) - PET_REACH;
                        if d > 0.0 {
                            delay += d / PET_SPEED;
                        }
                    }
                    if c.melee {
                        self.pet.pos = to;
                    }
                    self.pet_queue(t + delay);
                    return;
                }
                if c.melee {
                    self.pet.pos = self.pos(u);
                }
                u
            }
        };
        if c.melee {
            self.pet.pos = self.pos(u);
        }
        // An attack precept that is ready makes this attack its special one.
        let special = c.precepts.iter().enumerate().find_map(|(i, p)| match &p.effect {
            PreceptEffect::Attack { mult, strip, cooldown, forced, holds } if self.pet.ready[i] <= t => {
                Some((i, *mult, *strip, *cooldown, forced.clone(), *holds))
            }
            _ => None,
        });
        let mut p = self.pet_profile(u, special.as_ref().map_or(1.0, |s| s.1));
        if let Some((_, _, _, _, forced, _)) = &special {
            if !forced.is_empty() {
                let mut q = (*p).clone();
                q.forced.extend(forced.iter().cloned());
                p = Rc::new(q);
            }
        }
        let tm = &p.timing;
        let magazine = tm.magazine.filter(|m| *m > 0.0);
        if let Some(m) = magazine {
            let left = *self.pet.mag.get_or_insert(m);
            if left < tm.ammo_cost.max(1.0) {
                self.pet.mag = Some(m);
                let reload = tm.reload_time.unwrap_or(1.0);
                self.trace(|| format!("{} reloads ({reload:.2} s)", c.name));
                self.pet_queue(t + reload);
                return;
            }
            self.pet.mag = Some(left - tm.ammo_cost.max(1.0));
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
        // Diversified Denial: the specters attack in the hound's place.
        let specters = c.precepts.iter().find_map(|p| match p.effect {
            PreceptEffect::Specters { count, share, .. } if self.pet.specters_until > t => Some((count, share)),
            _ => None,
        });
        let mut procs = Vec::new();
        match specters {
            Some((count, k)) => {
                self.rules.add("precept.diversified_denial");
                for _ in 0..count {
                    if self.units[u].alive {
                        let o = self.hit_share(u, &p, 1.0, k, Part::Body, &source, false);
                        procs.extend(o.procs);
                    }
                }
            }
            None => procs = self.hit(u, &p, 1.0, Part::Body, &source, false).procs,
        }
        self.src = Src::Weapon;
        let dealt = self.out.total_damage - before;
        if let Some((i, _, strip, cooldown, _, holds)) = special {
            self.rules.add(c.precepts[i].rule);
            self.pet.ready[i] = t + cooldown;
            self.precept_used(i);
            if dealt > 0.0 && self.units[u].sundered < strip {
                self.units[u].sundered = strip;
                let name = self.s.templates[self.units[u].template].scaled.name.clone();
                self.trace(|| format!("{} sunders {name}'s armor by {:.0}%", c.precepts[i].name, strip * 100.0));
            }
            if holds > 0.0 {
                self.hold(u, holds);
            }
        }
        // Vicious Bond: melee hits strip armor.
        if c.melee && dealt > 0.0 {
            if let Some(strip) = c.precepts.iter().find_map(|p| match p.effect {
                PreceptEffect::StripOnHit { strip } => Some(strip),
                _ => None,
            }) {
                self.rules.add("precept.vicious_bond");
                let un = &mut self.units[u];
                if un.sundered < 1.0 {
                    un.sundered = (un.sundered + strip).min(1.0);
                }
            }
        }
        self.out.pellets = pellets;
        self.out.companion_damage += dealt;
        self.out.companion_attacks += 1;
        let n_procs = procs.len() as u32;
        let out = self.pet_out();
        out.attacks += 1;
        out.damage += dealt;
        out.procs += n_procs;
        // The Prismatic Gem reacts to companion attacks too.
        if self.units[u].alive {
            self.beam(u, 1);
        }
        if self.rules.alt(&s.build.assume, "companion.no_player_triggers") == Some("status_triggers") {
            let mut seen: Vec<DamageType> = Vec::new();
            for dt in procs {
                if !seen.contains(&dt) {
                    self.fire_trigger_by(Trigger::Status(dt.clone()), None);
                    seen.push(dt);
                }
            }
        }
        self.pet_queue(t + interval);
    }

    fn pet_queue(&mut self, at: f64) {
        self.pet.queued = true;
        self.push(at, EvKind::Companion);
    }

    fn precept_used(&mut self, i: usize) {
        let name = self.pet().precepts[i].name.clone();
        *self.out.ability_events.entry(name.clone()).or_default() += 1;
        *self.pet_out().precepts.entry(name).or_default() += 1;
    }

    fn hold(&mut self, u: usize, secs: f64) {
        self.rules.add("precept.unstated");
        let until = self.t + secs;
        let e = self.pet.held.entry(u).or_insert(0.0);
        *e = e.max(until);
    }

    // ------------------------------------------------------------ precepts

    /// Precept `i` may act (all but attack and passive precepts).
    pub(super) fn precept_event(&mut self, i: usize) {
        let s = self.s;
        let Some(c) = s.companion.as_ref() else { return };
        let t = self.t;
        if t + 1e-9 < self.pet.ready[i] {
            return; // a later event will come
        }
        if self.pet.down {
            self.pet.ready[i] = self.pet.revive_at;
            self.push(self.pet.revive_at, EvKind::Precept(i));
            return;
        }
        let p = &c.precepts[i];
        let wait = |r: &mut Run, at: f64| {
            r.pet.ready[i] = at;
            r.push(at, EvKind::Precept(i));
        };
        self.rules.add("precept.timing");
        match &p.effect {
            PreceptEffect::PlayerBuff { duration, cooldown, .. } => {
                if self.nearest_target().is_none() {
                    return wait(self, t + 0.5);
                }
                self.rules.add(p.rule);
                self.rules.add("precept.player_only");
                self.pet.until[i] = t + duration;
                self.pet.covered[i] += duration;
                self.precept_used(i);
                let (name, d) = (p.name.clone(), *duration);
                self.trace(|| format!("{name} on for {d:.0} s"));
                wait(self, t + duration + cooldown);
            }
            PreceptEffect::Charm { chance, cooldown } => {
                self.rules.add(p.rule);
                if self.rng.chance(*chance) {
                    self.precept_used(i);
                    let roll = self.rng.f64();
                    use wf_engine::precept::{
                        CHARM_CRIT_SECONDS, CHARM_CRIT_SHARE, CHARM_OVERSHIELD, CHARM_SHIELD_SHARE,
                    };
                    if roll < CHARM_CRIT_SHARE {
                        let start = self.pet.until[i].max(t);
                        let end = t + CHARM_CRIT_SECONDS;
                        self.pet.covered[i] += end - start;
                        self.pet.until[i] = end;
                        *self.out.ability_events.entry("Charm: critical chance".into()).or_default() += 1;
                        self.trace(|| "Charm: critical chance 200% for 30 s".to_string());
                    } else if roll < CHARM_CRIT_SHARE + CHARM_SHIELD_SHARE && self.me.on {
                        self.me_update();
                        if self.me.shield_max > 0.0 {
                            self.me.overshield = (self.me.overshield + CHARM_OVERSHIELD).min(OVERSHIELD_CAP);
                        }
                        *self.out.ability_events.entry("Charm: Reinforced Shields".into()).or_default() += 1;
                    }
                }
                wait(self, t + cooldown);
            }
            PreceptEffect::Strike(st) => {
                if t < self.pet.specters_until || t < self.pet.busy_until {
                    let at = self.pet.specters_until.max(self.pet.busy_until);
                    return wait(self, at);
                }
                let first = if st.around_self {
                    let at = self.pet.pos;
                    self.alive_units().into_iter().find(|&u| dist(self.pos(u), at) <= st.radius + HIT_RADIUS)
                } else {
                    self.pet_pick(Some(st.range))
                };
                let Some(first) = first else { return wait(self, t + 0.5) };
                self.rules.add(p.rule);
                self.precept_used(i);
                if st.busy > 0.0 {
                    self.pet.busy_until = t + st.busy;
                }
                let at = (!st.around_self).then_some(first);
                if st.delay > 0.0 {
                    self.push(t + st.delay, EvKind::Pet(PetEv::Strike { precept: i, left: st.hits, at }));
                } else {
                    self.strike_hit(i, st.hits, at);
                }
                wait(self, t + st.cooldown);
            }
            PreceptEffect::Mark { duration, cooldown, radius, .. } => {
                let near: Vec<usize> = self
                    .alive_units()
                    .into_iter()
                    .filter(|&u| dist(self.pos(u), (0.0, 0.0)) <= radius + HIT_RADIUS)
                    .collect();
                if near.is_empty() {
                    return wait(self, t + 0.5);
                }
                self.rules.add(p.rule);
                self.precept_used(i);
                for u in near {
                    self.pet.fear.entry(u).or_default().push(t + duration);
                }
                wait(self, t + cooldown);
            }
            PreceptEffect::Specters { duration, cooldown, .. } => {
                let near = self.alive_units().into_iter().any(|u| dist(self.pos(u), (0.0, 0.0)) <= SPECTER_REACH);
                if !near {
                    return wait(self, t + 0.5);
                }
                self.rules.add(p.rule);
                self.precept_used(i);
                self.pet.specters_until = t + duration;
                let d = *duration;
                self.trace(|| format!("Diversified Denial: specters for {d:.0} s"));
                wait(self, t + duration + cooldown);
            }
            PreceptEffect::Decoy { duration, health_share, .. } => {
                if self.pet.decoy.is_some() {
                    return wait(self, t + 0.5);
                }
                if self.nearest_target().is_none() {
                    return wait(self, t + 0.5);
                }
                self.rules.add(p.rule);
                self.precept_used(i);
                self.pet.decoy =
                    Some(Decoy { health: c.body.health * health_share, shield: c.body.shield * health_share });
                self.pet.decoy_gen += 1;
                let g = self.pet.decoy_gen;
                self.push(t + duration, EvKind::Pet(PetEv::DecoyEnd(g)));
                // The cooldown starts when the decoy goes (`precept.mischief`).
                self.pet.ready[i] = f64::INFINITY;
            }
            PreceptEffect::Heal { share, over, cooldown } => {
                if !self.me.on || self.nearest_target().is_none() {
                    return wait(self, t + 0.5);
                }
                let max = self.s.defense.as_ref().map_or(0.0, |d| d.health);
                if self.me.health >= max {
                    return wait(self, t + 0.5);
                }
                self.rules.add(p.rule);
                self.precept_used(i);
                let ticks = over.round().max(1.0) as u32;
                let amount = share * max / f64::from(ticks);
                self.pet_heal(ticks, amount);
                wait(self, t + cooldown);
            }
            PreceptEffect::ShieldRestore { share, cooldown } => {
                if !self.me.on || self.nearest_target().is_none() {
                    return wait(self, t + 0.5);
                }
                self.rules.add(p.rule);
                self.precept_used(i);
                let amount = share / 2.0 * c.body.shield;
                self.pet_give_shield(amount);
                self.push(t + 1.5, EvKind::Pet(PetEv::Shield(amount)));
                wait(self, t + cooldown);
            }
            PreceptEffect::Attack { .. } | PreceptEffect::StripOnHit { .. } | PreceptEffect::WeaponAttack { .. } => {}
        }
    }

    pub(super) fn pet_event(&mut self, e: PetEv) {
        match e {
            PetEv::Revive => self.pet_revive(),
            PetEv::DecoyEnd(g) => {
                if g == self.pet.decoy_gen && self.pet.decoy.is_some() {
                    self.decoy_gone();
                }
            }
            PetEv::Strike { precept, left, at } => {
                if !self.pet.down {
                    self.strike_hit(precept, left, at);
                }
            }
            PetEv::Heal { left, amount } => self.pet_heal(left, amount),
            PetEv::Shield(amount) => self.pet_give_shield(amount),
        }
    }

    /// One hit of a strike (several at once for spreading strikes with no
    /// spacing), then the next after its spacing.
    fn strike_hit(&mut self, i: usize, left: u32, at: Option<usize>) {
        if left == 0 || self.ended {
            return;
        }
        let c = self.pet();
        let PreceptEffect::Strike(st) = &c.precepts[i].effect else { return };
        let st: &'a Strike = st;
        let t = self.t;
        let source = format!("companion: {}", c.precepts[i].name);
        let before = self.out.total_damage;
        // The enemies hit now.
        let mut centres: Vec<usize> = Vec::new();
        let mut hit_list: Vec<usize> = Vec::new();
        if st.around_self {
            let p = self.pet.pos;
            hit_list =
                self.alive_units().into_iter().filter(|&u| dist(self.pos(u), p) <= st.radius + HIT_RADIUS).collect();
        } else if st.spread && st.every <= 0.0 {
            // Quills, Arc Coil: one each for the nearest enemies in range, round again if fewer.
            let mut near: Vec<(usize, f64)> = self
                .alive_units()
                .into_iter()
                .map(|u| (u, dist(self.pos(u), (0.0, 0.0))))
                .filter(|(_, d)| *d <= st.range + HIT_RADIUS)
                .collect();
            near.sort_by(|a, b| a.1.total_cmp(&b.1));
            if !near.is_empty() {
                for k in 0..left as usize {
                    centres.push(near[k % near.len()].0);
                }
            }
        } else {
            // One centre: the strike's target, or (ricochets) the enemy nearest the last one.
            let from = at.filter(|&u| self.units[u].alive);
            let centre = match (from, st.spread) {
                (Some(u), false) => Some(u),
                (prev, _) => {
                    let p = prev.or(at).map_or((0.0, 0.0), |u| self.pos(u));
                    let mut best: Option<(usize, f64)> = None;
                    for u in self.alive_units() {
                        let d = dist(self.pos(u), p);
                        let other = Some(u) != prev || self.alive_units().len() == 1;
                        if other && d <= st.range + HIT_RADIUS && best.is_none_or(|(_, bd)| d < bd) {
                            best = Some((u, d));
                        }
                    }
                    best.map(|(u, _)| u)
                }
            };
            centres.extend(centre);
        }
        for &cu in &centres {
            if st.radius > 0.0 {
                let p = self.pos(cu);
                hit_list
                    .extend(self.alive_units().into_iter().filter(|&u| dist(self.pos(u), p) <= st.radius + HIT_RADIUS));
            } else {
                hit_list.push(cu);
            }
        }
        let pellets = self.out.pellets;
        let mut procs = 0;
        self.src = Src::Companion;
        for u in hit_list.iter().copied() {
            if !self.units[u].alive {
                continue;
            }
            let p = self.strike_profile(i, u);
            procs += self.hit(u, &p, 1.0, Part::Body, &source, false).procs.len() as u32;
            if st.holds > 0.0 {
                self.hold(u, st.holds);
            }
        }
        self.src = Src::Weapon;
        self.out.pellets = pellets;
        let unstated = !(st.radius > 0.0 && st.spread) && st.forced.is_empty() && st.status_chance == 0.0;
        if (!centres.is_empty() || st.around_self) && unstated {
            self.rules.add("precept.unstated");
        }
        let dealt = self.out.total_damage - before;
        let out = self.pet_out();
        out.damage += dealt;
        out.precept_damage += dealt;
        out.procs += procs;
        // The rest of a spaced strike.
        let done = if st.spread && st.every <= 0.0 { left } else { 1 };
        if left > done && st.every > 0.0 {
            let next = centres.last().copied().or(at);
            self.push(t + st.every, EvKind::Pet(PetEv::Strike { precept: i, left: left - done, at: next }));
        }
    }

    fn pet_heal(&mut self, left: u32, amount: f64) {
        if left == 0 || !self.me.on || self.me.dead {
            return;
        }
        self.me_update();
        let max = self.s.defense.as_ref().map_or(0.0, |d| d.health);
        self.me.health = (self.me.health + amount).min(max.max(self.me.health));
        if left > 1 {
            self.push(self.t + 1.0, EvKind::Pet(PetEv::Heal { left: left - 1, amount }));
        }
    }

    fn pet_give_shield(&mut self, amount: f64) {
        if !self.me.on || self.me.dead || self.pet.down {
            return;
        }
        self.me_update();
        if self.me.shield_max > 0.0 {
            let room = self.me.shield_max - self.me.shield;
            let to_shield = amount.min(room.max(0.0));
            self.me.shield += to_shield;
            self.me.overshield = (self.me.overshield + amount - to_shield).min(OVERSHIELD_CAP);
        }
        self.pet_update();
        let max = self.pet().body.shield;
        self.pet.shield = (self.pet.shield + amount).min(max);
    }

    // ------------------------------------------------------------ body

    /// Brings the companion's regeneration and shield recharge up to now.
    fn pet_update(&mut self) {
        let t = self.t;
        let dt = t - self.pet.t;
        self.pet.t = t;
        if dt <= 0.0 || self.pet.down {
            return;
        }
        let b = &self.pet().body;
        if b.regen > 0.0 {
            self.pet.health = (self.pet.health + b.regen * dt).min(b.health);
        }
        if self.pet.shield < b.shield && t > self.pet.regen_at {
            self.rules.add("companion.shield_recharge");
            let start = self.pet.regen_at.max(t - dt);
            let gained =
                (defense::recharge_rate(b.shield, b.shield_recharge) * (t - start)).min(b.shield - self.pet.shield);
            if gained > 0.0 {
                self.pet.shield += gained;
                self.pet.replenished += gained;
            }
        }
    }

    /// Where enemy `u`'s attack goes (`companion.aggro`).
    pub(super) fn pet_aim(&mut self, u: usize) -> Aim {
        if self.s.companion.is_none() || !self.pet.on {
            return Aim::Player;
        }
        let t = self.t;
        if self.pet.held.get(&u).is_some_and(|&h| h > t) {
            self.rules.add("precept.unstated");
            self.pet_out().attacks_stopped += 1;
            if let Some(sv) = self.out.survival.as_mut() {
                sv.disarmed += 1;
            }
            return Aim::Held;
        }
        if self.pet.decoy.is_some() {
            self.rules.add("companion.decoy_aggro");
            if self.rng.chance(DECOY_AGGRO) {
                return Aim::Decoy;
            }
        }
        if self.rules.alt(&self.s.build.assume, "companion.aggro") == Some("never") {
            self.rules.add("companion.aggro");
            return Aim::Player;
        }
        if self.pet.down || self.pet.decoy.is_some() {
            return Aim::Player;
        }
        self.rules.add("companion.aggro");
        if self.rng.chance(COMPANION_AGGRO) {
            Aim::Pet
        } else {
            Aim::Player
        }
    }

    /// One pellet of an enemy attack aimed at the companion or its decoy.
    pub(super) fn pet_pellet(&mut self, aim: Aim, other: f64, toxin: f64) {
        if aim == Aim::Held || !self.rng.chance(self.s.realism.incoming_hit_rate) {
            return;
        }
        let t = self.t;
        match aim {
            Aim::Decoy => {
                let Some(evasion) = self.pet().precepts.iter().find_map(|p| match p.effect {
                    PreceptEffect::Decoy { evasion, .. } => Some(evasion),
                    _ => None,
                }) else {
                    return;
                };
                if self.rng.chance(evasion) {
                    return;
                }
                self.pet_out().decoy_hits += 1;
                let armor = self.pet().body.armor;
                let Some(d) = self.pet.decoy.as_mut() else { return };
                let mut p = Pools { health: d.health, shield: d.shield, overshield: 0.0, overguard: 0.0, armor };
                defense::apply_hit_shared(&mut p, other, toxin, 1.0, 1.0);
                d.health = p.health;
                d.shield = p.shield;
                if d.health <= 0.0 {
                    self.trace(|| "Mischief's decoy dies".to_string());
                    self.decoy_gone();
                }
            }
            Aim::Pet => {
                self.rules.add("companion.body");
                self.pet_update();
                let out = self.pet_out();
                out.hits_taken += 1;
                if t < self.pet.invuln_until || t < self.pet.gate_until {
                    if t < self.pet.gate_until {
                        self.pet.regen_at = self.pet.regen_at.max(t + RECHARGE_DELAY_GATED);
                    }
                    return;
                }
                let b = &self.pet().body;
                let shields_empty = self.pet.shield + self.pet.overshield <= 0.0;
                let mut p = Pools {
                    health: self.pet.health,
                    shield: self.pet.shield,
                    overshield: self.pet.overshield,
                    overguard: 0.0,
                    armor: b.armor,
                };
                let r = defense::apply_hit_shared(&mut p, other, toxin, 1.0, 1.0);
                (self.pet.health, self.pet.shield, self.pet.overshield) = (p.health, p.shield, p.overshield);
                if r.to_shield > 0.0 || r.gate || shields_empty {
                    let delay = if self.pet.shield <= 0.0 { RECHARGE_DELAY_GATED } else { RECHARGE_DELAY };
                    self.pet.regen_at = t + delay;
                }
                if r.gate {
                    self.pet.gate_until = t + defense::gate_seconds(self.pet.replenished.min(b.shield));
                    self.pet.replenished = 0.0;
                }
                self.pet_out().damage_taken += r.to_shield + r.to_health;
                if self.pet.health <= 0.0 {
                    if b.cheat_death > 0.0 {
                        self.rules.add("precept.tek_assault");
                        if self.rng.chance(b.cheat_death) {
                            self.pet.health = 1.0;
                            self.pet.invuln_until = t + b.cheat_death_seconds;
                            return;
                        }
                    }
                    self.pet_down();
                }
            }
            _ => {}
        }
    }

    fn pet_down(&mut self) {
        self.rules.add("companion.immortal");
        let t = self.t;
        let recovery = self.pet().body.recovery;
        self.pet.down = true;
        self.pet.down_since = t;
        self.pet.revive_at = t + recovery;
        self.pet.target = None;
        self.pet.specters_until = self.pet.specters_until.min(t);
        self.pet_out().downs += 1;
        let name = self.pet().name.clone();
        self.trace(|| format!("{name} is incapacitated for {recovery:.0} s"));
        self.push(t + recovery, EvKind::Pet(PetEv::Revive));
    }

    fn pet_revive(&mut self) {
        let t = self.t;
        let b = &self.pet().body;
        self.pet.down = false;
        self.pet.health = b.health;
        self.pet.shield = b.shield;
        self.pet.replenished = b.shield;
        self.pet.invuln_until = t + b.revive_invulnerable;
        self.pet.t = t;
        self.pet.pos = (0.0, 0.0);
        let since = self.pet.down_since;
        self.pet_out().time_downed += t - since;
        let name = self.pet().name.clone();
        self.trace(|| format!("{name} revives"));
        if !self.pet.queued {
            self.pet_queue(t);
        }
    }

    /// Mischief's decoy ends (time or death); the Smeeta can be hit again
    /// and the cooldown starts.
    fn decoy_gone(&mut self) {
        self.pet.decoy = None;
        let t = self.t;
        let found = self.pet().precepts.iter().enumerate().find_map(|(i, p)| match p.effect {
            PreceptEffect::Decoy { cooldown, .. } => Some((i, cooldown)),
            _ => None,
        });
        if let Some((i, cooldown)) = found {
            self.pet.ready[i] = t + cooldown;
            self.push(t + cooldown, EvKind::Precept(i));
        }
    }
}

fn o_insert(m: &mut BTreeMap<String, f64>, k: &str, v: f64) {
    m.insert(k.to_string(), v);
}
