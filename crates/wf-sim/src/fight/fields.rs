//! Marks that act on a group of enemies while the fight goes: which enemies
//! a mark picks (nearest first, inside a cone), damage shared between the
//! enemies one cast cursed (Collective Curse), and a field that stores the
//! player's bullet damage and deals it to enemies inside (Magnetize).

use super::*;
use wf_engine::frame::Field;

/// Seconds from the end of Pillage to its shields reaching the player
/// (Pillage@2817402: 0.5 s, not reduced).
const PILLAGE_RETURN: f64 = 0.5;

/// Seconds between a field's damage ticks (Magnetize@2821494: half-second
/// increments).
pub const FIELD_TICK: f64 = 0.5;

/// One field cast's state since it went on.
#[derive(Debug, Clone, Default)]
pub(super) struct FieldState {
    pub generation: u32,
    /// The enemy it holds; the field stays where that enemy was.
    pub unit: Option<usize>,
    pub until: f64,
    /// Damage stored so far.
    pub pool: f64,
    /// Damage the explosion has gathered (the stored total per enemy hit per tick).
    pub bonus: f64,
}

impl<'a> Run<'a> {
    /// The enemies a mark goes on: within its radius, inside its cone
    /// (aimed at the nearest enemy), at most `targets` of them, nearest first.
    pub(super) fn mark_targets(&mut self, m: &Mark) -> Vec<(usize, f64)> {
        self.mark_targets_of(m, None)
    }

    /// As `mark_targets`, for cast `cast`: a mark that is recast on new
    /// enemies skips the ones this cast still holds
    /// (`ability.recast_unaffected`).
    pub(super) fn mark_targets_of(&mut self, m: &Mark, cast: Option<usize>) -> Vec<(usize, f64)> {
        let t = self.t;
        let skip = |me: &Self, u: usize| match cast {
            Some(i) if m.recast_unaffected => me.units[u].marks.iter().any(|&(c, until)| c == i && until > t),
            _ => false,
        };
        let mut v: Vec<(usize, f64)> = self
            .alive_units()
            .into_iter()
            .filter(|&u| !skip(self, u))
            .map(|u| (u, dist(self.pos(u), (0.0, 0.0))))
            .filter(|&(_, d)| d <= m.radius + HIT_RADIUS)
            .collect();
        v.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal));
        if m.cone > 0.0 && m.cone < 360.0 && !v.is_empty() {
            self.cone_filter(&mut v, m.cone);
            if m.curse > 0.0 {
                self.rules.add("ability.collective_curse");
            }
        }
        if m.line_width > 0.0 && !v.is_empty() {
            self.line_filter(&mut v, m.line_width, m.radius);
        }
        if m.targets > 0 {
            v.truncate(m.targets as usize);
        }
        v
    }

    /// The casts whose auras are on now, with their marks (`ability.aura`).
    pub(super) fn auras(&self) -> Vec<(usize, &'a Mark)> {
        let s: &'a Setup = self.s;
        let Some(f) = s.frame.as_ref() else { return Vec::new() };
        let t = self.t;
        (0..f.resolved.outcomes.len())
            .filter(|&i| self.fs.until[i] > t)
            .filter_map(|i| self.mark_spec(i).filter(|m| m.aura).map(|m| (i, m)))
            .collect()
    }

    /// Cast `i`'s aura radius now: from `wave_start`, growing at
    /// `wave_speed` since the cast went on, at most `radius`.
    pub(super) fn aura_radius(&self, i: usize, m: &Mark) -> f64 {
        let Some(since) = self.fs.since[i] else { return 0.0 };
        if m.wave_speed <= 0.0 {
            return m.radius;
        }
        (m.wave_start + m.wave_speed * (self.t - since).max(0.0)).min(m.radius)
    }

    /// Alive enemies inside cast `i`'s aura now.
    pub(super) fn in_aura(&self, i: usize, m: &Mark) -> usize {
        let r = self.aura_radius(i, m) + HIT_RADIUS;
        self.alive_units().into_iter().filter(|&u| dist(self.pos(u), (0.0, 0.0)) <= r).count()
    }

    /// The strongest aura slow on `u` now.
    pub(super) fn aura_slow(&mut self, u: usize) -> f64 {
        let d = dist(self.pos(u), (0.0, 0.0));
        let mut slow: f64 = 0.0;
        for (i, m) in self.auras() {
            if m.slow > 0.0 && d <= self.aura_radius(i, m) + HIT_RADIUS {
                slow = slow.max(m.slow);
            }
        }
        if slow > 0.0 {
            self.rules.add("ability.aura");
        }
        slow
    }

    /// Energy per second auras drain now, by the enemies inside them.
    pub(super) fn aura_drain(&self) -> f64 {
        self.auras()
            .into_iter()
            .filter(|(_, m)| m.drain_per_enemy > 0.0)
            .map(|(i, m)| m.drain_per_enemy * self.in_aura(i, m).min(m.drain_cap.max(1) as usize) as f64)
            .sum()
    }

    /// Pillage on `u`: takes a share of its shields, or of its armor once
    /// it has none, to give back to the player as shields when the cast
    /// is over (`ability.pillage`).
    pub(super) fn pillage(&mut self, u: usize, i: usize, share: f64) {
        self.rules.add("ability.pillage");
        let share = share.clamp(0.0, 1.0);
        let armor = self.s.templates[self.units[u].template].scaled.armor;
        let un = &mut self.units[u];
        let taken = if un.shield > 0.0 {
            let x = un.shield * share;
            un.shield -= x;
            x
        } else if armor > 0.0 {
            self.rules.add("ability.pillage_stack");
            let before = un.sundered;
            un.sundered = (before + share).min(1.0);
            armor * (un.sundered - before)
        } else {
            0.0
        };
        if taken > 0.0 {
            self.stat_add("pillage_taken", taken);
            let at = self.fs.until[i].max(self.t) + PILLAGE_RETURN;
            self.push(at, EvKind::ShieldReturn(taken));
        }
    }

    /// Keeps the enemies inside a strip from the player toward the nearest
    /// one: `width` wide at the player, twice that at `length`
    /// (`ability.line_wave`).
    pub(super) fn line_filter(&mut self, v: &mut Vec<(usize, f64)>, width: f64, length: f64) {
        let Some(&(first, _)) = v.first() else { return };
        self.rules.add("ability.line_wave");
        let aim = self.pos(first);
        let n = (aim.0 * aim.0 + aim.1 * aim.1).sqrt().max(1e-9);
        let dir = (aim.0 / n, aim.1 / n);
        v.retain(|&(u, d)| {
            let p = self.pos(u);
            let along = p.0 * dir.0 + p.1 * dir.1;
            let across = (p.0 * dir.1 - p.1 * dir.0).abs();
            let half = width / 2.0 * (1.0 + (along / length.max(1e-9)).clamp(0.0, 1.0));
            d <= HIT_RADIUS || (along >= -HIT_RADIUS && across <= half + HIT_RADIUS)
        });
    }

    /// Armor removed from `u` for now by marks on it (Terrify); the largest
    /// counts (`ability.mark_strip_largest`).
    pub(super) fn mark_armor_reduction(&self, u: usize) -> f64 {
        let t = self.t;
        self.units[u]
            .marks
            .iter()
            .filter(|(_, until)| *until > t)
            .filter_map(|&(i, _)| self.mark_spec(i))
            .map(|m| m.armor_reduction)
            .fold(0.0, f64::max)
            .min(1.0)
    }

    /// Damage the player just dealt to `u` reaches the other enemies its
    /// curse chains (`ability.collective_curse`). Called for weapon hits and
    /// ability damage only: status ticks and Overguard damage do not spread.
    pub(super) fn curse_spread(&mut self, u: usize, dealt: f64) {
        if dealt <= 0.0 || self.spreading || self.units[u].overguard > 0.0 {
            return;
        }
        let t = self.t;
        let curses: Vec<(usize, f64)> = self.units[u]
            .marks
            .iter()
            .filter(|(_, until)| *until > t)
            .filter_map(|&(i, _)| self.mark_spec(i).filter(|m| m.curse > 0.0).map(|m| (i, m.curse.min(1.0))))
            .collect();
        if curses.is_empty() {
            return;
        }
        self.spreading = true;
        self.rules.add("ability.collective_curse");
        self.rules.add("ability.curse_share");
        for (i, share) in curses {
            let name = self.ability_name(i);
            let others: Vec<usize> = (0..self.units.len())
                .filter(|&v| v != u && self.units[v].alive)
                .filter(|&v| self.units[v].marks.iter().any(|&(c, until)| c == i && until > t))
                .collect();
            for v in others {
                let l = self.defend(v, &DamageType::True, dealt * share);
                let before = self.src;
                self.src = Src::Ability;
                let d = self.apply(v, &l, &name);
                self.stat_add("curse_shared_damage", d);
                self.src = before;
                self.check_death(v, None);
            }
        }
        self.spreading = false;
    }

    fn field_spec(&self, i: usize) -> Option<&'a Field> {
        self.mark_spec(i).and_then(|m| m.field.as_deref())
    }

    /// A field goes on around `u` (Magnetize's held enemy).
    pub(super) fn field_start(&mut self, i: usize, u: usize, until: f64) {
        if self.field_spec(i).is_none() {
            return;
        }
        self.rules.add("ability.magnetize_field");
        self.rules.add("ability.magnetize_store");
        // A recast as the old field ends: the old one finishes first.
        if self.fs.fields[i].unit.is_some() {
            self.field_end(i);
        }
        let st = &mut self.fs.fields[i];
        st.generation += 1;
        *st = FieldState { generation: st.generation, unit: Some(u), until, pool: 0.0, bonus: 0.0 };
        let generation = st.generation;
        self.push(self.t + FIELD_TICK, EvKind::Field { cast: i, generation });
    }

    /// Where field `i` stands now, and its spec, while it is on.
    fn field_at(&self, i: usize) -> Option<((f64, f64), &'a Field)> {
        let st = self.fs.fields.get(i)?;
        let u = st.unit?;
        if st.until <= self.t {
            return None;
        }
        Some((self.pos(u), self.field_spec(i)?))
    }

    /// A player bullet hit `u` for `raw` damage before crits and type
    /// bonuses: every field it is inside stores its share.
    pub(super) fn field_absorb(&mut self, u: usize, raw: f64) {
        if raw <= 0.0 || self.fs.fields.is_empty() {
            return;
        }
        let p = self.pos(u);
        for i in 0..self.fs.fields.len() {
            let Some((c, f)) = self.field_at(i) else { continue };
            if dist(p, c) <= f.radius + HIT_RADIUS {
                self.fs.fields[i].pool += raw * f.absorb;
                self.stat_add("magnetize_stored", raw * f.absorb);
                self.rules.add("ability.magnetize_no_drain");
            }
        }
    }

    /// A field's half-second tick: the stored total per second, less towards
    /// the edge, to every enemy inside; at its end, the explosion if the held
    /// enemy died.
    pub(super) fn field_tick(&mut self, i: usize, generation: u32) {
        let Some(f) = self.field_spec(i) else { return };
        let st = self.fs.fields[i].clone();
        if st.generation != generation {
            return;
        }
        let Some(u) = st.unit else { return };
        let center = self.pos(u);
        let name = self.ability_name(i);
        if st.pool > 0.0 {
            let mut hit = 0u32;
            for v in self.alive_units() {
                let d = dist(self.pos(v), center);
                if d > f.radius + HIT_RADIUS {
                    continue;
                }
                let k = 1.0 - (1.0 - f.edge) * (d / f.radius).min(1.0);
                self.ability_hit(v, &f.damage_type, st.pool * FIELD_TICK * k, false, &name);
                self.check_death(v, None);
                hit += 1;
            }
            self.fs.fields[i].bonus += st.pool * f64::from(hit);
        }
        if self.t + FIELD_TICK <= st.until + 1e-9 {
            self.push(self.t + FIELD_TICK, EvKind::Field { cast: i, generation });
            return;
        }
        self.field_end(i);
    }

    /// The field ends: it explodes if the enemy it held died.
    fn field_end(&mut self, i: usize) {
        let Some(f) = self.field_spec(i) else { return };
        let Some(u) = self.fs.fields[i].unit.take() else { return };
        let center = self.pos(u);
        let name = self.ability_name(i);
        let held_died = !self.units[u].alive;
        let (Some(x), true) = (&f.explosion, held_died) else { return };
        let damage = x.damage + self.fs.fields[i].bonus;
        let mut n = 0;
        for v in self.alive_units() {
            let d = dist(self.pos(v), center);
            if d > x.radius + HIT_RADIUS {
                continue;
            }
            let k = 1.0 - x.falloff * (d / x.radius).min(1.0);
            self.ability_hit(v, &x.damage_type, damage * k, false, &name);
            self.check_death(v, None);
            n += 1;
        }
        self.event(&format!("{name} explodes"));
        self.trace(|| format!("{name} explodes for {damage:.0} on {n} enemy(ies)"));
    }
}
