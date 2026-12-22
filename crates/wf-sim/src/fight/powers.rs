//! Ability mechanics that follow the fight as it goes: infections that
//! spread from dying hosts (Spores), buffs that grow with damage taken and
//! kills (Vex Armor, Covenant), holograms that copy weapon hits (Hall of
//! Mirrors), and an Exalted weapon whose every attack is a cast (Whipclaw).

use super::*;
use std::hash::{Hash, Hasher};
use wf_engine::frame::{Grow, Infect};

/// Most damage per second Spores reaches (Spores@2821548: hard cap).
pub const SPORE_DPS_CAP: f64 = 100_000.0;
/// Most spores one enemy carries (Spores@2821548: 12 via recast).
pub const SPORES_MAX: u32 = 12;
/// Seconds between Whipclaw casts that keep its combo (Whipclaw@2821473).
pub const WHIP_COMBO_WINDOW: f64 = 5.0;
/// Whipclaw's combo adds 1x per cast up to 12x (Whipclaw@2821473).
pub const WHIP_COMBO_MAX: u32 = 12;

/// Who dealt a unit its last damage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Src {
    #[default]
    Weapon,
    Ability,
    Spores,
    Companion,
}

/// One infection cast's state.
#[derive(Debug, Clone, Default)]
pub(super) struct InfectState {
    pub dps: f64,
    pub generation: u32,
    /// When the last host died (the damage decays from then).
    pub empty_since: Option<f64>,
}

/// One growing buff's state since its cast.
#[derive(Debug, Clone, Default)]
pub(super) struct GrowState {
    pub on: bool,
    pub start: f64,
    pub gained: f64,
}

impl<'a> Run<'a> {
    fn outcome(&self, i: usize) -> &'a wf_engine::frame::CastOutcome {
        let s: &'a Setup = self.s;
        &s.frame.as_ref().expect("casts come from the frame").resolved.outcomes[i]
    }

    pub(super) fn infect_spec(&self, i: usize) -> Option<&'a Infect> {
        self.outcome(i).enemy.iter().find_map(|e| match e {
            EnemyEffect::Infect(x) => Some(x),
            _ => None,
        })
    }

    /// A cast's effect stops now (no host left): it can be cast again.
    fn end_cast(&mut self, i: usize) {
        let t = self.t;
        if let Some(since) = self.fs.since[i].take() {
            self.fs.covered[i] += t - since;
        }
        self.fs.until[i] = self.fs.until[i].min(t);
    }

    // ------------------------------------------------------------ infection

    /// Whether an infection cast has a host in reach (no point casting it otherwise).
    pub(super) fn cast_has_target(&self, i: usize) -> bool {
        match self.infect_spec(i) {
            Some(x) => self.alive_units().into_iter().any(|u| dist(self.pos(u), (0.0, 0.0)) <= x.range + HIT_RADIUS),
            None => true,
        }
    }

    /// The infection's damage per second now, after any decay.
    fn infect_dps(&self, i: usize) -> f64 {
        let Some(x) = self.infect_spec(i) else { return 0.0 };
        let st = &self.fs.infect[i];
        let dps = if st.dps > 0.0 { st.dps } else { x.dps };
        match st.empty_since {
            Some(e) => {
                let steps = ((self.t - e) / x.decay_every).floor().max(0.0);
                (dps * (1.0 - x.reset_decay) * (1.0 - x.decay).powf(steps)).max(x.dps)
            }
            None => dps,
        }
    }

    pub(super) fn infect_cast(&mut self, i: usize, x: &'a Infect) {
        self.rules.add("ability.infection");
        self.rules.add("ability.spore_bursts");
        let host = self
            .alive_units()
            .into_iter()
            .map(|u| (u, dist(self.pos(u), (0.0, 0.0))))
            .filter(|(_, d)| *d <= x.range + HIT_RADIUS)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(u, _)| u);
        // On a live outbreak the recast goes on the nearest uninfected enemy
        // and costs the damage its reset decay (`ability.spores_recast`).
        let st = &self.fs.infect[i];
        let live = st.generation > 0
            && st.empty_since.is_none()
            && self.alive_units().into_iter().any(|v| self.units[v].spores > 0 && self.units[v].spore_cast == i);
        let host = if live {
            self.alive_units()
                .into_iter()
                .filter(|&v| self.units[v].spores == 0)
                .map(|v| (v, dist(self.pos(v), (0.0, 0.0))))
                .filter(|(_, d)| *d <= x.range + HIT_RADIUS)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(v, _)| v)
                .or(host)
        } else {
            host
        };
        let Some(u) = host else {
            self.end_cast(i);
            return;
        };
        let dps = if live { (self.infect_dps(i) * (1.0 - x.reset_decay)).max(x.dps) } else { self.infect_dps(i) };
        let st = &mut self.fs.infect[i];
        st.dps = dps;
        st.empty_since = None;
        st.generation += 1;
        let generation = st.generation;
        let un = &mut self.units[u];
        un.spores = (un.spores + x.spores).min(SPORES_MAX);
        un.spore_host = true;
        un.spore_cast = i;
        let name = self.ability_name(i);
        self.event(&format!("{name} infects"));
        self.push(self.t + 1.0, EvKind::Infect { cast: i, generation });
    }

    pub(super) fn infect_tick(&mut self, i: usize, generation: u32) {
        let Some(x) = self.infect_spec(i) else { return };
        if self.fs.infect[i].generation != generation || self.fs.infect[i].empty_since.is_some() {
            return;
        }
        let hosts: Vec<(usize, u32)> = self
            .alive_units()
            .into_iter()
            .filter(|&u| self.units[u].spores > 0 && self.units[u].spore_cast == i)
            .map(|u| (u, self.units[u].spores))
            .collect();
        if hosts.is_empty() {
            self.infect_empty(i);
            return;
        }
        let name = self.ability_name(i);
        let dps = self.fs.infect[i].dps;
        for &(u, n) in &hosts {
            for _ in 0..n {
                if !self.units[u].alive {
                    break;
                }
                let proc = self.rng.chance(x.status_chance);
                self.src = Src::Spores;
                self.ability_hit(u, &x.damage_type, dps, proc, &name);
                self.src = Src::Weapon;
            }
            self.check_death(u, None);
        }
        let grow = x.growth * f64::from((hosts.len() as u32).min(x.growth_cap.max(1)));
        self.stat_max("spores_infected_peak", hosts.len() as f64);
        let st = &mut self.fs.infect[i];
        st.dps = (st.dps + grow).min(SPORE_DPS_CAP);
        let (dps, live) = (st.dps, st.empty_since.is_none());
        self.stat_max("spores_dps_peak", dps);
        if live {
            self.push(self.t + 1.0, EvKind::Infect { cast: i, generation });
        }
    }

    /// No host left: the damage starts to decay and the cast can go again.
    fn infect_empty(&mut self, i: usize) {
        if self.fs.infect[i].empty_since.is_some() {
            return;
        }
        self.fs.infect[i].empty_since = Some(self.t);
        let name = self.ability_name(i);
        self.trace(|| format!("{name}: no host left"));
        self.end_cast(i);
    }

    /// Spores from `u` go to every enemy close enough: one each, up to the cap.
    fn spread(&mut self, u: usize) {
        let i = self.units[u].spore_cast;
        let Some(x) = self.infect_spec(i) else { return };
        if self.fs.infect[i].empty_since.is_some() && self.units[u].alive {
            return;
        }
        let center = self.pos(u);
        let mut n = 0;
        for v in self.alive_units() {
            if v == u || dist(self.pos(v), center) > x.spread_radius + HIT_RADIUS {
                continue;
            }
            let un = &mut self.units[v];
            if un.spores < x.spread_max {
                if un.spores == 0 {
                    un.spore_host = false;
                    un.spore_cast = i;
                    n += 1;
                }
                un.spores += 1;
            }
        }
        self.stat_add("spores_bursts", 1.0);
        if n > 0 {
            self.stat_add("spores_new_hosts", f64::from(n));
            let name = self.ability_name(i);
            self.event(&format!("{name} spreads"));
            self.trace(|| format!("{name} spreads to {n} new host(s)"));
        }
    }

    /// An infected enemy died: its spores spread unless the spores of a
    /// host they spread to killed it (or a companion did).
    pub(super) fn infection_death(&mut self, u: usize) {
        if self.units[u].spores == 0 {
            return;
        }
        let i = self.units[u].spore_cast;
        let un = &self.units[u];
        let marked = self.marked(u, |m| m.spread_on_death).is_some();
        let spreads = un.spore_host || marked || !matches!(un.last_src, Src::Spores | Src::Companion);
        if spreads {
            self.spread(u);
        }
        self.units[u].spores = 0;
        let left = self.alive_units().into_iter().any(|v| self.units[v].spores > 0 && self.units[v].spore_cast == i);
        if !left {
            self.infect_empty(i);
        }
    }

    /// Toxic Lash: while a burst cast is on, a weapon hit on an infected
    /// enemy spreads its spores.
    pub(super) fn burst_on_hit(&mut self, u: usize) {
        if self.units[u].spores == 0 || !self.units[u].alive {
            return;
        }
        let t = self.t;
        let on = (0..self.fs.until.len()).any(|i| {
            self.fs.until[i] > t && self.outcome(i).enemy.iter().any(|e| matches!(e, EnemyEffect::Burst { .. }))
        });
        if on {
            self.rules.add("ability.burst_spreads");
            self.spread(u);
        } else if self.spore_shot(u) {
            self.stat_add("spores_shot_bursts", 1.0);
            self.spread(u);
        }
    }

    // ------------------------------------------------------------ holograms

    /// Hall of Mirrors: each hologram repeats the hit at its share.
    pub(super) fn clone_hits(&mut self, l: &Landing) {
        let Some(f) = self.s.frame.as_ref() else { return };
        let t = self.t;
        let melee = self.w().melee();
        for i in 0..f.resolved.outcomes.len() {
            if self.fs.until[i] <= t {
                continue;
            }
            for e in &self.outcome(i).enemy {
                let EnemyEffect::Clones { count, share, melee_count, melee_share, keep_chances, summon, .. } = e else {
                    continue;
                };
                let (n, k) = if melee {
                    (melee_count.unwrap_or(*count), melee_share.unwrap_or(*share))
                } else {
                    (*count, *share)
                };
                if *summon {
                    // An AI ally attacks only part of the time (`companion.attack_rate`).
                    self.rules.add("companion.attack_rate");
                    let always = self.rules.alt(&self.s.build.assume, "companion.attack_rate") == Some("always");
                    if !always && !self.rng.chance(COMPANION_ATTACK_SHARE) {
                        continue;
                    }
                } else {
                    self.rules.add("ability.hologram_hits");
                    self.rules.add("ability.hologram_stacks");
                }
                self.clone_share = Some((k, *keep_chances));
                let p = self.profile(l.attack, l.unit, l.part);
                self.clone_share = None;
                let name = self.ability_name(i);
                self.src = Src::Ability;
                for _ in 0..n {
                    if !self.units[l.unit].alive {
                        break;
                    }
                    self.hit(l.unit, &p, l.falloff, l.part, &name, false);
                    self.stat_add(if *summon { "summon_hits" } else { "hologram_hits" }, 1.0);
                }
                self.src = Src::Weapon;
            }
        }
    }

    // ------------------------------------------------------------ growing buffs

    fn grow_spec(&self, i: usize, gi: usize) -> &'a Grow {
        &self.outcome(i).grows[gi]
    }

    pub(super) fn grow_start(&mut self, i: usize) {
        let t = self.t;
        for gi in 0..self.outcome(i).grows.len() {
            let g = self.grow_spec(i, gi);
            let st = &mut self.fs.grow[i][gi];
            // Recast while on keeps what it has gathered (Vex Armor@2821419).
            let on = st.on && t < st.start + g.collect + g.seconds;
            if !on {
                st.gained = 0.0;
            }
            st.on = true;
            st.start = t;
            self.rules.add("ability.grow");
        }
    }

    /// The value it gives now, if it is acting.
    fn grow_value(&self, i: usize, gi: usize) -> Option<f64> {
        let g = self.grow_spec(i, gi);
        let st = &self.fs.grow[i][gi];
        let from = st.start + g.collect;
        (st.on && self.t >= from && self.t < from + g.seconds).then(|| (g.base + st.gained).min(g.cap))
    }

    fn grows(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.fs.grow.iter().enumerate().flat_map(|(i, v)| (0..v.len()).map(move |gi| (i, gi)))
    }

    /// Damage taken adds to every buff gathering it.
    pub(super) fn grow_on_damage(&mut self, shield: f64, health: f64) {
        let t = self.t;
        for (i, gi) in self.grows().collect::<Vec<_>>() {
            let g = self.grow_spec(i, gi);
            let st = &mut self.fs.grow[i][gi];
            if st.on && t < st.start + g.collect + g.seconds {
                st.gained += g.per_shield_lost * shield + g.per_health_lost * health;
            }
        }
    }

    /// Damage the cast's invulnerability stopped (Covenant gathers it).
    pub(super) fn grow_on_absorb(&mut self, raw: f64) {
        let t = self.t;
        for (i, gi) in self.grows().collect::<Vec<_>>() {
            let g = self.grow_spec(i, gi);
            let st = &mut self.fs.grow[i][gi];
            if st.on && g.per_absorbed > 0.0 && t < st.start + g.collect {
                st.gained += g.per_absorbed * raw;
                self.rules.add("ability.grow_absorbed");
                self.stat_add("covenant_absorbed", raw);
            }
        }
    }

    /// A kill by the player's weapon adds to buffs that count such kills.
    pub(super) fn grow_on_kill(&mut self, u: usize) {
        if self.units[u].last_src != Src::Weapon {
            return;
        }
        let t = self.t;
        let melee = self.s.weapons[self.units[u].last_weapon].melee();
        for (i, gi) in self.grows().collect::<Vec<_>>() {
            let g = self.grow_spec(i, gi);
            let counts = match g.kills.as_deref() {
                Some("melee") => melee,
                Some("ranged") => !melee,
                _ => true,
            };
            let st = &mut self.fs.grow[i][gi];
            if counts && g.per_kill > 0.0 && st.on && t < st.start + g.collect + g.seconds {
                st.gained += g.per_kill;
            }
        }
    }

    /// Armor the growing buffs add (Scorn: a share of base armor).
    pub(super) fn grow_armor(&self) -> f64 {
        let Some(f) = &self.s.frame else { return 0.0 };
        let base = f.resolved.warframe.armor.value;
        self.grows()
            .filter_map(|(i, gi)| {
                let g = self.grow_spec(i, gi);
                let v = self.grow_value(i, gi)?;
                match (g.armor, g.armor_points) {
                    (true, _) => Some(v * base),
                    (_, true) => Some(v),
                    _ => None,
                }
            })
            .sum()
    }

    // ------------------------------------------------------------ Whipclaw

    /// The cast whose every attack is the weapon in use (Whipclaw).
    pub(super) fn weapon_cast(&self) -> Option<(usize, f64)> {
        if self.cur != 0 {
            return None;
        }
        let w = self.s.frame.as_ref()?.weapon_cast?;
        Some((w, self.outcome(w).weapon_attack.unwrap_or(0.0)))
    }

    /// Pays for one attack of a weapon cast; false while energy is short.
    pub(super) fn pay_weapon_cast(&mut self, w: usize) -> bool {
        self.energy_update();
        let o = self.outcome(w);
        if self.fs.energy + 1e-9 < o.cost {
            return false;
        }
        self.fs.energy -= o.cost;
        self.out.energy_spent += o.cost;
        self.fs.casts[w] += 1;
        let t = self.t;
        self.rules.add("ability.whipclaw_combo");
        self.rules.add("ability.whipclaw_reach");
        self.whip_combo =
            if t - self.whip_last <= WHIP_COMBO_WINDOW { (self.whip_combo + 1).min(WHIP_COMBO_MAX) } else { 1 };
        self.whip_last = t;
        true
    }

    // ------------------------------------------------------------ the build

    /// Buffs the fight adds beyond the casts' fixed ones, and a key that
    /// changes when they do: growing buffs (to 0.5%), the hologram share,
    /// and Whipclaw's strength and combo.
    pub(super) fn extra_buffs(&self) -> (u64, Vec<Buff>) {
        let mut out = Vec::new();
        let q = |v: f64| (v * 200.0).round() / 200.0;
        for (i, gi) in self.grows() {
            let g = self.grow_spec(i, gi);
            let (Some(v), Some(b)) = (self.grow_value(i, gi), &g.buff) else { continue };
            let v = q(v);
            if v <= 0.0 {
                continue;
            }
            out.push(Buff { label: b.label.clone(), kind: b.kind.clone(), value: v });
            if g.weak_point_multiplier > 0.0 {
                let wp = (v * g.weak_point_multiplier).min(g.weak_point_cap.max(v)) - v;
                if wp > 0.0 {
                    out.push(Buff { label: b.label.clone(), kind: BuffKind::WeakPointCritChanceFlat, value: q(wp) });
                }
            }
        }
        if let Some((k, keep)) = self.clone_share {
            out.push(Buff { label: "hologram".into(), kind: BuffKind::Multiplier, value: k - 1.0 });
            if !keep {
                out.push(Buff { label: "hologram".into(), kind: BuffKind::ChanceMultiplier, value: k.min(1.0) });
            }
        }
        if let (Some((w, _)), Some(f)) = (self.weapon_cast(), &self.s.frame) {
            // Ability Strength and the combo multiply base damage (Whipclaw@2821473).
            let m = f.resolved.stats.strength * f64::from(self.whip_combo.max(1));
            out.push(Buff { label: self.outcome(w).ability.clone(), kind: BuffKind::Multiplier, value: m - 1.0 });
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for b in &out {
            b.value.to_bits().hash(&mut h);
            format!("{:?}", b.kind).hash(&mut h);
        }
        (if out.is_empty() { 0 } else { h.finish() | 1 }, out)
    }
}
