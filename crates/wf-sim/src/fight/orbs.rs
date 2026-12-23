//! Health and energy orbs: enemies drop them on death (`orb.drops`), the
//! player picks some up a little later (`realism.orb_pickup`), and mods and
//! arcanes act on each pickup (`orb.equilibrium`, `orb.energize`,
//! `orb.health_conversion`).

use super::*;

/// Energy one small energy orb restores (Equilibrium@2821745: "a small
/// Energy Orb worth 25 Energy").
pub const ENERGY_ORB: f64 = 25.0;
/// Health one health orb restores (Pickups@2836730, Update 32.2).
pub const HEALTH_ORB: f64 = 50.0;
/// Chance a regular enemy drops an energy orb: the Sniper row of the
/// Pickups drop table, taken for every non-Eximus unit (`orb.drops`).
pub const ENERGY_DROP: f64 = 0.1085;

impl<'a> Run<'a> {
    /// Enemy `u` died: the orbs it drops, and which the player will reach.
    pub(super) fn orb_drops(&mut self, u: usize) {
        if !self.s.scenario.orbs || !self.me.on {
            return;
        }
        self.rules.add("orb.drops");
        let eximus = self.s.templates[self.units[u].template].eximus;
        // Eximus: an energy orb and two health orbs; others: energy at 10.85%.
        let (energy, health) = if eximus { (1.0, 2) } else { (ENERGY_DROP, 0) };
        if self.rng.chance(energy) {
            self.orb_drop(false);
        }
        for _ in 0..health {
            self.orb_drop(true);
        }
    }

    fn orb_drop(&mut self, health: bool) {
        self.rules.add("realism.orb_pickup");
        let r = &self.s.realism;
        let (share, delay) = (r.orb_pickup, r.orb_delay);
        if self.rng.chance(share) {
            self.push(self.t + delay, EvKind::Orb(health));
        }
    }

    /// The player picks up an orb.
    pub(super) fn orb_pickup(&mut self, health: bool) {
        if self.ended || self.me.dead {
            return;
        }
        let Some(f) = self.s.frame.as_ref() else { return };
        let o = f.resolved.stats.orbs;
        self.rules.add("orb.values");
        if health {
            self.stat_add("health_orbs", 1.0);
            self.orb_heal(HEALTH_ORB);
            if o.equilibrium > 0.0 {
                // Equilibrium uses the orb's base value, rounded down.
                self.orb_energy((HEALTH_ORB * o.equilibrium).floor(), "energy_from_equilibrium");
            }
            if let Some(hc) = o.health_conversion {
                self.me.orb_armor = (self.me.orb_armor + 1).min(hc.stacks);
                self.stat_add("health_conversion_stacks", 1.0);
            }
        } else {
            self.stat_add("energy_orbs", 1.0);
            let mult = if self.fs.mult_until > self.t { self.fs.mult } else { 1.0 };
            self.orb_energy(ENERGY_ORB * mult, "energy_from_orbs");
            if o.equilibrium > 0.0 {
                self.orb_heal((ENERGY_ORB * o.equilibrium).floor());
            }
            if let Some(e) = o.energize {
                if self.t >= self.me.energize_ready && self.rng.chance(e.chance) {
                    self.me.energize_ready = self.t + e.cooldown;
                    self.orb_energy(e.energy, "energy_from_energize");
                }
            }
        }
    }

    fn orb_energy(&mut self, x: f64, stat: &str) {
        let Some(f) = self.s.frame.as_ref() else { return };
        self.energy_update();
        let before = self.fs.energy;
        self.fs.energy = (before + x).min(f.resolved.stats.energy_max);
        self.stat_add(stat, self.fs.energy - before);
    }

    fn orb_heal(&mut self, x: f64) {
        self.me_update();
        let before = self.me.health;
        self.me.health = (before + x).min(self.health_max());
        self.stat_add("health_from_orbs", self.me.health - before);
    }

    /// Health damage takes a Health Conversion stack a few seconds later,
    /// one at a time.
    pub(super) fn orb_armor_hit(&mut self) {
        let Some(hc) = self.s.frame.as_ref().and_then(|f| f.resolved.stats.orbs.health_conversion) else { return };
        if self.me.orb_armor > 0 && !self.me.orb_armor_pending {
            self.me.orb_armor_pending = true;
            self.push(self.t + hc.seconds, EvKind::OrbArmorDecay);
        }
    }

    pub(super) fn orb_armor_decay(&mut self) {
        self.me.orb_armor_pending = false;
        self.me.orb_armor = self.me.orb_armor.saturating_sub(1);
    }

    /// Armor from Health Conversion stacks.
    pub(super) fn orb_armor(&self) -> f64 {
        let hc = self.s.frame.as_ref().and_then(|f| f.resolved.stats.orbs.health_conversion);
        hc.map(|h| h.armor * self.me.orb_armor as f64).unwrap_or(0.0)
    }
}
