//! What the simulator needs from one hit-calculator result: per crit tier,
//! the damage to each layer and the raw DoT / Blast values a proc carries.
//! Profiles are cached per target state, so the calculator runs once per
//! distinct situation rather than once per pellet.

use wf_core::DamageType;
use wf_engine::calc::{HitReport, Layers, Timing};

#[derive(Debug, Clone)]
pub struct DotSpec {
    pub damage_type: DamageType,
    /// Slash ticks as Cinematic (ignores armor).
    pub tick_type: DamageType,
    pub ticks: u32,
    /// Raw tick before the target's defenses, per crit tier index.
    pub raw: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct Profile {
    pub attack_name: String,
    pub timing: Timing,
    pub multishot: f64,
    /// Probability of each crit tier (same order as `tiers`).
    pub crit_weights: Vec<f64>,
    pub tier_numbers: Vec<u32>,
    /// One pellet's damage per tier, extra hits included.
    pub tiers: Vec<Layers>,
    /// Status chance per pellet on this target (Tau included).
    pub status_chance: f64,
    pub types: Vec<DamageType>,
    pub type_weights: Vec<f64>,
    pub forced: Vec<DamageType>,
    pub dots: Vec<DotSpec>,
    /// Blast H per tier (stored damage of one stack).
    pub blast_h: Vec<f64>,
    pub blast_cap: u32,
    pub status_duration: f64,
    /// The calculator's expected health damage per pellet.
    pub expected_pellet_health: f64,
    /// Share of the hit that range falloff does not reduce (the Condition
    /// Overload part of an Adding attack).
    pub falloff_exempt: f64,
    /// One pellet's damage after mods, before crits, faction and the
    /// target (what Magnetize stores a share of).
    pub raw_pellet: f64,
    /// Per tier: the extra hits' forced procs (type, raw tick, ticks), as
    /// Toxic Lash's Toxin (`extra_hit.forced_proc`).
    pub extra_procs: Vec<Vec<(DamageType, f64, u32)>>,
}

impl Profile {
    pub fn from_report(r: &HitReport) -> Profile {
        let tiers = r
            .tiers
            .iter()
            .map(|t| {
                let mut l = t.damage.clone();
                for e in &t.extra_hits {
                    l.add(&e.damage, 1.0);
                }
                l
            })
            .collect();
        let dots = r
            .status
            .dots
            .iter()
            .map(|d| DotSpec {
                damage_type: d.damage_type.clone(),
                tick_type: d.tick_type.clone(),
                ticks: d.ticks,
                raw: d.tick_by_tier.iter().map(|(_, raw, _)| *raw).collect(),
            })
            .collect();
        let (blast_h, blast_cap) = match &r.status.blast {
            Some(b) => (b.stored_by_tier.iter().map(|(_, h)| *h).collect(), b.stack_cap),
            None => (vec![], 10),
        };
        Profile {
            attack_name: r.attack.clone(),
            timing: r.modded.timing.clone(),
            multishot: r.modded.multishot,
            crit_weights: r.tiers.iter().map(|t| t.probability).collect(),
            tier_numbers: r.tiers.iter().map(|t| t.tier).collect(),
            tiers,
            status_chance: r.modded.status_chance_on_target,
            types: r.status.odds.iter().map(|o| o.damage_type.clone()).collect(),
            type_weights: r.status.odds.iter().map(|o| o.share).collect(),
            forced: r
                .status
                .forced
                .iter()
                .map(|f| DamageType::parse_name(f))
                .filter(|d| !matches!(d, DamageType::Other(_) | DamageType::True | DamageType::Cinematic))
                .collect(),
            dots,
            blast_h,
            blast_cap,
            status_duration: r.modded.status_duration,
            expected_pellet_health: r.expected.per_pellet.health,
            falloff_exempt: r.modded.condition_overload.falloff_exempt,
            raw_pellet: r.modded.total_per_pellet / (1.0 + r.modded.faction_bonus).max(1e-9),
            extra_procs: r
                .tiers
                .iter()
                .map(|t| {
                    t.extra_hits
                        .iter()
                        .filter_map(|e| e.proc_tick.map(|(tick, n)| (e.damage_type.clone(), tick, n)))
                        .collect()
                })
                .collect(),
        }
    }

    pub fn dot(&self, dt: &DamageType) -> Option<&DotSpec> {
        self.dots.iter().find(|d| &d.damage_type == dt)
    }
}
