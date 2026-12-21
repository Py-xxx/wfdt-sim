//! The fast score that decides which builds reach the simulator
//! (`opt.screening`): health damage per shot × sustained shots per second
//! against the scenario's first enemy, with status stacks estimated from
//! the build's own proc rates.

use std::collections::BTreeMap;
use wf_core::{Attack, DamageType, TriggerType, Weapon};
use wf_engine::calc::{calculate, ResolvedMod, Timing};
use wf_engine::target::{Statuses, Target};
use wf_engine::{condition, Build};

/// Stacks assumed for arcanes that reset after Big Critical Hits.
const RESET_ARCANE_STACKS: f64 = 5.0;
const STATUS_SECONDS: f64 = 6.0;

#[derive(Debug, Clone)]
pub struct Screener {
    pub weapon: Weapon,
    pub attack_index: usize,
    pub base: Build,
    pub target: Target,
    pub aiming: bool,
    pub max_semi_rate: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Screen {
    pub value: f64,
    /// Elemental damage types the build deals, sorted (`Corrosive`, `Viral`).
    pub elements: Vec<String>,
}

/// Shots per second over magazines and reloads.
pub fn sustained_rate(t: &Timing, max_semi_rate: f64) -> f64 {
    let fr = t.fire_rate.max(1e-6);
    let efr = match &t.trigger {
        Some(TriggerType::Charge) | Some(TriggerType::AutoCharge) => 1.0 / (t.charge_time.unwrap_or(0.0) + 1.0 / fr),
        Some(TriggerType::Burst) | Some(TriggerType::AutoBurst) => {
            let n = t.burst_count.unwrap_or(1.0).max(1.0);
            n / (1.0 / fr + (n - 1.0) * t.burst_delay.unwrap_or(0.0))
        }
        Some(TriggerType::Semi) => fr.min(max_semi_rate),
        _ => fr,
    };
    match (t.magazine, t.reload_time) {
        (Some(mag), Some(reload)) if reload > 0.0 => {
            let shots = mag / t.ammo_cost.max(1e-6);
            shots / (shots / efr + reload)
        }
        _ => efr,
    }
}

impl Screener {
    /// The stacks screening assumes for conditional effects.
    fn stacks(&self, mods: &[ResolvedMod]) -> BTreeMap<String, f64> {
        let mut out = self.base.stacks.clone();
        for m in mods {
            let mut n: f64 = 0.0;
            for s in &m.stats {
                let c = condition::parse(s);
                let Some(trig) = c.trigger.as_deref() else { continue };
                n = n.max(if c.reset_after_big_crits.is_some() {
                    RESET_ARCANE_STACKS
                } else if trig.eq_ignore_ascii_case("When Aiming") {
                    if self.aiming {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    f64::from(c.max_stacks.unwrap_or(1))
                });
            }
            if n > 0.0 && !out.keys().any(|k| k.eq_ignore_ascii_case(&m.name)) {
                out.insert(m.name.clone(), n);
            }
        }
        out
    }

    pub fn score(&self, mods: Vec<ResolvedMod>) -> Screen {
        let mut build = self.base.clone();
        build.stacks = self.stacks(&mods);
        let attack: &Attack = &self.weapon.attacks[self.attack_index];
        let first = calculate(&self.weapon, attack, &mods, &build, &self.target);
        let rate = sustained_rate(&first.modded.timing, self.max_semi_rate);
        let keep = STATUS_SECONDS * (1.0 + first.modded.status_duration).max(0.0);
        let mut st = Statuses::default();
        for o in &first.status.odds {
            let stacks = (o.per_shot * rate * keep).min(10.0);
            let n = stacks.round() as u32;
            match o.damage_type {
                DamageType::Viral => st.viral = n,
                DamageType::Magnetic => st.magnetic = n,
                DamageType::Corrosive => st.corrosive = n,
                DamageType::Cold => st.cold = n,
                DamageType::Puncture => st.puncture = n,
                DamageType::Tau => st.tau = n,
                DamageType::Heat => st.heat = stacks >= 0.5,
                _ if stacks >= 0.5 => st.other_types += 1,
                _ => {}
            }
        }
        let target = Target { statuses: st, ..self.target.clone() };
        let hit = calculate(&self.weapon, attack, &mods, &build, &target);
        let rate = sustained_rate(&hit.modded.timing, self.max_semi_rate);
        let mut elements: Vec<String> = hit
            .modded
            .quantized
            .iter()
            .filter(|(dt, v)| **v > 0.0 && (dt.is_primary_element() || dt.is_secondary_element()))
            .map(|(dt, _)| dt.as_str().to_string())
            .collect();
        elements.sort();
        Screen { value: hit.expected.total_health_per_shot * rate, elements }
    }
}
