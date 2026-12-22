//! Many runs summarised: median with the 10–90% range for every number.

use crate::fight::{Gun, PlayerDefense, RunResult, TraceLine};
use crate::scaling::Scaled;
use crate::scenario::{Realism, Scenario};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use wf_engine::rules::RulesReport;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Spread {
    pub median: f64,
    pub p10: f64,
    pub p90: f64,
    pub mean: f64,
}

/// Linear-interpolated percentile of sorted values.
fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let pos = q * (sorted.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64)
}

impl Spread {
    pub fn of(values: impl IntoIterator<Item = f64>) -> Spread {
        let mut v: Vec<f64> = values.into_iter().filter(|x| x.is_finite()).collect();
        if v.is_empty() {
            return Spread::default();
        }
        v.sort_by(f64::total_cmp);
        Spread {
            median: percentile(&v, 0.5),
            p10: percentile(&v, 0.1),
            p90: percentile(&v, 0.9),
            mean: v.iter().sum::<f64>() / v.len() as f64,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AmmoReport {
    pub shots: Spread,
    pub rounds_used: Spread,
    pub rounds_picked_up: Spread,
    pub reloads: Spread,
    /// Share of runs that ran dry, and when (median over those runs).
    pub out_of_ammo_share: f64,
    pub out_of_ammo_at: Option<Spread>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SimReport {
    pub weapon: String,
    pub attack: String,
    pub scenario: Scenario,
    pub realism: Realism,
    pub runs: u32,
    pub seed: u64,
    pub enemies: Vec<Scaled>,
    pub burst_dps: Spread,
    pub sustained_dps: Spread,
    pub total_damage: Spread,
    pub kills: Spread,
    pub kills_per_minute: Spread,
    /// When every enemy died; only over runs that cleared.
    pub clear_time: Option<Spread>,
    pub cleared_share: f64,
    pub time_to_kill: BTreeMap<String, Spread>,
    pub damage_by_source: BTreeMap<String, Spread>,
    pub accuracy: Spread,
    pub ammo: AmmoReport,
    pub buff_uptime: BTreeMap<String, Spread>,
    /// Time-averaged stacks per driven mod or arcane.
    pub buff_stacks: BTreeMap<String, Spread>,
    /// Enemies Bind pulled to a body, per run (when any were).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bind_pulls: Option<Spread>,
    /// The Warframe's casts and energy, when the build has a frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<FrameReport>,
    /// The companion's part, when the build has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub companion: Option<CompanionReport>,
    /// Per weapon, when the build's loadout takes part.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapons: Option<WeaponsReport>,
    /// The melee combo, when a melee weapon fights.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combo: Option<ComboReport>,
    /// Enemies one melee light-attack strike hits, over the runs that
    /// swung (`melee.sweep_arc`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enemies_per_swing: Option<Spread>,
    /// Melee heavy attacks, when the build does them (`melee.heavy_attack`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heavy: Option<HeavyReport>,
    /// What enemies did to the player, when they attack.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survival: Option<SurvivalReport>,
    /// Enemy fire and status effects in numbers to compare with the game.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub incoming: Option<IncomingReport>,
    /// Median damage per second of fight time.
    pub timeline: Vec<f64>,
    /// Per-run distributions (clear time, time to kill, time to death,
    /// DPS), for charts.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub histograms: BTreeMap<String, Histogram>,
    /// The first seconds of run 0, event by event.
    pub trace: Vec<TraceLine>,
    /// Simulated direct damage per pellet (mean over all runs) next to the
    /// calculator's expectation for the first target, as a cross-check.
    pub check: PelletCheck,
    pub notes: Vec<String>,
    pub rules: RulesReport,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct WeaponsReport {
    /// By role ("main", "primary", "secondary", "melee").
    pub by_weapon: BTreeMap<String, WeaponReport>,
    pub swaps: Spread,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct WeaponReport {
    pub damage: Spread,
    /// Share of all damage dealt (weapon hits and their status ticks).
    pub share: Spread,
    pub kills: Spread,
    pub shots: Spread,
    /// Share of the fight it was held.
    pub held: Spread,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ComboReport {
    pub peak: Spread,
    /// The combo multiplier averaged over the fight.
    pub multiplier_avg: Spread,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct HeavyReport {
    /// Heavy attacks per run.
    pub count: Spread,
    /// The combo multiplier they were made at, averaged.
    pub multiplier_avg: Spread,
    /// Share of all damage from their hits (forced Slash ticks count
    /// under Slash).
    pub damage_share: Spread,
}

/// The companion's part, per run (fields plainly named for wf-calib
/// observables: `companion.attacks_per_10s` and so on).
#[derive(Debug, Clone, Default, Serialize)]
pub struct CompanionReport {
    /// Weapon attacks per run (specters and precept hits not counted).
    pub attacks: Spread,
    /// Weapon attacks per 10 s of fight.
    pub attacks_per_10s: Spread,
    /// Damage of all its hits per run, precepts included (status ticks
    /// count under their status).
    pub damage: Spread,
    /// Its precepts' share of that damage, per run.
    pub precept_damage: Spread,
    /// Its hits' share of all damage dealt.
    pub share: Spread,
    /// Enemies whose last damage was the companion's.
    pub kills: Spread,
    /// Status procs its hits applied.
    pub procs: Spread,
    /// Times it switched to a new target.
    pub retargets: Spread,
    /// Enemy hits that landed on it, and their damage.
    pub hits_taken: Spread,
    pub damage_taken: Spread,
    /// Times incapacitated, seconds incapacitated, and that time's share
    /// of the fight.
    pub downs: Spread,
    pub time_downed: Spread,
    pub downed_share: Spread,
    /// Enemy hits Mischief's decoy took.
    pub decoy_hits: Spread,
    /// Enemy attacks a precept's stun, blind or disarm stopped.
    pub attacks_stopped: Spread,
    /// Uses per precept.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub precepts: BTreeMap<String, Spread>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FrameReport {
    pub casts: BTreeMap<String, Spread>,
    /// Channels ended because energy ran out.
    pub channel_drops: Spread,
    /// Seconds the player could not fire waiting for energy.
    pub energy_wait: Spread,
    pub energy_spent: Spread,
    /// What abilities did to enemies, per run: marks, hits, sparks,
    /// explosions, beams, pulses.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub enemy_events: BTreeMap<String, Spread>,
    /// Per-run ability numbers, by plain name (see `RunResult::abilities`):
    /// cast_seconds, cast_seconds_one_handed, energy_from_regen,
    /// energy_from_orbs, spores_infected_peak, spores_bursts,
    /// spores_new_hosts, spores_shot_bursts, spores_live_recasts,
    /// spores_dps_peak, extra_hit_procs, covenant_absorbed, hologram_hits,
    /// magnetize_stored, curse_shared_damage, whipclaw_ensnared_hits,
    /// whipclaw_dome_hits, immolation_full_heat_at,
    /// immolation_heat_drain_energy, inferno_energy, inferno_ring_spreads,
    /// holstered_seconds, penance_shields_sacrificed... Times (`_at`) are
    /// over the runs that reached them; everything else counts 0 for runs
    /// without it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub abilities: BTreeMap<String, Spread>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SurvivalReport {
    /// Share of runs the player was alive at the end (cleared or timed out).
    pub survival_chance: f64,
    /// When the player died, over the runs that died.
    pub time_to_death: Option<Spread>,
    /// Health, shields and armor at the start, and effective hit points
    /// against non-Toxin damage with no abilities up.
    pub defense: PlayerDefense,
    pub ehp: f64,
    pub damage_taken: Spread,
    /// Damage taken per second of fight.
    pub incoming_dps: Spread,
    pub health_lost: Spread,
    pub lowest_health: Spread,
    pub enemy_attacks: Spread,
    pub hits_taken: Spread,
    pub hits_blocked: Spread,
    /// Ranged hits that missed through evasion, per run.
    pub hits_evaded: Spread,
    pub shield_gates: Spread,
    /// Attacks stopped because the enemy was blinded or held.
    pub disarmed: Spread,
    /// How each enemy type attacks, at the scenario level.
    pub attackers: BTreeMap<String, Gun>,
}

/// Survival over the runs, when enemies attacked.
pub fn survival(runs: &[RunResult], defense: &PlayerDefense, attackers: BTreeMap<String, Gun>) -> SurvivalReport {
    let sv: Vec<(&crate::fight::RunSurvival, f64)> =
        runs.iter().filter_map(|r| r.survival.as_ref().map(|s| (s, r.end_time))).collect();
    let n = sv.len().max(1) as f64;
    let s = |f: &dyn Fn(&crate::fight::RunSurvival) -> f64| Spread::of(sv.iter().map(|(x, _)| f(x)));
    let deaths: Vec<f64> = sv.iter().filter_map(|(x, _)| x.died_at).collect();
    SurvivalReport {
        survival_chance: 1.0 - deaths.len() as f64 / n,
        time_to_death: (!deaths.is_empty()).then(|| Spread::of(deaths.iter().copied())),
        ehp: wf_engine::defense::ehp(defense.health, defense.shield, defense.armor, 0.0),
        defense: defense.clone(),
        damage_taken: s(&|x| x.damage_taken),
        incoming_dps: Spread::of(sv.iter().map(|(x, end)| if *end > 0.0 { x.damage_taken / end } else { 0.0 })),
        health_lost: s(&|x| x.health_lost),
        lowest_health: s(&|x| x.lowest_health),
        enemy_attacks: s(&|x| f64::from(x.attacks)),
        hits_taken: s(&|x| f64::from(x.hits)),
        hits_blocked: s(&|x| f64::from(x.blocked)),
        hits_evaded: s(&|x| f64::from(x.evaded)),
        shield_gates: s(&|x| f64::from(x.gates)),
        disarmed: s(&|x| f64::from(x.disarmed)),
        attackers,
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PelletCheck {
    pub simulated_mean: f64,
    pub pellets: u64,
}

/// Counts of values in equal bins from `lo` to `hi`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Histogram {
    pub lo: f64,
    pub hi: f64,
    pub counts: Vec<u32>,
}

impl Histogram {
    pub const BINS: usize = 24;

    pub fn of(values: &[f64]) -> Option<Histogram> {
        let v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
        if v.is_empty() {
            return None;
        }
        let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
        let mut hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if hi - lo < 1e-9 {
            hi = lo + lo.abs().max(1.0) * 0.01;
        }
        let mut counts = vec![0u32; Self::BINS];
        for x in v {
            let i = (((x - lo) / (hi - lo)) * Self::BINS as f64) as usize;
            counts[i.min(Self::BINS - 1)] += 1;
        }
        Some(Histogram { lo, hi, counts })
    }
}

pub fn aggregate(
    runs: &[RunResult],
    head: (String, String, Scenario, Realism, u64, Vec<Scaled>),
    notes: Vec<String>,
) -> SimReport {
    let (weapon, attack, scenario, realism, seed, enemies) = head;
    let s = |f: &dyn Fn(&RunResult) -> f64| Spread::of(runs.iter().map(f));
    let cleared: Vec<f64> = runs.iter().filter_map(|r| r.clear_time).collect();
    let mut ttk: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut sources: BTreeSet<String> = BTreeSet::new();
    let mut buffs: BTreeSet<String> = BTreeSet::new();
    let mut rules: BTreeSet<&'static str> = BTreeSet::new();
    for r in runs {
        for (k, v) in &r.time_to_kill {
            ttk.entry(k.clone()).or_default().extend(v);
        }
        sources.extend(r.damage_by_source.keys().cloned());
        buffs.extend(r.buff_uptime.keys().cloned());
        rules.extend(r.rules.iter().copied());
    }
    let len = runs.iter().map(|r| r.timeline.len()).max().unwrap_or(0);
    let timeline =
        (0..len).map(|i| Spread::of(runs.iter().map(|r| r.timeline.get(i).copied().unwrap_or(0.0))).median).collect();
    let mut histograms = BTreeMap::new();
    let mut hist = |k: String, v: &[f64]| {
        if let Some(h) = Histogram::of(v) {
            histograms.insert(k, h);
        }
    };
    hist("clear_time".into(), &cleared);
    for (k, v) in &ttk {
        hist(format!("time_to_kill {k}"), v);
    }
    hist("sustained_dps".into(), &runs.iter().map(|r| r.sustained_dps).collect::<Vec<_>>());
    hist("time_to_death".into(), &runs.iter().filter_map(|r| r.survival.as_ref()?.died_at).collect::<Vec<_>>());
    let dry: Vec<f64> = runs.iter().filter_map(|r| r.out_of_ammo_at).collect();
    let n = runs.len().max(1) as f64;
    let pellets: u64 = runs.iter().map(|r| r.direct_pellets).sum();
    let direct: f64 = runs.iter().map(|r| r.direct_damage).sum();
    // Alternatives are added by the caller, which has the build.
    let report = wf_engine::rules::report_for(rules, &BTreeMap::new());
    SimReport {
        weapon,
        attack,
        scenario,
        realism,
        runs: runs.len() as u32,
        seed,
        enemies,
        burst_dps: s(&|r| r.burst_dps),
        sustained_dps: s(&|r| r.sustained_dps),
        total_damage: s(&|r| r.total_damage),
        kills: s(&|r| f64::from(r.kills)),
        kills_per_minute: s(&|r| r.kills_per_minute),
        clear_time: (!cleared.is_empty()).then(|| Spread::of(cleared.iter().copied())),
        cleared_share: cleared.len() as f64 / n,
        time_to_kill: ttk.into_iter().map(|(k, v)| (k, Spread::of(v))).collect(),
        damage_by_source: sources
            .into_iter()
            .map(|k| {
                let sp = Spread::of(runs.iter().map(|r| r.damage_by_source.get(&k).copied().unwrap_or(0.0)));
                (k, sp)
            })
            .collect(),
        accuracy: s(&|r| {
            if r.shots > 0 {
                1.0 - f64::from(r.misses) / f64::from(r.shots)
            } else {
                0.0
            }
        }),
        ammo: AmmoReport {
            shots: s(&|r| f64::from(r.shots)),
            rounds_used: s(&|r| r.rounds_used),
            rounds_picked_up: s(&|r| r.rounds_picked_up),
            reloads: s(&|r| f64::from(r.reloads)),
            out_of_ammo_share: dry.len() as f64 / n,
            out_of_ammo_at: (!dry.is_empty()).then(|| Spread::of(dry.iter().copied())),
        },
        bind_pulls: runs.iter().any(|r| r.bind_pulls > 0).then(|| s(&|r| f64::from(r.bind_pulls))),
        companion: runs.iter().any(|r| r.companion.is_some()).then(|| companion_report(runs)),
        weapons: runs.iter().any(|r| !r.weapons.is_empty()).then(|| {
            let roles: BTreeSet<String> = runs.iter().flat_map(|r| r.weapons.keys().cloned()).collect();
            let get = |r: &RunResult, k: &str| r.weapons.get(k).cloned().unwrap_or_default();
            WeaponsReport {
                by_weapon: roles
                    .into_iter()
                    .map(|k| {
                        let w = WeaponReport {
                            damage: s(&|r| get(r, &k).damage),
                            share: s(&|r| if r.total_damage > 0.0 { get(r, &k).damage / r.total_damage } else { 0.0 }),
                            kills: s(&|r| f64::from(get(r, &k).kills)),
                            shots: s(&|r| f64::from(get(r, &k).shots)),
                            held: s(&|r| if r.end_time > 0.0 { get(r, &k).held / r.end_time } else { 0.0 }),
                        };
                        (k, w)
                    })
                    .collect(),
                swaps: s(&|r| f64::from(r.swaps)),
            }
        }),
        combo: runs.iter().any(|r| r.combo_peak > 0).then(|| ComboReport {
            peak: s(&|r| f64::from(r.combo_peak)),
            multiplier_avg: s(&|r| r.combo_multiplier_avg),
        }),
        heavy: runs.iter().any(|r| r.heavies > 0).then(|| HeavyReport {
            count: s(&|r| f64::from(r.heavies)),
            multiplier_avg: Spread::of(
                runs.iter().filter(|r| r.heavies > 0).map(|r| r.heavy_multiplier_sum / f64::from(r.heavies)),
            ),
            damage_share: s(&|r| if r.total_damage > 0.0 { r.heavy_damage / r.total_damage } else { 0.0 }),
        }),
        enemies_per_swing: runs.iter().any(|r| r.swings > 0).then(|| {
            Spread::of(runs.iter().filter(|r| r.swings > 0).map(|r| f64::from(r.swing_hits) / f64::from(r.swings)))
        }),
        frame: runs.iter().any(|r| !r.casts.is_empty()).then(|| {
            let names: BTreeSet<String> = runs.iter().flat_map(|r| r.casts.keys().cloned()).collect();
            FrameReport {
                casts: names
                    .into_iter()
                    .map(|k| {
                        let sp = Spread::of(runs.iter().map(|r| f64::from(r.casts.get(&k).copied().unwrap_or(0))));
                        (k, sp)
                    })
                    .collect(),
                channel_drops: s(&|r| f64::from(r.channel_drops)),
                energy_wait: s(&|r| r.energy_wait),
                energy_spent: s(&|r| r.energy_spent),
                enemy_events: runs
                    .iter()
                    .flat_map(|r| r.ability_events.keys().cloned())
                    .collect::<BTreeSet<String>>()
                    .into_iter()
                    .map(|k| {
                        let sp =
                            Spread::of(runs.iter().map(|r| f64::from(r.ability_events.get(&k).copied().unwrap_or(0))));
                        (k, sp)
                    })
                    .collect(),
                abilities: runs
                    .iter()
                    .flat_map(|r| r.abilities.keys().cloned())
                    .collect::<BTreeSet<String>>()
                    .into_iter()
                    .map(|k| {
                        let sp = if k.ends_with("_at") {
                            Spread::of(runs.iter().filter_map(|r| r.abilities.get(&k).copied()))
                        } else {
                            Spread::of(runs.iter().map(|r| r.abilities.get(&k).copied().unwrap_or(0.0)))
                        };
                        (k, sp)
                    })
                    .collect(),
            }
        }),
        buff_stacks: buffs
            .iter()
            .map(|k| (k.clone(), Spread::of(runs.iter().map(|r| r.buff_stacks.get(k).copied().unwrap_or(0.0)))))
            .collect(),
        buff_uptime: buffs
            .into_iter()
            .map(|k| {
                let sp = Spread::of(runs.iter().map(|r| r.buff_uptime.get(&k).copied().unwrap_or(0.0)));
                (k, sp)
            })
            .collect(),
        survival: None,
        incoming: None,
        timeline,
        histograms,
        trace: runs.first().map(|r| r.trace.clone()).unwrap_or_default(),
        check: PelletCheck { simulated_mean: if pellets > 0 { direct / pellets as f64 } else { 0.0 }, pellets },
        notes,
        rules: report,
    }
}

// enemy realism ------------------------------------------------------------

/// Enemy fire and status effects on the player, per run, named for
/// comparing with Simulacrum recordings. Rates per 10 s count from spawn
/// to the end of the fight or to being downed.
#[derive(Debug, Clone, Serialize)]
pub struct IncomingReport {
    /// Shots (swings) per enemy per 10 s it was alive.
    pub shots_per_enemy_10s: Spread,
    /// What the fire model gives one enemy of each type in 10 s from its
    /// first shot, in the open (average pauses, no line-of-sight breaks).
    pub model_shots_10s: BTreeMap<String, f64>,
    /// Bursts per enemy per 10 s alive.
    pub bursts_per_enemy_10s: Spread,
    /// Pellets that reached the player (blocked ones included) per 10 s.
    pub hits_per_10s: Spread,
    /// Share of pellets fired that reached the player.
    pub hit_share: Spread,
    /// Damage to Overguard, shields and health per hit that landed.
    pub damage_per_hit: Spread,
    /// When the player was downed, over the runs that went down.
    pub time_to_down: Option<Spread>,
    pub downed_share: f64,
    /// Mean distance of the shooter over shots.
    pub shot_distance: Spread,
    pub reloads: Spread,
    pub cover_pauses: Spread,
    /// Status procs on the player per run and per 10 s, by type.
    pub procs: BTreeMap<String, Spread>,
    pub procs_per_10s: BTreeMap<String, Spread>,
    /// Damage from status ticks per run, by type, and their share of all
    /// damage taken.
    pub status_damage: BTreeMap<String, Spread>,
    pub status_damage_share: Spread,
    pub energy_drained: Spread,
}

/// The incoming numbers over the runs, when enemies attacked.
pub fn incoming(runs: &[RunResult], attackers: &BTreeMap<String, Gun>) -> Option<IncomingReport> {
    use crate::fight::enemy_ai::RunIncoming;
    let v: Vec<&RunIncoming> = runs.iter().filter_map(|r| r.incoming.as_ref()).collect();
    if v.is_empty() {
        return None;
    }
    let per = |x: f64, secs: f64| if secs > 0.0 { x * 10.0 / secs } else { 0.0 };
    let s = |f: &dyn Fn(&RunIncoming) -> f64| Spread::of(v.iter().map(|x| f(x)));
    let downs: Vec<f64> = v.iter().filter_map(|x| x.downed_at).collect();
    let kinds: BTreeSet<&String> = v.iter().flat_map(|x| x.procs.keys().chain(x.status_damage.keys())).collect();
    let by_kind = |f: &dyn Fn(&RunIncoming, &str) -> f64| -> BTreeMap<String, Spread> {
        kinds.iter().map(|k| ((*k).clone(), Spread::of(v.iter().map(|x| f(x, k))))).collect()
    };
    let procs = |x: &RunIncoming, k: &str| f64::from(x.procs.get(k).copied().unwrap_or(0));
    let sdmg = |x: &RunIncoming, k: &str| x.status_damage.get(k).copied().unwrap_or(0.0);
    let damage_taken: Vec<f64> = runs.iter().filter_map(|r| r.survival.as_ref().map(|s| s.damage_taken)).collect();
    Some(IncomingReport {
        shots_per_enemy_10s: s(&|x| per(f64::from(x.shots), x.enemy_seconds)),
        model_shots_10s: attackers
            .iter()
            .map(|(k, g)| (k.clone(), crate::fight::enemy_ai::expected_shots(g, 10.0)))
            .collect(),
        bursts_per_enemy_10s: s(&|x| per(f64::from(x.bursts), x.enemy_seconds)),
        hits_per_10s: s(&|x| per(f64::from(x.hits), x.seconds)),
        hit_share: s(&|x| if x.pellets > 0 { f64::from(x.hits) / f64::from(x.pellets) } else { 0.0 }),
        damage_per_hit: Spread::of(
            v.iter().filter(|x| x.hits_landed > 0).map(|x| x.hit_damage / f64::from(x.hits_landed)),
        ),
        time_to_down: (!downs.is_empty()).then(|| Spread::of(downs.iter().copied())),
        downed_share: downs.len() as f64 / v.len() as f64,
        shot_distance: Spread::of(v.iter().filter(|x| x.shots > 0).map(|x| x.shot_distance / f64::from(x.shots))),
        reloads: s(&|x| f64::from(x.reloads)),
        cover_pauses: s(&|x| f64::from(x.cover_pauses)),
        procs: by_kind(&procs),
        procs_per_10s: by_kind(&|x, k| per(procs(x, k), x.seconds)),
        status_damage: by_kind(&sdmg),
        status_damage_share: Spread::of(v.iter().zip(damage_taken.iter().chain(std::iter::repeat(&0.0))).map(
            |(x, total)| {
                let st: f64 = x.status_damage.values().sum();
                if *total > 0.0 {
                    st / total
                } else {
                    0.0
                }
            },
        )),
        energy_drained: s(&|x| x.energy_drained),
    })
}

fn companion_report(runs: &[RunResult]) -> CompanionReport {
    let c = |r: &RunResult| r.companion.clone().unwrap_or_default();
    let s = |f: &dyn Fn(&RunResult) -> f64| Spread::of(runs.iter().map(f));
    let names: BTreeSet<String> = runs.iter().flat_map(|r| c(r).precepts.into_keys()).collect();
    CompanionReport {
        attacks: s(&|r| f64::from(c(r).attacks)),
        attacks_per_10s: s(&|r| if r.end_time > 0.0 { f64::from(c(r).attacks) * 10.0 / r.end_time } else { 0.0 }),
        damage: s(&|r| c(r).damage),
        precept_damage: s(&|r| c(r).precept_damage),
        share: s(&|r| if r.total_damage > 0.0 { c(r).damage / r.total_damage } else { 0.0 }),
        kills: s(&|r| f64::from(c(r).kills)),
        procs: s(&|r| f64::from(c(r).procs)),
        retargets: s(&|r| f64::from(c(r).retargets)),
        hits_taken: s(&|r| f64::from(c(r).hits_taken)),
        damage_taken: s(&|r| c(r).damage_taken),
        downs: s(&|r| f64::from(c(r).downs)),
        time_downed: s(&|r| c(r).time_downed),
        downed_share: s(&|r| if r.end_time > 0.0 { c(r).time_downed / r.end_time } else { 0.0 }),
        decoy_hits: s(&|r| f64::from(c(r).decoy_hits)),
        attacks_stopped: s(&|r| f64::from(c(r).attacks_stopped)),
        precepts: names
            .into_iter()
            .map(|k| {
                let sp = s(&|r| f64::from(c(r).precepts.get(&k).copied().unwrap_or(0)));
                (k, sp)
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_percentiles() {
        let s = Spread::of((1..=11).map(f64::from));
        assert_eq!((s.median, s.p10, s.p90, s.mean), (6.0, 2.0, 10.0, 6.0));
        assert_eq!(Spread::of(vec![]), Spread::default());
    }
}
