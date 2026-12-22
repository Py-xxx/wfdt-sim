//! Marks that act on a group of enemies while the fight goes: which enemies
//! a mark picks (nearest first, inside a cone), damage shared between the
//! enemies one cast cursed (Collective Curse), and a field that stores the
//! player's bullet damage and deals it to enemies inside (Magnetize).

use super::*;
use wf_engine::frame::Field;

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
        let mut v: Vec<(usize, f64)> = self
            .alive_units()
            .into_iter()
            .map(|u| (u, dist(self.pos(u), (0.0, 0.0))))
            .filter(|&(_, d)| d <= m.radius + HIT_RADIUS)
            .collect();
        v.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal));
        if m.cone > 0.0 && m.cone < 360.0 {
            if let Some(&(first, _)) = v.first() {
                let aim = self.pos(first);
                let aim = aim.1.atan2(aim.0);
                let half = (m.cone / 2.0).to_radians();
                v.retain(|&(u, d)| {
                    let p = self.pos(u);
                    let mut diff = (p.1.atan2(p.0) - aim).abs();
                    if diff > std::f64::consts::PI {
                        diff = 2.0 * std::f64::consts::PI - diff;
                    }
                    // An enemy the player stands in counts whatever its angle.
                    d <= HIT_RADIUS || diff <= half
                });
                self.rules.add("ability.collective_curse");
            }
        }
        if m.targets > 0 {
            v.truncate(m.targets as usize);
        }
        v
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
                self.apply(v, &l, &name);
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
