//! The player's survival: enemies attack on their own timers, hits go
//! through Overguard, overshields, shields and health in game order
//! (`wf_engine::defense`), shields recharge and gate, and defensive
//! abilities reduce, heal and protect.

use super::*;
use wf_engine::defense::{self, HitMods, Pools, OVERSHIELD_CAP, RECHARGE_DELAY, RECHARGE_DELAY_GATED};
use wf_engine::frame::Defense;

/// A melee enemy swings only this close (`enemy.melee_timing`).
pub const MELEE_REACH: f64 = 2.5;
/// Seconds of one fire / hold cycle (`enemy.fire_share`).
pub const FIRE_CYCLE: f64 = 4.0;

impl<'a> Run<'a> {
    fn defense_spec(&self, i: usize, di: usize) -> &'a Defense {
        let s: &'a Setup = self.s;
        &s.frame.as_ref().expect("defensive effects come from frame casts").resolved.outcomes[i].defense[di]
    }

    /// Every (cast, effect) whose defensive effect is on now.
    fn active_defenses(&self) -> Vec<(usize, usize)> {
        let t = self.t;
        let mut v = Vec::new();
        for (i, effects) in self.fs.def.iter().enumerate() {
            for (di, st) in effects.iter().enumerate() {
                if st.until > t {
                    v.push((i, di));
                }
            }
        }
        v
    }

    /// The effect's reduction now, after decay.
    fn reduction_now(&mut self, i: usize, di: usize) -> f64 {
        let d = self.defense_spec(i, di);
        let t = self.t;
        let st = &mut self.fs.def[i][di];
        if d.decay > 0.0 && st.dr > d.floor {
            st.dr = (st.dr - d.decay * (t - st.dr_t)).max(d.floor);
        }
        st.dr_t = t;
        let (dr, charges) = (st.dr, st.charges);
        // Immolation: from its no-heat to its full-heat value (`ability.immolation`).
        let dr = if d.heat_reduction > 0.0 { self.heat_reduction(i, d.damage_reduction, d.heat_reduction) } else { dr };
        d.reduction(dr, charges)
    }

    fn bonus(&self, pick: impl Fn(&Defense) -> f64) -> f64 {
        self.active_defenses().into_iter().map(|(i, di)| pick(self.defense_spec(i, di))).sum()
    }

    fn health_max(&self) -> f64 {
        self.s.defense.as_ref().map(|d| d.health).unwrap_or(0.0) + self.bonus(|d| d.health_bonus)
    }

    fn armor_now(&self) -> f64 {
        let armor =
            self.s.defense.as_ref().map(|d| d.armor).unwrap_or(0.0) + self.bonus(|d| d.armor_bonus) + self.grow_armor();
        // Heat and Corrosive procs on the player (`player_status.*`).
        armor * self.pst.armor_keep(self.t)
    }

    /// Brings healing and shield recharge up to now.
    pub(super) fn me_update(&mut self) {
        let t = self.t;
        let dt = t - self.me.t;
        if dt <= 0.0 || self.me.dead {
            self.me.t = t;
            return;
        }
        let heal = self.bonus(|d| d.heal_per_s);
        let max = self.health_max();
        if heal > 0.0 {
            self.me.health = (self.me.health + heal * dt).min(max);
        }
        self.me.health = self.me.health.min(max);
        let me = &mut self.me;
        if me.shield < me.shield_max && t > me.regen_at {
            self.rules.add("player.shield_recharge");
            let start = me.regen_at.max(me.t);
            let gained = (defense::recharge_rate(me.shield_max, 0.0) * (t - start)).min(me.shield_max - me.shield);
            if gained > 0.0 {
                me.shield += gained;
                me.replenished += gained;
                // Restoring shields ends a gate.
                if me.gate_until > start {
                    me.gate_until = start;
                }
            }
        }
        me.t = t;
    }

    /// Cast `i`'s defensive effect `di` goes on.
    pub(super) fn defense_on(&mut self, i: usize, di: usize) {
        self.me_update();
        let d = self.defense_spec(i, di);
        let t = self.t;
        let was_on = self.fs.def[i][di].until > t;
        let until = match d.seconds {
            Some(sec) => t + sec,
            // Charges stay until they are spent.
            None if d.charges > 0 || d.blocks > 0 => f64::INFINITY,
            None => self.fs.until[i].max(t),
        };
        self.fs.def[i][di] = DefState { until, dr: d.damage_reduction, dr_t: t, charges: d.charges, blocks: d.blocks };
        if d.health_bonus > 0.0 && !was_on {
            self.me.health += d.health_bonus;
        }
        if d.overguard > 0.0 {
            self.rules.add("player.overguard");
            self.me.overguard += d.overguard;
        }
        if d.overshield > 0.0 && self.me.shield_max > 0.0 {
            self.rules.add("player.shields");
            self.me.overshield = (self.me.overshield + d.overshield).min(OVERSHIELD_CAP);
        }
        if d.invulnerable > 0.0 {
            self.me.invuln_until = self.me.invuln_until.max(t + d.invulnerable);
        }
        if d.charge_every > 0.0 && d.charges > 0 {
            self.fs.def_gen[i] += 1;
            let generation = self.fs.def_gen[i];
            self.push(t + d.charge_every, EvKind::Charge { cast: i, effect: di, generation });
        }
    }

    /// A charge leaves if an enemy is in range.
    pub(super) fn charge(&mut self, i: usize, di: usize, generation: u32) {
        if self.fs.def_gen[i] != generation || self.fs.def[i][di].until <= self.t {
            return;
        }
        let d = self.defense_spec(i, di);
        let near = self.alive_units().into_iter().any(|u| dist(self.pos(u), (0.0, 0.0)) <= d.radius + HIT_RADIUS);
        let st = &mut self.fs.def[i][di];
        if near && st.charges > 0 {
            st.charges -= 1;
        }
        if st.charges > 0 {
            self.push(self.t + d.charge_every, EvKind::Charge { cast: i, effect: di, generation });
        } else if d.damage_reduction <= 0.0 {
            st.until = self.t;
            self.spent(i);
        }
    }

    /// A cast whose defenses are all spent ends (and can be cast again),
    /// unless something else of it lasts.
    fn spent(&mut self, i: usize) {
        let t = self.t;
        let Some(f) = self.s.frame.as_ref() else { return };
        let o = &f.resolved.outcomes[i];
        let other = o.effects.iter().map(|e| e.duration).chain(o.enemy.iter().map(|e| e.lasts())).fold(0.0, f64::max);
        if o.drain.is_some() || o.placed || other > 0.0 || self.fs.def[i].iter().any(|d| d.until > t) {
            return;
        }
        if let Some(since) = self.fs.since[i].take() {
            self.fs.covered[i] += t - since;
        }
        self.fs.until[i] = t;
        let name = o.ability.clone();
        self.trace(|| format!("{name} spent"));
    }

    /// A kill adds to reductions that grow with kills.
    pub(super) fn defense_kill(&mut self) {
        for (i, di) in self.active_defenses() {
            let d = self.defense_spec(i, di);
            if d.per_kill > 0.0 {
                self.reduction_now(i, di);
                let cap = d.cap.unwrap_or(1.0);
                let st = &mut self.fs.def[i][di];
                st.dr = (st.dr + d.per_kill).min(cap);
            }
        }
    }

    /// Enemy `u` attacks, if it can.
    pub(super) fn enemy_attack(&mut self, u: usize) {
        if self.ended || self.me.dead || !self.units[u].alive {
            return;
        }
        let tpl = self.units[u].template;
        let Some(g) = self.s.templates[tpl].gun.as_ref() else { return };
        let t = self.t;
        // Blinded or held: try again when the mark ends.
        if self.units[u].overguard <= 0.0 && self.marked(u, |m| m.disarm).is_some() {
            let until = self.units[u]
                .marks
                .iter()
                .filter(|(i, until)| *until > t && self.mark_spec(*i).is_some_and(|m| m.disarm))
                .map(|(_, until)| *until)
                .fold(t, f64::max);
            self.rules.add("ability.disarm");
            if let Some(sv) = self.out.survival.as_mut() {
                sv.disarmed += 1;
            }
            self.push(until.max(t + 0.05), EvKind::EnemyAttack(u));
            return;
        }
        if self.ai_on() {
            self.ai_attack(u);
            return;
        }
        let share = self.s.realism.enemy_fire_share.clamp(0.0, 1.0);
        if share < 1.0 {
            self.rules.add("enemy.fire_share");
            if share <= 0.0 {
                return;
            }
            let pos = (t + self.units[u].phase).rem_euclid(FIRE_CYCLE);
            if pos >= share * FIRE_CYCLE {
                self.push(t + (FIRE_CYCLE - pos) + 1e-9, EvKind::EnemyAttack(u));
                return;
            }
        }
        if g.melee {
            self.rules.add("enemy.melee_timing");
            if dist(self.pos(u), (0.0, 0.0)) > MELEE_REACH {
                self.push(t + 0.25, EvKind::EnemyAttack(u));
                return;
            }
        } else {
            self.rules.add("enemy.fire_timing");
        }
        self.rules.add("realism.incoming_hits");
        self.ai.out.shots += 1;
        if self.land_attack(u, g, self.s.realism.incoming_hit_rate) {
            return;
        }
        // Slowed enemies attack less often.
        let slow = self.slow_of(u);
        let stretch = 1.0 / (1.0 - slow);
        let next = match g.magazine {
            Some(m) if m > 0 => {
                let un = &mut self.units[u];
                un.rounds = un.rounds.saturating_sub(1);
                if un.rounds == 0 {
                    un.rounds = m;
                    t + g.reload.max(g.interval) * stretch
                } else {
                    t + g.interval * stretch
                }
            }
            _ => t + g.interval * stretch,
        };
        self.push(next, EvKind::EnemyAttack(u));
    }

    /// One attack of `g` from `u`: each pellet hits with chance `p`, past
    /// evasion, and may proc. True when the player is down.
    pub(super) fn land_attack(&mut self, u: usize, g: &Gun, p: f64) -> bool {
        self.rules.add("enemy.damage_scaling");
        if let Some(sv) = self.out.survival.as_mut() {
            sv.attacks += 1;
        }
        let ranged = !g.melee;
        // Evasion: chances to be hit multiply across effects.
        let evade = if ranged && self.s.frame.is_some() {
            1.0 - self
                .active_defenses()
                .into_iter()
                .map(|(i, di)| 1.0 - self.defense_spec(i, di).evasion.clamp(0.0, 1.0))
                .product::<f64>()
        } else {
            0.0
        };
        // The companion, its decoy or a precept's hold may take this attack (fight/companion.rs).
        let aim = self.pet_aim(u);
        for _ in 0..g.pellets.max(1) {
            if aim != companion::Aim::Player {
                self.pet_pellet(aim, g.other, g.toxin);
                continue;
            }
            self.ai.out.pellets += 1;
            if self.rng.chance(p) {
                if evade > 0.0 {
                    self.rules.add("defense.evasion");
                    if self.rng.chance(evade) {
                        if let Some(sv) = self.out.survival.as_mut() {
                            sv.evaded += 1;
                        }
                        continue;
                    }
                }
                self.ai.out.hits += 1;
                if let Some(dealt) = self.hit_player(g.other, g.toxin, ranged, false, false) {
                    self.ai.out.hits_landed += 1;
                    self.ai.out.hit_damage += dealt;
                    if !self.me.dead {
                        self.maybe_proc(g);
                    }
                }
                if self.me.dead {
                    return true;
                }
            }
        }
        false
    }

    /// One hit on the player, or a status tick (`dot`: not counted as a
    /// hit; `bleed`: past armor). The damage dealt, or None when blocked.
    pub(super) fn hit_player(&mut self, other: f64, toxin: f64, ranged: bool, dot: bool, bleed: bool) -> Option<f64> {
        self.me_update();
        let t = self.t;
        if !dot {
            if let Some(sv) = self.out.survival.as_mut() {
                sv.hits += 1;
            }
        }
        let shields_empty = self.me.shield + self.me.overshield <= 0.0;
        if t < self.me.invuln_until || t < self.me.gate_until {
            if t < self.me.invuln_until {
                self.grow_on_absorb(other + toxin);
            }
            if t < self.me.gate_until {
                self.me.regen_at = self.me.regen_at.max(t + RECHARGE_DELAY_GATED);
            }
            if !dot {
                self.rules.add("player_status.blocked_no_proc");
                if let Some(sv) = self.out.survival.as_mut() {
                    sv.blocked += 1;
                }
            }
            return None;
        }
        // A blocking charge stops the hit outright (Mesmer Skin).
        let charge =
            if dot { None } else { self.active_defenses().into_iter().find(|&(i, di)| self.fs.def[i][di].blocks > 0) };
        if let Some((i, di)) = charge {
            self.rules.add("ability.block_charges");
            let inv = self.defense_spec(i, di).block_invulnerable;
            let st = &mut self.fs.def[i][di];
            st.blocks -= 1;
            let spent = st.blocks == 0;
            self.me.invuln_until = self.me.invuln_until.max(t + inv);
            if let Some(sv) = self.out.survival.as_mut() {
                sv.blocked += 1;
            }
            if spent {
                self.fs.def[i][di].until = t;
                self.spent(i);
            }
            return None;
        }
        let mut keep = 1.0;
        for (i, di) in self.active_defenses() {
            if self.defense_spec(i, di).ranged_only && !ranged {
                continue;
            }
            keep *= 1.0 - self.reduction_now(i, di);
        }
        if keep < 1.0 {
            self.rules.add("player.damage_reduction");
        }
        self.rules.add("player.armor");
        if self.me.shield_max > 0.0 {
            self.rules.add("player.shields");
        }
        let mut p = Pools {
            health: self.me.health,
            shield: self.me.shield,
            overshield: self.me.overshield,
            overguard: self.me.overguard,
            armor: self.armor_now(),
        };
        let mods = HitMods { skip_armor: bleed, ..self.pst.mods(t) };
        let r = defense::apply_hit_with(&mut p, other, toxin, keep, mods);
        self.me.health = p.health;
        self.me.shield = p.shield;
        self.me.overshield = p.overshield;
        self.me.overguard = p.overguard;
        if r.to_shield > 0.0 || r.gate || shields_empty {
            let delay = if self.me.shield <= 0.0 { RECHARGE_DELAY_GATED } else { RECHARGE_DELAY };
            // Magnetic stops recharge until it ends (`player_status.magnetic`).
            self.me.regen_at = (t + delay).max(self.pst.magnetic_until());
        }
        if r.gate {
            self.rules.add("player.shield_gate");
            let len = defense::gate_seconds(self.me.replenished.min(self.me.shield_max));
            self.me.gate_until = t + len;
            self.me.replenished = 0.0;
            self.trace(|| format!("shield gate: invulnerable {len:.2} s"));
        }
        self.grow_on_damage(r.to_shield, r.to_health);
        let health = self.me.health;
        if let Some(sv) = self.out.survival.as_mut() {
            sv.damage_taken += r.to_overguard + r.to_shield + r.to_health;
            sv.health_lost += r.to_health;
            if r.gate {
                sv.gates += 1;
            }
            sv.lowest_health = sv.lowest_health.min(health.max(0.0));
        }
        if health <= 0.0 {
            self.me.dead = true;
            self.ended = true;
            if let Some(sv) = self.out.survival.as_mut() {
                sv.died_at = Some(t);
            }
            self.trace(|| "the player dies".to_string());
        }
        Some(r.to_overguard + r.to_shield + r.to_health)
    }
}
