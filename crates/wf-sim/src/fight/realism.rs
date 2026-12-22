//! How casts play out in the fight: when a recast is worth it, energy
//! regeneration and its pauses, one-handed casts, Immolation's heat, cone
//! and wall geometry, live Spores recasts, spore shots, Whipclaw against
//! held enemies, and the per-run ability numbers (`RunResult::abilities`).

use super::*;
use wf_engine::frame::Casting;

/// Energy regeneration stops for about a second after each cast
/// (Energy_Capacity@2814475).
pub const REGEN_PAUSE: f64 = 1.0;
/// A live Spores outbreak is recast while fewer enemies than this are
/// infected (`ability.spores_recast_timing`: Spores' growth enemy cap).
pub const SPORES_RECAST_BELOW: usize = 7;
/// Seconds between live Spores recasts at most (`ability.spores_recast_timing`).
pub const SPORES_RECAST_EVERY: f64 = 2.0;
/// Chance per spore that a weapon hit bursts one, and its cap (`ability.spore_shots`).
pub const SPORE_SHOT_CHANCE: f64 = 0.05;
pub const SPORE_SHOT_CAP: f64 = 0.3;
/// Mark key bits: the enemy is spored while an Extra Hit that doubles on
/// spored enemies is on (Toxic Lash), and a Whipclaw hit on an Ensnared enemy.
pub const KEY_SPORED: u64 = 1 << 63;
pub const KEY_ENSNARED: u64 = 1 << 62;
/// Casts beyond this share key bits with the two above and are not tracked per bit.
pub const MASK_CASTS: usize = 62;

/// A placed wall: its centre and the unit direction it faces.
pub(super) type WallAt = ((f64, f64), (f64, f64));

/// Immolation's heat since its cast.
#[derive(Debug, Clone, Default)]
pub(super) struct Heat {
    pub h0: f64,
    pub t0: f64,
    /// Fraction of the bar per second, without the floor.
    pub rate: f64,
    pub floor: f64,
    /// Energy drain growth at full heat (energy/s per second).
    pub drain: f64,
}

impl Heat {
    fn rate_now(&self) -> f64 {
        self.rate.max(self.floor)
    }
    pub fn at(&self, t: f64) -> f64 {
        (self.h0 + self.rate_now() * (t - self.t0).max(0.0)).clamp(0.0, 1.0)
    }
    /// When the bar is full.
    pub fn full_at(&self) -> f64 {
        if self.h0 >= 1.0 {
            self.t0
        } else {
            self.t0 + (1.0 - self.h0) / self.rate_now().max(1e-9)
        }
    }
    fn rebase(&mut self, t: f64) {
        let h = self.at(t);
        // Time already spent at full heat keeps counting for the drain.
        if h >= 1.0 && self.h0 >= 1.0 {
            return;
        }
        if h >= 1.0 {
            let full = self.full_at();
            self.h0 = 1.0;
            self.t0 = full;
        } else {
            self.h0 = h;
            self.t0 = t;
        }
    }
    /// Energy the growing drain takes between `a` and `b`.
    pub fn drain_between(&self, a: f64, b: f64) -> f64 {
        let tf = self.full_at();
        let (a, b) = (a.max(tf), b.max(tf));
        self.drain / 2.0 * ((b - tf).powi(2) - (a - tf).powi(2))
    }
}

/// Ability state beyond the frame's own: heat, walls, regen pauses, and
/// the per-run numbers.
#[derive(Debug, Clone, Default)]
pub(super) struct AbState {
    /// Per cast: Immolation's heat while it is on.
    pub heat: Vec<Option<Heat>>,
    /// Per cast: a placed wall's centre and the unit direction it faces.
    pub wall: Vec<Option<WallAt>>,
    /// Per cast: the heat at its cast (Inferno's ring bonus).
    pub cast_heat: Vec<f64>,
    /// Per cast: when it was last recast on a live outbreak (Spores).
    pub live_recast: Vec<f64>,
    /// The cast going on now is one-handed.
    pub one_handed: bool,
    pub regen_paused_until: f64,
    pub stats: BTreeMap<String, f64>,
}

impl<'a> Run<'a> {
    pub(super) fn ab_init(&mut self, n: usize) {
        self.ab.heat = vec![None; n];
        self.ab.wall = vec![None; n];
        self.ab.cast_heat = vec![0.0; n];
        self.ab.live_recast = vec![f64::NEG_INFINITY; n];
    }

    pub(super) fn stat_add(&mut self, key: &str, x: f64) {
        *self.ab.stats.entry(key.to_string()).or_default() += x;
    }

    pub(super) fn stat_max(&mut self, key: &str, x: f64) {
        let e = self.ab.stats.entry(key.to_string()).or_insert(x);
        *e = e.max(x);
    }

    fn casting(&self, i: usize) -> &'a Casting {
        let s: &'a Setup = self.s;
        &s.frame.as_ref().expect("casts come from the frame").resolved.outcomes[i].casting
    }

    // ------------------------------------------------------------ casting

    /// The reach of a cast's effects on enemies, if it has any that need an
    /// enemy near (`frame.recast`): None for effects that need only a
    /// living enemy, or none.
    fn enemy_reach(&self, i: usize) -> Option<f64> {
        let s: &'a Setup = self.s;
        let o = &s.frame.as_ref()?.resolved.outcomes[i];
        o.enemy
            .iter()
            .filter_map(|e| match e {
                EnemyEffect::Mark(m) => Some(m.radius),
                EnemyEffect::Strike { radius, .. } => Some(*radius),
                EnemyEffect::Pulse { radius, around_marked, .. } if *around_marked <= 0.0 => Some(*radius),
                _ => None,
            })
            .reduce(f64::max)
    }

    /// Whether a cast would do something now (`frame.recast`): an effect on
    /// enemies needs an enemy in its reach, a weapon buff a living enemy;
    /// defensive and placed casts always go.
    pub(super) fn cast_useful(&self, i: usize) -> bool {
        let s: &'a Setup = self.s;
        let Some(f) = s.frame.as_ref() else { return true };
        let o = &f.resolved.outcomes[i];
        if !o.defense.is_empty() || o.placed || !o.grows.is_empty() || o.energy_multiplier.is_some() {
            return true;
        }
        let alive = self.alive_units();
        if let Some(r) = self.enemy_reach(i) {
            return alive.iter().any(|&u| dist(self.pos(u), (0.0, 0.0)) <= r + HIT_RADIUS);
        }
        alive.iter().any(|&u| !self.units[u].dummy || self.units[u].alive)
    }

    /// The energy cast `i` costs now: per enemy reached (Inferno), or its
    /// cost. None when a per-enemy cast reaches nobody.
    pub(super) fn cast_cost(&mut self, i: usize) -> Option<f64> {
        let s: &'a Setup = self.s;
        let o = &s.frame.as_ref()?.resolved.outcomes[i];
        let Some(pt) = &o.casting.per_target else { return Some(o.cost) };
        let n = self.effect_targets(i).len().min(pt.cap as usize);
        (n > 0).then_some(pt.energy * n as f64)
    }

    /// Enemies a per-enemy cast reaches: its strike's (or mark's) targets.
    fn effect_targets(&mut self, i: usize) -> Vec<(usize, f64)> {
        let s: &'a Setup = self.s;
        let o = &s.frame.as_ref().expect("a frame").resolved.outcomes[i];
        for e in &o.enemy {
            match e {
                EnemyEffect::Strike { radius, cone, .. } => return self.in_reach(*radius, *cone),
                EnemyEffect::Mark(m) => return self.mark_targets(m),
                _ => {}
            }
        }
        Vec::new()
    }

    /// Spores on a live outbreak (`ability.spores_recast`,
    /// `ability.spores_recast_timing`): fewer than 7 infected, an uninfected
    /// enemy in cast range, and none in the last 2 s.
    pub(super) fn spores_recast_due(&self, i: usize) -> bool {
        let Some(x) = self.infect_spec(i) else { return false };
        if self.fs.until[i] <= self.t || self.fs.infect[i].empty_since.is_some() {
            return false;
        }
        if self.t - self.ab.live_recast[i] < SPORES_RECAST_EVERY {
            return false;
        }
        let alive = self.alive_units();
        let infected = alive.iter().filter(|&&u| self.units[u].spores > 0).count();
        infected > 0
            && infected < SPORES_RECAST_BELOW
            && alive.iter().any(|&u| self.units[u].spores == 0 && dist(self.pos(u), (0.0, 0.0)) <= x.range + HIT_RADIUS)
    }

    /// Book-keeping when a cast starts: its time, and whether the player keeps firing.
    pub(super) fn cast_started(&mut self, i: usize, cast_time: f64) -> bool {
        self.rules.add("frame.casting_speed");
        let one = self.casting(i).one_handed;
        self.stat_add("cast_seconds", cast_time);
        self.ab.one_handed = one;
        if one {
            self.rules.add("frame.one_handed");
            self.stat_add("cast_seconds_one_handed", cast_time);
        }
        one
    }

    /// The effect's length for this cast: Penance's from the shields it takes.
    pub(super) fn cast_lasts(&mut self, i: usize) -> f64 {
        let s: &'a Setup = self.s;
        let o = &s.frame.as_ref().expect("a frame").resolved.outcomes[i];
        let Some(sc) = &o.casting.sacrifice else { return o.lasts() };
        self.rules.add("ability.penance_sacrifice");
        let shields = if self.me.on {
            self.me_update();
            let x = self.me.shield + self.me.overshield;
            self.me.shield = 0.0;
            self.me.overshield = 0.0;
            x
        } else {
            s.frame.as_ref().map_or(0.0, |f| f.resolved.stats.shield)
        };
        self.stat_add("penance_shields_sacrificed", shields);
        (sc.base + sc.per_shield * shields).min(sc.max)
    }

    /// What a cast does as it lands, beyond its effects: heat, walls,
    /// regen pause.
    pub(super) fn cast_landed(&mut self, i: usize) {
        let s: &'a Setup = self.s;
        let Some(f) = s.frame.as_ref() else { return };
        let t = self.t;
        let o = &f.resolved.outcomes[i];
        self.ab.regen_paused_until = t + REGEN_PAUSE;
        self.ab.one_handed = false;
        // A heat-building defense starts cold.
        if let Some(d) = o.defense.iter().find(|d| d.heat_reduction > 0.0) {
            self.rules.add("ability.immolation");
            if self.ab.heat[i].is_none() {
                self.ab.heat[i] =
                    Some(Heat { h0: 0.0, t0: t, rate: d.heat_rate, floor: d.heat_rate, drain: d.heat_drain });
            }
        }
        self.ab.cast_heat[i] = self.heat_now();
        if let Some(hc) = &o.casting.heat {
            for h in self.ab.heat.iter_mut().flatten() {
                h.rebase(t);
                h.rate += hc.rate;
                if hc.take > 0.0 {
                    let now = h.at(t);
                    h.h0 = now * (1.0 - hc.take);
                    h.t0 = t;
                }
            }
        }
        if let Some(w) = &o.casting.wall {
            self.rules.add("ability.wall_placement");
            let dir = match self.nearest_target() {
                Some(u) => {
                    let p = self.pos(u);
                    let d = (p.0 * p.0 + p.1 * p.1).sqrt().max(1e-9);
                    (p.0 / d, p.1 / d)
                }
                None => (1.0, 0.0),
            };
            self.ab.wall[i] = Some(((dir.0 * w.distance, dir.1 * w.distance), dir));
        }
    }

    // ------------------------------------------------------------ energy

    /// Energy regenerated between `a` and `b` (`frame.energy_regen`): none
    /// for a second after each cast, while a channel drains, or while a
    /// heat-building defense is at full heat.
    pub(super) fn regen_between(&self, a: f64, b: f64) -> f64 {
        let s: &'a Setup = self.s;
        let Some(f) = s.frame.as_ref() else { return 0.0 };
        let rate = f.resolved.stats.energy_regen;
        if rate <= 0.0 {
            return 0.0;
        }
        let channel = f.resolved.outcomes.iter().enumerate().any(|(i, o)| o.drain.is_some() && self.fs.until[i] > a);
        if channel {
            return 0.0;
        }
        let mut end = b;
        for h in self.ab.heat.iter().enumerate().filter(|(i, _)| self.fs.until[*i] > a).filter_map(|(_, h)| h.as_ref())
        {
            end = end.min(h.full_at());
        }
        rate * (end - a.max(self.ab.regen_paused_until)).max(0.0)
    }

    /// Energy the heat drains take between `a` and `b` (`ability.immolation`).
    pub(super) fn heat_drain_between(&self, a: f64, b: f64) -> f64 {
        self.ab
            .heat
            .iter()
            .enumerate()
            .filter(|(i, _)| self.fs.until[*i] > a)
            .filter_map(|(_, h)| h.as_ref())
            .map(|h| h.drain_between(a, b))
            .sum()
    }

    /// A heat cast that ran out of energy: its heat is gone.
    pub(super) fn heat_end(&mut self, i: usize) {
        if let Some(h) = self.ab.heat[i].take() {
            let full = h.full_at();
            if full < self.t {
                // The first time in the run it got there.
                self.ab.stats.entry("immolation_full_heat_at".into()).or_insert(full);
            }
        }
    }

    pub(super) fn has_heat_drain(&self) -> bool {
        self.s
            .frame
            .as_ref()
            .is_some_and(|f| f.resolved.outcomes.iter().any(|o| o.defense.iter().any(|d| d.heat_drain > 0.0)))
    }

    /// The highest heat of the heat casts on now.
    pub(super) fn heat_now(&self) -> f64 {
        let t = self.t;
        self.ab
            .heat
            .iter()
            .enumerate()
            .filter(|(i, _)| self.fs.until[*i] > t)
            .filter_map(|(_, h)| h.as_ref())
            .map(|h| h.at(t))
            .fold(0.0, f64::max)
    }

    /// Immolation's damage reduction now: from its no-heat value to its
    /// full-heat value with the heat (`ability.immolation`).
    pub(super) fn heat_reduction(&self, i: usize, lo: f64, hi: f64) -> f64 {
        let h = self.ab.heat.get(i).and_then(|h| h.as_ref()).map_or(1.0, |h| h.at(self.t));
        lo + (hi - lo) * h
    }

    // ------------------------------------------------------------ geometry

    /// Alive enemies within `radius` of the player (nearest first), inside
    /// a `cone` (degrees) aimed at the nearest one (`ability.cone_aim`).
    pub(super) fn in_reach(&mut self, radius: f64, cone: f64) -> Vec<(usize, f64)> {
        let mut v: Vec<(usize, f64)> = self
            .alive_units()
            .into_iter()
            .map(|u| (u, dist(self.pos(u), (0.0, 0.0))))
            .filter(|&(_, d)| d <= radius + HIT_RADIUS)
            .collect();
        v.sort_by(|a, b| a.1.total_cmp(&b.1));
        self.cone_filter(&mut v, cone);
        v
    }

    /// Keeps the enemies inside a cone aimed at the first (nearest) one; an
    /// enemy the player stands in counts whatever its angle.
    pub(super) fn cone_filter(&mut self, v: &mut Vec<(usize, f64)>, cone: f64) {
        if cone <= 0.0 || cone >= 360.0 {
            return;
        }
        let Some(&(first, _)) = v.first() else { return };
        self.rules.add("ability.cone_aim");
        let aim = self.pos(first);
        let aim = aim.1.atan2(aim.0);
        let half = (cone / 2.0).to_radians();
        v.retain(|&(u, d)| {
            let p = self.pos(u);
            let mut diff = (p.1.atan2(p.0) - aim).abs();
            if diff > std::f64::consts::PI {
                diff = 2.0 * std::f64::consts::PI - diff;
            }
            d <= HIT_RADIUS || diff <= half
        });
    }

    /// Whether a shot at `u` goes through the wall of cast `i`
    /// (`ability.wall_placement`): farther than the wall and within its
    /// width as seen from the player.
    fn through_wall(&self, i: usize, u: usize) -> bool {
        let Some(w) = &self.casting(i).wall else { return true };
        let Some((c, dir)) = self.ab.wall[i] else { return false };
        let p = self.pos(u);
        let along = p.0 * dir.0 + p.1 * dir.1;
        let across = (p.0 * dir.1 - p.1 * dir.0).abs();
        let wall_d = (c.0 * c.0 + c.1 * c.1).sqrt().max(1e-9);
        along > wall_d && across / along <= w.width / 2.0 / wall_d
    }

    /// The casts whose weapon buffs reach a hit on `u` now: walls only
    /// for gun shots through them.
    pub(super) fn cast_mask(&self, u: usize) -> u64 {
        let mut m = self.active_mask();
        if self.ab.wall.iter().all(Option::is_none) {
            return m;
        }
        let melee = self.w().melee();
        for i in 0..self.ab.wall.len().min(64) {
            if m & (1 << i) != 0 && self.casting(i).wall.is_some() && (melee || !self.through_wall(i, u)) {
                m &= !(1 << i);
            }
        }
        m
    }

    /// While a cast that holsters guns is on, a gun cannot fire.
    pub(super) fn holstered(&self) -> bool {
        let Some(f) = &self.s.frame else { return false };
        let t = self.t;
        !self.w().melee()
            && f.resolved.outcomes.iter().enumerate().any(|(i, o)| o.casting.holsters && self.fs.until[i] > t)
    }

    // ------------------------------------------------------------ marks on hits

    /// Key bits for a hit on `u` beyond vulnerability marks: spored under
    /// Toxic Lash, Ensnared under Whipclaw.
    pub(super) fn hit_bits(&self, u: usize) -> u64 {
        let Some(f) = &self.s.frame else { return 0 };
        let t = self.t;
        let mut m = 0;
        if self.units[u].spores > 0 {
            let twice = f.resolved.outcomes.iter().enumerate().any(|(i, o)| {
                self.fs.until[i] > t
                    && o.effects.iter().any(|e| matches!(&e.buff.kind, BuffKind::ExtraHit { infected_twice: true, .. }))
            });
            if twice {
                m |= KEY_SPORED;
            }
        }
        if self.weapon_cast().is_some() && self.marked(u, |mk| mk.weapon_cast_multiplier > 0.0).is_some() {
            m |= KEY_ENSNARED;
        }
        m
    }

    /// The buffs `hit_bits` stand for.
    pub(super) fn hit_bit_buffs(&mut self, b: &mut Build, bits: u64, u: usize) {
        if bits & KEY_SPORED != 0 {
            self.rules.add("ability.toxic_lash");
            let twice: Vec<Buff> = b
                .buffs
                .iter()
                .filter_map(|x| match &x.kind {
                    BuffKind::ExtraHit { damage_type, only, infected_twice: true, .. } => Some(Buff {
                        label: x.label.clone(),
                        kind: BuffKind::ExtraHit {
                            damage_type: damage_type.clone(),
                            only: only.clone(),
                            forced_proc: false,
                            infected_twice: false,
                        },
                        value: x.value,
                    }),
                    _ => None,
                })
                .collect();
            b.buffs.extend(twice);
        }
        if bits & KEY_ENSNARED != 0 {
            if let Some((i, m)) = self.marked(u, |mk| mk.weapon_cast_multiplier > 0.0) {
                self.rules.add("ability.whipclaw_marks");
                b.buffs.push(Buff {
                    label: self.ability_name(i),
                    kind: BuffKind::Multiplier,
                    value: m.weapon_cast_multiplier - 1.0,
                });
            }
        }
    }

    /// Whipclaw hitting an enemy held by a dome: every other enemy in that
    /// dome takes a share of the hit, rolled for each (`ability.whipclaw_marks`).
    pub(super) fn whip_share(&mut self, l: &Landing) {
        if self.weapon_cast().is_none() {
            return;
        }
        if self.hit_bits(l.unit) & KEY_ENSNARED != 0 {
            self.stat_add("whipclaw_ensnared_hits", 1.0);
        }
        let Some((i, m)) = self.marked(l.unit, |mk| mk.weapon_cast_share > 0.0) else { return };
        let share = m.weapon_cast_share;
        self.rules.add("ability.whipclaw_marks");
        let t = self.t;
        let held: Vec<usize> = self
            .alive_units()
            .into_iter()
            .filter(|&v| v != l.unit && self.units[v].marks.iter().any(|&(c, until)| c == i && until > t))
            .collect();
        let name = self.ability_name(i);
        for v in held {
            let p = self.profile(l.attack, v, Part::Body);
            let o = self.hit_share(v, &p, l.falloff, share, Part::Body, &name, false);
            self.stat_add("whipclaw_dome_hits", 1.0);
            self.after_hit(&o);
        }
    }

    /// A weapon hit on a spored enemy may burst a spore (`ability.spore_shots`).
    pub(super) fn spore_shot(&mut self, u: usize) -> bool {
        let n = self.units[u].spores;
        if n == 0 || !self.units[u].alive || self.src != Src::Weapon {
            return false;
        }
        self.rules.add("ability.spore_shots");
        if self.rules.alt(&self.s.build.assume, "ability.spore_shots") == Some("never") {
            return false;
        }
        let chance = (SPORE_SHOT_CHANCE * f64::from(n)).min(SPORE_SHOT_CAP);
        self.rng.chance(chance)
    }
}

impl<'a> Run<'a> {
    /// Enemies under cast `i`'s mark (Inferno's rings) now.
    fn ringed(&self, i: usize) -> Vec<usize> {
        let t = self.t;
        self.alive_units()
            .into_iter()
            .filter(|&v| self.units[v].marks.iter().any(|&(c, until)| c == i && until > t))
            .collect()
    }

    pub(super) fn rings_left(&self, i: usize) -> bool {
        !self.ringed(i).is_empty()
    }

    /// Inferno's rings: each spreads to unringed enemies within its spread
    /// (once a pulse, `ability.inferno_rings`), then every enemy within
    /// `around` of a ring takes one hit per ring (rings overlap).
    pub(super) fn ring_hits(&mut self, i: usize, around: f64) -> Vec<(usize, u32)> {
        let spread = self.mark_spec(i).map_or(0.0, |m| m.spread);
        if spread > 0.0 {
            self.rules.add("ability.inferno_rings");
            let ringed = self.ringed(i);
            let new: Vec<usize> = self
                .alive_units()
                .into_iter()
                .filter(|v| !ringed.contains(v))
                .filter(|&v| ringed.iter().any(|&r| dist(self.pos(v), self.pos(r)) <= spread + HIT_RADIUS))
                .collect();
            self.stat_add("inferno_ring_spreads", new.len() as f64);
            for v in new {
                self.put_mark(v, i);
            }
        }
        let rings: Vec<(f64, f64)> = self.ringed(i).into_iter().map(|r| self.pos(r)).collect();
        self.alive_units()
            .into_iter()
            .filter_map(|v| {
                let p = self.pos(v);
                let n = rings.iter().filter(|&&r| dist(p, r) <= around + HIT_RADIUS).count() as u32;
                (n > 0).then_some((v, n))
            })
            .collect()
    }
}
